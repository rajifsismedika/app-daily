use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use laravel::db;
use laravel::model::{create, update};
use laravel::numeric::Decimal;
use laravel::queue::job;
use laravel::time::{Dates, ToSpan, civil::Date};
use laravel::validation::invalid;
use laravel::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::actions::periods::ensure_date_open;
use crate::actions::worklog::WorklogChanges;
use crate::actions::{plan, worklog};
use crate::config::services::TaskMgr;
use crate::integration::taskmgr::{CreateOutcome, NewTask, TaskCreator, TaskMgrCreate, WorklogGateway, upsert_tasks};
use crate::models::plan_item::{PRIORITIES, STATUSES as PLAN_STATUSES};
use crate::models::support_capture::{FAILED, PUBLISHED, QUEUED, SOURCES};
use crate::models::{IntegrationOutbox, PlanItem, SupportCapture, User, WorklogEntry, link, ref_of};

const SYSTEM: &str = "taskmgr";
const ENTITY: &str = "support_capture";
const TASK_CREATE_EVENT: &str = "task.create";
/// `external_refs.system` of the pointer from a capture to the worklog entry it produced.
const WORKLOG_LINK: &str = "kpi_worklog";

/// Plan and TaskMgr titles come from the problem text; anything longer is cut here.
const TITLE_LIMIT: usize = 120;

/// One support note as the form submits it. `existing_task_id` means the issue already has a
/// ticket, so no task is created.
pub struct CaptureInput {
    pub employee_id: i64,
    pub product_code: String,
    pub module_code: Option<String>,
    pub problem: String,
    pub source: String,
    pub hours: Decimal,
    pub work_date: Date,
    pub reported_by: Option<String>,
    pub existing_task_id: Option<String>,
}

/// Record one support note: the plan row, the capture, and (unless a ticket already exists) the
/// intent to create the TaskMgr task, all in one transaction. Then hand the task creation to the
/// queue, or finish immediately when the task is already known.
pub async fn capture(taskmgr: &TaskMgr, input: CaptureInput) -> Result<SupportCapture> {
    validate(&input)?;

    let correlation_id = correlation_id(&input);
    if let Some(existing) = SupportCapture::query()
        .filter(SupportCapture::correlation_id.eq(&correlation_id))
        .first()
        .await?
    {
        return Ok(existing);
    }

    let existing_task_id = input
        .existing_task_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string);
    let title = summary_title(&input.problem);
    let base_url = taskmgr.base_url.clone();
    let existing_for_outbox = existing_task_id.clone();

    let capture = db::transaction(async move |_tx| {
        let mut item = plan::create_item(
            input.employee_id,
            input.employee_id,
            input.work_date,
            plan::PlanFields {
                product_code: input.product_code.clone(),
                title: title.clone(),
                exec_date: Some(input.work_date),
                priority: PRIORITIES[1].to_string(),
                is_adhoc: true,
                blocker: None,
                status: PLAN_STATUSES[0].to_string(),
                done_date: None,
            },
        )
        .await?;

        // `create_item` derives the origin from `is_adhoc`; support keeps its own origin so the
        // weekly plan can tell it apart from other unplanned work.
        update! { item { origin: "support".to_string() } }.await?;

        let capture = create!(SupportCapture {
            employee_id: input.employee_id,
            product_code: input.product_code.clone(),
            module_code: input.module_code.clone(),
            problem: input.problem.clone(),
            source: input.source.clone(),
            hours: input.hours.clone(),
            work_date: input.work_date,
            reported_by: input.reported_by.clone(),
            correlation_id: correlation_id.clone(),
            plan_item_id: Some(item.id),
            status: QUEUED.to_string(),
            last_error: None,
            published_at: None,
        })
        .await?;

        match &existing_for_outbox {
            Some(external_id) => link_task(&capture, external_id, &base_url).await?,
            None => {
                create!(IntegrationOutbox {
                    system: SYSTEM.to_string(),
                    event_type: TASK_CREATE_EVENT.to_string(),
                    entity_type: ENTITY.to_string(),
                    entity_id: capture.id,
                    payload: intent(&capture),
                    status: "pending".to_string(),
                    attempts: 0,
                    last_error: None,
                    next_attempt_at: None,
                    sent_at: None,
                })
                .await?;
            }
        }

        Ok::<_, Error>(capture)
    })
    .await?;

    match existing_task_id {
        Some(external_id) => {
            publish_linked(&capture, taskmgr, &external_id).await?;
            find(capture.id).await
        }
        None => {
            PublishSupportJob { capture_id: capture.id }.dispatch().await?;
            Ok(capture)
        }
    }
}

