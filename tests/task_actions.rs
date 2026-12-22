use std::sync::{Arc, Mutex};

use laravel::http::client;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::json;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::task_actions::{SendTaskActionJob, TaskAction, deliver_task_action, queue_task_action};
use app::actions::worklog::{load_web_session, store_web_session};
use app::config::services::TaskMgr;
use app::integration::taskmgr::{TakeoverGateway, TakeoverOutcome, TaskMgrWeb, WebAssignOutcome, WebSession};
use app::models::{IntegrationOutbox, TaskAssignmentEvent, TaskCache, User};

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

    let mut user = User::factory().taskmgr(username).create().await.expect("user created");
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

fn web_session() -> WebSession {
    WebSession {
        cookie: "taskmgn_session=abc; taskmgn_csrf=csrf-1".to_string(),
        csrf_token: "csrf-1".to_string(),
    }
}

/// Records the session and task id each takeover post was made with.
#[derive(Clone)]
struct FakeTakeover {
    outcome: TakeoverOutcome,
    calls: Arc<Mutex<Vec<(String, String)>>>,
}

impl FakeTakeover {
    fn replying(outcome: TakeoverOutcome) -> Self {
        Self {
            outcome,
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn calls(&self) -> Vec<(String, String)> {
        self.calls.lock().expect("calls lock").clone()
    }
}

impl TakeoverGateway for FakeTakeover {
    fn post_takeover(
        &self,
        _base_url: &str,
        session: &WebSession,
        external_id: &str,
    ) -> impl std::future::Future<Output = TakeoverOutcome> + Send {
        let outcome = self.outcome.clone();
        let calls = self.calls.clone();
        let cookie = session.cookie.clone();
        let external_id = external_id.to_string();

        async move {
            calls.lock().expect("calls lock").push((cookie, external_id));
            outcome
        }
    }

    async fn post_assignment(
        &self,
        _base_url: &str,
        _session: &WebSession,
        _external_id: &str,
        _target_user_id: &str,
        _task_status: &str,
    ) -> WebAssignOutcome {
        WebAssignOutcome::Unreachable("not faked".to_string())
    }
}

/// Records the session, task id and target user each assignment post was made with.
#[derive(Clone)]
struct FakeAssign {
    outcome: WebAssignOutcome,
    calls: Arc<Mutex<Vec<(String, String, String, String)>>>,
}

impl FakeAssign {
    fn replying(outcome: WebAssignOutcome) -> Self {
        Self {
            outcome,
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn calls(&self) -> Vec<(String, String, String, String)> {
        self.calls.lock().expect("calls lock").clone()
    }
}

impl TakeoverGateway for FakeAssign {
    async fn post_takeover(&self, _base_url: &str, _session: &WebSession, _external_id: &str) -> TakeoverOutcome {
        TakeoverOutcome::Unreachable("not faked".to_string())
    }

    fn post_assignment(
        &self,
        _base_url: &str,
        session: &WebSession,
        external_id: &str,
        target_user_id: &str,
        task_status: &str,
    ) -> impl std::future::Future<Output = WebAssignOutcome> + Send {
        let outcome = self.outcome.clone();
        let calls = self.calls.clone();
        let cookie = session.cookie.clone();
        let external_id = external_id.to_string();
        let target_user_id = target_user_id.to_string();
        let task_status = task_status.to_string();

        async move {
            calls
                .lock()
                .expect("calls lock")
                .push((cookie, external_id, target_user_id, task_status));
            outcome
        }
    }
}

async fn assign_outbox(
    task: &TaskCache,
    actor_user_id: &str,
    actor_employee_id: i64,
    target_user_id: &str,
) -> IntegrationOutbox {
    IntegrationOutbox::create()
        .system("taskmgr".to_string())
        .event_type("task.assigned".to_string())
        .entity_type("task_cache".to_string())
        .entity_id(task.id)
        .payload(json!({
            "external_id": task.external_id,
            "target_user_id": target_user_id,
            "target_employee_id": 1,
            "actor_user_id": actor_user_id,
            "actor_employee_id": actor_employee_id,
        }))
        .status("pending".to_string())
        .attempts(0)
        .await
        .expect("outbox created")
}

async fn takeover_outbox(task: &TaskCache, actor_user_id: &str, actor_employee_id: i64) -> IntegrationOutbox {
    IntegrationOutbox::create()
        .system("taskmgr".to_string())
        .event_type("task.takeover".to_string())
        .entity_type("task_cache".to_string())
        .entity_id(task.id)
        .payload(json!({
            "external_id": task.external_id,
            "actor_user_id": actor_user_id,
            "actor_employee_id": actor_employee_id,
        }))
        .status("pending".to_string())
        .attempts(0)
        .await
        .expect("outbox created")
}

async fn reload_outbox(id: i64) -> IntegrationOutbox {
    IntegrationOutbox::find(id)
        .await
        .expect("outbox queried")
        .expect("outbox exists")
}

async fn reload_task(external_id: &str) -> TaskCache {
    TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(external_id))
        .first()
        .await
        .expect("task queried")
        .expect("task exists")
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

    assert_eq!(
        outbox_rows().await.len(),
        0,
        "only the taker or a lead may mark dev done"
    );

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

    deliver_task_action(outbox.id, &taskmgr_config(), &TaskMgrWeb)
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

    let _ = deliver_task_action(outbox.id, &taskmgr_config(), &TaskMgrWeb)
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

#[laravel::test]
async fn taking_over_without_the_permission_is_refused(app: Application) {
    // No role: nobody granted tasks.takeover to this account.
    let nobody = User::factory().taskmgr("no.role").create().await.expect("user created");
    task_row("T-7", "IN_DEV", Some("tm-other")).await;
    let queue = laravel::queue::fake();

    app.post("/tasks/T-7/takeover")
        .acting_as(&nobody)
        .json(json!({ "external_id": "T-7" }))
        .await
        .assert_status(403);

    assert_eq!(outbox_rows().await.len(), 0, "no outbox row without tasks.takeover");
    assert_eq!(queue.pushed::<SendTaskActionJob>().len(), 0);
}

#[laravel::test]
async fn a_lead_queues_a_web_takeover_for_an_in_dev_task_of_someone_else(app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    task_row("T-8", "IN_DEV", Some("tm-other")).await;
    let queue = laravel::queue::fake();

    app.post("/tasks/T-8/takeover")
        .acting_as(&lead)
        .json(json!({ "external_id": "T-8" }))
        .await
        .assert_redirect();

    let rows = outbox_rows().await;
    assert_eq!(rows.len(), 1, "one takeover queued");
    assert_eq!(rows[0].event_type, "task.takeover");
    assert_eq!(rows[0].status, "pending");
    assert_eq!(rows[0].payload["external_id"], "T-8");
    assert_eq!(rows[0].payload["actor_user_id"], "tm-lead-1");
    assert_eq!(rows[0].payload["actor_employee_id"], lead.id as i64);
    assert_eq!(queue.pushed::<SendTaskActionJob>().len(), 1);
}

#[laravel::test]
async fn take_over_is_denied_for_own_tasks_other_statuses_and_users_without_the_permission(_app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;

    let own = task_row("T-9", "IN_DEV", Some("tm-lead-1")).await;
    assert!(
        TaskAction::TakeOver.allowed(&own, &lead).await.is_err(),
        "own task cannot be taken over"
    );

    let reported = task_row("T-10", "REPORTED", Some("tm-other")).await;
    assert!(
        TaskAction::TakeOver.allowed(&reported, &lead).await.is_err(),
        "REPORTED goes through Take, not takeover-dev"
    );

    let untaken = task_row("T-11", "IN_DEV", None).await;
    assert!(
        TaskAction::TakeOver.allowed(&untaken, &lead).await.is_err(),
        "nothing to take over when nobody holds the task"
    );

    let others = task_row("T-12", "IN_DEV", Some("tm-other")).await;
    TaskAction::TakeOver
        .allowed(&others, &member)
        .await
        .expect("members may take over someone else's IN_DEV task");
    TaskAction::TakeOver
        .allowed(&others, &lead)
        .await
        .expect("lead may take over someone else's IN_DEV task");

    let nobody = User::factory().taskmgr("no.role").create().await.expect("user created");
    assert!(
        TaskAction::TakeOver.allowed(&others, &nobody).await.is_err(),
        "a user without tasks.takeover cannot take over"
    );
}

#[laravel::test]
async fn takeover_delivery_posts_the_users_session_and_records_the_assignment(_app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    let task = task_row("T-13", "IN_DEV", Some("tm-other")).await;
    store_web_session(lead.id as i64, &web_session())
        .await
        .expect("session stored");
    let outbox = takeover_outbox(&task, "tm-lead-1", lead.id as i64).await;

    let gateway = FakeTakeover::replying(TakeoverOutcome::Taken);
    deliver_task_action(outbox.id, &taskmgr_config(), &gateway)
        .await
        .expect("takeover delivered");

    let calls = gateway.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, web_session().cookie);
    assert_eq!(calls[0].1, "T-13");

    let delivered = reload_outbox(outbox.id).await;
    assert_eq!(delivered.status, "sent");
    assert!(delivered.sent_at.is_some());
    assert_eq!(delivered.attempts, 1);

    let mirrored = reload_task("T-13").await;
    assert_eq!(mirrored.taken_by_user_id.as_deref(), Some("tm-lead-1"));
    assert_eq!(mirrored.status, "IN_DEV", "takeover keeps the task in the dev lane");

    let events = TaskAssignmentEvent::query()
        .filter(TaskAssignmentEvent::external_id.eq("T-13"))
        .get()
        .await
        .expect("events queried");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].source, "APP_ACTION");
    assert_eq!(events[0].field, "taken_by");
    assert_eq!(events[0].from_user_id.as_deref(), Some("tm-other"));
    assert_eq!(events[0].to_user_id.as_deref(), Some("tm-lead-1"));
    assert_eq!(events[0].actor_user_id.as_deref(), Some("tm-lead-1"));
    assert_eq!(events[0].outbox_id, Some(outbox.id));
}

#[laravel::test]
async fn takeover_with_an_expired_session_fails_with_the_relogin_message(_app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    let task = task_row("T-14", "IN_DEV", Some("tm-other")).await;
    store_web_session(lead.id as i64, &web_session())
        .await
        .expect("session stored");
    let outbox = takeover_outbox(&task, "tm-lead-1", lead.id as i64).await;

    let gateway = FakeTakeover::replying(TakeoverOutcome::SessionExpired);
    deliver_task_action(outbox.id, &taskmgr_config(), &gateway)
        .await
        .expect("an expired session is not retried by the queue");

    let failed = reload_outbox(outbox.id).await;
    assert_eq!(failed.status, "failed");
    assert_eq!(failed.attempts, 1);
    assert_eq!(
        failed.last_error.as_deref(),
        Some("Sesi TaskMgr kedaluwarsa — logout lalu login ulang")
    );
    assert!(
        load_web_session(lead.id as i64).await.expect("session read").is_none(),
        "the expired session is dropped so the next attempt asks for a fresh login"
    );
    assert_eq!(reload_task("T-14").await.taken_by_user_id.as_deref(), Some("tm-other"));
}

#[laravel::test]
async fn takeover_without_a_stored_session_fails_without_calling_taskmgr(_app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    let task = task_row("T-15", "IN_DEV", Some("tm-other")).await;
    let outbox = takeover_outbox(&task, "tm-lead-1", lead.id as i64).await;

    let gateway = FakeTakeover::replying(TakeoverOutcome::Taken);
    deliver_task_action(outbox.id, &taskmgr_config(), &gateway)
        .await
        .expect("a missing session is not retried by the queue");

    assert_eq!(gateway.calls().len(), 0, "TaskMgr is never called without a session");
    let failed = reload_outbox(outbox.id).await;
    assert_eq!(failed.status, "failed");
    assert_eq!(failed.attempts, 1);
    assert_eq!(
        failed.last_error.as_deref(),
        Some("Sesi TaskMgr kedaluwarsa — logout lalu login ulang")
    );
}

#[laravel::test]
async fn a_rejected_takeover_keeps_the_mirror_and_schedules_a_retry(_app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    let task = task_row("T-16", "IN_DEV", Some("tm-other")).await;
    store_web_session(lead.id as i64, &web_session())
        .await
        .expect("session stored");
    let outbox = takeover_outbox(&task, "tm-lead-1", lead.id as i64).await;

    let gateway = FakeTakeover::replying(TakeoverOutcome::Rejected("TaskMgr 409 wrong task status".to_string()));
    let _ = deliver_task_action(outbox.id, &taskmgr_config(), &gateway)
        .await
        .expect_err("a rejected takeover is reported back to the queue");

    let failed = reload_outbox(outbox.id).await;
    assert_eq!(failed.status, "failed");
    assert!(failed.last_error.is_some());
    assert!(failed.next_attempt_at.is_some(), "retry scheduled");
    assert_eq!(reload_task("T-16").await.taken_by_user_id.as_deref(), Some("tm-other"));
}

#[laravel::test]
async fn assigning_without_the_permission_is_refused(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let target = user_with_role("target.dev", "tm-target-1", "anggota").await;
    task_row("T-17", "REPORTED", None).await;
    let queue = laravel::queue::fake();

    app.post("/tasks/T-17/assign")
        .acting_as(&member)
        .json(json!({ "external_id": "T-17", "target_employee_id": target.id as i64 }))
        .await
        .assert_status(403);

    assert_eq!(outbox_rows().await.len(), 0, "no outbox row without tasks.assign");
    assert_eq!(queue.pushed::<SendTaskActionJob>().len(), 0);
}

#[laravel::test]
async fn a_lead_queues_an_assignment_for_a_reported_task(app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    let target = user_with_role("target.dev", "tm-target-1", "anggota").await;
    task_row("T-18", "REPORTED", None).await;
    let queue = laravel::queue::fake();

    app.post("/tasks/T-18/assign")
        .acting_as(&lead)
        .json(json!({ "external_id": "T-18", "target_employee_id": target.id as i64 }))
        .await
        .assert_redirect();

    let rows = outbox_rows().await;
    assert_eq!(rows.len(), 1, "one assignment queued");
    assert_eq!(rows[0].event_type, "task.assigned");
    assert_eq!(rows[0].status, "pending");
    assert_eq!(rows[0].payload["external_id"], "T-18");
    assert_eq!(rows[0].payload["target_user_id"], "tm-target-1");
    assert_eq!(rows[0].payload["target_employee_id"], target.id as i64);
    assert_eq!(rows[0].payload["actor_user_id"], "tm-lead-1");
    assert_eq!(rows[0].payload["actor_employee_id"], lead.id as i64);
    assert_eq!(queue.pushed::<SendTaskActionJob>().len(), 1);
}

#[laravel::test]
async fn assign_is_denied_for_missing_taskmgr_id_same_assignee_and_terminal_statuses(_app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    let target = user_with_role("target.dev", "tm-target-1", "anggota").await;
    let no_id = User::factory().taskmgr("no.id").create().await.expect("user created");
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;

    let reported = task_row("T-19", "REPORTED", None).await;
    let assign = |id: i64| TaskAction::Assign { target_employee_id: id };

    assert!(
        assign(no_id.id as i64).allowed(&reported, &lead).await.is_err(),
        "target without a TaskMgr id is rejected"
    );
    assert!(
        assign(target.id as i64).allowed(&reported, &member).await.is_err(),
        "members do not hold tasks.assign"
    );

    let already = task_row("T-20", "IN_DEV", Some("tm-target-1")).await;
    assert!(
        assign(target.id as i64).allowed(&already, &lead).await.is_err(),
        "target is already the taker"
    );

    let pre_assigned = TaskCache::create()
        .system("taskmgr".to_string())
        .external_id("T-21".to_string())
        .product_code("PRD-1".to_string())
        .title("Task under test".to_string())
        .status("REPORTED".to_string())
        .pre_assigned_user_id(Some("tm-target-1".to_string()))
        .synced_at(laravel::now())
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .blocked(false)
        .is_subtask(false)
        .await
        .expect("task created");
    assert!(
        assign(target.id as i64).allowed(&pre_assigned, &lead).await.is_err(),
        "target is already the pre-assigned user"
    );

    for (id, status) in [
        ("T-22", "DEV_DONE"),
        ("T-23", "QA"),
        ("T-24", "HOLD"),
        ("T-25", "DELETED"),
    ] {
        let closed = task_row(id, status, None).await;
        assert!(
            assign(target.id as i64).allowed(&closed, &lead).await.is_err(),
            "{status} is outside the dev assignment lane"
        );
    }

    assign(target.id as i64)
        .allowed(&reported, &lead)
        .await
        .expect("lead may assign a REPORTED task");
    let in_dev = task_row("T-26", "IN_DEV", Some("tm-other")).await;
    assign(target.id as i64)
        .allowed(&in_dev, &lead)
        .await
        .expect("lead may reassign an IN_DEV task");
}

#[laravel::test]
async fn assignment_delivery_posts_the_users_session_and_records_the_assignment(_app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    let task = task_row("T-27", "IN_DEV", Some("tm-other")).await;
    store_web_session(lead.id as i64, &web_session())
        .await
        .expect("session stored");
    let outbox = assign_outbox(&task, "tm-lead-1", lead.id as i64, "tm-target-1").await;

    let _http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/T-27", task_summary("T-27", "IN_DEV", "tm-target-1"));

    let gateway = FakeAssign::replying(WebAssignOutcome::Assigned);
    deliver_task_action(outbox.id, &taskmgr_config(), &gateway)
        .await
        .expect("assignment delivered");

    let calls = gateway.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, web_session().cookie);
    assert_eq!(calls[0].1, "T-27");
    assert_eq!(calls[0].2, "tm-target-1");

