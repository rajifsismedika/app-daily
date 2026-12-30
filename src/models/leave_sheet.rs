use laravel::model::model;
use laravel::time::Timestamp;

/// A leave form being filled in the spreadsheet editor; the xlsx itself lives under the leave storage dir.
#[model(table = "leave_sheets")]
pub struct LeaveSheet {
    pub id: i64,
    pub employee_id: i64,
    pub leave_request_id: Option<i64>,
    pub replacement_email: String,
    pub supervisor_email: String,
    pub file_version: i32,
    pub revision: i32,
    pub error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
