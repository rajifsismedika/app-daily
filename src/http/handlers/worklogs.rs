use std::collections::HashMap;

use crate::actions::team;
use crate::actions::worklog::{
    SendWorklogJob, WorklogChanges, flush_queued, idempotency_key_for, load_web_session, queue_entry, update_entry,
};
use crate::config::services::TaskMgr;
use crate::integration::taskmgr::TaskMgrWeb;
use crate::models::{
    ALREADY_EXISTS, ExternalRef, NEEDS_CHECK, QUEUED, SENT, STATUSES, TaskCache, User, WorklogEntry, WorklogEntryPolicy,
};
use laravel::auth::{Access, Authenticated, policy};
use laravel::config::Section;
use laravel::db::{self, Builder, Condition, col};
use laravel::head::{self, Head};
use laravel::http::{Json, Response};
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Valid, invalid};
use serde::{Deserialize, Serialize};
use serde_json::json;
use spatie_permission::permission_to;

/// Entries the task pages carry, so a worklog queued from the detail panel shows up straight away.
const TASK_PAGE_ENTRIES: u64 = 100;
/// Entries one visit of the worklog page shows.
const PAGE_ENTRIES: u64 = 200;

#[laravel::input]
#[validate(anyone)]
pub struct WorklogInput {
    #[validate(required, today_or_before)]
    pub work_date: Date,
    #[validate(required, decimal(0, 2), min_value(0.01), max_value(24))]
    pub hours: Decimal,
    #[validate(required, min_length(3), max_length(1000))]
    pub description: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct ResolveInput {
    #[validate(required, one_of(["already_exists", "resend"]))]
    pub resolution: String,
}

#[laravel::query]
pub struct WorklogScope {
    pub status: Option<String>,
    pub employee: Option<i64>,
    pub scope: Option<String>,
}

#[derive(Serialize)]
pub struct WorklogRow {
    pub id: i64,
    pub employee_id: i64,
    pub employee_name: Option<String>,
    pub work_date: String,
    pub hours: String,
    pub description: String,
    pub status: String,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub sent_at: Option<String>,
    pub resolved_at: Option<String>,
    pub task_external_id: Option<String>,
    pub task_title: Option<String>,
}

#[derive(Serialize)]
pub struct EmployeeOption {
    pub id: i64,
    pub name: String,
}

/// Queue a worklog for the signed-in employee. The task is identified by its TaskMgr external id;
/// a repeated submission is reported as a flash, never as an error, and never writes a second row.
pub async fn store(
    user: Authenticated<User>,
    taskmgr: Section<TaskMgr>,
    Params(external_id): Params<String>,
    form: Valid<WorklogInput>,
) -> laravel::Result<Redirect> {
    let known_task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(&external_id))
        .first()
        .await?
        .is_some();
    if !known_task {
        return Err(laravel::abort(404));
    }

    let description = form.description.trim().to_string();
    let key = idempotency_key_for(user.id as i64, &external_id, form.work_date, &form.hours, &description);
    let duplicate = WorklogEntry::query()
        .filter(WorklogEntry::idempotency_key.eq(&key))
        .first()
        .await?
        .is_some();

    queue_entry(
        &user,
        &taskmgr,
        &external_id,
        form.work_date,
        form.hours.clone(),
        &description,
    )
    .await?;

    let message = if duplicate {
        "Worklog ini sudah pernah dicatat, jadi tidak dikirim dua kali."
    } else {
        "Worklog masuk antrean. Status kirimnya bisa dipantau di halaman Worklog."
    };

    Ok(Redirect::back().with("success", message))
}