    let delivered = reload_outbox(outbox.id).await;
    assert_eq!(delivered.status, "sent");
    assert!(delivered.sent_at.is_some());
    assert_eq!(delivered.attempts, 1);

    let mirrored = reload_task("T-27").await;
    assert_eq!(mirrored.taken_by_user_id.as_deref(), Some("tm-target-1"));
    assert_eq!(mirrored.status, "IN_DEV");

    let events = TaskAssignmentEvent::query()
        .filter(TaskAssignmentEvent::external_id.eq("T-27"))
        .get()
        .await
        .expect("events queried");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].source, "APP_ACTION");
    assert_eq!(events[0].field, "taken_by");
    assert_eq!(events[0].from_user_id.as_deref(), Some("tm-other"));
    assert_eq!(events[0].to_user_id.as_deref(), Some("tm-target-1"));
    assert_eq!(events[0].actor_user_id.as_deref(), Some("tm-lead-1"));
    assert_eq!(events[0].outbox_id, Some(outbox.id));

    let history = app::models::TaskAssignmentHistory::query()
        .filter(app::models::TaskAssignmentHistory::external_id.eq("T-27"))
        .get()
        .await
        .expect("history queried");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].action, "assigned");
    assert_eq!(history[0].previous_assignee_id.as_deref(), Some("tm-other"));
    assert_eq!(history[0].new_assignee_id.as_deref(), Some("tm-target-1"));
    assert_eq!(history[0].actor_user_id, "tm-lead-1");
}

