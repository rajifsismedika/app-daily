use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;

/// Evidence kinds.
pub const EVIDENCE_KINDS: [&str; 2] = ["file", "link"];

#[model(table = "evidences")]
#[derive(Deserialize)]
pub struct Evidence {
    pub id: i64,
    pub note_id: i64,
    pub kind: String,
    pub path_or_url: String,
    pub label: Option<String>,
    pub uploaded_by_employee_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(Evidence)]
pub struct EvidenceFactory;

impl EvidenceFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<Evidence> {
        create!(Evidence {
            note_id: fake.number(1..=100),
            kind: "link".to_string(),
            path_or_url: format!("https://example.com/evidence/{}", fake.uuid()),
            label: Some(fake.word().to_string()),
            uploaded_by_employee_id: fake.number(1..=1000),
        })
    }
}
