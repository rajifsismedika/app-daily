use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;
use serde_json::Value;

#[model(table = "audit_events")]
#[derive(Deserialize)]
pub struct AuditEvent {
    pub id: i64,
    pub actor_employee_id: i64,
    pub action: String,
    pub target_type: String,
    pub target_id: i64,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(AuditEvent)]
pub struct AuditEventFactory;

impl AuditEventFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<AuditEvent> {
        create!(AuditEvent {
            actor_employee_id: fake.number(1..=1000),
            action: "create".to_string(),
            target_type: "note".to_string(),
            target_id: fake.number(1..=100),
            before: None,
            after: Some(serde_json::json!({"title": fake.sentence()})),
        })
    }
}
