use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

/// One row per (Lead, employee) pair the Lead monitors. Lead-facing reads default to these employees.
#[model(table = "team_members")]
pub struct TeamMember {
    pub id: i64,
    pub lead_id: i64,
    pub employee_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(TeamMember)]
pub struct TeamMemberFactory;

impl TeamMemberFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<TeamMember> {
        create!(TeamMember {
            lead_id: fake.number(1..=1000),
            employee_id: fake.number(1..=1000),
        })
    }
}