/// The signed-in employee's entries; a Lead sees their team by default (`?scope=all` = everyone) and
/// may filter by employee.
pub async fn index(user: Authenticated<User>, Query(scope): Query<WorklogScope>) -> laravel::Result<Page> {
    let team = can_view_team(&user).await?;
    let viewer = team::scope_view(&user, scope.scope.as_deref()).await?;
    let employee_filter = if team {
        // Lead: optional filter by employee; None = the whole current scope.
        scope.employee
    } else if let Some(requested) = scope.employee {
        // Member asking for another employee's entries answers 404.
        if requested != user.id as i64 {
            return Err(laravel::abort(404));
        }
        Some(user.id as i64)
    } else {
        // Member: only their own entries.
        Some(user.id as i64)
    };
    let status_filter = status_filter(scope.status.as_deref());

    let entries = entry_rows(
        employee_filter,
        viewer.visible.as_deref(),
        status_filter.as_deref(),
        PAGE_ENTRIES,
    )
    .await?;
    let employees = if team {
        employee_options(viewer.visible.as_deref()).await?
    } else {
        Vec::new()
    };
    let session_ready = session_ready(&user).await?;

    head::merge(Head::new().title("Worklog"));

    Ok(inertia::render(
        "Worklogs/Index",
        props! {
            entries,
            employee_id => employee_filter.unwrap_or(user.id as i64),
            can_view_team => team,
            scope => viewer.name,
            team_size => viewer.team_size,
            employees,
            status_filter => status_filter.unwrap_or_default(),
            session_ready,
            statuses => STATUSES.to_vec(),
        },
    ))
}

/// Resolve an entry the owner flagged: TaskMgr already had the worklog, or it is resent.
pub async fn resolve(
    user: Authenticated<User>,
    mut entry: WorklogEntry,
    form: Valid<ResolveInput>,
) -> laravel::Result<Redirect> {
    user.authorize(WorklogEntryPolicy::resolve, &entry).await?;

    if form.resolution == "already_exists" {
        update!(entry {
            status: ALREADY_EXISTS.to_string(),
            resolved_by_employee_id: Some(user.id as i64),
            resolved_at: Some(laravel::now().timestamp()),
            last_error: None,
        })
        .await?;

        return Ok(Redirect::back().with("success", "Worklog ditandai sudah ada di TaskMgr."));
    }

    if !matches!(entry.status.as_str(), NEEDS_CHECK | QUEUED) {
        invalid!(resolution => "Hanya worklog yang menunggu atau perlu dicek bisa dikirim ulang.");
    }

    update!(entry {
        status: QUEUED.to_string(),
        last_error: None,
    })
    .await?;
    SendWorklogJob { entry_id: entry.id }.dispatch().await?;

    // The send runs with the owner's TaskMgr session. When a Lead resends a teammate's entry and
    // that session is gone, the entry waits in the queue and is flushed at the owner's next login.
    let message = if entry.employee_id != user.id as i64 && !owner_session_ready(entry.employee_id).await? {
        "Worklog masuk antrean. Pemiliknya belum punya sesi TaskMgr aktif, jadi akan terkirim saat ia login berikutnya."
    } else {
        "Worklog dikirim ulang ke TaskMgr."
    };

    Ok(Redirect::back().with("success", message))
}

/// Re-dispatch the signed-in employee's queued entries after a re-login or a manual retry.
pub async fn flush(user: Authenticated<User>) -> laravel::Result<Redirect> {
    let count = flush_queued(user.id as i64).await?;

    let message = match count {
        0 => "Tidak ada worklog yang menunggu pengiriman.".to_string(),
        count => format!("{count} worklog masuk antrean pengiriman."),
    };

    Ok(Redirect::back().with("success", message))
}

/// Whether the viewer still holds a TaskMgr web session, which decides if sending is possible.
pub async fn session_ready(user: &User) -> laravel::Result<bool> {
    owner_session_ready(user.id as i64).await
}

async fn owner_session_ready(employee_id: i64) -> laravel::Result<bool> {
    Ok(load_web_session(employee_id).await?.is_some())
}