/// What the owner may change on a capture. Product, module and source stay as captured.
pub struct CaptureChanges {
    pub problem: String,
    pub hours: Decimal,
    pub work_date: Date,
}

/// Edit the note, hours and date of a capture: the capture row, the plan row derived from it, the
/// pending task intent, and the worklog it produced (through the same action as a worklog edit, so
/// a sent worklog is pushed to TaskMgr as an edit). The worklog goes first: when it refuses, nothing
/// else has changed.
pub async fn update<G: WorklogGateway>(
    mut capture: SupportCapture,
    taskmgr: &TaskMgr,
    gateway: &G,
    changes: CaptureChanges,
) -> Result<SupportCapture> {
    let problem = changes.problem.trim().to_string();
    ensure_date_open(changes.work_date).await?;

    let correlation_id = correlation_for(
        capture.employee_id,
        &capture.product_code,
        &problem,
        changes.work_date,
        &changes.hours,
    );
    let duplicate = SupportCapture::query()
        .filter(SupportCapture::correlation_id.eq(&correlation_id))
        .filter(SupportCapture::id.ne(capture.id))
        .first()
        .await?;
    if duplicate.is_some() {
        invalid!(problem => "Catatan support yang sama sudah ada.");
    }

    if let Some(entry) = worklog_of(&capture).await? {
        let worklog_changes = WorklogChanges {
            work_date: changes.work_date,
            hours: changes.hours.clone(),
            description: problem.clone(),
        };
        worklog::update_entry(entry, taskmgr, gateway, worklog_changes).await?;
    }

    let plan_item_id = capture.plan_item_id;
    let hours = changes.hours;
    let work_date = changes.work_date;
    let title = summary_title(&problem);

    db::transaction(async move |_tx| {
        update! { capture {
            problem: problem.clone(),
            hours: hours.clone(),
            work_date,
            correlation_id: correlation_id.clone(),
        } }
        .await?;

        if let Some(plan_item_id) = plan_item_id
            && let Some(mut item) = PlanItem::find(plan_item_id as u64).await?
        {
            update! { item { title: title.clone(), exec_date: Some(work_date) } }.await?;
        }

        let pending = IntegrationOutbox::query()
            .filter(IntegrationOutbox::entity_type.eq(ENTITY))
            .filter(IntegrationOutbox::entity_id.eq(capture.id))
            .filter(IntegrationOutbox::event_type.eq(TASK_CREATE_EVENT))
            .filter(IntegrationOutbox::status.ne("sent"))
            .first()
            .await?;
        if let Some(mut row) = pending {
            update! { row { payload: intent(&capture) } }.await?;
        }

        Ok::<_, Error>(capture)
    })
    .await
}

/// The worklog entry a capture produced: through the stored pointer, or for captures published
/// before it existed, through the idempotency key its worklog was queued with.
pub async fn worklog_of(capture: &SupportCapture) -> Result<Option<WorklogEntry>> {
    if let Some(pointer) = ref_of(ENTITY, capture.id, WORKLOG_LINK).await? {
        let entry_id: i64 = pointer.external_id.parse()?;
        return WorklogEntry::find(entry_id).await;
    }

    let Some(task) = ref_of(ENTITY, capture.id, SYSTEM).await? else {
        return Ok(None);
    };
    let key = worklog::idempotency_key_for(
        capture.employee_id,
        &task.external_id,
        capture.work_date,
        &capture.hours,
        &capture.problem,
    );

    WorklogEntry::query()
        .filter(WorklogEntry::idempotency_key.eq(&key))
        .first()
        .await
}

/// Job to create the TaskMgr task for a queued capture and finish the chain.
#[derive(Debug, Serialize, Deserialize, laravel::queue::Queueable)]
pub struct PublishSupportJob {
    pub capture_id: i64,
}

#[job(queue = "sync", tries = 3, backoff = [30.seconds(), 2.minutes(), 10.minutes()], timeout = 2.minutes())]
impl PublishSupportJob {
    async fn handle(self, taskmgr: laravel::config::Section<TaskMgr>) -> Result<()> {
        publish(self.capture_id, &taskmgr, &TaskMgrCreate).await
    }
}

