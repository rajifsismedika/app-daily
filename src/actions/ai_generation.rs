use crate::actions::estimates;
use crate::config::services::TaskMgr;
use crate::integration::ai::ProposedTask;
use crate::integration::taskmgr::{AssignOutcome, CreateOutcome, GeneralTaskInput, TaskCreator, upsert_tasks};
use crate::models::{
    APPROVAL_FAILED, APPROVED, AiGeneration, IntegrationOutbox, LEAD_SLOT, PARTIAL, PENDING_APPROVAL,
    QUEUED as OUTBOX_QUEUED, User, link,
};
use laravel::model::{create, update};
use laravel::numeric::Decimal;
use laravel::queue::job;
use laravel::time::{Dates, ToSpan};
use laravel::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;

const SYSTEM: &str = "taskmgr";
const ENTITY: &str = "ai_generation";
const TASK_CREATE_EVENT: &str = "ai.task_created";

/// Approve edited proposals: create the generation record, one outbox row per proposal,
/// and dispatch a delivery job for each. Returns (generation_id, approved_count, queued_count).
pub async fn approve_generation(
    user_id: u64,
    text: String,
    product_codes: Vec<String>,
    edited_proposals: Vec<ProposedTask>,
) -> Result<(i64, usize, usize)> {
    if edited_proposals.is_empty() {
        return Err(Error::msg("No proposals to approve"));
    }

    let proposals_json = serde_json::to_value(&edited_proposals)?;
    let generation = create!(AiGeneration {
        user_id,
        text,
        product_codes: serde_json::to_value(product_codes)?,
        status: PENDING_APPROVAL.to_string(),
        proposals: Some(proposals_json.clone()),
        approved_proposals: Some(proposals_json),
        approval_status: Some(PENDING_APPROVAL.to_string()),
        error: None,
    })
    .await?;

    let reported_at = format!("{}T00:00:00Z", laravel::time::today().format("%Y-%m-%d"));
    let reporter_name = User::find(user_id as i64).await?.map(|user| user.name);
    let mut queued = 0;

    for (index, proposal) in edited_proposals.iter().enumerate() {
        let input = GeneralTaskInput {
            product_code: proposal.product_code.clone(),
            module_code: Some(proposal.module_code.clone()),
            title: proposal.title.clone(),
            description: proposal.description.clone(),
            type_code: proposal.type_code.clone(),
            severity_code: proposal.severity_code.clone(),
            priority_code: proposal.priority_code.clone(),
            assignee_user_id: proposal.assignee_user_id.clone().filter(|id| !id.trim().is_empty()),
            reported_at: reported_at.clone(),
            reporter_name: reporter_name.clone(),
        };

        let outbox = create!(IntegrationOutbox {
            system: SYSTEM.to_string(),
            event_type: TASK_CREATE_EVENT.to_string(),
            entity_type: ENTITY.to_string(),
            entity_id: generation.id,
            payload: json!({
                "generation_id": generation.id,
                "proposal_index": index,
                "input": input,
                "lead_estimate": proposal.lead_estimate_hours.as_ref().map(|hours| LeadEstimate {
                    hours: hours.clone(),
                    ai_suggested: proposal.estimated_hours.and_then(|value| format!("{value:.2}").parse().ok()),
                }),
            }),
            status: OUTBOX_QUEUED.to_string(),
            attempts: 0,
            last_error: None,
            next_attempt_at: None,
            sent_at: None,
        })
        .await?;

        ApproveAiTaskJob { outbox_id: outbox.id }.dispatch().await?;
        queued += 1;
    }

    Ok((generation.id, edited_proposals.len(), queued))
}

/// Carried in the outbox payload until TaskMgr has given the task an id.
#[derive(Debug, Serialize, Deserialize)]
struct LeadEstimate {
    hours: Decimal,
    ai_suggested: Option<Decimal>,
}

/// Safe to repeat: the Lead slot of a task is filled at most once.
async fn store_lead_estimate(outbox: &IntegrationOutbox, task_id: &str) -> Result<()> {
    let Some(estimate) = serde_json::from_value::<Option<LeadEstimate>>(outbox.payload["lead_estimate"].clone())?
    else {
        return Ok(());
    };
    let approver = AiGeneration::find(outbox.entity_id)
        .await?
        .ok_or_else(|| Error::msg("AI generation not found"))?;

    estimates::record_initial(
        task_id,
        LEAD_SLOT,
        estimate.hours,
        approver.user_id as i64,
        estimate.ai_suggested,
    )
    .await?;

    Ok(())
}

/// Result of approving a single proposal.
#[derive(Debug, Serialize, Deserialize)]
pub struct ApproveResult {
    pub index: usize,
    pub success: bool,
    pub task_id: Option<String>,
    pub error: Option<String>,
}

/// Job to process a single approval outbox entry: CREATE the task in TaskMgr.
#[derive(Debug, Serialize, Deserialize, laravel::queue::Queueable)]
pub struct ApproveAiTaskJob {
    pub outbox_id: i64,
}

