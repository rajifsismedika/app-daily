use crate::config::services::TaskMgr;
use crate::integration::taskmgr::actions::{dev_done_task, take_task};
use crate::integration::taskmgr::tasks::{TaskMgrTask, parse_timestamp};
use crate::models::{IntegrationOutbox, TaskCache, User};
use laravel::config::Section;
use laravel::time::ToSpan;
use laravel::{queue::job, Result};
use serde::{Deserialize, Serialize};
use spatie_permission::HasRoles;

#[derive(Debug, Serialize, Deserialize, laravel::queue::Queueable)]
pub struct SendTaskActionJob {
    pub outbox_id: i64,
}

#[job(queue = "sync", tries = 3, backoff = [30.seconds(), 2.minutes(), 10.minutes()], timeout = 2.minutes())]
impl SendTaskActionJob {
    async fn handle(self, taskmgr: Section<TaskMgr>) -> Result<()> {
        deliver_task_action(self.outbox_id, &taskmgr).await
    }
}

/// Send one queued action to TaskMgr and record the outcome on the outbox row.
///
/// Public so the delivery half can be exercised directly, without a running worker.
pub async fn deliver_task_action(outbox_id: i64, taskmgr: &TaskMgr) -> Result<()> {
    let mut outbox = IntegrationOutbox::find(outbox_id)
        .await?
        .ok_or_else(|| laravel::Error::msg("Outbox entry not found"))?;

    let attempts = outbox.attempts + 1;
    laravel::model::update! {
        outbox { status: "sending".to_string(), attempts }
    }
    .await?;

    let token = crate::integration::taskmgr::authenticate::service_token(taskmgr).await?;
    let external_id = outbox.payload["external_id"].as_str().unwrap_or("").to_string();
    let actor_user_id = outbox.payload["actor_user_id"].as_str().unwrap_or("").to_string();

    let result = match outbox.event_type.as_str() {
        "task.taken" => take_task(taskmgr, &token, &external_id, &actor_user_id).await,
        "task.dev_done" => dev_done_task(taskmgr, &token, &external_id, &actor_user_id).await,
        other => Err(laravel::Error::msg(format!("Unknown event type: {other}"))),
    };

    match result {
        Ok(updated) => {
            apply_task_update(&external_id, &updated).await?;

            laravel::model::update! {
                outbox { status: "sent".to_string(), sent_at: Some(laravel::now().timestamp()) }
            }
            .await?;

            Ok(())
        }
        Err(error) => {
            let delay = match attempts {
                1 => 30,
                2 => 120,
                _ => 600,
            };
            let next_attempt_at = laravel::now()
                .checked_add(delay.seconds())
                .ok()
                .map(|next| next.timestamp());

            laravel::model::update! {
                outbox {
                    status: "failed".to_string(),
                    last_error: Some(error.to_string()),
                    next_attempt_at,
                }
            }
            .await?;

            Err(error)
        }
    }
}

/// Refresh the mirrored row from the TaskMgr summary a write action returned.
pub async fn apply_task_update(external_id: &str, updated: &TaskMgrTask) -> Result<()> {
    let Some(mut cache) = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(external_id))
        .first()
        .await?
    else {
        return Ok(());
    };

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

    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskAction {
    Take,
    DevDone,
}

impl TaskAction {
    pub fn event_type(&self) -> &'static str {
        match self {
            TaskAction::Take => "task.taken",
            TaskAction::DevDone => "task.dev_done",
        }
    }

    pub async fn allowed(&self, task: &TaskCache, user: &User) -> Result<()> {
        let is_lead = user.has_role("lead").await?;
        match self {
            TaskAction::Take => {
                if task.status != "REPORTED" {
                    return Err(laravel::Error::msg("Hanya task berstatus REPORTED yang bisa diambil"));
                }
                if task.taken_by_user_id.is_some() {
                    return Err(laravel::Error::msg("Task sudah diambil"));
                }
            }
            TaskAction::DevDone => {
                if task.status != "IN_DEV" && task.status != "DEV_DONE" {
                    return Err(laravel::Error::msg(
                        "Hanya task IN_DEV yang bisa ditandai Dev Done",
                    ));
                }
                let user_taskmgr_id = user
                    .taskmgr_user_id
                    .as_deref()
                    .ok_or_else(|| laravel::Error::msg("User tidak punya TaskMgr ID"))?;
                if !is_lead && task.taken_by_user_id.as_deref() != Some(user_taskmgr_id) {
                    return Err(laravel::Error::msg(
                        "Hanya pengambil task atau Lead yang boleh Dev Done",
                    ));
                }
            }
        }
        Ok(())
    }
}

pub async fn queue_task_action(
    user: &User,
    task: &TaskCache,
    action: TaskAction,
) -> Result<IntegrationOutbox> {
    action.allowed(task, user).await?;

    let actor_user_id = user
        .taskmgr_user_id
        .clone()
        .ok_or_else(|| laravel::Error::msg("User tidak punya TaskMgr ID"))?;

    let outbox = laravel::model::create!(IntegrationOutbox {
        system: "taskmgr".to_string(),
        event_type: action.event_type().to_string(),
        entity_type: "task_cache".to_string(),
        entity_id: task.id,
        payload: serde_json::json!({
            "external_id": task.external_id,
            "actor_user_id": actor_user_id,
            "action": action.event_type(),
        }),
        status: "pending".to_string(),
        attempts: 0,
        last_error: None::<String>,
        next_attempt_at: None::<laravel::time::Timestamp>,
        sent_at: None::<laravel::time::Timestamp>,
    })
    .await?;

    SendTaskActionJob {
        outbox_id: outbox.id,
    }
    .dispatch()
    .await?;

    Ok(outbox)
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