/// Publish one capture: create the task when it has no TaskMgr reference yet, link the capture and
/// its plan row, queue the worklog, then mark the capture published.
///
/// Public so the delivery half can be exercised directly with a fake creator.
pub async fn publish<C: TaskCreator>(capture_id: i64, taskmgr: &TaskMgr, creator: &C) -> Result<()> {
    let capture = find(capture_id).await?;
    if capture.status != QUEUED {
        return Ok(());
    }

    let outbox = outbox_of(capture_id).await?;
    let attempts = outbox.as_ref().map(|row| row.attempts + 1).unwrap_or(1);

    let external_id = match ref_of(ENTITY, capture.id, SYSTEM).await? {
        Some(reference) => reference.external_id,
        None => {
            let task = new_task(&capture, assignee(&capture).await?);
            match creator.create_task(taskmgr, &task).await {
                CreateOutcome::Created(created) => {
                    let external_id = created.task_id.clone();
                    upsert_tasks(vec![*created]).await?;
                    link_task(&capture, &external_id, &taskmgr.base_url).await?;
                    external_id
                }
                CreateOutcome::Rejected(message) => {
                    // TaskMgr refused the payload: keep the note, stop retrying, show the reason.
                    record_failure(&capture, FAILED, outbox, attempts, message, "failed", None).await?;
                    return Ok(());
                }
                CreateOutcome::Unknown(message) => {
                    // Timeout or 5xx after the request left us: the task may already exist, so no
                    // automatic retry — a human reconciles it in TaskMgr.
                    record_failure(&capture, FAILED, outbox, attempts, message, "needs_check", None).await?;
                    return Ok(());
                }
                CreateOutcome::Unreachable(message) => {
                    let next_attempt_at = laravel::now()
                        .checked_add(backoff_delay(attempts).seconds())
                        .ok()
                        .map(|ts| ts.timestamp());
                    record_failure(&capture, QUEUED, outbox, attempts, message, "failed", next_attempt_at).await?;
                    return Err(Error::msg("TaskMgr unreachable, support capture stays queued"));
                }
            }
        }
    };

    publish_linked(&capture, taskmgr, &external_id).await?;

    if let Some(mut row) = outbox {
        update! { row {
            status: "sent".to_string(),
            last_error: None::<String>,
            next_attempt_at: None::<laravel::time::Timestamp>,
            sent_at: Some(laravel::now().timestamp()),
        } }
        .await?;
    }

    Ok(())
}

/// Queue the worklog for an already-linked task and mark the capture published.
async fn publish_linked(capture: &SupportCapture, taskmgr: &TaskMgr, external_id: &str) -> Result<()> {
    let user = User::find(capture.employee_id as u64)
        .await?
        .ok_or_else(|| Error::msg("Pencatat support tidak ditemukan"))?;

    let entry = worklog::queue_entry(
        &user,
        taskmgr,
        external_id,
        capture.work_date,
        capture.hours.clone(),
        &capture.problem,
    )
    .await?;
    link(ENTITY, capture.id, WORKLOG_LINK, &entry.id.to_string(), None, None).await?;

    let mut published = find(capture.id).await?;
    update! { published {
        status: PUBLISHED.to_string(),
        published_at: Some(laravel::now().timestamp()),
        last_error: None::<String>,
    } }
    .await
}

/// Point the capture and its plan row at the TaskMgr task.
async fn link_task(capture: &SupportCapture, external_id: &str, base_url: &str) -> Result<()> {
    let url = format!("{}/tasks/{}", base_url.trim_end_matches('/'), external_id);
    link(ENTITY, capture.id, SYSTEM, external_id, Some(url.clone()), None).await?;
    if let Some(plan_item_id) = capture.plan_item_id {
        link("plan_item", plan_item_id, SYSTEM, external_id, Some(url), None).await?;
    }
    Ok(())
}

/// Record that a capture did not publish, on the capture and on its outbox row.
async fn record_failure(
    capture: &SupportCapture,
    status: &str,
    outbox: Option<IntegrationOutbox>,
    attempts: i32,
    message: String,
    outbox_status: &str,
    next_attempt_at: Option<laravel::time::Timestamp>,
) -> Result<()> {
    let mut failed = find(capture.id).await?;
    update! { failed {
        status: status.to_string(),
        last_error: Some(message.clone()),
    } }
    .await?;

    if let Some(mut row) = outbox {
        update! { row {
            status: outbox_status.to_string(),
            attempts,
            last_error: Some(message),
            next_attempt_at,
        } }
        .await?;
    }

    Ok(())
}

