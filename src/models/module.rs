use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;

#[model]
#[derive(Deserialize)]
pub struct Module {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub product_code: String,
    pub parent_code: Option<String>,
    pub level: Option<i32>,
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(Module)]
pub struct ModuleFactory;

impl ModuleFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<Module> {
        create!(Module {
            code: format!("MOD-{:04}", fake.number(1..=9999)),
            name: fake.word(),
            product_code: format!("PRD-{:04}", fake.number(1..=9999)),
            parent_code: None,
            level: Some(1),
            is_active: true,
        })
    }
}
