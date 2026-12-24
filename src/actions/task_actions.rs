use crate::actions::task_assignment_events::{Assignees, ChangeOrigin, record_changes};
use crate::actions::worklog::{forget_web_session, load_web_session};
use crate::config::services::TaskMgr;
use crate::integration::taskmgr::tasks::{TaskMgrTask, fetch_task_detail, parse_timestamp};
use crate::integration::taskmgr::{
    DevDoneGateway, DevDoneOutcome, TakeoverGateway, TakeoverOutcome, TaskMgrWeb, WebAssignOutcome,
};
use crate::models::task_assignment_event::SOURCE_APP_ACTION;
use crate::models::{IntegrationOutbox, TaskAssignmentHistory, TaskCache, User};
use laravel::auth::Authorizable;
use laravel::config::Section;
use laravel::time::ToSpan;
use laravel::{Result, queue::job};
use serde::{Deserialize, Serialize};
use spatie_permission::{HasRoles, permission_to};

pub const TAKE_EVENT: &str = "task.taken";
pub const TAKEOVER_EVENT: &str = "task.takeover";
pub const ASSIGN_EVENT: &str = "task.assigned";
pub const DEV_DONE_EVENT: &str = "task.dev_done";

/// TaskMgr's web session is per user: without it the worker cannot post the takeover until that user logs in again.
const SESSION_EXPIRED: &str = "Sesi TaskMgr kedaluwarsa — logout lalu login ulang";

/// How a TaskMgr write ended: sent, terminally refused, or not delivered yet.
#[derive(Debug)]
pub enum DeliveryOutcome {
    Sent,
    Rejected(String),
    Unreachable(String),
}

#[derive(Debug, Serialize, Deserialize, laravel::queue::Queueable)]
pub struct SendTaskActionJob {
    pub outbox_id: i64,
}

#[job(queue = "sync", tries = 3, backoff = [30.seconds(), 2.minutes(), 10.minutes()], timeout = 2.minutes())]
impl SendTaskActionJob {
    async fn handle(self, taskmgr: Section<TaskMgr>) -> Result<()> {
        match deliver_task_action(self.outbox_id, &taskmgr, &TaskMgrWeb).await? {
            DeliveryOutcome::Unreachable(message) => Err(laravel::Error::msg(message)),
            DeliveryOutcome::Sent | DeliveryOutcome::Rejected(_) => Ok(()),
        }
    }
}

/// Send one queued action to TaskMgr and record the outcome on the outbox row.
///
/// Public so the delivery half can be exercised directly, without a running worker.
pub async fn deliver_task_action<G: TakeoverGateway + DevDoneGateway>(
    outbox_id: i64,
    taskmgr: &TaskMgr,
    gateway: &G,
) -> Result<DeliveryOutcome> {
    let mut outbox = IntegrationOutbox::find(outbox_id)
        .await?
        .ok_or_else(|| laravel::Error::msg("Outbox entry not found"))?;

    let attempts = outbox.attempts + 1;
    laravel::model::update! {
        outbox { status: "sending".to_string(), attempts }
    }
    .await?;
    outbox.status = "sending".to_string();
    outbox.attempts = attempts;

    let external_id = outbox.payload["external_id"].as_str().unwrap_or("").to_string();
    let actor_user_id = outbox.payload["actor_user_id"].as_str().unwrap_or("").to_string();

    if outbox.event_type == TAKE_EVENT {
        return deliver_takeover(outbox, taskmgr, gateway, &external_id, &actor_user_id, Lane::Take).await;
    }

    if outbox.event_type == TAKEOVER_EVENT {
        return deliver_takeover(outbox, taskmgr, gateway, &external_id, &actor_user_id, Lane::TakeOver).await;
    }

    if outbox.event_type == ASSIGN_EVENT {
        return deliver_assign(outbox, taskmgr, gateway, &external_id, &actor_user_id).await;
    }

    if outbox.event_type == DEV_DONE_EVENT {
        return deliver_dev_done(outbox, taskmgr, gateway, &external_id, &actor_user_id).await;
    }

    let message = format!("Unknown event type: {}", outbox.event_type);
    fail_outbox(outbox, &message, None).await?;
    Ok(DeliveryOutcome::Rejected(message))
}