/// The TaskMgr payload for a capture, rebuilt from the stored note.
fn new_task(capture: &SupportCapture, assignee_user_id: Option<String>) -> NewTask {
    NewTask {
        product_code: capture.product_code.clone(),
        module_code: capture.module_code.clone(),
        title: summary_title(&capture.problem),
        description: capture.problem.clone(),
        raised_by: capture.source.clone(),
        reason: capture.problem.clone(),
        assignee_user_id,
        reported_at: format!("{}T00:00:00Z", capture.work_date.format("%Y-%m-%d")),
    }
}

/// What the queued creation intends to do; kept on the outbox row for humans, not replayed.
fn intent(capture: &SupportCapture) -> serde_json::Value {
    serde_json::json!({
        "capture_id": capture.id,
        "employee_id": capture.employee_id,
        "product_code": capture.product_code,
        "module_code": capture.module_code,
        "title": summary_title(&capture.problem),
        "source": capture.source,
        "work_date": capture.work_date.format("%Y-%m-%d"),
        "correlation_id": capture.correlation_id,
    })
}

async fn assignee(capture: &SupportCapture) -> Result<Option<String>> {
    Ok(User::find(capture.employee_id as u64)
        .await?
        .and_then(|user| user.taskmgr_user_id))
}

async fn find(capture_id: i64) -> Result<SupportCapture> {
    SupportCapture::find(capture_id)
        .await?
        .ok_or_else(|| Error::msg("Support capture not found"))
}

async fn outbox_of(capture_id: i64) -> Result<Option<IntegrationOutbox>> {
    IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq(ENTITY))
        .filter(IntegrationOutbox::entity_id.eq(capture_id))
        .filter(IntegrationOutbox::event_type.eq(TASK_CREATE_EVENT))
        .order_by(IntegrationOutbox::id.desc())
        .first()
        .await
}

/// Guard the values the form must supply. Codes are checked here so the handler stays lean.
fn validate(input: &CaptureInput) -> Result<()> {
    if input.problem.trim().is_empty() {
        return Err(Error::msg("Masalah tidak boleh kosong"));
    }
    if input.product_code.trim().is_empty() {
        return Err(Error::msg("Produk tidak boleh kosong"));
    }
    // TaskMgr requires a module on every create; the existing-ticket path never creates a task.
    if input.existing_task_id.is_none() && input.module_code.as_deref().map(str::trim).unwrap_or("").is_empty() {
        return Err(Error::msg("Modul wajib diisi untuk support baru"));
    }
    if !SOURCES.contains(&input.source.as_str()) {
        return Err(Error::msg(format!("Sumber tidak dikenal: {}", input.source)));
    }
    if input.hours <= "0".parse::<Decimal>()? || input.hours > "24".parse::<Decimal>()? {
        return Err(Error::msg("Jam harus lebih dari 0 dan paling banyak 24"));
    }
    Ok(())
}

/// The same employee writing the same note on the same day for the same hours is the same capture,
/// so a double submit returns the row that already exists instead of creating a second one.
fn correlation_id(input: &CaptureInput) -> String {
    correlation_for(
        input.employee_id,
        &input.product_code,
        &input.problem,
        input.work_date,
        &input.hours,
    )
}

fn correlation_for(employee_id: i64, product_code: &str, problem: &str, work_date: Date, hours: &Decimal) -> String {
    let mut hasher = DefaultHasher::new();
    employee_id.hash(&mut hasher);
    product_code.hash(&mut hasher);
    normalize(problem).hash(&mut hasher);
    work_date.format("%Y-%m-%d").hash(&mut hasher);
    hours.normalized().to_string().hash(&mut hasher);
    format!("support-{:016x}", hasher.finish())
}

/// First non-empty line of the problem, whitespace collapsed and capped: usable as a plan title.
fn summary_title(problem: &str) -> String {
    let line = problem
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    let collapsed = line.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(TITLE_LIMIT).collect()
}

fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Backoff delays matching the job's backoff attribute: 30s, 2m, 10m.
fn backoff_delay(attempts: i32) -> i64 {
    match attempts {
        1 => 30,
        2 => 120,
        _ => 600,
    }
}
