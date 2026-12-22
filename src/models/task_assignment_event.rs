use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;

pub const FIELD_TAKEN_BY: &str = "taken_by";
pub const FIELD_PRE_ASSIGNED: &str = "pre_assigned";
pub const SOURCE_CHANGE_DETECTION: &str = "CHANGE_DETECTION";
pub const SOURCE_APP_ACTION: &str = "APP_ACTION";

#[model(table = "task_assignment_events")]
#[derive(Deserialize)]
pub struct TaskAssignmentEvent {
    pub id: i64,
    pub system: String,
    pub external_id: String,
    pub field: String,
    pub from_user_id: Option<String>,
    pub to_user_id: Option<String>,
    pub source: String,
    pub detected_at: Timestamp,
    pub actor_user_id: Option<String>,
    pub outbox_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(TaskAssignmentEvent)]
pub struct TaskAssignmentEventFactory;

impl TaskAssignmentEventFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<TaskAssignmentEvent> {
        create!(TaskAssignmentEvent {
            system: "taskmgr".to_string(),
            external_id: fake.uuid().to_string(),
            field: FIELD_TAKEN_BY.to_string(),
            from_user_id: None,
            to_user_id: Some(fake.uuid().to_string()),
            source: SOURCE_CHANGE_DETECTION.to_string(),
            detected_at: laravel::now().timestamp(),
            actor_user_id: None,
            outbox_id: None,
        })
    }
}
