use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;

#[model]
#[derive(Deserialize)]
pub struct SyncRun {
    pub id: i64,
    pub product_code: Option<String>,
    pub scope: String,
    #[default]
    pub status: String,
    #[default]
    pub fetched_count: i64,
    #[default]
    pub upserted_count: i64,
    pub error_message: Option<String>,
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(SyncRun)]
pub struct SyncRunFactory;

impl SyncRunFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<SyncRun> {
        create!(SyncRun {
            product_code: Some(format!("PRD-{:04}", fake.number(1..=9999))),
            scope: "product".to_string(),
            status: "success".to_string(),
            fetched_count: fake.number(1..=100),
            upserted_count: fake.number(1..=100),
            error_message: None,
            started_at: laravel::now(),
            finished_at: Some(laravel::now()),
        })
    }
}
