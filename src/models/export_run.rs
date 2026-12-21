use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

pub const KINDS: [&str; 2] = ["weekly_plan", "period"];
pub const FORMATS: [&str; 3] = ["tsv", "csv", "json"];

#[model(table = "export_runs")]
pub struct ExportRun {
    pub id: i64,
    pub kind: String,
    pub period: String,
    pub format: String,
    pub scope: Option<String>,
    pub path: Option<String>,
    pub created_by_employee_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(ExportRun)]
pub struct ExportRunFactory;

impl ExportRunFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<ExportRun> {
        create!(ExportRun {
            kind: "period".to_string(),
            period: "2020-01".to_string(),
            format: "csv".to_string(),
            scope: None::<String>,
            path: None::<String>,
            created_by_employee_id: fake.number(1..=1000),
        })
    }
}