/// Refresh the mirrored row from the TaskMgr summary a write action returned.
pub async fn apply_task_update(
    external_id: &str,
    updated: &TaskMgrTask,
    task_cache_id: i64,
    actor_user_id: &str,
    event_type: &str,
    outbox_id: Option<i64>,
) -> Result<()> {
    let Some(mut cache) = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(external_id))
        .first()
        .await?
    else {
        // Task not yet mirrored; still record history if we have task_cache_id
        if task_cache_id > 0 {
            record_assignment_history(
                "taskmgr",
                external_id,
                task_cache_id,
                actor_user_id,
                event_type,
                updated,
            )
            .await?;
        }
        return Ok(());
    };

    let previous = Assignees {
        taken_by: cache.taken_by_user_id.clone(),
        pre_assigned: cache.pre_assigned_user_id.clone(),
    };
    let incoming = Assignees {
        taken_by: updated.taken_by_user_id.clone(),
        pre_assigned: previous.pre_assigned.clone(),
    };
    let origin = ChangeOrigin {
        source: SOURCE_APP_ACTION,
        actor_user_id: Some(actor_user_id),
        outbox_id,
    };
    record_changes("taskmgr", external_id, Some(&previous), &incoming, &origin).await?;

    let previous_status = cache.status.clone();
    laravel::model::update! {
        cache {
            status: updated.cached_status(),
            taken_by_user_id: updated.taken_by_user_id.clone(),
            dev_done_at: parse_timestamp(updated.dev_done_at.as_deref()),
            qc_done_at: parse_timestamp(updated.qc_done_at.as_deref()),
            synced_at: Some(laravel::now().timestamp()),
        }
    }
    .await?;

    crate::actions::plan_follow::task_status_changed(
        external_id,
        Some(&previous_status),
        &updated.cached_status(),
        parse_timestamp(updated.dev_done_at.as_deref()),
        updated.taken_by_user_id.as_deref(),
    )
    .await?;

    // Record assignment history for KPI
    record_assignment_history("taskmgr", external_id, cache.id, actor_user_id, event_type, updated).await?;

    Ok(())
}

/// Record assignment history for KPI tracking.
async fn record_assignment_history(
    system: &str,
    external_id: &str,
    task_cache_id: i64,
    actor_user_id: &str,
    event_type: &str,
    updated: &TaskMgrTask,
) -> Result<()> {
    let (action, previous_assignee, new_assignee) = match event_type {
        "task.taken" => {
            let new_assignee = updated.taken_by_user_id.clone();
            // On first take from REPORTED, there's no previous; on takeover from IN_DEV, there was.
            // We infer from updated status: if status is IN_DEV and was REPORTED, it's new claim.
            // Since we don't have old status here, we check if there was a previous taken_by_user_id
            // by looking at what TaskMgr returned. For simplicity, we only record new_assignee.
            ("taken".to_string(), None, new_assignee)
        }
        "task.dev_done" => (
            "dev_done".to_string(),
            updated.taken_by_user_id.clone(),
            updated.taken_by_user_id.clone(),
        ),
        _ => return Ok(()),
    };

    let meta = serde_json::json!({
        "status_after": updated.cached_status(),
    });

    laravel::model::create!(TaskAssignmentHistory {
        system: system.to_string(),
        external_id: external_id.to_string(),
        task_cache_id,
        actor_user_id: actor_user_id.to_string(),
        action,
        previous_assignee_id: previous_assignee,
        new_assignee_id: new_assignee,
        meta: Some(meta),
        occurred_at: laravel::now().timestamp(),
    })
    .await?;

    Ok(())
}

/// Which web form a takeover-style delivery posts: claiming a REPORTED task or taking over an IN_DEV one.
#[derive(Clone, Copy)]
enum Lane {
    Take,
    TakeOver,
}

impl Lane {
    fn verb(self) -> &'static str {
        match self {
            Lane::Take => "klaim",
            Lane::TakeOver => "ambil alih",
        }
    }
}

