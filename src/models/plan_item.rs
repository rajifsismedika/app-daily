use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::{Timestamp, civil::Date};
use serde::Deserialize;

/// Allowed codes for `plan_items.priority`, in display order.
pub const PRIORITIES: [&str; 3] = ["high", "medium", "low"];

/// Allowed codes for `plan_items.status`.
pub const STATUSES: [&str; 5] = ["not_started", "in_progress", "blocked", "done", "declined"];

/// Statuses that are still open work, so they can be carried into the next week.
pub const OPEN_STATUSES: [&str; 3] = ["not_started", "in_progress", "blocked"];

/// Allowed codes for `plan_items.origin`.
pub const ORIGINS: [&str; 5] = ["planned", "adhoc", "support", "unplanned_done", "rework"];

#[model(table = "plan_items")]
#[derive(Deserialize)]
pub struct PlanItem {
    pub id: i64,
    pub week: Date,
    pub employee_id: i64,
    pub product_code: String,
    pub title: String,
    pub exec_date: Option<Date>,
    pub priority: String,
    pub is_adhoc: bool,
    pub carry_over: bool,
    pub first_planned: Date,
    pub blocker: Option<String>,
    pub status: String,
    pub done_date: Option<Date>,
    pub origin: String,
    pub created_by_employee_id: i64,
    pub backfilled_at: Option<Timestamp>,
    pub backfilled_by_employee_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(PlanItem)]
pub struct PlanItemFactory;

impl PlanItemFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<PlanItem> {
        let today = laravel::time::today();

        create!(PlanItem {
            week: today,
            employee_id: fake.number(1..=1000),
            product_code: format!("PRD-{:04}", fake.number(1..=9999)),
            title: fake.sentence(),
            exec_date: None,
            priority: "medium".to_string(),
            is_adhoc: false,
            carry_over: false,
            first_planned: today,
            blocker: None,
            status: "not_started".to_string(),
            done_date: None,
            origin: "planned".to_string(),
            created_by_employee_id: fake.number(1..=1000),
            backfilled_at: None,
            backfilled_by_employee_id: None,
        })
    }
}