#[laravel::test]
async fn assignment_with_an_expired_session_fails_with_the_relogin_message(_app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    let task = task_row("T-28", "IN_DEV", Some("tm-other")).await;
    store_web_session(lead.id as i64, &web_session())
        .await
        .expect("session stored");
    let outbox = assign_outbox(&task, "tm-lead-1", lead.id as i64, "tm-target-1").await;

    let gateway = FakeAssign::replying(WebAssignOutcome::SessionExpired);
    deliver_task_action(outbox.id, &taskmgr_config(), &gateway)
        .await
        .expect("an expired session is not retried by the queue");

    let failed = reload_outbox(outbox.id).await;
    assert_eq!(failed.status, "failed");
    assert_eq!(failed.attempts, 1);
    assert_eq!(
        failed.last_error.as_deref(),
        Some("Sesi TaskMgr kedaluwarsa — logout lalu login ulang")
    );
    assert!(
        load_web_session(lead.id as i64).await.expect("session read").is_none(),
        "the expired session is dropped so the next attempt asks for a fresh login"
    );
    assert_eq!(reload_task("T-28").await.taken_by_user_id.as_deref(), Some("tm-other"));
}

#[laravel::test]
async fn a_rejected_assignment_keeps_the_mirror_and_schedules_a_retry(_app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    let task = task_row("T-29", "IN_DEV", Some("tm-other")).await;
    store_web_session(lead.id as i64, &web_session())
        .await
        .expect("session stored");
    let outbox = assign_outbox(&task, "tm-lead-1", lead.id as i64, "tm-target-1").await;

    let gateway = FakeAssign::replying(WebAssignOutcome::Rejected("TaskMgr 409 wrong status".to_string()));
    let _ = deliver_task_action(outbox.id, &taskmgr_config(), &gateway)
        .await
        .expect_err("a rejected assignment is reported back to the queue");

    let failed = reload_outbox(outbox.id).await;
    assert_eq!(failed.status, "failed");
    assert!(failed.last_error.is_some());
    assert!(failed.next_attempt_at.is_some(), "retry scheduled");
    assert_eq!(reload_task("T-29").await.taken_by_user_id.as_deref(), Some("tm-other"));
}
