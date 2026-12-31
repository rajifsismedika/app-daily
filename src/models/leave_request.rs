use laravel::auth::{Access, Authorizable, policy};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::{Timestamp, civil::Date};
use serde_json::Value;

pub const LEAVE_TYPES: [(&str, &str); 5] = [
    ("annual", "Cuti Tahunan"),
    ("maternity", "Cuti Melahirkan"),
    ("marriage", "Cuti Menikah"),
    ("sick", "Cuti Sakit"),
    ("other", "Yang Lain"),
];

pub const OFFICE_LOCATIONS: [(&str, &str); 2] = [("head_office", "Kantor Pusat"), ("site", "Site")];

pub const DRAFT: &str = "draft";
pub const CONFIRMED: &str = "confirmed";
pub const SENDING: &str = "sending";
pub const PENDING_SIGNATURE: &str = "pending_signature";
pub const COMPLETED: &str = "completed";
pub const DECLINED: &str = "declined";
pub const CANCELLED: &str = "cancelled";
pub const FAILED: &str = "failed";

pub const STATUSES: [&str; 8] = [
    DRAFT,
    CONFIRMED,
    SENDING,
    PENDING_SIGNATURE,
    COMPLETED,
    DECLINED,
    CANCELLED,
    FAILED,
];

pub fn leave_type_label(code: &str) -> &'static str {
    LEAVE_TYPES.iter().find(|(c, _)| *c == code).map_or("", |(_, l)| l)
}

pub fn is_office_location(code: &str) -> bool {
    OFFICE_LOCATIONS.iter().any(|(c, _)| *c == code)
}

pub fn is_leave_type(code: &str) -> bool {
    LEAVE_TYPES.iter().any(|(c, _)| *c == code)
}

/// A signed form is a record and stays. One being delivered right now is busy, unless delivery is
/// stuck waiting for the provider.
pub fn is_deletable(leave: &LeaveRequest) -> bool {
    match leave.status.as_str() {
        COMPLETED => false,
        SENDING => leave.last_error.is_some(),
        _ => true,
    }
}

#[model(table = "leave_requests")]
pub struct LeaveRequest {
    pub id: i64,
    pub employee_id: i64,
    pub supervisor_name: String,
    pub supervisor_email: String,
    pub replacement_name: String,
    pub replacement_email: String,
    pub replacement_department_code: String,
    pub replacement_position_code: String,
    pub office_location: String,
    pub leave_type: String,
    pub leave_type_other: Option<String>,
    pub start_date: Date,
    pub end_date: Date,
    pub total_days: i32,
    pub return_date: Date,
    pub notes: String,
    pub destination: String,
    pub leave_phone: String,
    pub status: String,
    pub profile_snapshot: Option<Value>,
    pub document_path: Option<String>,
    pub signed_document_path: Option<String>,
    pub submitted_at: Option<Timestamp>,
    pub completed_at: Option<Timestamp>,
    pub last_error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

pub struct LeaveRequestPolicy;

async fn allows(user: &crate::models::User, permission: &str) -> bool {
    user.can(spatie_permission::permission_to(permission), ())
        .await
        .unwrap_or(false)
}

#[policy]
impl LeaveRequestPolicy {
    /// The owner reads their own request; `leave.manage` reads all. Others get `404`.
    pub async fn view(user: &crate::models::User, leave: &LeaveRequest) -> Access {
        if leave.employee_id == user.id as i64 || allows(user, "leave.manage").await {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    /// Only the owner sends for signature: a draft, or again after a failed send.
    pub async fn send(user: &crate::models::User, leave: &LeaveRequest) -> Access {
        if leave.employee_id != user.id as i64 {
            Access::deny_as_not_found()
        } else if [DRAFT, CONFIRMED, FAILED].contains(&leave.status.as_str()) {
            Access::allow()
        } else {
            Access::deny("Pengajuan sudah dikirim.")
        }
    }

    /// Only the owner edits, and only while the request is still a draft.
    pub async fn update(user: &crate::models::User, leave: &LeaveRequest) -> Access {
        if leave.employee_id != user.id as i64 {
            Access::deny_as_not_found()
        } else if leave.status == DRAFT {
            Access::allow()
        } else {
            Access::deny("Pengajuan yang sudah dikirim tidak bisa diubah.")
        }
    }

    /// The owner deletes their own request and `leave.manage` anyone's, both with `leave.delete`; see
    /// [`is_deletable`].
    pub async fn delete(user: &crate::models::User, leave: &LeaveRequest) -> Access {
        if leave.employee_id != user.id as i64 && !allows(user, "leave.manage").await {
            Access::deny_as_not_found()
        } else if !allows(user, "leave.delete").await {
            Access::deny("Anda tidak punya izin menghapus cuti.")
        } else if is_deletable(leave) {
            Access::allow()
        } else {
            Access::deny("Cuti yang sudah selesai atau sedang dikirim tidak bisa dihapus.")
        }
    }
}

#[factory(LeaveRequest)]
pub struct LeaveRequestFactory;

impl LeaveRequestFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<LeaveRequest> {
        let today = laravel::time::today();
        create!(LeaveRequest {
            employee_id: fake.number(1..=1000),
            supervisor_name: fake.name(),
            supervisor_email: fake.unique().email(),
            replacement_name: fake.name(),
            replacement_email: fake.unique().email(),
            replacement_department_code: "it_dev".to_string(),
            replacement_position_code: "staff".to_string(),
            office_location: "head_office".to_string(),
            leave_type: "annual".to_string(),
            leave_type_other: None,
            start_date: today,
            end_date: today,
            total_days: 1,
            return_date: today,
            notes: fake.sentence(),
            destination: fake.sentence(),
            leave_phone: "08123456789".to_string(),
            status: DRAFT.to_string(),
            profile_snapshot: None,
            document_path: None,
            signed_document_path: None,
            submitted_at: None,
            completed_at: None,
            last_error: None,
        })
    }
}
