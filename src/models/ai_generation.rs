use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;

/// AI generation status codes.
pub const QUEUED: &str = "queued";
pub const RUNNING: &str = "running";
pub const DONE: &str = "done";
pub const FAILED: &str = "failed";

/// Approval status codes.
pub const PENDING_APPROVAL: &str = "pending_approval";
pub const APPROVED: &str = "approved";
pub const PARTIAL: &str = "partial";
pub const APPROVAL_FAILED: &str = "approval_failed";

/// All generation statuses, for validation and display.
pub const STATUSES: [&str; 8] = [
    QUEUED,
    RUNNING,
    DONE,
    FAILED,
    PENDING_APPROVAL,
    APPROVED,
    PARTIAL,
    APPROVAL_FAILED,
];

#[model(table = "ai_generations")]
#[derive(Deserialize)]
pub struct AiGeneration {
    pub id: i64,
    pub user_id: u64,
    pub text: String,
    pub product_codes: serde_json::Value,
    pub status: String,
    pub proposals: Option<serde_json::Value>,
    pub approved_proposals: Option<serde_json::Value>,
    pub approval_status: Option<String>,
    pub error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(AiGeneration)]
pub struct AiGenerationFactory;

impl AiGenerationFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<AiGeneration> {
        create!(AiGeneration {
            user_id: fake.number(1..=1000),
            text: fake.paragraph(),
            product_codes: serde_json::json!([]),
            status: QUEUED.to_string(),
            proposals: None,
            approved_proposals: None,
            approval_status: None,
            error: None,
        })
    }
}
