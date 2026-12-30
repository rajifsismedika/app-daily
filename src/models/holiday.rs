use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use laravel::time::civil::{Date, date};

/// A public holiday. Leave requests do not count it as a working day.
#[model(table = "holidays")]
pub struct Holiday {
    pub id: i64,
    pub date: Date,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(Holiday)]
pub struct HolidayFactory;

impl HolidayFactory {
    pub fn definition(_fake: &mut Faker) -> impl IntoCreate<Holiday> {
        create!(Holiday {
            date: date(2026, 12, 25),
            name: "Hari Raya Natal",
        })
    }
}
