//! HTTP handlers for Assessments (Penilaian Atasan)

use crate::actions::assessments::{
    ASSESSMENT_DIMENSIONS, ASSESSMENT_SOURCES, AssessmentInput, delete_assessment, get_assessment_periods,
    get_assessments_for_period, upsert_assessment,
};
use crate::actions::team;
use crate::models::assessment::AssessmentPolicy;
use crate::models::{Assessment, User};
use laravel::auth::Authenticated;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::Valid;
use laravel::{Error, Result};

#[laravel::query]
pub struct AssessmentScope {
    pub period: Option<String>,
    pub employee_id: Option<i64>,
    pub dimension: Option<String>,
    pub scope: Option<String>,
    pub page: Option<u32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpsertAssessmentInput {
    pub employee_id: i64,
    pub period: String,
    pub dimension: String,
    pub positive_feedback: i64,
    pub total_feedback: i64,
    pub note: Option<String>,
    pub source: Option<String>,
}

/// GET /assessments — daftar penilaian (Lead: Tim saya, `?scope=all` semua; Anggota: sendiri)
pub async fn index(user: Authenticated<User>, Query(scope): Query<AssessmentScope>) -> Result<Page> {
    let viewer = team::scope_view(&user, scope.scope.as_deref()).await?;

    let period = scope.period.unwrap_or_else(|| {
        // Default to current month
        chrono::Utc::now().format("%Y-%m").to_string()
    });

    let employee_id = if viewer.is_lead {
        scope.employee_id
    } else {
        Some(user.id as i64)
    };
    let page_num = scope.page.unwrap_or(1).max(1);

    let assessments = get_assessments_for_period(&period, employee_id, viewer.visible.as_deref()).await?;

    // Get total for pagination
    let mut total_query = Assessment::query().filter(Assessment::period.eq(period.clone()));
    if let Some(eid) = employee_id {
        total_query = total_query.filter(Assessment::employee_id.eq(eid));
    }
    if let Some(ids) = &viewer.visible {
        total_query = total_query.filter(Assessment::employee_id.is_in(ids.clone()));
    }
    let total = total_query.count().await?;

    // Get list of employees for filter (Lead only, within the current scope)
    let employees = if viewer.is_lead {
        let mut query = User::query().order_by(User::name);
        if let Some(ids) = &viewer.visible {
            query = query.filter(User::id.is_in(ids.iter().map(|id| *id as u64).collect::<Vec<u64>>()));
        }
        query.get().await?
    } else {
        vec![]
    };

    // Get distinct periods for filter
    let periods = get_assessment_periods().await?;

    head::merge(Head::new().title("Penilaian Atasan"));
    Ok(inertia::render(
        "Assessments/Index",
        props! {
            assessments,
            total => total,
            page => page_num,
            page_size => 20,
            period => period,
            employee_id => employee_id.unwrap_or(0),
            dimension => scope.dimension.unwrap_or_default(),
            can_manage => viewer.is_lead,
            scope => viewer.name,
            team_size => viewer.team_size,
            employees,
            periods,
            dimensions => ASSESSMENT_DIMENSIONS.to_vec(),
            sources => ASSESSMENT_SOURCES.to_vec(),
        },
    ))
}

/// POST /assessments — create/update penilaian (Lead only)
pub async fn store(user: Authenticated<User>, Valid(input): Valid<UpsertAssessmentInput>) -> Result<Redirect> {
    // Create a minimal assessment for policy check
    let assessment_for_policy = Assessment {
        id: 0,
        employee_id: input.employee_id,
        period: input.period.clone(),
        dimension: input.dimension.clone(),
        positive_feedback: input.positive_feedback,
        total_feedback: input.total_feedback,
        note: input.note.clone(),
        source: input.source.clone(),
        backfilled_at: None,
        backfilled_by_employee_id: None,
        created_at: Timestamp::default(),
        updated_at: Timestamp::default(),
        __connection: Default::default(),
    };
    AssessmentPolicy::create(&user, &assessment_for_policy)
        .await
        .authorize()?;

    upsert_assessment(
        AssessmentInput {
            employee_id: input.employee_id,
            period: input.period.clone(),
            dimension: input.dimension.clone(),
            positive_feedback: input.positive_feedback,
            total_feedback: input.total_feedback,
            note: input.note,
            source: input.source,
        },
        user.id as i64,
        None,
    )
    .await?;

    Ok(Redirect::to(format!("/assessments?period={}", input.period)).with("success", "Penilaian disimpan"))
}

#[laravel::query]
pub struct DeleteAssessmentInput {
    pub employee_id: i64,
    pub period: String,
    pub dimension: String,
}

/// DELETE /assessments — hapus penilaian (Lead only)
pub async fn destroy(user: Authenticated<User>, Query(input): Query<DeleteAssessmentInput>) -> Result<Redirect> {
    let assessment = Assessment::query()
        .filter(Assessment::employee_id.eq(input.employee_id))
        .filter(Assessment::period.eq(input.period.clone()))
        .filter(Assessment::dimension.eq(input.dimension.clone()))
        .first()
        .await?
        .ok_or_else(|| Error::msg("Penilaian tidak ditemukan"))?;

    AssessmentPolicy::delete(&user, &assessment).await.authorize()?;

    delete_assessment(input.employee_id, &input.period, &input.dimension, user.id as i64).await?;

    Ok(Redirect::back().with("success", "Penilaian dihapus"))
}

/// GET /assessments/periods — list periode yang punya penilaian
pub async fn periods() -> Result<Json<Vec<String>>> {
    Ok(Json(get_assessment_periods().await?))
}
