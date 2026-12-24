use laravel::auth::Authorizable;
use laravel::auth::{Access, policy};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::User;

#[model(table = "periods")]
pub struct Period {
    pub id: i64,
    pub period: String, // YYYY-MM
    pub locked_at: Option<Timestamp>,
    pub locked_by_employee_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Period {
    pub fn is_locked(&self) -> bool {
        self.locked_at.is_some()
    }
}

#[factory(Period)]
pub struct PeriodFactory;

impl PeriodFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<Period> {
        create!(Period {
            period: format!("2020-{:02}", fake.number::<u8>(1..=12)),
            locked_at: None::<Timestamp>,
            locked_by_employee_id: None::<i64>,
        })
    }
}

pub struct PeriodPolicy;

#[policy]
impl PeriodPolicy {
    /// Summary, export and lock need `periods.manage`. Anyone else answers `404`.
    pub async fn manage(user: &User) -> Access {
        if user
            .can(spatie_permission::permission_to("periods.manage"), ())
            .await
            .unwrap_or(false)
        {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}