/// Post the takeover with the acting user's own TaskMgr web session and record what happened.
async fn deliver_takeover<G: TakeoverGateway>(
    outbox: IntegrationOutbox,
    taskmgr: &TaskMgr,
    gateway: &G,
    external_id: &str,
    actor_user_id: &str,
    lane: Lane,
) -> Result<DeliveryOutcome> {
    let outbox_id = outbox.id;
    let Some(employee_id) = outbox.payload["actor_employee_id"].as_i64() else {
        let message = "Outbox ambil alih tanpa actor_employee_id";
        fail_outbox(outbox, message, None).await?;
        return Ok(DeliveryOutcome::Rejected(message.to_string()));
    };

    let Some(session) = load_web_session(employee_id).await? else {
        fail_outbox(outbox, SESSION_EXPIRED, None).await?;
        return Ok(DeliveryOutcome::Rejected(SESSION_EXPIRED.to_string()));
    };

    let outcome = match lane {
        Lane::Take => gateway.post_take(&taskmgr.base_url, &session, external_id).await,
        Lane::TakeOver => gateway.post_takeover(&taskmgr.base_url, &session, external_id).await,
    };

    match outcome {
        TakeoverOutcome::Taken => {
            apply_takeover(external_id, actor_user_id, outbox_id, lane).await?;
            mark_sent(outbox).await?;
            Ok(DeliveryOutcome::Sent)
        }
        TakeoverOutcome::SessionExpired => {
            forget_web_session(employee_id).await?;
            fail_outbox(outbox, SESSION_EXPIRED, None).await?;
            Ok(DeliveryOutcome::Rejected(SESSION_EXPIRED.to_string()))
        }
        TakeoverOutcome::Rejected(message) => {
            fail_outbox(outbox, &message, None).await?;
            Ok(DeliveryOutcome::Rejected(format!(
                "TaskMgr menolak {}: {message}",
                lane.verb()
            )))
        }
        TakeoverOutcome::Unreachable(message) => {
            let next_attempt_at = retry_at(outbox.attempts);
            defer_outbox(outbox, &message, next_attempt_at).await?;
            Ok(DeliveryOutcome::Unreachable(format!("TaskMgr unreachable: {message}")))
        }
    }
}

/// Post the assignment with the acting user's own TaskMgr web session and record what happened.
async fn deliver_assign<G: TakeoverGateway>(
    outbox: IntegrationOutbox,
    taskmgr: &TaskMgr,
    gateway: &G,
    external_id: &str,
    actor_user_id: &str,
) -> Result<DeliveryOutcome> {
    let outbox_id = outbox.id;
    let Some(employee_id) = outbox.payload["actor_employee_id"].as_i64() else {
        let message = "Outbox tugaskan tanpa actor_employee_id";
        fail_outbox(outbox, message, None).await?;
        return Ok(DeliveryOutcome::Rejected(message.to_string()));
    };
    let Some(target_user_id) = outbox.payload["target_user_id"].as_str().map(str::to_string) else {
        let message = "Outbox tugaskan tanpa target_user_id";
        fail_outbox(outbox, message, None).await?;
        return Ok(DeliveryOutcome::Rejected(message.to_string()));
    };

    // Fetch task status to choose the right assignment mode (preassign for REPORTED, dev for IN_DEV).
    let task_status = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(external_id))
        .first()
        .await?
        .map(|t| t.status)
        .unwrap_or_else(|| "REPORTED".to_string());

    let Some(session) = load_web_session(employee_id).await? else {
        fail_outbox(outbox, SESSION_EXPIRED, None).await?;
        return Ok(DeliveryOutcome::Rejected(SESSION_EXPIRED.to_string()));
    };

    match gateway
        .post_assignment(&taskmgr.base_url, &session, external_id, &target_user_id, &task_status)
        .await
    {
        WebAssignOutcome::Assigned => {
            apply_assignment(external_id, &target_user_id, actor_user_id, outbox_id, taskmgr).await?;
            mark_sent(outbox).await?;
            Ok(DeliveryOutcome::Sent)
        }
        WebAssignOutcome::SessionExpired => {
            forget_web_session(employee_id).await?;
            fail_outbox(outbox, SESSION_EXPIRED, None).await?;
            Ok(DeliveryOutcome::Rejected(SESSION_EXPIRED.to_string()))
        }
        WebAssignOutcome::Rejected(message) => {
            fail_outbox(outbox, &message, None).await?;
            Ok(DeliveryOutcome::Rejected(format!(
                "TaskMgr menolak penugasan: {message}"
            )))
        }
        WebAssignOutcome::Unreachable(message) => {
            let next_attempt_at = retry_at(outbox.attempts);
            defer_outbox(outbox, &message, next_attempt_at).await?;
            Ok(DeliveryOutcome::Unreachable(format!("TaskMgr unreachable: {message}")))
        }
    }
}

