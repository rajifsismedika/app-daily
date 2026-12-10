use laravel::hash::PasswordHash;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

#[model]
pub struct LoginFallback {
    pub id: u64,
    pub user_id: u64,
    #[serde(skip)]
    pub password_hash: PasswordHash,
    pub last_verified_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(LoginFallback)]
pub struct LoginFallbackFactory;

impl LoginFallbackFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<LoginFallback> {
        create!(LoginFallback {
            user_id: 1,
            password_hash: "password",
            last_verified_at: laravel::now(),
        })
    }
}
