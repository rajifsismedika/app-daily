use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;

#[model(table = "task_detail_cache")]
#[derive(Deserialize)]
pub struct TaskDetailCache {
    pub id: i64,
    pub system: String,
    pub external_id: String,
    pub task: serde_json::Value,
    pub discussion: serde_json::Value,
    pub fetched_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(TaskDetailCache)]
pub struct TaskDetailCacheFactory;

impl TaskDetailCacheFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<TaskDetailCache> {
        create!(TaskDetailCache {
            system: "taskmgr".to_string(),
            external_id: fake.uuid().to_string(),
            task: serde_json::json!({}),
            discussion: serde_json::json!([]),
            fetched_at: laravel::now(),
        })
    }
}
