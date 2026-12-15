use std::sync::{Arc, Mutex};

use laravel::queue::fake;
use laravel::testing::prelude::*;
use serde::{Deserialize, Serialize};
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::worklog::{SendWorklogJob, deliver_worklog, queue_entry};
use app::config::services::TaskMgr;
use app::integration::taskmgr::{WebLoginOutcome, WebSession, WorklogGateway, WorklogOutcome, WorklogSubmission};
use app::models::{IntegrationOutbox, NEEDS_CHECK, QUEUED, SENT, User, WorklogEntry, ref_of};

fn taskmgr_config() -> TaskMgr {
    TaskMgr {
        base_url: "https://taskmgr.test".to_string(),
        api_token: None,
        service_user: Some("kpi-service".to_string()),
        service_password: Some("service-secret".to_string()),
    }
}

fn web_session(cookie: &str, csrf: &str) -> WebSession {
    WebSession {
        cookie: cookie.to_string(),
        csrf_token: csrf.to_string(),
    }
}

/// A fake gateway that records what it was asked to send.
#[derive(Clone)]
struct FakeGateway {
    outcome: WorklogOutcome,
    calls: Arc<Mutex<Vec<FakeCall>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FakeCall {
    cookie: String,
    csrf_token: String,
    task_external_id: String,
    hours: String,
    work_date: String,
}

impl FakeGateway {
    fn replying(outcome: WorklogOutcome) -> Self {
        Self {
            outcome,
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn sent() -> Self {
        Self::replying(WorklogOutcome::Sent)
    }

    fn calls(&self) -> Vec<FakeCall> {
        self.calls.lock().expect("calls lock").clone()
    }
}

impl WorklogGateway for FakeGateway {
    async fn login(&self, _base_url: &str, _username: &str, _password: &str) -> WebLoginOutcome {
        WebLoginOutcome::Failed("delivery never logs in".to_string())
    }

    fn post_worklog(
        &self,
        _base_url: &str,
        session: &WebSession,
        worklog: &WorklogSubmission,
    ) -> impl std::future::Future<Output = WorklogOutcome> + Send {
        let outcome = self.outcome.clone();
        let calls = self.calls.clone();
        let cookie = session.cookie.clone();
        let csrf = session.csrf_token.clone();
        let task_id = worklog.task_external_id.clone();
        let hours = worklog.hours.clone();
        let work_date = worklog.work_date.clone();

        async move {
            calls.lock().expect("calls lock").push(FakeCall {
                cookie,
                csrf_token: csrf,
                task_external_id: task_id,
                hours,
                work_date,
            });

            outcome
        }
    }
}

async fn user_with_role(username: &str, taskmgr_user_id: &str, role: &str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let mut user = User::factory().taskmgr(username).create().await.expect("user created");
    laravel::model::update!(user {
        taskmgr_user_id: Some(taskmgr_user_id.to_string()),
    })
    .await
    .expect("taskmgr id stored");
    user.assign_role(role).await.expect("role assigned");
    user
}

async fn store_session(user: &User, session: &WebSession) {
    app::actions::worklog::store_web_session(user.id as i64, session)
        .await
        .expect("session stored");
}

/// Queue one entry; the caller fakes the queue so the job does not run inline.
async fn queue(user: &User, task_external_id: &str) -> WorklogEntry {
    queue_entry(
        user,
        &taskmgr_config(),
        task_external_id,
        laravel::time::today(),
        "2.00".parse().expect("valid decimal"),
        "Test worklog",
    )
    .await
    .expect("entry queued")
}

async fn outbox_of(entry: &WorklogEntry) -> IntegrationOutbox {
    IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq("worklog_entry"))
        .filter(IntegrationOutbox::entity_id.eq(entry.id))
        .first()
        .await
        .expect("outbox query")
        .expect("outbox row")
}

#[laravel::test]
async fn queue_writes_the_entry_the_outbox_row_and_the_task_reference(_app: Application) {
    let user = user_with_role("dev.user", "tm-dev-1", "anggota").await;

    let queue_fake = fake();
    let entry = queue(&user, "T-1").await;

    assert_eq!(entry.status, QUEUED);
    assert_eq!(entry.attempts, 0);

    let outbox = outbox_of(&entry).await;
    assert_eq!(outbox.system, "taskmgr");
    assert_eq!(outbox.event_type, "worklog.sent");
    assert_eq!(outbox.status, "pending");
    assert_eq!(outbox.payload["task_external_id"], "T-1");

    let reference = ref_of("worklog_entry", entry.id, "taskmgr")
        .await
        .expect("ext ref query")
        .expect("external ref");
    assert_eq!(reference.external_id, "T-1");

    let pushed = queue_fake.pushed::<SendWorklogJob>();
    assert_eq!(pushed.len(), 1, "delivery job dispatched");
    assert_eq!(pushed[0].job().entry_id, entry.id);
}

#[laravel::test]
async fn duplicate_idempotency_key_returns_the_existing_entry(_app: Application) {
    let user = user_with_role("dev.user", "tm-dev-1", "anggota").await;

    let _queue = fake();
    let first = queue(&user, "T-1").await;
    let second = queue(&user, "T-1").await;

    assert_eq!(first.id, second.id, "the same entry comes back");
    assert_eq!(WorklogEntry::query().count().await.expect("count"), 1);
    assert_eq!(IntegrationOutbox::query().count().await.expect("count"), 1);
}

#[laravel::test]
async fn successful_delivery_marks_entry_and_outbox_sent(_app: Application) {
    let user = user_with_role("dev.user", "tm-dev-1", "anggota").await;

    let _queue = fake();
    let entry = queue(&user, "T-1").await;
    store_session(&user, &web_session("taskmgn_session=abc; taskmgn_csrf=def", "def")).await;

    let gateway = FakeGateway::sent();
    deliver_worklog(entry.id, &taskmgr_config(), &gateway)
        .await
        .expect("delivery succeeded");

    let delivered = WorklogEntry::find(entry.id)
        .await
        .expect("query")
        .expect("entry exists");
    assert_eq!(delivered.status, SENT);
    assert!(delivered.sent_at.is_some());
    assert_eq!(delivered.attempts, 1);
    assert!(delivered.last_error.is_none());

    let outbox = outbox_of(&entry).await;
    assert_eq!(outbox.status, "sent");
    assert!(outbox.sent_at.is_some());
}

#[laravel::test]
async fn expired_session_keeps_the_entry_queued_without_counting_an_attempt(_app: Application) {
    let user = user_with_role("dev.user", "tm-dev-1", "anggota").await;

    let _queue = fake();
    let entry = queue(&user, "T-1").await;

    let gateway = FakeGateway::sent();
    deliver_worklog(entry.id, &taskmgr_config(), &gateway)
        .await
        .expect("nothing to retry while the session is missing");

    let delivered = WorklogEntry::find(entry.id)
        .await
        .expect("query")
        .expect("entry exists");
    assert_eq!(delivered.status, QUEUED, "still queued for a later login");
    assert_eq!(delivered.attempts, 0, "no attempt was made");
    let error = delivered.last_error.expect("error recorded");
    assert!(error.contains("kedaluwarsa"), "message asks to log in again: {error}");

    let outbox = outbox_of(&entry).await;
    assert_eq!(outbox.status, "pending");
    assert!(outbox.next_attempt_at.is_none(), "no retry scheduled");
    assert!(gateway.calls().is_empty(), "no worklog was sent");
}

#[laravel::test]
async fn session_rejected_by_taskmgr_is_dropped_and_the_entry_stays_queued(_app: Application) {
    let user = user_with_role("dev.user", "tm-dev-1", "anggota").await;

    let _queue = fake();
    let entry = queue(&user, "T-1").await;
    store_session(&user, &web_session("taskmgn_session=stale; taskmgn_csrf=old", "old")).await;

    let gateway = FakeGateway::replying(WorklogOutcome::SessionExpired);
    deliver_worklog(entry.id, &taskmgr_config(), &gateway)
        .await
        .expect("nothing to retry until the user logs in again");

    let delivered = WorklogEntry::find(entry.id)
        .await
        .expect("query")
        .expect("entry exists");
    assert_eq!(delivered.status, QUEUED);
    assert_eq!(delivered.attempts, 0, "attempts unchanged on an expired session");

    let outbox = outbox_of(&entry).await;
    assert_eq!(outbox.attempts, 0);
    assert!(outbox.next_attempt_at.is_none());

    assert!(
        app::actions::worklog::load_web_session(user.id as i64)
            .await
            .expect("load")
            .is_none(),
        "the stale session is dropped so the user logs in again"
    );
}

#[laravel::test]
async fn timeout_or_5xx_becomes_needs_check_without_retry(_app: Application) {
    let user = user_with_role("dev.user", "tm-dev-1", "anggota").await;

    let _queue = fake();
    let entry = queue(&user, "T-1").await;
    store_session(&user, &web_session("taskmgn_session=abc; taskmgn_csrf=def", "def")).await;

    let gateway = FakeGateway::replying(WorklogOutcome::NeedsCheck("TaskMgr 500".to_string()));
    deliver_worklog(entry.id, &taskmgr_config(), &gateway)
        .await
        .expect("delivery records the uncertain outcome");

    let delivered = WorklogEntry::find(entry.id)
        .await
        .expect("query")
        .expect("entry exists");
    assert_eq!(delivered.status, NEEDS_CHECK);
    assert_eq!(delivered.attempts, 1);
    assert!(delivered.last_error.is_some());

    let outbox = outbox_of(&entry).await;
    assert_eq!(outbox.status, "needs_check");
    assert!(outbox.next_attempt_at.is_none(), "never retried automatically");
}

#[laravel::test]
async fn connection_failure_retries_with_backoff(_app: Application) {
    let user = user_with_role("dev.user", "tm-dev-1", "anggota").await;

    let _queue = fake();
    let entry = queue(&user, "T-1").await;
    store_session(&user, &web_session("taskmgn_session=abc; taskmgn_csrf=def", "def")).await;

    let gateway = FakeGateway::replying(WorklogOutcome::Unreachable("connection refused".to_string()));
    let result = deliver_worklog(entry.id, &taskmgr_config(), &gateway).await;
    assert!(result.is_err(), "the queue retries an unreachable TaskMgr");

    let delivered = WorklogEntry::find(entry.id)
        .await
        .expect("query")
        .expect("entry exists");
    assert_eq!(delivered.status, QUEUED, "entry stays queued");
    assert_eq!(delivered.attempts, 1);
    assert!(delivered.last_error.is_some());

    let outbox = outbox_of(&entry).await;
    assert_eq!(outbox.status, "failed");
    assert!(outbox.next_attempt_at.is_some(), "retry scheduled");
}

#[laravel::test]
async fn delivery_uses_the_cached_session_of_the_entry_owner(_app: Application) {
    let owner = user_with_role("dev.owner", "tm-owner", "anggota").await;
    let other = user_with_role("dev.other", "tm-other", "anggota").await;

    let _queue = fake();
    store_session(
        &owner,
        &web_session("taskmgn_session=owner; taskmgn_csrf=owner-csrf", "owner-csrf"),
    )
    .await;
    store_session(
        &other,
        &web_session("taskmgn_session=other; taskmgn_csrf=other-csrf", "other-csrf"),
    )
    .await;

    let entry = queue(&owner, "T-1").await;

    let gateway = FakeGateway::sent();
    deliver_worklog(entry.id, &taskmgr_config(), &gateway)
        .await
        .expect("delivery succeeded");

    let calls = gateway.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].cookie, "taskmgn_session=owner; taskmgn_csrf=owner-csrf");
    assert_eq!(calls[0].csrf_token, "owner-csrf");
    assert_eq!(calls[0].task_external_id, "T-1");
    assert_eq!(calls[0].hours, "2");
    assert_eq!(
        calls[0].work_date,
        laravel::time::today().format("%Y-%m-%d"),
        "the original work date is sent, not today"
    );
}