#[job(queue = "sync", tries = 3, backoff = [30.seconds(), 2.minutes(), 10.minutes()], timeout = 2.minutes())]
impl ApproveAiTaskJob {
    async fn handle(self, taskmgr: laravel::config::Section<TaskMgr>) -> Result<()> {
        deliver_approval_create(
            self.outbox_id,
            &taskmgr,
            &crate::integration::taskmgr::TaskMgrGeneralCreate,
        )
        .await
    }
}

/// Job to assign a previously created task to a developer.
#[derive(Debug, Serialize, Deserialize, laravel::queue::Queueable)]
pub struct AssignAiTaskJob {
    pub outbox_id: i64,
}

#[job(queue = "sync", tries = 3, backoff = [30.seconds(), 2.minutes(), 10.minutes()], timeout = 2.minutes())]
impl AssignAiTaskJob {
    async fn handle(self, taskmgr: laravel::config::Section<TaskMgr>) -> Result<()> {
        deliver_approval_assign(
            self.outbox_id,
            &taskmgr,
            &crate::integration::taskmgr::TaskMgrGeneralCreate,
        )
        .await
    }
}

/// Create the task in TaskMgr from an approval outbox entry, then dispatch the assign job.
///
/// Public so the delivery half can be exercised directly with a fake creator.
pub async fn deliver_approval_create<C: TaskCreator>(outbox_id: i64, taskmgr: &TaskMgr, creator: &C) -> Result<()> {
    // Load outbox row
    let mut outbox = IntegrationOutbox::find(outbox_id)
        .await?
        .ok_or_else(|| Error::msg("Outbox entry not found"))?;

    // Only process if status is queued
    if outbox.status != OUTBOX_QUEUED {
        return Ok(());
    }

    let attempts = outbox.attempts + 1;

    // Extract input from payload
    let input: GeneralTaskInput = match serde_json::from_value(outbox.payload["input"].clone()) {
        Ok(input) => input,
        Err(e) => {
            // Invalid payload - mark as failed, no retry
            update! { outbox {
                status: "failed".to_string(),
                attempts,
                last_error: Some(format!("Invalid payload: {e}")),
                next_attempt_at: None::<laravel::time::Timestamp>,
            } }
            .await?;
            return Ok(());
        }
    };

    let generation_id = outbox.entity_id;

    // A task id already in the payload means a previous attempt created the task:
    // this should not happen for the CREATE job (only for assign job).
    // If it does, just dispatch the assign job and return.
    if let Some(task_id) = outbox.payload["task_id"].as_str() {
        store_lead_estimate(&outbox, task_id).await?;
        AssignAiTaskJob { outbox_id }.dispatch().await?;
        return Ok(());
    }

    match creator.create_general_task(taskmgr, &input).await {
        CreateOutcome::Created(created_task) => {
            let task_id = created_task.task_id.clone();

            // Upsert to tasks_cache
            upsert_tasks(vec![*created_task]).await?;

            // Link external_refs (entity_type = ai_generation, entity_id = generation_id)
            let url = format!("{}/tasks/{}", taskmgr.base_url.trim_end_matches('/'), task_id);
            link(ENTITY, generation_id, SYSTEM, &task_id, Some(url), None).await?;

            // Persist the task id in the outbox payload, then dispatch the ASSIGN job.
            let mut payload = outbox.payload.clone();
            payload["task_id"] = json!(task_id);
            update! { outbox { payload } }.await?;
            store_lead_estimate(&outbox, &task_id).await?;

            AssignAiTaskJob { outbox_id }.dispatch().await?;
        }
        CreateOutcome::Rejected(message) => {
            // TaskMgr refused the payload: no retry
            update! { outbox {
                status: "failed".to_string(),
                attempts,
                last_error: Some(message),
                next_attempt_at: None::<laravel::time::Timestamp>,
            } }
            .await?;
        }
        CreateOutcome::Unknown(message) => {
            // Timeout or 5xx after request left us: task may exist, no automatic retry
            update! { outbox {
                status: "failed".to_string(),
                attempts,
                last_error: Some(message),
                next_attempt_at: None::<laravel::time::Timestamp>,
            } }
            .await?;
        }
        CreateOutcome::Unreachable(message) => {
            // TaskMgr unreachable: retry with backoff
            let next_attempt_at = laravel::now()
                .checked_add(backoff_delay(attempts).seconds())
                .ok()
                .map(|ts| ts.timestamp());

            update! { outbox {
                status: OUTBOX_QUEUED.to_string(),
                attempts,
                last_error: Some(message),
                next_attempt_at,
            } }
            .await?;

            return Err(Error::msg("TaskMgr unreachable, approval stays queued"));
        }
    }

    // Check if all outbox entries for this generation are done, update generation status
    update_generation_approval_status(generation_id).await?;

    Ok(())
}

