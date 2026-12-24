use laravel::model::model;
use laravel::time::Timestamp;
use serde::Deserialize;

/// One observed change of a mirrored task's status. Kept so rework (DEV_DONE back to IN_DEV)
/// can be counted later; history before this table existed cannot be reconstructed.
#[model(table = "task_status_events")]
#[derive(Deserialize)]
pub struct TaskStatusEvent {
    pub id: i64,
    pub system: String,
    pub external_id: String,
    pub from_status: Option<String>,
    pub to_status: String,
    pub holder_user_id: Option<String>,
    pub detected_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
