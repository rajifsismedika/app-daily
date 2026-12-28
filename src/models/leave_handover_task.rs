use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::{Timestamp, civil::Date};

/// One row of the Form PTK (task delegation). Narrative only, not a TaskMgr task.
#[model(table = "leave_handover_tasks")]
pub struct LeaveHandoverTask {
    pub id: i64,
    pub leave_request_id: i64,
    pub position: i32,
    pub description: String,
    pub due_date: Date,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(LeaveHandoverTask)]
pub struct LeaveHandoverTaskFactory;

impl LeaveHandoverTaskFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<LeaveHandoverTask> {
        create!(LeaveHandoverTask {
            leave_request_id: fake.number(1..=1000),
            position: 1,
            description: fake.sentence(),
            due_date: laravel::time::today(),
        })
    }
}