/// Post the dev-done with the acting user's own TaskMgr web session and record what happened.
async fn deliver_dev_done<G: DevDoneGateway>(
    outbox: IntegrationOutbox,
    taskmgr: &TaskMgr,
    gateway: &G,
    external_id: &str,
    actor_user_id: &str,
) -> Result<DeliveryOutcome> {
    let outbox_id = outbox.id;
    let Some(employee_id) = outbox.payload["actor_employee_id"].as_i64() else {
        let message = "Outbox dev-done tanpa actor_employee_id";
        fail_outbox(outbox, message, None).await?;
        return Ok(DeliveryOutcome::Rejected(message.to_string()));
    };

    let Some(session) = load_web_session(employee_id).await? else {
        fail_outbox(outbox, SESSION_EXPIRED, None).await?;
        return Ok(DeliveryOutcome::Rejected(SESSION_EXPIRED.to_string()));
    };

    match gateway.post_dev_done(&taskmgr.base_url, &session, external_id).await {
        DevDoneOutcome::Done => {
            apply_dev_done(external_id, actor_user_id, outbox_id).await?;
            mark_sent(outbox).await?;
            Ok(DeliveryOutcome::Sent)
        }
        DevDoneOutcome::SessionExpired => {
            forget_web_session(employee_id).await?;
            fail_outbox(outbox, SESSION_EXPIRED, None).await?;
            Ok(DeliveryOutcome::Rejected(SESSION_EXPIRED.to_string()))
        }
        DevDoneOutcome::Rejected(message) => {
            fail_outbox(outbox, &message, None).await?;
            Ok(DeliveryOutcome::Rejected(format!(
                "TaskMgr menolak dev-done: {message}"
            )))
        }
        DevDoneOutcome::Unreachable(message) => {
            let next_attempt_at = retry_at(outbox.attempts);
            defer_outbox(outbox, &message, next_attempt_at).await?;
            Ok(DeliveryOutcome::Unreachable(format!("TaskMgr unreachable: {message}")))
        }
    }
}

/// The web dev-done answers with a flash, so refresh the mirror from TaskMgr when possible.
async fn apply_dev_done(external_id: &str, actor_user_id: &str, outbox_id: i64) -> Result<()> {
    let Some(mut cache) = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(external_id))
        .first()
        .await?
    else {
        return Ok(());
    };

    let now = laravel::now().timestamp();
    laravel::model::update! {
        cache {
            status: "DEV_DONE".to_string(),
            dev_done_at: Some(now.clone()),
            taken_by_user_id: Some(actor_user_id.to_string()),
            synced_at: Some(now),
        }
    }
    .await?;

    let previous = Assignees {
        taken_by: cache.taken_by_user_id.clone(),
        pre_assigned: cache.pre_assigned_user_id.clone(),
    };
    let incoming = Assignees {
        taken_by: Some(actor_user_id.to_string()),
        pre_assigned: cache.pre_assigned_user_id.clone(),
    };
    let origin = ChangeOrigin {
        source: SOURCE_APP_ACTION,
        actor_user_id: Some(actor_user_id),
        outbox_id: Some(outbox_id),
    };
    record_changes("taskmgr", external_id, Some(&previous), &incoming, &origin).await?;

    Ok(())
}

