use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;

#[model(table = "tasks_cache")]
#[derive(Deserialize)]
pub struct TaskCache {
    pub id: i64,
    pub system: String,
    pub external_id: String,
    pub product_code: String,
    pub module_code: Option<String>,
    pub title: String,
    pub type_code: Option<String>,
    pub severity_code: Option<String>,
    pub status: String,
    pub pre_assigned_user_id: Option<String>,
    pub taken_by_user_id: Option<String>,
    pub dev_done_at: Option<Timestamp>,
    pub qc_done_at: Option<Timestamp>,
    pub reported_at: Option<Timestamp>,
    pub reported_by_user_id: Option<String>,
    pub reported_by_name: Option<String>,
    pub synced_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub blocked: bool,
    pub parent_external_id: Option<String>,
    pub is_subtask: bool,
}

#[factory(TaskCache)]
pub struct TaskCacheFactory;

impl TaskCacheFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<TaskCache> {
        create!(TaskCache {
            system: "taskmgr".to_string(),
            external_id: fake.uuid().to_string(),
            product_code: format!("PRD-{:04}", fake.number(1..=9999)),
            module_code: Some(fake.word()),
            title: fake.sentence(),
            type_code: Some(fake.word()),
            severity_code: Some(fake.word()),
            status: "open".to_string(),
            pre_assigned_user_id: Some(fake.uuid().to_string()),
            taken_by_user_id: None,
            dev_done_at: None,
            qc_done_at: None,
            reported_at: Some(laravel::now()),
            reported_by_user_id: None,
            reported_by_name: None,
            synced_at: Some(laravel::now()),
            blocked: false,
            parent_external_id: None,
            is_subtask: false,
        })
    }
}
