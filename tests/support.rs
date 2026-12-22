use std::future::Future;
use std::sync::{Arc, Mutex};

use laravel::queue::fake;
use laravel::testing::prelude::*;

use app::actions::plan::week_start;
use app::actions::support::{CaptureInput, PublishSupportJob, capture, publish};
use app::config::services::TaskMgr;
use app::integration::taskmgr::{CreateOutcome, NewTask, TaskCreator, TaskMgrTask};
use app::models::support_capture::{FAILED, PUBLISHED, QUEUED};
use app::models::{IntegrationOutbox, PlanItem, SupportCapture, TaskCache, User, WorklogEntry, ref_of};

fn taskmgr_config() -> TaskMgr {
    TaskMgr {
        base_url: "https://taskmgr.test".to_string(),
        api_token: None,
        service_user: Some("kpi-service".to_string()),
        service_password: Some("service-secret".to_string()),
    }
}

/// What the fake creator should answer; the outcome itself is not `Clone`, this is.
#[derive(Clone)]
enum Reply {
    Created(&'static str),
    Rejected(&'static str),
    Unreachable(&'static str),
    Unknown(&'static str),
}

/// Build the task summary TaskMgr answers a create with; parsing a payload keeps the fake in step
/// with the DTO instead of listing every field of the contract again.
fn created_task(external_id: &str) -> TaskMgrTask {
    serde_json::from_value(serde_json::json!({
        "taskID": external_id,
        "title": "Support: printer macet",
        "status": "REPORTED",
        "productCode": "PRD-1",
        "moduleCode": "MOD-1",
        "typeCode": "IMPROVEMENT",
        "preAssignedUserID": "tm-dev-1",
    }))
    .expect("created task payload parses")
}

#[derive(Clone)]
struct SeenTask {
    product_code: String,
    module_code: Option<String>,
    title: String,
    description: String,
    raised_by: String,
    reason: String,
    assignee_user_id: Option<String>,
    reported_at: String,
}

struct FakeCreator {
    reply: Reply,
    calls: Arc<Mutex<Vec<SeenTask>>>,
}

impl FakeCreator {
    fn replying(reply: Reply) -> Self {
        Self {
            reply,
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn created(external_id: &'static str) -> Self {
        Self::replying(Reply::Created(external_id))
    }

    fn calls(&self) -> Vec<SeenTask> {
        self.calls.lock().expect("calls lock").clone()
    }
}

impl TaskCreator for FakeCreator {
    fn create_task(&self, _taskmgr: &TaskMgr, task: &NewTask) -> impl Future<Output = CreateOutcome> + Send {
        let reply = self.reply.clone();
        let calls = self.calls.clone();
        let seen = SeenTask {
            product_code: task.product_code.clone(),
            module_code: task.module_code.clone(),
            title: task.title.clone(),
            description: task.description.clone(),
            raised_by: task.raised_by.clone(),
            reason: task.reason.clone(),
            assignee_user_id: task.assignee_user_id.clone(),
            reported_at: task.reported_at.clone(),
        };

        async move {
            calls.lock().expect("calls lock").push(seen);

            match reply {
                Reply::Created(external_id) => CreateOutcome::Created(Box::new(created_task(external_id))),
                Reply::Rejected(message) => CreateOutcome::Rejected(message.to_string()),
                Reply::Unreachable(message) => CreateOutcome::Unreachable(message.to_string()),
                Reply::Unknown(message) => CreateOutcome::Unknown(message.to_string()),
            }
        }
    }
}

async fn user_with_taskmgr_id(username: &str, taskmgr_user_id: &str) -> User {
    let mut user = User::factory().taskmgr(username).create().await.expect("user created");
    laravel::model::update!(user {
        taskmgr_user_id: Some(taskmgr_user_id.to_string()),
    })
    .await
    .expect("taskmgr id stored");
    user
}

fn input(employee_id: i64, problem: &str) -> CaptureInput {
    CaptureInput {
        employee_id,
        product_code: "PRD-1".to_string(),
        module_code: Some("MOD-1".to_string()),
        problem: problem.to_string(),
        source: "qa".to_string(),
        hours: "1.50".parse().expect("valid decimal"),
        work_date: laravel::time::today(),
        reported_by: Some("QA Rani".to_string()),
        existing_task_id: None,
    }
}

async fn plan_of(capture: &SupportCapture) -> PlanItem {
    PlanItem::find(capture.plan_item_id.expect("capture has a plan row") as u64)
        .await
        .expect("plan query")
        .expect("plan row exists")
}

async fn task_outbox_of(capture: &SupportCapture) -> IntegrationOutbox {
    IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq("support_capture"))
        .filter(IntegrationOutbox::entity_id.eq(capture.id))
        .filter(IntegrationOutbox::event_type.eq("task.create"))
        .first()
        .await
        .expect("outbox query")
        .expect("outbox row")
}

#[laravel::test]
async fn capture_writes_the_note_the_plan_row_and_the_task_intent(_app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1").await;

    let queue_fake = fake();
    let capture = capture(&taskmgr_config(), input(user.id as i64, "Printer macet di loket 2"))
        .await
        .expect("capture stored");

    assert_eq!(
        capture.status, QUEUED,
        "only the intent is stored until TaskMgr answers"
    );
    assert!(capture.published_at.is_none());
    assert!(capture.correlation_id.starts_with("support-"));
    assert_eq!(SupportCapture::query().count().await.expect("count"), 1);

    let plan = plan_of(&capture).await;
    assert_eq!(plan.employee_id, user.id as i64);
    assert_eq!(plan.product_code, "PRD-1");
    assert_eq!(plan.title, "Printer macet di loket 2");
    assert_eq!(plan.exec_date, Some(capture.work_date));
    assert_eq!(plan.week, week_start(capture.work_date));
    assert_eq!(plan.origin, "support");
    assert!(plan.is_adhoc, "support work is unplanned work");
    assert_eq!(plan.status, "not_started");
    assert_eq!(PlanItem::query().count().await.expect("count"), 1);

    let outbox = task_outbox_of(&capture).await;
    assert_eq!(outbox.system, "taskmgr");
    assert_eq!(outbox.status, "pending");
    assert_eq!(outbox.payload["product_code"], "PRD-1");
    assert_eq!(outbox.payload["source"], "qa");
    assert_eq!(IntegrationOutbox::query().count().await.expect("count"), 1);

    let pushed = queue_fake.pushed::<PublishSupportJob>();
    assert_eq!(pushed.len(), 1, "the publish job is dispatched once");
    assert_eq!(pushed[0].job().capture_id, capture.id);
}

#[laravel::test]
async fn a_new_support_without_a_module_is_refused(_app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1").await;
    let _queue = fake();

    let mut note = input(user.id as i64, "Printer macet di loket 2");
    note.module_code = None;

    let error = capture(&taskmgr_config(), note)
        .await
        .expect_err("TaskMgr requires a module on create");

    assert!(error.to_string().contains("Modul"), "unexpected message: {error}");
    assert_eq!(SupportCapture::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn publish_creates_the_task_links_both_refs_and_queues_one_worklog(_app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1").await;

    let _queue = fake();
    let capture = capture(&taskmgr_config(), input(user.id as i64, "Printer macet di loket 2"))
        .await
        .expect("capture stored");

    let creator = FakeCreator::created("T-77");
    publish(capture.id, &taskmgr_config(), &creator)
        .await
        .expect("publish succeeded");

    let calls = creator.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].product_code, "PRD-1");
    assert_eq!(calls[0].module_code.as_deref(), Some("MOD-1"));
    assert_eq!(calls[0].title, "Printer macet di loket 2");
    assert_eq!(calls[0].raised_by, "qa", "adHocRaisedBy carries the source");
    assert_eq!(
        calls[0].reason, "Printer macet di loket 2",
        "adHocReason carries the problem"
    );
    assert_eq!(calls[0].description, "Printer macet di loket 2");
    assert_eq!(calls[0].assignee_user_id.as_deref(), Some("tm-dev-1"));
    assert!(calls[0].reported_at.ends_with("T00:00:00Z"), "reportedAt is RFC 3339");

    let published = SupportCapture::find(capture.id)
        .await
        .expect("query")
        .expect("capture exists");
    assert_eq!(published.status, PUBLISHED);
    assert!(published.published_at.is_some());
    assert!(published.last_error.is_none());

    let capture_ref = ref_of("support_capture", capture.id, "taskmgr")
        .await
        .expect("ref query")
        .expect("capture ref");
    assert_eq!(capture_ref.external_id, "T-77");

    let plan_ref = ref_of("plan_item", published.plan_item_id.expect("plan id"), "taskmgr")
        .await
        .expect("ref query")
        .expect("plan ref");
    assert_eq!(plan_ref.external_id, "T-77");

    let entries = WorklogEntry::query().get().await.expect("worklog query");
    assert_eq!(entries.len(), 1, "exactly one worklog for the capture");
    assert_eq!(entries[0].status, QUEUED);
    assert_eq!(entries[0].description, "Printer macet di loket 2");
    assert_eq!(entries[0].employee_id, user.id as i64);

    let outbox = task_outbox_of(&published).await;
    assert_eq!(outbox.status, "sent");

    let mirrored = TaskCache::query()
        .filter(TaskCache::external_id.eq("T-77"))
        .first()
        .await
        .expect("cache query")
        .expect("the new task is mirrored right away");
    assert_eq!(mirrored.product_code, "PRD-1");
}

#[laravel::test]
async fn rejected_create_keeps_the_note_and_stops_retrying(_app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1").await;

    let _queue = fake();
    let capture = capture(&taskmgr_config(), input(user.id as i64, "Printer macet di loket 2"))
        .await
        .expect("capture stored");

    let creator = FakeCreator::replying(Reply::Rejected("TaskMgr 422 moduleCode is invalid"));
    publish(capture.id, &taskmgr_config(), &creator)
        .await
        .expect("a rejected create is final, not an error to retry");

    let failed = SupportCapture::find(capture.id)
        .await
        .expect("query")
        .expect("capture exists");
    assert_eq!(failed.status, FAILED);
    assert_eq!(failed.problem, "Printer macet di loket 2", "the note is never lost");
    let error = failed.last_error.clone().expect("reason recorded");
    assert!(error.contains("422"), "the TaskMgr answer is kept: {error}");
    assert!(failed.published_at.is_none());

    assert_eq!(
        WorklogEntry::query().count().await.expect("count"),
        0,
        "no task, no worklog"
    );

    let outbox = task_outbox_of(&failed).await;
    assert_eq!(outbox.status, "failed");
    assert!(outbox.next_attempt_at.is_none(), "no retry scheduled");
}

#[laravel::test]
async fn unreachable_create_keeps_the_capture_queued_and_asks_for_a_retry(_app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1").await;

    let _queue = fake();
    let capture = capture(&taskmgr_config(), input(user.id as i64, "Printer macet di loket 2"))
        .await
        .expect("capture stored");

    let creator = FakeCreator::replying(Reply::Unreachable("connection refused"));
    let result = publish(capture.id, &taskmgr_config(), &creator).await;
    assert!(result.is_err(), "the queue retries an unreachable TaskMgr");

    let queued = SupportCapture::find(capture.id)
        .await
        .expect("query")
        .expect("capture exists");
    assert_eq!(queued.status, QUEUED, "still waiting for TaskMgr");
    assert!(queued.last_error.is_some());
    assert_eq!(WorklogEntry::query().count().await.expect("count"), 0);

    let outbox = task_outbox_of(&queued).await;
    assert_eq!(outbox.status, "failed");
    assert!(outbox.next_attempt_at.is_some(), "retry scheduled");
}

#[laravel::test]
async fn unknown_outcome_marks_the_capture_failed_without_auto_retry(_app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1").await;

    let _queue = fake();
    let capture = capture(&taskmgr_config(), input(user.id as i64, "Printer macet di loket 2"))
        .await
        .expect("capture stored");

    let creator = FakeCreator::replying(Reply::Unknown("TaskMgr timeout: 30s"));
    publish(capture.id, &taskmgr_config(), &creator)
        .await
        .expect("an uncertain outcome is recorded, not retried");

    let failed = SupportCapture::find(capture.id)
        .await
        .expect("query")
        .expect("capture exists");
    assert_eq!(failed.status, FAILED);
    assert!(
        failed.last_error.clone().expect("reason recorded").contains("timeout"),
        "the reason stays visible for the human reconciling TaskMgr"
    );

    let outbox = task_outbox_of(&failed).await;
    assert_eq!(outbox.status, "needs_check");
    assert!(
        outbox.next_attempt_at.is_none(),
        "the task may exist, so nothing is resent"
    );
    assert_eq!(WorklogEntry::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn existing_task_id_skips_creation_and_publishes_immediately(_app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1").await;

    let _queue = fake();
    let mut submission = input(user.id as i64, "Printer macet di loket 2");
    submission.existing_task_id = Some("T-9".to_string());

    let capture = capture(&taskmgr_config(), submission).await.expect("capture stored");

    assert_eq!(capture.status, PUBLISHED, "a known task needs no queue round trip");
    assert!(capture.published_at.is_some());

    let capture_ref = ref_of("support_capture", capture.id, "taskmgr")
        .await
        .expect("ref query")
        .expect("capture ref");
    assert_eq!(capture_ref.external_id, "T-9");
    let plan_ref = ref_of("plan_item", capture.plan_item_id.expect("plan id"), "taskmgr")
        .await
        .expect("ref query")
        .expect("plan ref");
    assert_eq!(plan_ref.external_id, "T-9");

    let entries = WorklogEntry::query().get().await.expect("worklog query");
    assert_eq!(entries.len(), 1);
    assert_eq!(
        ref_of("worklog_entry", entries[0].id, "taskmgr")
            .await
            .expect("ref query")
            .expect("worklog ref")
            .external_id,
        "T-9"
    );

    assert!(
        IntegrationOutbox::query()
            .filter(IntegrationOutbox::event_type.eq("task.create"))
            .first()
            .await
            .expect("outbox query")
            .is_none(),
        "no task creation is queued when the ticket already exists"
    );

    let creator = FakeCreator::created("T-99");
    publish(capture.id, &taskmgr_config(), &creator)
        .await
        .expect("publishing a finished capture is a no-op");
    assert!(creator.calls().is_empty(), "the existing task is never created twice");
}

#[laravel::test]
async fn identical_capture_returns_the_row_that_already_exists(_app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1").await;

    let queue_fake = fake();
    let first = capture(&taskmgr_config(), input(user.id as i64, "Printer macet di loket 2"))
        .await
        .expect("capture stored");
    let second = capture(&taskmgr_config(), input(user.id as i64, "Printer  macet  di loket 2"))
        .await
        .expect("duplicate capture stored");

    assert_eq!(
        first.id, second.id,
        "the same note comes back instead of a second capture"
    );
    assert_eq!(SupportCapture::query().count().await.expect("count"), 1);
    assert_eq!(PlanItem::query().count().await.expect("count"), 1);
    assert_eq!(IntegrationOutbox::query().count().await.expect("count"), 1);
    assert_eq!(
        queue_fake.pushed::<PublishSupportJob>().len(),
        1,
        "the publish job is not queued twice"
    );
}

#[laravel::test]
async fn an_unknown_source_writes_nothing(_app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1").await;

    let _queue = fake();
    let mut submission = input(user.id as i64, "Printer macet di loket 2");
    submission.source = "email".to_string();

    assert!(capture(&taskmgr_config(), submission).await.is_err());
    assert_eq!(SupportCapture::query().count().await.expect("count"), 0);
    assert_eq!(PlanItem::query().count().await.expect("count"), 0);
}
