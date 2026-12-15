use laravel::model::{Faker, IntoCreate, create, factory, model};
use serde::Deserialize;

#[model(table = "integration_outbox")]
#[derive(Deserialize)]
pub struct IntegrationOutbox {
    pub id: i64,
    pub system: String,
    pub event_type: String,
    pub entity_type: String,
    pub entity_id: i64,
    pub payload: serde_json::Value,
    pub status: String,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub next_attempt_at: Option<laravel::time::Timestamp>,
    pub sent_at: Option<laravel::time::Timestamp>,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

#[factory(IntegrationOutbox)]
pub struct IntegrationOutboxFactory;

impl IntegrationOutboxFactory {
    pub fn definition(_fake: &mut Faker) -> impl IntoCreate<IntegrationOutbox> {
        create!(IntegrationOutbox {
            system: "taskmgr".to_string(),
            event_type: "task.taken".to_string(),
            entity_type: "task_cache".to_string(),
            entity_id: 1,
            payload: serde_json::json!({}),
            status: "pending".to_string(),
            attempts: 0,
            last_error: None,
            next_attempt_at: None,
            sent_at: None,
        })
    }
}
