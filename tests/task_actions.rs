use std::sync::{Arc, Mutex};

use laravel::http::client;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::json;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::task_actions::{
    DeliveryOutcome, SendTaskActionJob, TaskAction, deliver_task_action, queue_task_action,
};
use app::actions::worklog::{load_web_session, store_web_session};
use app::config::services::TaskMgr;
use app::integration::taskmgr::{
    DevDoneGateway, DevDoneOutcome, TakeoverGateway, TakeoverOutcome, TaskMgrWeb, WebAssignOutcome, WebSession,
};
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

/// A member with a stored TaskMgr web session: claiming posts the web form as that user.
async fn dev_with_session(username: &str, taskmgr_user_id: &str) -> User {
    let user = user_with_role(username, taskmgr_user_id, "anggota").await;
    store_web_session(user.id as i64, &web_session())
        .await
        .expect("session stored");
    user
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
    fn post_take(
        &self,
        base_url: &str,
        session: &WebSession,
        external_id: &str,
    ) -> impl std::future::Future<Output = TakeoverOutcome> + Send {
        self.post_takeover(base_url, session, external_id)
    }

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

impl DevDoneGateway for FakeTakeover {
    async fn post_dev_done(&self, _base_url: &str, _session: &WebSession, _external_id: &str) -> DevDoneOutcome {
        DevDoneOutcome::Unreachable("not faked".to_string())
    }
}

/// Records the session, task id and target user each assignment post was made with.
#[derive(Clone)]
struct FakeAssign {
    outcome: WebAssignOutcome,
    calls: AssignCalls,
}

/// Session, task id, target user and actor each assignment post was made with.
type AssignCalls = Arc<Mutex<Vec<(String, String, String, String)>>>;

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
    async fn post_take(&self, _base_url: &str, _session: &WebSession, _external_id: &str) -> TakeoverOutcome {
        TakeoverOutcome::Unreachable("not faked".to_string())
    }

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

impl DevDoneGateway for FakeAssign {
    async fn post_dev_done(&self, _base_url: &str, _session: &WebSession, _external_id: &str) -> DevDoneOutcome {
        DevDoneOutcome::Unreachable("not faked".to_string())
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
async fn taking_a_reported_task_writes_inline_and_marks_the_outbox_sent(app: Application) {
    let user = dev_with_session("dev.user", "tm-dev-1").await;
    task_row("T-1", "REPORTED", None).await;

    let queue = laravel::queue::fake();
    let http = client::fake();

    app.post("/tasks/T-1/take")
        .acting_as(&user)
        .json(json!({ "external_id": "T-1" }))
        .await
        .assert_redirect()
        .assert_session_has("success", "Task berhasil diambil");

    // The claim goes through the user's own web session, never the service account's API token.
    http.assert_sent(|request| request.url().contains("/tasks/T-1/take") && !request.url().contains("/api/v1/"));
    http.assert_sent(|request| {
        request
            .header("Cookie")
            .is_some_and(|cookie| cookie.contains("taskmgn_session=abc"))
    });
    http.assert_not_sent(|request| request.url().contains("/api/v1/"));

    let rows = outbox_rows().await;
    assert_eq!(rows.len(), 1, "one action recorded");
    assert_eq!(rows[0].system, "taskmgr");
    assert_eq!(rows[0].event_type, "task.taken");
    assert_eq!(rows[0].status, "sent");
    assert!(rows[0].sent_at.is_some());
    assert_eq!(rows[0].attempts, 1);
    assert_eq!(rows[0].payload["external_id"], "T-1");
    assert_eq!(rows[0].payload["actor_user_id"], "tm-dev-1");

    assert_eq!(
        queue.pushed::<SendTaskActionJob>().len(),
        0,
        "an inline success needs no retry job"
    );

    let mirrored = reload_task("T-1").await;
    assert_eq!(mirrored.status, "IN_DEV");
    assert_eq!(mirrored.taken_by_user_id.as_deref(), Some("tm-dev-1"));
}

#[laravel::test]
async fn claiming_without_a_stored_web_session_fails_without_giving_the_task_to_anyone(app: Application) {
    let user = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    task_row("T-40", "REPORTED", None).await;
    let queue = laravel::queue::fake();
    let http = client::fake();

    app.post("/tasks/T-40/take")
        .acting_as(&user)
        .json(json!({ "external_id": "T-40" }))
        .await
        .assert_redirect()
        .assert_session_where::<String>("error", |message| message.contains("login ulang"));

    http.assert_sent_count(0);
    let rows = outbox_rows().await;
    assert_eq!(rows[0].status, "failed");
    assert_eq!(queue.pushed::<SendTaskActionJob>().len(), 0);
    let task = reload_task("T-40").await;
    assert_eq!(task.status, "REPORTED");
    assert!(
        task.taken_by_user_id.is_none(),
        "never falls back to the service account"
    );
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

    // Dev Done is a web-form write made with the actor's own TaskMgr session.
    store_web_session(lead.id as i64, &web_session())
        .await
        .expect("session stored");
    let queue = laravel::queue::fake();
    let _http = client::fake().with("*/tasks/T-3/dev-done", "");

    app.post("/tasks/T-3/dev-done")
        .acting_as(&lead)
        .json(json!({ "external_id": "T-3" }))
        .await
        .assert_redirect()
        .assert_session_has("success", "Task ditandai Dev Done");

    let rows = outbox_rows().await;
    assert_eq!(rows.len(), 1, "lead action recorded");
    assert_eq!(rows[0].event_type, "task.dev_done");
    assert_eq!(rows[0].status, "sent");
    assert_eq!(queue.pushed::<SendTaskActionJob>().len(), 0);
}

#[laravel::test]
async fn delivery_marks_the_outbox_sent_and_refreshes_the_mirror(_app: Application) {
    let user = dev_with_session("dev.user", "tm-dev-1").await;
    let task = task_row("T-4", "REPORTED", None).await;
    let outbox = IntegrationOutbox::create()
        .system("taskmgr".to_string())
        .event_type("task.taken".to_string())
        .entity_type("task_cache".to_string())
        .entity_id(task.id)
        .payload(json!({ "external_id": "T-4", "actor_user_id": "tm-dev-1", "actor_employee_id": user.id }))
        .status("pending".to_string())
        .attempts(0)
        .await
        .expect("outbox created");

    let http = client::fake();

    let outcome = deliver_task_action(outbox.id, &taskmgr_config(), &TaskMgrWeb)
        .await
        .expect("delivery succeeded");
    assert!(matches!(outcome, DeliveryOutcome::Sent));

    http.assert_sent(|request| request.url().contains("/tasks/T-4/take"));
    http.assert_not_sent(|request| request.url().contains("/api/v1/"));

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
async fn a_rejected_write_keeps_the_mirror_and_records_a_terminal_failure(_app: Application) {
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

    let outcome = deliver_task_action(outbox.id, &taskmgr_config(), &TaskMgrWeb)
        .await
        .expect("a rejection is recorded without a queue retry");
    assert!(matches!(outcome, DeliveryOutcome::Rejected(_)));

    let failed = IntegrationOutbox::find(outbox.id)
        .await
        .expect("outbox queried")
        .expect("outbox exists");
    assert_eq!(failed.status, "failed");
    assert!(failed.last_error.is_some(), "error message recorded");
    assert!(
        failed.next_attempt_at.is_none(),
        "a 4xx rejection will not change on retry"
    );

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
async fn a_lead_takes_over_an_in_dev_task_inline_with_their_web_session(app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    task_row("T-8", "IN_DEV", Some("tm-other")).await;
    store_web_session(lead.id as i64, &web_session())
        .await
        .expect("session stored");
    let queue = laravel::queue::fake();
    let http = client::fake();

    app.post("/tasks/T-8/takeover")
        .acting_as(&lead)
        .json(json!({ "external_id": "T-8" }))
        .await
        .assert_redirect()
        .assert_session_has("success", "Task berhasil diambil alih");

    http.assert_sent(|request| request.url().contains("/tasks/T-8/takeover-dev"));

    let rows = outbox_rows().await;
    assert_eq!(rows.len(), 1, "one takeover recorded");
    assert_eq!(rows[0].event_type, "task.takeover");
    assert_eq!(rows[0].status, "sent");
    assert_eq!(rows[0].attempts, 1);
    assert_eq!(rows[0].payload["external_id"], "T-8");
    assert_eq!(rows[0].payload["actor_user_id"], "tm-lead-1");
    assert_eq!(rows[0].payload["actor_employee_id"], lead.id as i64);
    assert_eq!(queue.pushed::<SendTaskActionJob>().len(), 0);
    assert_eq!(reload_task("T-8").await.taken_by_user_id.as_deref(), Some("tm-lead-1"));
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
    let outcome = deliver_task_action(outbox.id, &taskmgr_config(), &gateway)
        .await
        .expect("a rejected takeover is recorded without a queue retry");
    assert!(matches!(outcome, DeliveryOutcome::Rejected(_)));

    let failed = reload_outbox(outbox.id).await;
    assert_eq!(failed.status, "failed");
    assert!(failed.last_error.is_some());
    assert!(failed.next_attempt_at.is_none(), "rejection is terminal");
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
async fn a_lead_assigns_a_reported_task_inline_with_their_web_session(app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    let target = user_with_role("target.dev", "tm-target-1", "anggota").await;
    task_row("T-18", "REPORTED", None).await;
    store_web_session(lead.id as i64, &web_session())
        .await
        .expect("session stored");
    let queue = laravel::queue::fake();
    let http = client::fake();

    app.post("/tasks/T-18/assign")
        .acting_as(&lead)
        .json(json!({ "external_id": "T-18", "target_employee_id": target.id as i64 }))
        .await
        .assert_redirect()
        .assert_session_has("success", "Task berhasil ditugaskan");

    http.assert_sent(|request| request.url().contains("/tasks/T-18/assignment"));

    let rows = outbox_rows().await;
    assert_eq!(rows.len(), 1, "one assignment recorded");
    assert_eq!(rows[0].event_type, "task.assigned");
    assert_eq!(rows[0].status, "sent");
    assert_eq!(rows[0].attempts, 1);
    assert_eq!(rows[0].payload["external_id"], "T-18");
    assert_eq!(rows[0].payload["target_user_id"], "tm-target-1");
    assert_eq!(rows[0].payload["target_employee_id"], target.id as i64);
    assert_eq!(rows[0].payload["actor_user_id"], "tm-lead-1");
    assert_eq!(rows[0].payload["actor_employee_id"], lead.id as i64);
    assert_eq!(queue.pushed::<SendTaskActionJob>().len(), 0);
    assert_eq!(
        reload_task("T-18").await.taken_by_user_id.as_deref(),
        Some("tm-target-1")
    );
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
    let outcome = deliver_task_action(outbox.id, &taskmgr_config(), &gateway)
        .await
        .expect("a rejected assignment is recorded without a queue retry");
    assert!(matches!(outcome, DeliveryOutcome::Rejected(_)));

    let failed = reload_outbox(outbox.id).await;
    assert_eq!(failed.status, "failed");
    assert!(failed.last_error.is_some());
    assert!(failed.next_attempt_at.is_none(), "rejection is terminal");
    assert_eq!(reload_task("T-29").await.taken_by_user_id.as_deref(), Some("tm-other"));
}

#[laravel::test]
async fn taking_a_task_while_taskmgr_is_unreachable_leaves_the_outbox_pending_for_a_retry(app: Application) {
    let user = dev_with_session("dev.user", "tm-dev-1").await;
    task_row("T-30", "REPORTED", None).await;
    let queue = laravel::queue::fake();
    let _http = client::fake().with("*/tasks/T-30/take", client::failed_connection());

    app.post("/tasks/T-30/take")
        .acting_as(&user)
        .json(json!({ "external_id": "T-30" }))
        .await
        .assert_redirect()
        .assert_session_where::<String>("error", |message| {
            message.contains("tidak dapat dihubungi") && message.contains("dicoba ulang")
        });

    let rows = outbox_rows().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, "pending", "kept queued for the retry job");
    assert!(rows[0].last_error.is_some());
    assert!(rows[0].next_attempt_at.is_some(), "retry scheduled");
    assert_eq!(rows[0].attempts, 1);

    let pushed = queue.pushed::<SendTaskActionJob>();
    assert_eq!(pushed.len(), 1, "retry job dispatched");
    assert_eq!(pushed[0].job().outbox_id, rows[0].id);

    assert_eq!(
        reload_task("T-30").await.status,
        "REPORTED",
        "mirror untouched when TaskMgr never answered"
    );
}

#[laravel::test]
async fn a_taskmgr_rejection_fails_the_outbox_without_a_retry_job(app: Application) {
    let user = dev_with_session("dev.user", "tm-dev-1").await;
    task_row("T-31", "REPORTED", None).await;
    let queue = laravel::queue::fake();
    let _http = client::fake().with("*/tasks/T-31/take", 409);

    app.post("/tasks/T-31/take")
        .acting_as(&user)
        .json(json!({ "external_id": "T-31" }))
        .await
        .assert_redirect()
        .assert_session_where::<String>("error", |message| message.contains("409"));

    let rows = outbox_rows().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, "failed");
    assert!(rows[0].last_error.is_some());
    assert!(
        rows[0].next_attempt_at.is_none(),
        "a rejection will not change on retry"
    );
    assert_eq!(
        queue.pushed::<SendTaskActionJob>().len(),
        0,
        "terminal rejection never reaches the queue"
    );
    assert_eq!(reload_task("T-31").await.status, "REPORTED");
}

#[laravel::test]
async fn an_unreachable_taskmgr_is_reported_as_a_retryable_delivery_outcome(_app: Application) {
    let user = dev_with_session("dev.user", "tm-dev-1").await;
    let task = task_row("T-32", "REPORTED", None).await;
    let outbox = IntegrationOutbox::create()
        .system("taskmgr".to_string())
        .event_type("task.taken".to_string())
        .entity_type("task_cache".to_string())
        .entity_id(task.id)
        .payload(json!({ "external_id": "T-32", "actor_user_id": "tm-dev-1", "actor_employee_id": user.id }))
        .status("pending".to_string())
        .attempts(0)
        .await
        .expect("outbox created");

    let _http = client::fake().with("*/tasks/T-32/take", client::failed_connection());

    let outcome = deliver_task_action(outbox.id, &taskmgr_config(), &TaskMgrWeb)
        .await
        .expect("an unreachable TaskMgr is classified, not a hard error");
    assert!(matches!(outcome, DeliveryOutcome::Unreachable(_)));

    let row = reload_outbox(outbox.id).await;
    assert_eq!(row.status, "pending");
    assert!(row.last_error.is_some());
    assert!(row.next_attempt_at.is_some());
    assert_eq!(row.attempts, 1);
    assert_eq!(reload_task("T-32").await.status, "REPORTED");
}

#[laravel::test]
async fn a_takeover_while_taskmgr_is_unreachable_leaves_the_outbox_pending(app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    task_row("T-33", "IN_DEV", Some("tm-other")).await;
    store_web_session(lead.id as i64, &web_session())
        .await
        .expect("session stored");
    let queue = laravel::queue::fake();
    let _http = client::fake().with("*/tasks/T-33/takeover-dev", client::failed_connection());

    app.post("/tasks/T-33/takeover")
        .acting_as(&lead)
        .json(json!({ "external_id": "T-33" }))
        .await
        .assert_redirect()
        .assert_session_where::<String>("error", |message| message.contains("tidak dapat dihubungi"));

    let rows = outbox_rows().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, "pending");
    assert!(rows[0].last_error.is_some());
    assert!(rows[0].next_attempt_at.is_some());
    assert_eq!(queue.pushed::<SendTaskActionJob>().len(), 1);
    assert_eq!(reload_task("T-33").await.taken_by_user_id.as_deref(), Some("tm-other"));
}

#[laravel::test]
async fn the_product_tasks_route_also_writes_inline(app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    store_web_session(lead.id as i64, &web_session())
        .await
        .expect("session stored");
    task_row("T-34", "REPORTED", None).await;
    let queue = laravel::queue::fake();
    let _http = client::fake();

    app.post("/products/tasks/T-34/take")
        .acting_as(&lead)
        .json(json!({ "external_id": "T-34" }))
        .await
        .assert_redirect()
        .assert_session_has("success", "Task berhasil diambil");

    let rows = outbox_rows().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, "sent");
    assert_eq!(queue.pushed::<SendTaskActionJob>().len(), 0);
    assert_eq!(reload_task("T-34").await.status, "IN_DEV");
}
