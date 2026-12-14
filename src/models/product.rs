use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;

#[model]
#[derive(Deserialize)]
pub struct Product {
    pub id: i64,
    pub product_code: String,
    pub name: String,
    pub category: Option<String>,
    #[default]
    pub is_synced: bool,
    pub last_synced_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(Product)]
pub struct ProductFactory;

impl ProductFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<Product> {
        create!(Product {
            product_code: format!("PRD-{:04}", fake.number(1..=9999)),
            name: fake.company(),
            category: Some(fake.word()),
            is_synced: false,
            last_synced_at: None,
        })
    }

    pub fn is_synced(self, is_synced: bool) -> Self {
        self.state(move |product, _| product.is_synced(is_synced))
    }
}