/// The viewer's own recent entries, used by the task detail panel to show what was already logged.
pub async fn recent_entries(user: &User) -> laravel::Result<Vec<WorklogRow>> {
    let entries = WorklogEntry::query()
        .filter(WorklogEntry::employee_id.eq(user.id as i64))
        .order_by(WorklogEntry::work_date.desc())
        .order_by(WorklogEntry::id.desc())
        .limit(TASK_PAGE_ENTRIES)
        .get()
        .await?;

    rows_with_tasks(entries).await
}

async fn entry_rows(
    employee_id: Option<i64>,
    employee_ids: Option<&[i64]>,
    status: Option<&str>,
    limit: u64,
) -> laravel::Result<Vec<WorklogRow>> {
    let mut query = WorklogEntry::query();
    if let Some(employee_id) = employee_id {
        query = query.filter(WorklogEntry::employee_id.eq(employee_id));
    }
    if let Some(ids) = employee_ids {
        query = query.filter(WorklogEntry::employee_id.is_in(ids.to_vec()));
    }
    if let Some(status) = status {
        query = query.filter(WorklogEntry::status.eq(status));
    }

    let entries = query
        .order_by(WorklogEntry::work_date.desc())
        .order_by(WorklogEntry::id.desc())
        .limit(limit)
        .get()
        .await?;

    rows_with_tasks(entries).await
}

/// Task titles come from the local mirror at render time, never from a column on the entry.
async fn rows_with_tasks(entries: Vec<WorklogEntry>) -> laravel::Result<Vec<WorklogRow>> {
    let ids: Vec<i64> = entries.iter().map(|entry| entry.id).collect();
    let references = task_references(&ids).await?;
    let titles = task_titles(&references).await?;

    // Collect unique employee IDs
    let employee_ids: Vec<i64> = entries.iter().map(|e| e.employee_id).collect();
    let unique_employee_ids: Vec<i64> = employee_ids
        .into_iter()
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    let employee_names = employee_names(&unique_employee_ids).await?;

    Ok(entries
        .into_iter()
        .map(|entry| {
            let task_external_id = references.get(&entry.id).cloned();
            let task_title = task_external_id
                .as_ref()
                .and_then(|external_id| titles.get(external_id).cloned());

            WorklogRow {
                id: entry.id,
                employee_id: entry.employee_id,
                employee_name: employee_names.get(&entry.employee_id).cloned(),
                work_date: entry.work_date.to_string(),
                hours: entry.hours.normalized().to_string(),
                description: entry.description,
                status: entry.status,
                attempts: entry.attempts,
                last_error: entry.last_error,
                sent_at: entry.sent_at.map(timestamp_text),
                resolved_at: entry.resolved_at.map(timestamp_text),
                task_external_id,
                task_title,
            }
        })
        .collect())
}

async fn task_references(entry_ids: &[i64]) -> laravel::Result<HashMap<i64, String>> {
    if entry_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let references = ExternalRef::query()
        .filter(ExternalRef::entity_type.eq("worklog_entry"))
        .filter(ExternalRef::system.eq("taskmgr"))
        .filter(ExternalRef::entity_id.is_in(entry_ids.to_vec()))
        .get()
        .await?;

    Ok(references
        .into_iter()
        .map(|reference| (reference.entity_id, reference.external_id))
        .collect())
}

async fn task_titles(references: &HashMap<i64, String>) -> laravel::Result<HashMap<String, String>> {
    let external_ids: Vec<String> = references.values().cloned().collect();
    if external_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let tasks = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.is_in(external_ids))
        .get()
        .await?;

    Ok(tasks.into_iter().map(|task| (task.external_id, task.title)).collect())
}

fn timestamp_text(timestamp: laravel::time::Timestamp) -> String {
    timestamp.format("%Y-%m-%d %H:%M")
}

async fn can_view_team(user: &User) -> laravel::Result<bool> {
    Ok(user.can(permission_to("team.view"), ()).await.unwrap_or(false))
}

/// Query filters stay lenient: an unknown status falls back to showing every status.
fn status_filter(status: Option<&str>) -> Option<String> {
    match status.map(str::trim).filter(|status| !status.is_empty()) {
        Some(status) if STATUSES.contains(&status) => Some(status.to_string()),
        _ => None,
    }
}

