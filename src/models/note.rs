use laravel::auth::{Authorizable, policy};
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

/// Permission check for the policies below; `level` is seniority (junior/senior/lead), never a
/// grant, so every ability is decided by the role's permissions.
async fn allows(user: &crate::models::User, permission: &str) -> bool {
    user.can(spatie_permission::permission_to(permission), ())
        .await
        .unwrap_or(false)
}

#[policy]
impl NotePolicy {
    /// The owner reads their own note; anyone holding `team.view` reads every note.
    /// Other employee's notes answer `404`.
    pub async fn view(user: &crate::models::User, note: &Note) -> laravel::auth::Access {
        if note.employee_id == user.id as i64 {
            return laravel::auth::Access::allow();
        }
        if allows(user, "team.view").await {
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

    /// Verifying and rejecting belong to whoever holds the `evidence.verify` permission.
    pub async fn verify(user: &crate::models::User, _note: &Note) -> laravel::auth::Access {
        if allows(user, "evidence.verify").await {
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
