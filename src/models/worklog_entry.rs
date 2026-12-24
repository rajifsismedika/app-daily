use laravel::auth::{Access, Authorizable, policy};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::numeric::Decimal;
use laravel::time::{Timestamp, civil::Date};
use serde::Deserialize;

use crate::models::User;

/// Worklog status codes.
pub const QUEUED: &str = "queued";
pub const SENDING: &str = "sending";
pub const SENT: &str = "sent";
pub const NEEDS_CHECK: &str = "needs_check";
pub const ALREADY_EXISTS: &str = "already_exists";
pub const CANCELLED: &str = "cancelled";

/// All statuses for validation / display.
pub const STATUSES: [&str; 6] = [QUEUED, SENDING, SENT, NEEDS_CHECK, ALREADY_EXISTS, CANCELLED];

#[model(table = "worklog_entries")]
#[derive(Deserialize)]
pub struct WorklogEntry {
    pub id: i64,
    pub employee_id: i64,
    pub work_date: Date,
    pub hours: Decimal,
    pub description: String,
    pub idempotency_key: String,
    pub status: String,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub sent_at: Option<Timestamp>,
    pub resolved_by_employee_id: Option<i64>,
    pub resolved_at: Option<Timestamp>,
    pub backfilled_at: Option<Timestamp>,
    pub backfilled_by_employee_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

pub struct WorklogEntryPolicy;

#[policy]
impl WorklogEntryPolicy {
    /// The owner resolves their own entries; whoever can see the team (`team.view`, i.e. Lead) can
    /// resolve a teammate's. Anyone else gets `404`, so a member cannot learn that the entry exists.
    pub async fn resolve(user: &User, entry: &WorklogEntry) -> Access {
        if entry.employee_id == user.id as i64 {
            return Access::allow();
        }

        if user
            .can(spatie_permission::permission_to("team.view"), ())
            .await
            .unwrap_or(false)
        {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    /// Only the employee who wrote an entry edits it, whatever its status; leads included. Anyone
    /// else gets `404`.
    pub async fn update(user: &User, entry: &WorklogEntry) -> Access {
        if entry.employee_id == user.id as i64 {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[factory(WorklogEntry)]
pub struct WorklogEntryFactory;

impl WorklogEntryFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<WorklogEntry> {
        let today = laravel::time::today();

        create!(WorklogEntry {
            employee_id: fake.number(1..=1000),
            work_date: today,
            hours: "2.00".parse::<Decimal>().expect("valid decimal"),
            description: fake.sentence(),
            idempotency_key: format!("test-key-{}", fake.uuid()),
            status: QUEUED.to_string(),
            attempts: 0,
            last_error: None,
            sent_at: None,
            resolved_by_employee_id: None,
            resolved_at: None,
            backfilled_at: None,
            backfilled_by_employee_id: None,
        })
    }
}
