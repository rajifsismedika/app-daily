//! Assessment (Penilaian Atasan) — form bulanan dua dimensi: team_communication & stakeholder.
//! Satu baris per orang per periode per dimensi.

use laravel::auth::{Access, Authorizable, policy};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

pub const ASSESSMENT_DIMENSIONS: &[&str] = &["team_communication", "stakeholder"];
pub const ASSESSMENT_SOURCES: &[&str] = &["manual", "ai"];

#[model(table = "assessments")]
pub struct Assessment {
    pub id: i64,
    pub employee_id: i64,
    pub period: String,    // YYYY-MM
    pub dimension: String, // team_communication / stakeholder
    pub positive_feedback: i64,
    pub total_feedback: i64,
    pub note: Option<String>,
    pub source: Option<String>, // manual / ai
    pub backfilled_at: Option<Timestamp>,
    pub backfilled_by_employee_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Assessment {
    pub fn percentage(&self) -> f64 {
        if self.total_feedback == 0 {
            0.0
        } else {
            (self.positive_feedback as f64 / self.total_feedback as f64) * 100.0
        }
    }
}

/// Factory for testing
#[factory(Assessment)]
pub struct AssessmentFactory;

impl AssessmentFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<Assessment> {
        let period = chrono::Utc::now().format("%Y-%m").to_string();

        create!(Assessment {
            employee_id: fake.number(1..=1000),
            period,
            dimension: "team_communication".to_string(),
            positive_feedback: fake.number(0..=10),
            total_feedback: fake.number(5..=20),
            note: None,
            source: Some("manual".to_string()),
            backfilled_at: None,
            backfilled_by_employee_id: None,
        })
    }
}

/// Policy for Assessment
pub struct AssessmentPolicy;

/// `level` is seniority (junior/senior/lead), never a grant: abilities follow the role's permissions.
async fn allows(user: &crate::models::User, permission: &str) -> bool {
    user.can(spatie_permission::permission_to(permission), ())
        .await
        .unwrap_or(false)
}

#[policy]
impl AssessmentPolicy {
    pub async fn view(user: &crate::models::User, assessment: &Assessment) -> Access {
        if allows(user, "team.view").await {
            return Access::allow();
        }
        // Employee can only view their own
        if user.id as i64 == assessment.employee_id {
            return Access::allow();
        }
        Access::deny("Tidak diizinkan melihat penilaian ini")
    }

    pub async fn create(user: &crate::models::User, _assessment: &Assessment) -> Access {
        if allows(user, "reviews.manage").await {
            return Access::allow();
        }
        Access::deny("Butuh izin reviews.manage untuk membuat penilaian")
    }

    pub async fn update(user: &crate::models::User, _assessment: &Assessment) -> Access {
        if allows(user, "reviews.manage").await {
            return Access::allow();
        }
        Access::deny("Butuh izin reviews.manage untuk mengubah penilaian")
    }

    pub async fn delete(user: &crate::models::User, _assessment: &Assessment) -> Access {
        if allows(user, "reviews.manage").await {
            return Access::allow();
        }
        Access::deny("Butuh izin reviews.manage untuk menghapus penilaian")
    }
}