/// The web assignment answers with a flash, so refresh the mirror from TaskMgr when possible and
/// fall back to applying the target as the taker.
async fn apply_assignment(
    external_id: &str,
    target_user_id: &str,
    actor_user_id: &str,
    outbox_id: i64,
    taskmgr: &TaskMgr,
) -> Result<()> {
    let Some(mut cache) = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(external_id))
        .first()
        .await?
    else {
        return Ok(());
    };

    let refreshed = match fetch_task_detail(taskmgr, external_id).await {
        Ok(task) => task,
        Err(error) => {
            tracing::warn!(%error, %external_id, "TaskMgr refresh after assignment failed");
            None
        }
    };

    let previous = Assignees {
        taken_by: cache.taken_by_user_id.clone(),
        pre_assigned: cache.pre_assigned_user_id.clone(),
    };
    let new_taken_by = refreshed
        .as_ref()
        .and_then(|task| task.taken_by_user_id.clone())
        .or_else(|| Some(target_user_id.to_string()));
    let incoming = Assignees {
        taken_by: new_taken_by.clone(),
        pre_assigned: previous.pre_assigned.clone(),
    };
    let origin = ChangeOrigin {
        source: SOURCE_APP_ACTION,
        actor_user_id: Some(actor_user_id),
        outbox_id: Some(outbox_id),
    };
    record_changes("taskmgr", external_id, Some(&previous), &incoming, &origin).await?;

    let task_cache_id = cache.id;
    let old_dev_done = cache.dev_done_at;
    let old_qc_done = cache.qc_done_at;
    let status_after = refreshed
        .as_ref()
        .map(|task| task.cached_status())
        .unwrap_or_else(|| cache.status.clone());
    laravel::model::update! {
        cache {
            status: status_after.clone(),
            taken_by_user_id: new_taken_by.clone(),
            dev_done_at: refreshed
                .as_ref()
                .map(|task| parse_timestamp(task.dev_done_at.as_deref()))
                .unwrap_or(old_dev_done),
            qc_done_at: refreshed
                .as_ref()
                .map(|task| parse_timestamp(task.qc_done_at.as_deref()))
                .unwrap_or(old_qc_done),
            synced_at: Some(laravel::now().timestamp()),
        }
    }
    .await?;

    laravel::model::create!(TaskAssignmentHistory {
        system: "taskmgr".to_string(),
        external_id: external_id.to_string(),
        task_cache_id,
        actor_user_id: actor_user_id.to_string(),
        action: "assigned".to_string(),
        previous_assignee_id: previous.taken_by,
        new_assignee_id: new_taken_by,
        meta: Some(serde_json::json!({
            "status_after": status_after,
            "target_user_id": target_user_id,
        })),
        occurred_at: laravel::now().timestamp(),
    })
    .await?;

    Ok(())
}

/// Mark the outbox row failed and keep the reason for the drawer banner.
async fn fail_outbox(
    mut outbox: IntegrationOutbox,
    message: &str,
    next_attempt_at: Option<laravel::time::Timestamp>,
) -> Result<()> {
    laravel::model::update! {
        outbox {
            status: "failed".to_string(),
            last_error: Some(message.to_string()),
            next_attempt_at,
        }
    }
    .await?;
    Ok(())
}

/// Leave the outbox row pending for a queued retry and keep why it has not landed yet.
async fn defer_outbox(
    mut outbox: IntegrationOutbox,
    message: &str,
    next_attempt_at: Option<laravel::time::Timestamp>,
) -> Result<()> {
    laravel::model::update! {
        outbox {
            status: "pending".to_string(),
            last_error: Some(message.to_string()),
            next_attempt_at,
        }
    }
    .await?;
    Ok(())
}

async fn mark_sent(mut outbox: IntegrationOutbox) -> Result<()> {
    laravel::model::update! {
        outbox {
            status: "sent".to_string(),
            sent_at: Some(laravel::now().timestamp()),
            last_error: None::<String>,
            next_attempt_at: None::<laravel::time::Timestamp>,
        }
    }
    .await?;
    Ok(())
}

/// Backoff delays matching the job's backoff attribute: 30s, 2m, 10m.
fn retry_at(attempts: i32) -> Option<laravel::time::Timestamp> {
    let delay = match attempts {
        1 => 30,
        2 => 120,
        _ => 600,
    };
    laravel::now()
        .checked_add(delay.seconds())
        .ok()
        .map(|next| next.timestamp())
}

/// TaskMgr's web takeover answers with a flash, not the task, so the acting user becomes the taker.
async fn apply_takeover(external_id: &str, actor_user_id: &str, outbox_id: i64, lane: Lane) -> Result<()> {
    let Some(mut cache) = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(external_id))
        .first()
        .await?
    else {
        return Ok(());
    };

    let previous = Assignees {
        taken_by: cache.taken_by_user_id.clone(),
        pre_assigned: cache.pre_assigned_user_id.clone(),
    };
    let incoming = Assignees {
        taken_by: Some(actor_user_id.to_string()),
        pre_assigned: previous.pre_assigned.clone(),
    };
    let origin = ChangeOrigin {
        source: SOURCE_APP_ACTION,
        actor_user_id: Some(actor_user_id),
        outbox_id: Some(outbox_id),
    };
    record_changes("taskmgr", external_id, Some(&previous), &incoming, &origin).await?;

    let task_cache_id = cache.id;
    // Claiming moves REPORTED to IN_DEV; a takeover is already IN_DEV.
    let status_after = match lane {
        Lane::Take => "IN_DEV".to_string(),
        Lane::TakeOver => cache.status.clone(),
    };
    laravel::model::update! {
        cache {
            status: status_after.clone(),
            taken_by_user_id: incoming.taken_by.clone(),
            synced_at: Some(laravel::now().timestamp()),
        }
    }
    .await?;

    laravel::model::create!(TaskAssignmentHistory {
        system: "taskmgr".to_string(),
        external_id: external_id.to_string(),
        task_cache_id,
        actor_user_id: actor_user_id.to_string(),
        action: match lane {
            Lane::Take => "taken",
            Lane::TakeOver => "takeover",
        }
        .to_string(),
        previous_assignee_id: previous.taken_by,
        new_assignee_id: incoming.taken_by,
        meta: Some(serde_json::json!({ "status_after": status_after })),
        occurred_at: laravel::now().timestamp(),
    })
    .await?;

    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskAction {
    Take,
    DevDone,
    TakeOver,
    Assign { target_employee_id: i64 },
}

