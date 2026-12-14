use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;

#[model]
#[derive(Deserialize)]
pub struct ExternalRef {
    pub id: i64,
    pub entity_type: String,
    pub entity_id: i64,
    pub system: String,
    pub external_id: String,
    pub external_url: Option<String>,
    pub synced_at: Option<Timestamp>,
    pub meta: Option<serde_json::Value>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(ExternalRef)]
pub struct ExternalRefFactory;

impl ExternalRefFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<ExternalRef> {
        create!(ExternalRef {
            entity_type: "task_cache".to_string(),
            entity_id: fake.number(1..=1000),
            system: "taskmgr".to_string(),
            external_id: fake.uuid().to_string(),
            external_url: None,
            synced_at: Some(laravel::now()),
            meta: None,
        })
    }
}

/// Create or update an external reference for a local entity.
pub async fn link(
    entity_type: &str,
    entity_id: i64,
    system: &str,
    external_id: &str,
    external_url: Option<String>,
    meta: Option<serde_json::Value>,
) -> laravel::Result<ExternalRef> {
    // Try to find existing reference
    let existing = ExternalRef::query()
        .filter(ExternalRef::system.eq(system))
        .filter(ExternalRef::entity_type.eq(entity_type))
        .filter(ExternalRef::entity_id.eq(entity_id))
        .first()
        .await?;

    let now = laravel::now();

    if let Some(mut ext) = existing {
        ext.external_id = external_id.to_string();
        ext.external_url = external_url;
        ext.synced_at = Some(now.timestamp());
        ext.meta = meta;
        ext.updated_at = now.timestamp();
        ext.update().await?;
        Ok(ext)
    } else {
        let ext = create!(ExternalRef {
            entity_type: entity_type.to_string(),
            entity_id,
            system: system.to_string(),
            external_id: external_id.to_string(),
            external_url,
            synced_at: Some(now.timestamp()),
            meta,
            created_at: now.timestamp(),
            updated_at: now.timestamp(),
        })
        .await?;
        Ok(ext)
    }
}

/// Find the external reference for a local entity in a given system.
pub async fn ref_of(entity_type: &str, entity_id: i64, system: &str) -> laravel::Result<Option<ExternalRef>> {
    ExternalRef::query()
        .filter(ExternalRef::system.eq(system))
        .filter(ExternalRef::entity_type.eq(entity_type))
        .filter(ExternalRef::entity_id.eq(entity_id))
        .first()
        .await
}
