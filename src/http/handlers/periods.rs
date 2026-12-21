//! Lead-only monthly period page: summary per employee, CSV/JSON export, and period lock.

use crate::actions::periods::{
    EXPORT_FORMATS, current_period, export_period, is_locked, lock_period, period_start, period_summary,
    recent_exports, unlock_period,
};
use crate::actions::team;
use crate::models::{PeriodPolicy, User};
use laravel::auth::Authenticated;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{Valid, invalid};
use serde_json::json;

/// Rows the "recent exports" list carries.
const RECENT_LIMIT: u64 = 10;

#[laravel::query]
pub struct PeriodScope {
    pub period: Option<String>,
    pub scope: Option<String>,
}

#[laravel::query]
pub struct ExportScope {
    pub period: Option<String>,
    pub format: Option<String>,
    pub scope: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PeriodInput {
    #[validate(required)]
    pub period: String,
}

/// GET /periods — summary of the chosen month (default: this month) for the Lead's team
/// (`?scope=all` = everyone), its lock state, recent exports.
pub async fn index(user: Authenticated<User>, Query(scope): Query<PeriodScope>) -> laravel::Result<Page> {
    PeriodPolicy::manage(&user).await.authorize()?;

    let viewer = team::scope_view(&user, scope.scope.as_deref()).await?;
    let period = scope
        .period
        .filter(|value| period_start(value).is_ok())
        .unwrap_or_else(current_period);

    let summary = period_summary(&period, viewer.visible.as_deref()).await?;
    let locked = is_locked(&period).await?;
    let exports = recent_export_rows().await?;

    head::merge(Head::new().title("Periode"));

    Ok(inertia::render(
        "Periods/Index",
        props! {
            period,
            locked,
            summary,
            exports,
            scope => viewer.name,
            team_size => viewer.team_size,
            formats => EXPORT_FORMATS.to_vec(),
        },
    ))
}

/// POST /periods/lock
pub async fn lock(user: Authenticated<User>, form: Valid<PeriodInput>) -> laravel::Result<Redirect> {
    PeriodPolicy::manage(&user).await.authorize()?;

    let period = form.period.trim().to_string();
    lock_period(&period, user.id as i64).await?;

    Ok(Redirect::to(format!("/periods?period={period}")).with("success", format!("Periode {period} dikunci.")))
}

/// POST /periods/unlock
pub async fn unlock(user: Authenticated<User>, form: Valid<PeriodInput>) -> laravel::Result<Redirect> {
    PeriodPolicy::manage(&user).await.authorize()?;

    let period = form.period.trim().to_string();
    unlock_period(&period, user.id as i64).await?;

    Ok(Redirect::to(format!("/periods?period={period}")).with("success", format!("Periode {period} dibuka.")))
}

/// GET /periods/export?period=YYYY-MM&format=csv|json — the download, one `export_runs` row per call.
/// Same scope rules as the page: the Lead's team by default, `?scope=all` for everyone.
pub async fn export(user: Authenticated<User>, Query(scope): Query<ExportScope>) -> laravel::Result<Response> {
    PeriodPolicy::manage(&user).await.authorize()?;

    let viewer = team::scope_view(&user, scope.scope.as_deref()).await?;
    let Some(period) = scope.period.filter(|value| period_start(value).is_ok()) else {
        invalid!(period => "Periode harus berformat YYYY-MM.");
    };
    let Some(format) = scope.format.filter(|value| EXPORT_FORMATS.contains(&value.as_str())) else {
        invalid!(format => "Format harus csv atau json.");
    };

    let (filename, content_type, body) =
        export_period(&period, &format, viewer.visible.as_deref(), user.id as i64).await?;

    Ok(body.with_headers([
        ("content-type", content_type.to_string()),
        ("content-disposition", format!("attachment; filename=\"{filename}\"")),
    ]))
}

async fn recent_export_rows() -> laravel::Result<Vec<serde_json::Value>> {
    let runs = recent_exports(RECENT_LIMIT).await?;
    let mut rows = Vec::with_capacity(runs.len());

    for run in runs {
        let by = User::find(run.created_by_employee_id as u64)
            .await?
            .map(|user| user.name)
            .unwrap_or_default();
        rows.push(json!({
            "id": run.id,
            "period": run.period,
            "format": run.format,
            "scope": run.scope,
            "created_by": by,
            "created_at": run.created_at.to_string(),
        }));
    }

    Ok(rows)
}
