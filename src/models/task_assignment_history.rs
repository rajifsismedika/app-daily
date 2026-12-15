use laravel::model::{Faker, IntoCreate, create, factory, model};
use serde::Deserialize;

#[model(table = "task_assignment_history")]
#[derive(Deserialize)]
pub struct TaskAssignmentHistory {
    pub id: i64,
    pub system: String,
    pub external_id: String,
    pub task_cache_id: i64,
    pub actor_user_id: String,
    pub action: String,
    pub previous_assignee_id: Option<String>,
    pub new_assignee_id: Option<String>,
    pub meta: Option<serde_json::Value>,
    pub occurred_at: laravel::time::Timestamp,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

#[factory(TaskAssignmentHistory)]
pub struct TaskAssignmentHistoryFactory;

impl TaskAssignmentHistoryFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<TaskAssignmentHistory> {
        create!(TaskAssignmentHistory {
            system: "taskmgr".to_string(),
            external_id: fake.uuid().to_string(),
            task_cache_id: 1,
            actor_user_id: fake.uuid().to_string(),
            action: "taken".to_string(),
            previous_assignee_id: None,
            new_assignee_id: Some(fake.uuid().to_string()),
            meta: None,
            occurred_at: laravel::now(),
        })
    }
}
