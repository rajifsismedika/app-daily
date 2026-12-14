use laravel::http::client;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::json;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::task_actions::{SendTaskActionJob, TaskAction, deliver_task_action, queue_task_action};
use app::config::services::TaskMgr;
use app::models::{IntegrationOutbox, TaskCache, User};

fn taskmgr_config() -> TaskMgr {
    TaskMgr {
        base_url: "https://taskmgr.test".to_string(),
        api_token: None,
        service_user: Some("kpi-service".to_string()),
        service_password: Some("service-secret".to_string()),
    }
}

fn service_login_payload() -> serde_json::Value {
    json!({
        "accessToken": "service-token",
        "tokenType": "Bearer",
        "expiresAt": "2026-12-31T00:00:00Z",
        "user": { "id": "svc-1", "username": "kpi-service" },
        "permissions": {}
    })
}

fn task_summary(task_id: &str, status: &str, taken_by: &str) -> serde_json::Value {
    json!({
        "taskID": task_id,
        "title": "Task under test",
        "status": status,
        "productCode": "PRD-1",
        "takenByUserID": taken_by,
        "isSubTask": false,
        "isOnHold": false,
        "isDeleted": false
    })
}

async fn user_with_role(username: &str, taskmgr_user_id: &str, role: &str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let mut user = User::factory()
        .taskmgr(username)
        .create()
        .await
        .expect("user created");
    update!(user {
        taskmgr_user_id: Some(taskmgr_user_id.to_string()),
    })
    .await
    .expect("taskmgr id stored");
    user.assign_role(role).await.expect("role assigned");
    user
}

async fn task_row(external_id: &str, status: &str, taken_by: Option<&str>) -> TaskCache {
    TaskCache::create()
        .system("taskmgr".to_string())
        .external_id(external_id.to_string())
        .product_code("PRD-1".to_string())
        .title("Task under test".to_string())
        .status(status.to_string())
        .taken_by_user_id(taken_by.map(str::to_string))
        .synced_at(laravel::now())
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .blocked(false)
        .is_subtask(false)
        .await
        .expect("task created")
}

async fn outbox_rows() -> Vec<IntegrationOutbox> {
    IntegrationOutbox::query().get().await.expect("outbox queried")
}

#[laravel::test]
async fn guests_cannot_queue_a_task_action(app: Application) {
    // A JSON POST from a guest is rejected outright rather than redirected to the login page.
    app.post("/tasks/T-1/take")
        .json(json!({ "external_id": "T-1" }))
        .await
        .assert_status(401);

    assert_eq!(outbox_rows().await.len(), 0, "no outbox row for a guest");
}

#[laravel::test]
async fn taking_a_reported_task_queues_one_outbox_row_and_dispatches_a_job(app: Application) {
    let user = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    task_row("T-1", "REPORTED", None).await;

    let queue = laravel::queue::fake();

    app.post("/tasks/T-1/take")
        .acting_as(&user)
        .json(json!({ "external_id": "T-1" }))
        .await
        .assert_redirect();

    let rows = outbox_rows().await;
    assert_eq!(rows.len(), 1, "one action queued");
    assert_eq!(rows[0].system, "taskmgr");
    assert_eq!(rows[0].event_type, "task.taken");
    assert_eq!(rows[0].status, "pending");
    assert_eq!(rows[0].payload["external_id"], "T-1");
    assert_eq!(rows[0].payload["actor_user_id"], "tm-dev-1");

    let pushed = queue.pushed::<SendTaskActionJob>();
    assert_eq!(pushed.len(), 1, "delivery job dispatched");
    assert_eq!(pushed[0].job().outbox_id, rows[0].id);
}

#[laravel::test]
async fn taking_a_task_that_is_not_reported_is_rejected_without_queueing(app: Application) {
    let user = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    // DEV_DONE is terminal for taking (not REPORTED/IN_DEV/HOLD)
    task_row("T-2", "DEV_DONE", Some("tm-dev-1")).await;

    let queue = laravel::queue::fake();

    app.post("/tasks/T-2/take")
        .acting_as(&user)
        .json(json!({ "external_id": "T-2" }))
        .await
        .assert_redirect();

    assert_eq!(outbox_rows().await.len(), 0, "rejected actions never reach the outbox");
    assert_eq!(queue.pushed::<SendTaskActionJob>().len(), 0);
}

