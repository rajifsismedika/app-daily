use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::numeric::Decimal;
use laravel::time::{Timestamp, civil::Date};
use serde::Deserialize;

/// Capture status codes: `queued` means only the intent is stored, no TaskMgr task exists yet.
pub const DRAFT: &str = "draft";
pub const QUEUED: &str = "queued";
pub const PUBLISHED: &str = "published";
pub const FAILED: &str = "failed";

/// All statuses, for validation and display.
pub const STATUSES: [&str; 4] = [DRAFT, QUEUED, PUBLISHED, FAILED];

/// Where the support request came from, matching the legacy form's source column.
pub const SOURCES: [&str; 4] = ["chat_group", "pm", "qa", "client"];

#[model(table = "support_captures")]
#[derive(Deserialize)]
pub struct SupportCapture {
    pub id: i64,
    pub employee_id: i64,
    pub product_code: String,
    pub module_code: Option<String>,
    pub problem: String,
    pub source: String,
    pub hours: Decimal,
    pub work_date: Date,
    pub reported_by: Option<String>,
    pub correlation_id: String,
    pub plan_item_id: Option<i64>,
    pub status: String,
    pub last_error: Option<String>,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(SupportCapture)]
pub struct SupportCaptureFactory;

impl SupportCaptureFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<SupportCapture> {
        create!(SupportCapture {
            employee_id: fake.number(1..=1000),
            product_code: format!("PRD-{:04}", fake.number(1..=9999)),
            module_code: None,
            problem: fake.sentence(),
            source: "chat_group".to_string(),
            hours: "1.00".parse::<Decimal>().expect("valid decimal"),
            work_date: laravel::time::today(),
            reported_by: None,
            correlation_id: format!("support-{}", fake.uuid()),
            plan_item_id: None,
            status: QUEUED.to_string(),
            last_error: None,
            published_at: None,
        })
    }
}