impl TaskAction {
    pub fn event_type(&self) -> &'static str {
        match self {
            TaskAction::Take => "task.taken",
            TaskAction::DevDone => "task.dev_done",
            TaskAction::TakeOver => TAKEOVER_EVENT,
            TaskAction::Assign { .. } => ASSIGN_EVENT,
        }
    }

    pub async fn allowed(&self, task: &TaskCache, user: &User) -> Result<()> {
        let is_lead = user.has_role("lead").await?;
        let user_taskmgr_id = user
            .taskmgr_user_id
            .as_deref()
            .ok_or_else(|| laravel::Error::msg("User tidak punya TaskMgr ID"))?;

        match self {
            TaskAction::Take => {
                // TaskMgr /take only accepts REPORTED: IN_DEV answers 409 ("wrong task status"),
                // HOLD and later states are closed to taking.
                if task.status != "REPORTED" {
                    return Err(laravel::Error::msg("Task tidak bisa diambil pada status ini"));
                }
                // No local block - TaskMgr enforces ownership; we just queue the intent.
            }
            TaskAction::DevDone => {
                if task.status != "IN_DEV" && task.status != "DEV_DONE" {
                    return Err(laravel::Error::msg("Hanya task IN_DEV yang bisa ditandai Dev Done"));
                }
                if !is_lead && task.taken_by_user_id.as_deref() != Some(user_taskmgr_id) {
                    return Err(laravel::Error::msg(
                        "Hanya pengambil task atau Lead yang boleh Dev Done",
                    ));
                }
            }
            TaskAction::TakeOver => {
                // The web form only exists for the IN_DEV lane (`takeover-dev`).
                if task.status != "IN_DEV" {
                    return Err(laravel::Error::msg("Hanya task IN_DEV yang bisa diambil alih"));
                }
                if !user.can(permission_to("tasks.takeover"), ()).await? {
                    return Err(laravel::Error::msg("Tidak punya izin mengambil alih task"));
                }
                let taken_by = task.taken_by_user_id.as_deref();
                if taken_by.is_none() || taken_by == Some(user_taskmgr_id) {
                    return Err(laravel::Error::msg("Task ini tidak sedang diambil orang lain"));
                }
            }
            TaskAction::Assign { target_employee_id } => {
                if !user.can(permission_to("tasks.assign"), ()).await? {
                    return Err(laravel::Error::msg("Tidak punya izin menugaskan task"));
                }
                let target = User::find(*target_employee_id)
                    .await?
                    .ok_or_else(|| laravel::Error::msg("Developer tujuan tidak ditemukan"))?;
                let target_taskmgr_id = target
                    .taskmgr_user_id
                    .as_deref()
                    .ok_or_else(|| laravel::Error::msg("Developer tujuan tidak punya TaskMgr ID"))?;
                // The web form only takes the dev lane; closed and QC/QA states are left alone.
                if task.status != "REPORTED" && task.status != "IN_DEV" {
                    return Err(laravel::Error::msg(
                        "Hanya task REPORTED atau IN_DEV yang bisa ditugaskan",
                    ));
                }
                if task.taken_by_user_id.as_deref() == Some(target_taskmgr_id)
                    || task.pre_assigned_user_id.as_deref() == Some(target_taskmgr_id)
                {
                    return Err(laravel::Error::msg("Task sudah ditugaskan ke developer itu"));
                }
            }
        }
        Ok(())
    }
}