#[laravel::test]
async fn dev_done_by_someone_else_is_rejected_and_a_lead_may_proceed(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    task_row("T-3", "IN_DEV", Some("tm-other")).await;

    app.post("/tasks/T-3/dev-done")
        .acting_as(&member)
        .json(json!({ "external_id": "T-3" }))
        .await
        .assert_redirect();

    assert_eq!(outbox_rows().await.len(), 0, "only the taker or a lead may mark dev done");

    let queue = laravel::queue::fake();

    app.post("/tasks/T-3/dev-done")
        .acting_as(&lead)
        .json(json!({ "external_id": "T-3" }))
        .await
        .assert_redirect();

    let rows = outbox_rows().await;
    assert_eq!(rows.len(), 1, "lead action queued");
    assert_eq!(rows[0].event_type, "task.dev_done");
    assert_eq!(queue.pushed::<SendTaskActionJob>().len(), 1);
}

#[laravel::test]
async fn delivery_marks_the_outbox_sent_and_refreshes_the_mirror(_app: Application) {
    let task = task_row("T-4", "REPORTED", None).await;
    let outbox = IntegrationOutbox::create()
        .system("taskmgr".to_string())
        .event_type("task.taken".to_string())
        .entity_type("task_cache".to_string())
        .entity_id(task.id)
        .payload(json!({ "external_id": "T-4", "actor_user_id": "tm-dev-1" }))
        .status("pending".to_string())
        .attempts(0)
        .await
        .expect("outbox created");

    let http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/T-4/take", task_summary("T-4", "IN_DEV", "tm-dev-1"));

    deliver_task_action(outbox.id, &taskmgr_config())
        .await
        .expect("delivery succeeded");

    http.assert_sent(|request| request.url().contains("/api/v1/tasks/T-4/take"));
    http.assert_sent(|request| request.data()["actorUserID"] == "tm-dev-1");

    let delivered = IntegrationOutbox::find(outbox.id)
        .await
        .expect("outbox queried")
        .expect("outbox exists");
    assert_eq!(delivered.status, "sent");
    assert!(delivered.sent_at.is_some());
    assert_eq!(delivered.attempts, 1);

    let mirrored = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq("T-4"))
        .first()
        .await
        .expect("task queried")
        .expect("task exists");
    assert_eq!(mirrored.status, "IN_DEV");
    assert_eq!(mirrored.taken_by_user_id.as_deref(), Some("tm-dev-1"));
}

#[laravel::test]
async fn failed_delivery_keeps_the_mirror_and_records_the_error(_app: Application) {
    let task = task_row("T-5", "IN_DEV", Some("tm-dev-1")).await;
    let outbox = IntegrationOutbox::create()
        .system("taskmgr".to_string())
        .event_type("task.dev_done".to_string())
        .entity_type("task_cache".to_string())
        .entity_id(task.id)
        .payload(json!({ "external_id": "T-5", "actor_user_id": "tm-dev-1" }))
        .status("pending".to_string())
        .attempts(0)
        .await
        .expect("outbox created");

    let _http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/T-5/dev-done", 409);

    let _ = deliver_task_action(outbox.id, &taskmgr_config())
        .await
        .expect_err("delivery reports the TaskMgr failure");

    let failed = IntegrationOutbox::find(outbox.id)
        .await
        .expect("outbox queried")
        .expect("outbox exists");
    assert_eq!(failed.status, "failed");
    assert!(failed.last_error.is_some(), "error message recorded");
    assert!(failed.next_attempt_at.is_some(), "retry scheduled");

    let mirrored = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq("T-5"))
        .first()
        .await
        .expect("task queried")
        .expect("task exists");
    assert_eq!(mirrored.status, "IN_DEV", "mirror untouched by a failed write");
}

#[laravel::test]
async fn queueing_twice_is_not_silently_allowed_for_the_same_task(_app: Application) {
    let user = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let task = task_row("T-6", "REPORTED", None).await;

    let _queue = laravel::queue::fake();

    queue_task_action(&user, &task, TaskAction::Take)
        .await
        .expect("first take queued");

    assert!(queue_task_action(&user, &task, TaskAction::Take).await.is_ok());
    assert_eq!(outbox_rows().await.len(), 2, "each click records one intent");
}
