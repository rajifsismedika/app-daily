use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::{Timestamp, civil::Date};
use serde::Deserialize;

pub const GENDERS: [&str; 2] = ["male", "female"];

/// Department codes -> label printed on the form (labels match `Form Cuti.xlsx`).
pub const DEPARTMENTS: [(&str, &str); 12] = [
    ("management", "Management"),
    ("hrd", "HRD"),
    ("finance_accounting", "Finance & Accounting"),
    ("it_dev", "IT. Dev./Developer"),
    ("it_product", "IT. Product"),
    ("it_ops_support", "IT. Ops. Support"),
    ("it_innovation_dev", "IT. Innovation Dev."),
    ("business_marketing", "Bisnis & Marketing"),
    ("software_dev", "Software Dev."),
    ("design", "Design"),
    ("mobile_apps", "Mobile Apps."),
    ("it_hospital_core", "IT Hospital Core"),
];

pub const POSITIONS: [(&str, &str); 8] = [
    ("ceo", "CEO"),
    ("cto", "CTO"),
    ("spv_coordinator", "SPV / Koordinator"),
    ("senior_staff", "Senior Staf"),
    ("coo", "COO"),
    ("head_of_division", "Head of Divisi"),
    ("leader", "Leader"),
    ("staff", "Staf"),
];

pub fn department_label(code: &str) -> &'static str {
    DEPARTMENTS.iter().find(|(c, _)| *c == code).map_or("", |(_, l)| l)
}

pub fn position_label(code: &str) -> &'static str {
    POSITIONS.iter().find(|(c, _)| *c == code).map_or("", |(_, l)| l)
}

pub fn is_department(code: &str) -> bool {
    DEPARTMENTS.iter().any(|(c, _)| *c == code)
}

pub fn is_position(code: &str) -> bool {
    POSITIONS.iter().any(|(c, _)| *c == code)
}

/// Reusable form profile, one per employee. Copied into `leave_requests.profile_snapshot` on submit.
#[model(table = "employee_profiles")]
#[derive(Deserialize)]
pub struct EmployeeProfile {
    pub id: i64,
    pub employee_id: i64,
    pub full_name: String,
    pub gender: String,
    pub nip: String,
    pub birth_place: String,
    pub birth_date: Date,
    pub address: String,
    pub phone: String,
    pub office_phone: Option<String>,
    pub office_email: String,
    pub department_code: String,
    pub position_code: String,
    // Default: snapshots frozen before these columns existed lack them.
    #[serde(default)]
    pub supervisor_name: String,
    #[serde(default)]
    pub supervisor_email: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(EmployeeProfile)]
pub struct EmployeeProfileFactory;

impl EmployeeProfileFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<EmployeeProfile> {
        create!(EmployeeProfile {
            employee_id: fake.number(1..=1000),
            full_name: fake.name(),
            gender: "male".to_string(),
            nip: "SM2025010".to_string(),
            birth_place: "Jakarta".to_string(),
            birth_date: laravel::time::today(),
            address: fake.sentence(),
            phone: "08123456789".to_string(),
            office_phone: None,
            office_email: fake.unique().email(),
            department_code: "it_dev".to_string(),
            position_code: "senior_staff".to_string(),
            supervisor_name: String::new(),
            supervisor_email: String::new(),
        })
    }
}