/// Assign the created task to the proposed developer (separate job after create).
///
/// Public so the delivery half can be exercised directly with a fake creator.
pub async fn deliver_approval_assign<C: TaskCreator>(outbox_id: i64, taskmgr: &TaskMgr, creator: &C) -> Result<()> {
    // Load outbox row
    let mut outbox = IntegrationOutbox::find(outbox_id)
        .await?
        .ok_or_else(|| Error::msg("Outbox entry not found"))?;

    // Only process if status is queued
    if outbox.status != OUTBOX_QUEUED {
        return Ok(());
    }

    let attempts = outbox.attempts + 1;

    // Extract input from payload
    let input: GeneralTaskInput = match serde_json::from_value(outbox.payload["input"].clone()) {
        Ok(input) => input,
        Err(e) => {
            update! { outbox {
                status: "failed".to_string(),
                attempts,
                last_error: Some(format!("Invalid payload: {e}")),
                next_attempt_at: None::<laravel::time::Timestamp>,
            } }
            .await?;
            return Ok(());
        }
    };

    let generation_id = outbox.entity_id;

    // Task ID must already be in the payload (set by the CREATE job).
    let task_id = match outbox.payload["task_id"].as_str() {
        Some(id) => id,
        None => {
            // No task_id yet - something went wrong with create job, don't retry assign
            update! { outbox {
                status: "failed".to_string(),
                attempts,
                last_error: Some("Task ID not found in outbox payload; create job may have failed".to_string()),
                next_attempt_at: None::<laravel::time::Timestamp>,
            } }
            .await?;
            return Ok(());
        }
    };

    // Assign the task (if assignee exists and approver has TaskMgr id).
    let mut note: Option<String> = None;

    if let Some(assignee) = input.assignee_user_id.as_deref() {
        let approver = match AiGeneration::find(outbox.entity_id).await? {
            Some(generation) => User::find(generation.user_id).await?,
            None => None,
        };

        if let Some(_actor) = approver.and_then(|user| user.taskmgr_user_id) {
            match creator.assign_task(taskmgr, task_id, assignee).await {
                AssignOutcome::Assigned(refreshed) => {
                    if let Some(task) = refreshed {
                        upsert_tasks(vec![*task]).await?;
                    }
                }
                AssignOutcome::Unsupported => note = Some("Assignment not supported by creator".to_string()),
                AssignOutcome::Retry(message) => {
                    let next_attempt_at = laravel::now()
                        .checked_add(backoff_delay(attempts).seconds())
                        .ok()
                        .map(|ts| ts.timestamp());

                    update! { outbox {
                        status: OUTBOX_QUEUED.to_string(),
                        attempts,
                        last_error: Some(format!("Assignment failed: {message}")),
                        next_attempt_at,
                    } }
                    .await?;

                    return Err(Error::msg("TaskMgr assignment failed, approval stays queued"));
                }
            }
        }
    }

    update! { outbox {
        status: "sent".to_string(),
        attempts,
        last_error: note,
        next_attempt_at: None::<laravel::time::Timestamp>,
        sent_at: Some(laravel::now().timestamp()),
    } }
    .await?;

    // Check if all outbox entries for this generation are done, update generation status
    update_generation_approval_status(generation_id).await?;

    Ok(())
}

/// Backoff delays matching the job's backoff attribute: 30s, 2m, 10m.
fn backoff_delay(attempts: i32) -> i64 {
    match attempts {
        1 => 30,
        2 => 120,
        _ => 600,
    }
}

/// Update generation approval status based on outbox entries.
pub async fn update_generation_approval_status(generation_id: i64) -> Result<()> {
    let outbox_entries = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq(ENTITY))
        .filter(IntegrationOutbox::entity_id.eq(generation_id))
        .filter(IntegrationOutbox::event_type.eq(TASK_CREATE_EVENT))
        .get()
        .await?;

    if outbox_entries.is_empty() {
        return Ok(());
    }

    let sent = outbox_entries.iter().filter(|o| o.status == "sent").count();
    let failed = outbox_entries.iter().filter(|o| o.status == "failed").count();
    let pending = outbox_entries.iter().filter(|o| o.status == OUTBOX_QUEUED).count();

    let mut generation = AiGeneration::find(generation_id)
        .await?
        .ok_or_else(|| Error::msg("AI generation not found"))?;

    let new_approval_status = if pending > 0 {
        PENDING_APPROVAL.to_string()
    } else if failed == 0 {
        APPROVED.to_string()
    } else if sent == 0 {
        APPROVAL_FAILED.to_string()
    } else {
        PARTIAL.to_string()
    };

    if generation.approval_status.as_deref() != Some(&new_approval_status) {
        update! { generation {
            approval_status: Some(new_approval_status.clone()),
            updated_at: laravel::now().timestamp(),
        } }
        .await?;
    }

    // Also update the main status for backward compatibility (DONE -> PENDING_APPROVAL -> APPROVED/PARTIAL/APPROVAL_FAILED)
    let main_status = match new_approval_status.as_str() {
        PENDING_APPROVAL => PENDING_APPROVAL,
        APPROVED => APPROVED,
        PARTIAL => PARTIAL,
        APPROVAL_FAILED => APPROVAL_FAILED,
        _ => generation.status.as_str(),
    };

    if generation.status != main_status {
        update! { generation {
            status: main_status.to_string(),
            updated_at: laravel::now().timestamp(),
        } }
        .await?;
    }

    Ok(())
}
