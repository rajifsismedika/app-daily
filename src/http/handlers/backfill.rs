//! HTTP handlers for the Lead-only Backfill page: plan rows, worklogs, assessments and notes filled
//! in on someone's behalf for a past date. Every row written here carries a backfill stamp, so a
//! late entry never passes for something recorded when the work happened.

use std::collections::HashMap;

use crate::actions::assessments::{ASSESSMENT_DIMENSIONS, AssessmentInput, upsert_assessment};
use crate::actions::notes::NOTE_KINDS_LIST;
use crate::actions::plan::{self, PlanFields, week_start};
use crate::actions::team;
use crate::actions::worklog::backfill_entry;
use crate::config::services::TaskMgr;
use crate::http::handlers::plans::{employee_options_in, product_options};
use crate::models::plan_item::{PRIORITIES, STATUSES};
use crate::models::{Assessment, Note, PlanItem, User, WorklogEntry};
use laravel::auth::{Access, Authenticated, policy};
use laravel::config::Section;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::{Span, Timestamp, civil::Date};
use laravel::validation::{Valid, invalid};
use serde::Serialize;

/// Rows each "recently backfilled" list on the page carries.
const RECENT_LIMIT: u64 = 20;

pub struct BackfillPolicy;

#[policy]
impl BackfillPolicy {
    /// Backfill needs `backfill.manage`. Anyone else answers `404`, so the page stays invisible to them.
    pub async fn manage(user: &User) -> Access {
        if user
            .can(spatie_permission::permission_to("backfill.manage"), ())
            .await
            .unwrap_or(false)
        {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct BackfillPlanInput {
    pub employee_id: i64,
    #[validate(required, date, today_or_before)]
    pub week: Date,
    #[validate(required, max_length(100))]
    pub product_code: String,
    #[validate(required, max_length(500))]
    pub title: String,
    #[validate(date)]
    pub exec_date: Option<Date>,
    #[validate(required)]
    pub priority: String,
    pub is_adhoc: Option<bool>,
    pub blocker: Option<String>,
    #[validate(required)]
    pub status: String,
    #[validate(date)]
    pub done_date: Option<Date>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BackfillWorklogInput {
    pub employee_id: i64,
    #[validate(required)]
    pub task_external_id: String,
    #[validate(required, today_or_before)]
    pub work_date: Date,
    #[validate(required, decimal(0, 2), min_value(0.01), max_value(24))]
    pub hours: Decimal,
    #[validate(required, min_length(3), max_length(1000))]
    pub description: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BackfillAssessmentInput {
    pub employee_id: i64,
    #[validate(required, max_length(7))]
    pub period: String,
    #[validate(required)]
    pub dimension: String,
    #[validate(min_value(0))]
    pub positive_feedback: i64,
    #[validate(min_value(0))]
    pub total_feedback: i64,
    pub note: Option<String>,
    pub source: Option<String>,
}

/// One row of a "recently backfilled" list. Every list shares this shape so the page can badge them
/// the same way.
#[derive(Serialize)]
pub struct BackfillRow {
    pub id: i64,
    pub employee: String,
    pub summary: String,
    pub occurred_on: String,
    pub backfilled_at: String,
    pub backfilled_by: String,
}

#[laravel::query]
pub struct BackfillScope {
    pub scope: Option<String>,
}

/// GET /backfill — the Lead's four forms plus what was backfilled last, so the work is reviewable.
/// The employee picker offers the Lead's team; `?scope=all` offers everyone.
pub async fn index(user: Authenticated<User>, Query(scope): Query<BackfillScope>) -> laravel::Result<Page> {
    BackfillPolicy::manage(&user).await.authorize()?;

    let viewer = team::scope_view(&user, scope.scope.as_deref()).await?;
    let employees = employee_options_in(viewer.visible.as_deref()).await?;
    let products = product_options().await?;
    let (default_week, default_work_date, default_period) = past_defaults();

    let plan_items = recent_plan_items().await?;
    let notes = recent_notes().await?;
    let worklogs = recent_worklogs().await?;
    let assessments = recent_assessments().await?;

    head::merge(Head::new().title("Backfill"));

    Ok(inertia::render(
        "Backfill/Index",
        props! {
            employees,
            scope => viewer.name,
            team_size => viewer.team_size,
            products,
            plan_items,
            notes,
            worklogs,
            assessments,
            default_week => default_week.to_string(),
            default_work_date => default_work_date.to_string(),
            default_period,
            kinds => NOTE_KINDS_LIST.to_vec(),
            dimensions => ASSESSMENT_DIMENSIONS.to_vec(),
            priorities => PRIORITIES.to_vec(),
            statuses => STATUSES.to_vec(),
        },
    ))
}

/// POST /backfill/plans — a past week's plan row for the chosen employee.
pub async fn store_plan(user: Authenticated<User>, form: Valid<BackfillPlanInput>) -> laravel::Result<Redirect> {
    BackfillPolicy::manage(&user).await.authorize()?;

    let fields = plan_fields(&form);
    check_codes(&fields)?;

    plan::backfill_item(form.employee_id, user.id as i64, form.week, fields).await?;

    Ok(Redirect::to("/backfill").with("success", "Plan backfill tersimpan."))
}

/// POST /backfill/worklogs — queue a worklog for the chosen employee, stamped as a backfill.
pub async fn store_worklog(
    user: Authenticated<User>,
    taskmgr: Section<TaskMgr>,
    form: Valid<BackfillWorklogInput>,
) -> laravel::Result<Redirect> {
    BackfillPolicy::manage(&user).await.authorize()?;

    let employee = User::find(form.employee_id as u64)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    let description = form.description.trim().to_string();
    let (_, queued) = backfill_entry(
        &employee,
        &taskmgr,
        form.task_external_id.trim(),
        form.work_date,
        form.hours.clone(),
        &description,
        user.id as i64,
    )
    .await?;

    let message = if queued {
        "Worklog backfill masuk antrean pengiriman."
    } else {
        "Worklog ini sudah pernah dicatat, jadi tidak dikirim dua kali."
    };

    Ok(Redirect::to("/backfill").with("success", message))
}

/// POST /backfill/assessments — upsert the chosen employee's assessment for a past period.
pub async fn store_assessment(
    user: Authenticated<User>,
    form: Valid<BackfillAssessmentInput>,
) -> laravel::Result<Redirect> {
    BackfillPolicy::manage(&user).await.authorize()?;

    let lead_id = user.id as i64;
    upsert_assessment(
        AssessmentInput {
            employee_id: form.employee_id,
            period: form.period.trim().to_string(),
            dimension: form.dimension.clone(),
            positive_feedback: form.positive_feedback,
            total_feedback: form.total_feedback,
            note: form.note.clone(),
            source: form.source.clone(),
        },
        lead_id,
        Some(lead_id),
    )
    .await?;

    Ok(Redirect::to("/backfill").with("success", "Penilaian backfill tersimpan."))
}

/// Backfill writes the past, so the forms start on a past week, a past day and the previous month.
fn past_defaults() -> (Date, Date, String) {
    let today = laravel::time::today();
    let this_week = week_start(today);

    let last_week = this_week.checked_sub(Span::new().days(7)).unwrap_or(this_week);
    let yesterday = today.checked_sub(Span::new().days(1)).unwrap_or(today);
    let now = chrono::Utc::now().date_naive();
    let last_month = now
        .checked_sub_months(chrono::Months::new(1))
        .map(|date| date.format("%Y-%m").to_string())
        .unwrap_or_else(|| now.format("%Y-%m").to_string());

    (last_week, yesterday, last_month)
}

fn plan_fields(form: &BackfillPlanInput) -> PlanFields {
    PlanFields {
        product_code: form.product_code.trim().to_string(),
        title: form.title.trim().to_string(),
        exec_date: form.exec_date,
        priority: form.priority.clone(),
        is_adhoc: form.is_adhoc.unwrap_or(false),
        blocker: form
            .blocker
            .as_deref()
            .map(str::trim)
            .filter(|blocker| !blocker.is_empty())
            .map(str::to_string),
        status: form.status.clone(),
        done_date: form.done_date,
    }
}

/// Codes come from the model constants, so a bad one is a field error with the database untouched.
fn check_codes(fields: &PlanFields) -> laravel::Result<()> {
    if !PRIORITIES.contains(&fields.priority.as_str()) {
        invalid!(priority => "Prioritas tidak dikenal.");
    }
    if !STATUSES.contains(&fields.status.as_str()) {
        invalid!(status => "Status tidak dikenal.");
    }

    Ok(())
}

async fn recent_plan_items() -> laravel::Result<Vec<BackfillRow>> {
    let rows = PlanItem::query()
        .filter(!PlanItem::backfilled_at.is_null())
        .order_by(PlanItem::backfilled_at.desc())
        .order_by(PlanItem::id.desc())
        .limit(RECENT_LIMIT)
        .get()
        .await?;

    let ids = backfill_ids(rows.iter().map(|row| (row.employee_id, row.backfilled_by_employee_id)));
    let names = employee_names(&ids).await?;

    Ok(rows
        .into_iter()
        .map(|row| BackfillRow {
            id: row.id,
            employee: name_of(&names, row.employee_id),
            summary: row.title,
            occurred_on: row.week.to_string(),
            backfilled_at: timestamp_text(row.backfilled_at),
            backfilled_by: name_of(&names, row.backfilled_by_employee_id.unwrap_or_default()),
        })
        .collect())
}

async fn recent_notes() -> laravel::Result<Vec<BackfillRow>> {
    let rows = Note::query()
        .filter(!Note::backfilled_at.is_null())
        .order_by(Note::backfilled_at.desc())
        .order_by(Note::id.desc())
        .limit(RECENT_LIMIT)
        .get()
        .await?;

    let ids = backfill_ids(rows.iter().map(|row| (row.employee_id, row.backfilled_by_employee_id)));
    let names = employee_names(&ids).await?;

    Ok(rows
        .into_iter()
        .map(|row| BackfillRow {
            id: row.id,
            employee: name_of(&names, row.employee_id),
            summary: row.title,
            occurred_on: row.occurred_at.to_string(),
            backfilled_at: timestamp_text(row.backfilled_at),
            backfilled_by: name_of(&names, row.backfilled_by_employee_id.unwrap_or_default()),
        })
        .collect())
}

async fn recent_worklogs() -> laravel::Result<Vec<BackfillRow>> {
    let rows = WorklogEntry::query()
        .filter(!WorklogEntry::backfilled_at.is_null())
        .order_by(WorklogEntry::backfilled_at.desc())
        .order_by(WorklogEntry::id.desc())
        .limit(RECENT_LIMIT)
        .get()
        .await?;

    let ids = backfill_ids(rows.iter().map(|row| (row.employee_id, row.backfilled_by_employee_id)));
    let names = employee_names(&ids).await?;

    Ok(rows
        .into_iter()
        .map(|row| BackfillRow {
            id: row.id,
            employee: name_of(&names, row.employee_id),
            summary: row.description,
            occurred_on: row.work_date.to_string(),
            backfilled_at: timestamp_text(row.backfilled_at),
            backfilled_by: name_of(&names, row.backfilled_by_employee_id.unwrap_or_default()),
        })
        .collect())
}

async fn recent_assessments() -> laravel::Result<Vec<BackfillRow>> {
    let rows = Assessment::query()
        .filter(!Assessment::backfilled_at.is_null())
        .order_by(Assessment::backfilled_at.desc())
        .order_by(Assessment::id.desc())
        .limit(RECENT_LIMIT)
        .get()
        .await?;

    let ids = backfill_ids(rows.iter().map(|row| (row.employee_id, row.backfilled_by_employee_id)));
    let names = employee_names(&ids).await?;

    Ok(rows
        .into_iter()
        .map(|row| BackfillRow {
            id: row.id,
            employee: name_of(&names, row.employee_id),
            summary: format!("{}: {}/{}", row.dimension, row.positive_feedback, row.total_feedback),
            occurred_on: row.period,
            backfilled_at: timestamp_text(row.backfilled_at),
            backfilled_by: name_of(&names, row.backfilled_by_employee_id.unwrap_or_default()),
        })
        .collect())
}

fn backfill_ids(pairs: impl Iterator<Item = (i64, Option<i64>)>) -> Vec<i64> {
    let mut ids = Vec::new();
    for (employee_id, lead_id) in pairs {
        ids.push(employee_id);
        if let Some(lead_id) = lead_id {
            ids.push(lead_id);
        }
    }
    ids
}

async fn employee_names(ids: &[i64]) -> laravel::Result<HashMap<i64, String>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }

    let ids: Vec<u64> = ids.iter().map(|id| *id as u64).collect();
    let users = User::query().filter(User::id.is_in(ids)).get().await?;

    Ok(users.into_iter().map(|user| (user.id as i64, user.name)).collect())
}

fn name_of(names: &HashMap<i64, String>, employee_id: i64) -> String {
    names.get(&employee_id).cloned().unwrap_or_default()
}

fn timestamp_text(timestamp: Option<Timestamp>) -> String {
    timestamp
        .map(|timestamp| timestamp.format("%Y-%m-%d %H:%M"))
        .unwrap_or_default()
}
