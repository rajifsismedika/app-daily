use laravel::auth::{Access, Authorizable, policy};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::numeric::Decimal;
use laravel::time::Timestamp;
use serde::Deserialize;

use crate::models::{TaskCache, User};

/// `developer_id` of the Lead's estimate; every other value is the developer who owns the row.
pub const LEAD_SLOT: i64 = 0;

/// Upper bound of a single estimate: about five working weeks, beyond which a task must be split.
pub const MAX_ESTIMATE_HOURS: u32 = 200;

pub const MANAGE_ESTIMATES: &str = "estimates.manage";

#[model(table = "task_estimates")]
#[derive(Deserialize)]
pub struct TaskEstimate {
    pub id: i64,
    pub system: String,
    pub external_id: String,
    pub developer_id: i64,
    pub initial_hours: Decimal,
    pub hours: Decimal,
    pub ai_suggested_hours: Option<Decimal>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Append-only: rows are inserted with every change and never updated or deleted.
#[model(table = "task_estimate_revisions")]
#[derive(Deserialize)]
pub struct TaskEstimateRevision {
    pub id: i64,
    pub task_estimate_id: i64,
    pub old_hours: Option<Decimal>,
    pub new_hours: Decimal,
    pub reason: Option<String>,
    pub changed_by_employee_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

pub struct TaskEstimatePolicy;

#[policy]
impl TaskEstimatePolicy {
    pub async fn manage(user: &User) -> Access {
        if user
            .can(spatie_permission::permission_to(MANAGE_ESTIMATES), ())
            .await
            .unwrap_or(false)
        {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    /// A developer estimates only a task they hold, either taken or pre-assigned to them.
    pub fn estimate(user: &User, task: &TaskCache) -> Access {
        let holds = user.taskmgr_user_id.as_ref().is_some_and(|id| {
            task.taken_by_user_id.as_ref() == Some(id) || task.pre_assigned_user_id.as_ref() == Some(id)
        });

        if holds {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[factory(TaskEstimate)]
pub struct TaskEstimateFactory;

impl TaskEstimateFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<TaskEstimate> {
        create!(TaskEstimate {
            system: "taskmgr".to_string(),
            external_id: fake.uuid().to_string(),
            developer_id: LEAD_SLOT,
            initial_hours: Decimal::from(4).with_scale(2),
            hours: Decimal::from(4).with_scale(2),
            ai_suggested_hours: None,
        })
    }
}