pub async fn queue_task_action(user: &User, task: &TaskCache, action: TaskAction) -> Result<IntegrationOutbox> {
    action.allowed(task, user).await?;

    let actor_user_id = user
        .taskmgr_user_id
        .clone()
        .ok_or_else(|| laravel::Error::msg("User tidak punya TaskMgr ID"))?;

    let mut payload = serde_json::json!({
        "external_id": task.external_id,
        "actor_user_id": actor_user_id,
        "actor_employee_id": user.id,
        "action": action.event_type(),
    });
    if let TaskAction::Assign { target_employee_id } = action {
        let target = User::find(target_employee_id)
            .await?
            .ok_or_else(|| laravel::Error::msg("Developer tujuan tidak ditemukan"))?;
        let target_user_id = target
            .taskmgr_user_id
            .ok_or_else(|| laravel::Error::msg("Developer tujuan tidak punya TaskMgr ID"))?;
        payload["target_user_id"] = serde_json::json!(target_user_id);
        payload["target_employee_id"] = serde_json::json!(target_employee_id);
    }

    let outbox = laravel::model::create!(IntegrationOutbox {
        system: "taskmgr".to_string(),
        event_type: action.event_type().to_string(),
        entity_type: "task_cache".to_string(),
        entity_id: task.id,
        payload,
        status: "pending".to_string(),
        attempts: 0,
        last_error: None::<String>,
        next_attempt_at: None::<laravel::time::Timestamp>,
        sent_at: None::<laravel::time::Timestamp>,
    })
    .await?;

    Ok(outbox)
}

/// Record the action, then try TaskMgr inside the request. Only an unreachable TaskMgr leaves the
/// outbox pending and hands the retry to the queue.
pub async fn perform_task_action(
    user: &User,
    task: &TaskCache,
    action: TaskAction,
    taskmgr: &TaskMgr,
) -> Result<DeliveryOutcome> {
    let outbox = match queue_task_action(user, task, action).await {
        Ok(outbox) => outbox,
        Err(error) => return Ok(DeliveryOutcome::Rejected(error.to_string())),
    };
    let outcome = deliver_task_action(outbox.id, taskmgr, &TaskMgrWeb).await?;

    if let DeliveryOutcome::Unreachable(_) = outcome {
        SendTaskActionJob { outbox_id: outbox.id }.dispatch().await?;
    }

    Ok(outcome)
}

/// Flash key and text for the handlers that trigger a task action.
pub fn flash_message(action: &TaskAction, outcome: &DeliveryOutcome) -> (&'static str, String) {
    match outcome {
        DeliveryOutcome::Sent => (
            "success",
            match action {
                TaskAction::Take => "Task berhasil diambil",
                TaskAction::DevDone => "Task ditandai Dev Done",
                TaskAction::TakeOver => "Task berhasil diambil alih",
                TaskAction::Assign { .. } => "Task berhasil ditugaskan",
            }
            .to_string(),
        ),
        DeliveryOutcome::Unreachable(_) => (
            "error",
            "TaskMgr tidak dapat dihubungi — permintaan akan dicoba ulang otomatis".to_string(),
        ),
        DeliveryOutcome::Rejected(message) => ("error", message.clone()),
    }
}

/// Actions still waiting on TaskMgr for the given local task rows, keyed by `tasks_cache.id`.
#[derive(Debug, Serialize)]
pub struct QueuedAction {
    pub task_id: i64,
    pub external_id: String,
    pub event_type: String,
    pub status: String,
    pub last_error: Option<String>,
}

pub async fn queued_actions(tasks: &[TaskCache]) -> Result<Vec<QueuedAction>> {
    if tasks.is_empty() {
        return Ok(Vec::new());
    }

    let ids: Vec<i64> = tasks.iter().map(|task| task.id).collect();
    let rows = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq("task_cache"))
        .filter(IntegrationOutbox::entity_id.is_in(ids))
        .filter(IntegrationOutbox::status.is_in(["pending", "sending", "failed"]))
        .order_by(IntegrationOutbox::id.desc())
        .get()
        .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let task = tasks.iter().find(|task| task.id == row.entity_id)?;
            Some(QueuedAction {
                task_id: task.id,
                external_id: task.external_id.clone(),
                event_type: row.event_type,
                status: row.status,
                last_error: row.last_error,
            })
        })
        .collect())
}