async fn employee_options(visible: Option<&[i64]>) -> laravel::Result<Vec<EmployeeOption>> {
    let mut query = User::query().order_by(User::name).order_by(User::id);
    if let Some(ids) = visible {
        query = query.filter(User::id.is_in(ids.iter().map(|id| *id as u64).collect::<Vec<u64>>()));
    }
    let users = query.get().await?;

    Ok(users
        .into_iter()
        .map(|user| EmployeeOption {
            id: user.id as i64,
            name: user.name,
        })
        .collect())
}

async fn employee_names(ids: &[i64]) -> laravel::Result<HashMap<i64, String>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let users = User::query()
        .filter(User::id.is_in(ids.iter().map(|id| *id as u64).collect::<Vec<u64>>()))
        .get()
        .await?;

    Ok(users.into_iter().map(|user| (user.id as i64, user.name)).collect())
}

/// Re-dispatch an employee's queue right after a successful login, so entries written while TaskMgr
/// was down go out without the user doing anything. Failures are logged, never fatal to the login.
pub async fn flush_after_login(employee_id: i64) {
    match flush_queued(employee_id).await {
        Ok(0) => {}
        Ok(count) => tracing::info!(employee_id, count, "Queued worklogs dispatched after login"),
        Err(error) => tracing::warn!(%error, employee_id, "Worklog flush after login failed"),
    }
}

/// Total hours logged today by the signed-in employee.
pub async fn today_total(user: Authenticated<User>) -> laravel::Result<Json<serde_json::Value>> {
    let today = laravel::time::today();
    let total: f64 = WorklogEntry::query()
        .filter(WorklogEntry::employee_id.eq(user.id as i64))
        .filter(WorklogEntry::work_date.eq(today))
        .filter(WorklogEntry::status.ne("cancelled"))
        .sum(WorklogEntry::hours)
        .await?
        .unwrap_or(0.0);

    Ok(Json(json!({
        "total_hours": total,
        "date": today.to_string(),
    })))
}

/// Show the edit form for an entry the signed-in employee wrote.
pub async fn edit(user: Authenticated<User>, entry: WorklogEntry) -> laravel::Result<Page> {
    user.authorize(WorklogEntryPolicy::update, &entry).await?;

    head::merge(Head::new().title("Edit Worklog"));

    Ok(inertia::render(
        "Worklogs/Edit",
        props! {
            entry => json!({
                "id": entry.id,
                "work_date": entry.work_date.to_string(),
                "hours": entry.hours.normalized().to_string(),
                "description": entry.description,
                "status": entry.status,
                "attempts": entry.attempts,
                "last_error": entry.last_error,
                "sent_at": entry.sent_at.map(timestamp_text),
            }),
        },
    ))
}

/// Update date, hours and description; a sent entry is pushed to TaskMgr as an edit.
pub async fn update(
    user: Authenticated<User>,
    taskmgr: Section<TaskMgr>,
    entry: WorklogEntry,
    Valid(form): Valid<WorklogInput>,
) -> laravel::Result<Redirect> {
    user.authorize(WorklogEntryPolicy::update, &entry).await?;

    let changes = WorklogChanges {
        work_date: form.work_date,
        hours: form.hours,
        description: form.description.trim().to_string(),
    };
    let entry = update_entry(entry, &taskmgr, &TaskMgrWeb, changes).await?;

    let message = match entry.status.as_str() {
        SENT => "Worklog diperbarui di TaskMgr.",
        NEEDS_CHECK => "Worklog diperbarui, tetapi TaskMgr belum bisa memastikannya; cek statusnya di halaman Worklog.",
        _ => "Worklog diperbarui; perubahan dikirim ke TaskMgr saat sambungan tersedia.",
    };

    Ok(Redirect::to("/worklogs").with("success", message))
}
