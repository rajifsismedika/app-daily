use laravel::auth::policy;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::{Timestamp, civil::Date};
use serde::Deserialize;

/// Catatan kinds.
pub const NOTE_KINDS: [&str; 5] = [
    "training",
    "documentation",
    "sharing",
    "code_review",
    "process_improvement",
];

/// Note status codes.
pub const DRAFT: &str = "draft";
pub const SUBMITTED: &str = "submitted";
pub const VERIFIED: &str = "verified";
pub const REJECTED: &str = "rejected";

/// All statuses for validation / display.
pub const STATUSES: [&str; 4] = [DRAFT, SUBMITTED, VERIFIED, REJECTED];

#[model(table = "notes")]
#[derive(Deserialize)]
pub struct Note {
    pub id: i64,
    pub employee_id: i64,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub occurred_at: Date,
    pub status: String,
    pub reviewed_by_employee_id: Option<i64>,
    pub reviewed_at: Option<Timestamp>,
    pub reject_reason: Option<String>,
    pub backfilled_at: Option<Timestamp>,
    pub backfilled_by_employee_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

pub struct NotePolicy;

#[policy]
impl NotePolicy {
    /// Members can only access their own notes; a Lead may read any (the list scopes by team).
    /// Other employee's notes answer `404`.
    pub async fn view(user: &crate::models::User, note: &Note) -> laravel::auth::Access {
        if note.employee_id == user.id as i64 || user.level == "lead" {
            laravel::auth::Access::allow()
        } else {
            laravel::auth::Access::deny_as_not_found()
        }
    }

    /// Only the owner changes evidence, and only while the note is a draft or was rejected.
    pub async fn manage_evidence(user: &crate::models::User, note: &Note) -> laravel::auth::Access {
        if note.employee_id != user.id as i64 {
            laravel::auth::Access::deny_as_not_found()
        } else if note.status == DRAFT || note.status == REJECTED {
            laravel::auth::Access::allow()
        } else {
            laravel::auth::Access::deny("Bukti hanya bisa diubah saat catatan draft atau ditolak.")
        }
    }

    /// Only Lead (has permission `evidence.verify`) can verify/reject.
    pub async fn verify(user: &crate::models::User, _note: &Note) -> laravel::auth::Access {
        if user.level == "lead" {
            laravel::auth::Access::allow()
        } else {
            laravel::auth::Access::deny_as_not_found()
        }
    }

    /// Owner can submit their own draft notes.
    pub async fn submit(user: &crate::models::User, note: &Note) -> laravel::auth::Access {
        if note.employee_id == user.id as i64 && note.status == DRAFT {
            laravel::auth::Access::allow()
        } else {
            laravel::auth::Access::deny_as_not_found()
        }
    }
}

#[factory(Note)]
pub struct NoteFactory;

impl NoteFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<Note> {
        let today = laravel::time::today();

        create!(Note {
            employee_id: fake.number(1..=1000),
            kind: NOTE_KINDS[fake.number::<u8>(0..=4) as usize].to_string(),
            title: fake.sentence(),
            detail: fake.paragraph(),
            occurred_at: today,
            status: DRAFT.to_string(),
            reviewed_by_employee_id: None,
            reviewed_at: None,
            reject_reason: None,
            backfilled_at: None,
            backfilled_by_employee_id: None,
        })
    }
}
