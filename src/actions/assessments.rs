//! Actions for Assessments (Penilaian Atasan)

use crate::actions::periods::ensure_period_open;
use crate::models::Assessment;
use crate::models::audit_event::AuditEvent;
use laravel::model::{create, update};
use laravel::validation::invalid;
use laravel::{Error, Result};
use serde_json::json;

pub const ASSESSMENT_DIMENSIONS: &[&str] = &["team_communication", "stakeholder"];
pub const ASSESSMENT_SOURCES: &[&str] = &["manual", "ai"];

/// Create or update an assessment (upsert by unique key employee_id + period + dimension).
/// `backfilled_by` stamps the row when a Lead fills in a past period; a later normal save keeps
/// that stamp, because the row was still written late.
pub struct AssessmentInput {
    pub employee_id: i64,
    pub period: String,
    pub dimension: String,
    pub positive_feedback: i64,
    pub total_feedback: i64,
    pub note: Option<String>,
    pub source: Option<String>,
}

pub async fn upsert_assessment(
    input: AssessmentInput,
    actor_employee_id: i64,
    backfilled_by: Option<i64>,
) -> Result<Assessment> {
    let AssessmentInput {
        employee_id,
        period,
        dimension,
        positive_feedback,
        total_feedback,
        note,
        source,
    } = input;

    ensure_period_open(&period).await?;

    // Validate dimension
    if !ASSESSMENT_DIMENSIONS.contains(&dimension.as_str()) {
        invalid!(dimension => "Dimensi tidak valid (team_communication atau stakeholder)");
    }

    // Validate source
    if let Some(ref s) = source
        && !ASSESSMENT_SOURCES.contains(&s.as_str())
    {
        invalid!(source => "Sumber tidak valid (manual atau ai)");
    }

    // Validate feedback numbers
    if positive_feedback > total_feedback {
        invalid!(positive_feedback => "Feedback positif tidak boleh lebih dari total feedback");
    }
    if total_feedback < 0 {
        invalid!(total_feedback => "Total feedback tidak boleh negatif");
    }

    // Try to find existing
    let existing = Assessment::query()
        .filter(Assessment::employee_id.eq(employee_id))
        .filter(Assessment::period.eq(period.clone()))
        .filter(Assessment::dimension.eq(dimension.clone()))
        .first()
        .await?;

    let backfill_at = backfilled_by.map(|_| laravel::now().timestamp());

    let assessment = match existing {
        Some(mut a) => {
            let before = json!({
                "positive_feedback": a.positive_feedback,
                "total_feedback": a.total_feedback,
                "note": a.note.clone(),
                "source": a.source.clone(),
            });
            // The row's own stamp wins over nothing: a normal save never erases a backfill mark.
            let stamped_at = a.backfilled_at.take();
            let stamped_by = a.backfilled_by_employee_id.take();
            update! {
                a {
                    positive_feedback,
                    total_feedback,
                    note,
                    source: source.unwrap_or_else(|| "manual".to_string()),
                    backfilled_at: backfill_at.or(stamped_at),
                    backfilled_by_employee_id: backfilled_by.or(stamped_by),
                }
            }
            .await?;

            log_audit(
                actor_employee_id,
                audit_action(backfilled_by, "update"),
                "assessment",
                a.id,
                Some(before),
                Some(json!({
                    "positive_feedback": a.positive_feedback,
                    "total_feedback": a.total_feedback,
                    "note": a.note,
                    "source": a.source,
                })),
            )
            .await?;

            a
        }
        None => {
            let assessment = create!(Assessment {
                employee_id,
                period: period.clone(),
                dimension: dimension.clone(),
                positive_feedback,
                total_feedback,
                note,
                source: source.unwrap_or_else(|| "manual".to_string()),
                backfilled_at: backfill_at,
                backfilled_by_employee_id: backfilled_by,
            })
            .await?;

            log_audit(
                actor_employee_id,
                audit_action(backfilled_by, "create"),
                "assessment",
                assessment.id,
                None,
                Some(json!({
                    "employee_id": employee_id,
                    "period": period,
                    "dimension": dimension,
                    "positive_feedback": assessment.positive_feedback,
                    "total_feedback": assessment.total_feedback,
                })),
            )
            .await?;

            assessment
        }
    };

    Ok(assessment)
}

/// Get assessments for a period. `employee_ids` is the viewer's scope (`None` = all staff).
pub async fn get_assessments_for_period(
    period: &str,
    employee_id: Option<i64>,
    employee_ids: Option<&[i64]>,
) -> Result<Vec<Assessment>> {
    let mut query = Assessment::query().filter(Assessment::period.eq(period.to_string()));
    if let Some(eid) = employee_id {
        query = query.filter(Assessment::employee_id.eq(eid));
    }
    if let Some(ids) = employee_ids {
        query = query.filter(Assessment::employee_id.is_in(ids.to_vec()));
    }
    query
        .order_by(Assessment::employee_id)
        .order_by(Assessment::dimension)
        .get()
        .await
}

/// Get assessment for specific employee + period + dimension
pub async fn get_assessment(employee_id: i64, period: &str, dimension: &str) -> Result<Option<Assessment>> {
    Assessment::query()
        .filter(Assessment::employee_id.eq(employee_id))
        .filter(Assessment::period.eq(period.to_string()))
        .filter(Assessment::dimension.eq(dimension.to_string()))
        .first()
        .await
}

/// Delete assessment (Lead only)
pub async fn delete_assessment(employee_id: i64, period: &str, dimension: &str, actor_employee_id: i64) -> Result<()> {
    ensure_period_open(period).await?;

    let assessment = Assessment::query()
        .filter(Assessment::employee_id.eq(employee_id))
        .filter(Assessment::period.eq(period.to_string()))
        .filter(Assessment::dimension.eq(dimension.to_string()))
        .first()
        .await?
        .ok_or_else(|| Error::msg("Penilaian tidak ditemukan"))?;

    let assessment_id = assessment.id;
    let before = json!({
        "employee_id": assessment.employee_id,
        "period": assessment.period,
        "dimension": assessment.dimension,
        "positive_feedback": assessment.positive_feedback,
        "total_feedback": assessment.total_feedback,
    });

    assessment.delete().await?;

    log_audit(
        actor_employee_id,
        "delete",
        "assessment",
        assessment_id,
        Some(before),
        None,
    )
    .await?;

    Ok(())
}

/// Get all distinct periods that have assessments
pub async fn get_assessment_periods() -> Result<Vec<String>> {
    let rows = Assessment::query().order_by(Assessment::period.desc()).get().await?;
    let mut periods: Vec<String> = rows.into_iter().map(|a| a.period).collect();
    periods.sort();
    periods.dedup();
    Ok(periods)
}

/// A late write is logged as a backfill, so the trail separates it from a normal save.
fn audit_action(backfilled_by: Option<i64>, default_action: &'static str) -> &'static str {
    if backfilled_by.is_some() {
        "backfill"
    } else {
        default_action
    }
}

async fn log_audit(
    actor_employee_id: i64,
    action: &str,
    target_type: &str,
    target_id: i64,
    before: Option<serde_json::Value>,
    after: Option<serde_json::Value>,
) -> Result<()> {
    create!(AuditEvent {
        actor_employee_id,
        action: action.to_string(),
        target_type: target_type.to_string(),
        target_id,
        before,
        after,
    })
    .await?;
    Ok(())
}
