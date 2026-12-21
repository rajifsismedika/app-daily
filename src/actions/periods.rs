//! Period (month) summary, CSV/JSON export built from it, and period locking.

use std::collections::BTreeMap;

use crate::actions::team;
use crate::models::note::{NOTE_KINDS, VERIFIED};
use crate::models::worklog_entry::CANCELLED;
use crate::models::{
    ASSESSMENT_DIMENSIONS, Assessment, AuditEvent, Evidence, ExportRun, Note, Period, PlanItem, User, WorklogEntry,
};
use laravel::Result;
use laravel::model::{create, update};
use laravel::numeric::Decimal;
use laravel::time::{Dates, Span, Timestamp, civil::Date};
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::json;

pub const EXPORT_FORMATS: [&str; 2] = ["csv", "json"];

fn user_ids(employee_ids: &[i64]) -> Vec<u64> {
    employee_ids.iter().map(|id| *id as u64).collect()
}

/// Month (`YYYY-MM`) a date belongs to.
pub fn period_of(date: Date) -> String {
    date.format("%Y-%m")
}

/// The month the app is in right now, the default for the page and the export.
pub fn current_period() -> String {
    period_of(laravel::time::today())
}

/// First day of `period`, or a field error when it is not a real `YYYY-MM` month.
pub fn period_start(period: &str) -> Result<Date> {
    let shaped = period.len() == 7 && period.as_bytes()[4] == b'-';
    let start = if shaped {
        format!("{period}-01").parse::<Date>().ok()
    } else {
        None
    };
    match start {
        Some(date) => Ok(date),
        None => {
            invalid!(period => "Periode harus berformat YYYY-MM.");
        }
    }
}

fn period_end(start: Date) -> Result<Date> {
    Ok(start.checked_add(Span::new().months(1))?)
}

/// Reject a write when its month is locked. Every action that writes plan, worklog, note or
/// assessment data calls this first, so a locked month stays untouched.
pub async fn ensure_period_open(period: &str) -> Result<()> {
    let locked = Period::query()
        .filter(Period::period.eq(period))
        .first()
        .await?
        .is_some_and(|row| row.is_locked());

    if locked {
        invalid!(period => format!("Periode {period} sudah dikunci"));
    }
    Ok(())
}

/// Same check for a date: the month holding that date.
pub async fn ensure_date_open(date: Date) -> Result<()> {
    ensure_period_open(&period_of(date)).await
}

async fn find_or_create(period: &str) -> Result<Period> {
    match Period::query().filter(Period::period.eq(period)).first().await? {
        Some(row) => Ok(row),
        None => {
            create!(Period {
                period: period.to_string(),
                locked_at: None::<Timestamp>,
                locked_by_employee_id: None::<i64>,
            })
            .await
        }
    }
}

pub async fn lock_period(period: &str, actor_employee_id: i64) -> Result<Period> {
    period_start(period)?;
    let mut row = find_or_create(period).await?;
    if row.is_locked() {
        invalid!(period => format!("Periode {period} sudah dikunci"));
    }

    update! {
        row {
            locked_at: Some(laravel::now().timestamp()),
            locked_by_employee_id: Some(actor_employee_id),
        }
    }
    .await?;
    log_audit(
        actor_employee_id,
        "lock",
        &row,
        json!({"locked": false}),
        json!({"locked": true}),
    )
    .await?;
    Ok(row)
}

pub async fn unlock_period(period: &str, actor_employee_id: i64) -> Result<Period> {
    period_start(period)?;
    let mut row = find_or_create(period).await?;
    if !row.is_locked() {
        invalid!(period => format!("Periode {period} belum dikunci"));
    }

    update! {
        row {
            locked_at: None::<Timestamp>,
            locked_by_employee_id: None::<i64>,
        }
    }
    .await?;
    log_audit(
        actor_employee_id,
        "unlock",
        &row,
        json!({"locked": true}),
        json!({"locked": false}),
    )
    .await?;
    Ok(row)
}

async fn log_audit(
    actor_employee_id: i64,
    action: &str,
    row: &Period,
    before: serde_json::Value,
    after: serde_json::Value,
) -> Result<()> {
    create!(AuditEvent {
        actor_employee_id,
        action: action.to_string(),
        target_type: "period".to_string(),
        target_id: row.id,
        before: Some(before),
        after: Some(json!({ "period": row.period, "state": after })),
    })
    .await?;
    Ok(())
}

pub async fn is_locked(period: &str) -> Result<bool> {
    Ok(Period::query()
        .filter(Period::period.eq(period))
        .first()
        .await?
        .is_some_and(|row| row.is_locked()))
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PlanCounts {
    pub done: i64,
    pub postponed: i64,
    pub cancelled: i64,
    pub carry_over: i64,
    pub total: i64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Score {
    pub positive: i64,
    pub total: i64,
}

/// One employee's month. Names are resolved at build time; every other value stays a code or number.
#[derive(Clone, Debug, Serialize)]
pub struct EmployeeSummary {
    pub employee_id: i64,
    pub employee: String,
    pub plan: PlanCounts,
    pub worklog_hours: String,
    pub notes: BTreeMap<String, i64>,
    pub assessments: BTreeMap<String, Score>,
}

/// A verified note's evidence, so every counted note can be traced.
#[derive(Clone, Debug, Serialize)]
pub struct EvidenceRef {
    pub note_id: i64,
    pub employee_id: i64,
    pub note_kind: String,
    pub title: String,
    pub evidence_kind: String,
    pub path_or_url: String,
    pub label: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Legend {
    pub key: String,
    pub description: String,
}

impl EmployeeSummary {
    fn columns() -> Vec<(String, String)> {
        let mut columns = vec![
            ("employee_id".to_string(), "Employee id".to_string()),
            ("employee".to_string(), "Employee name".to_string()),
            (
                "plan_done".to_string(),
                "Plan items with status done (plan weeks whose Monday falls in the month)".to_string(),
            ),
            (
                "plan_postponed".to_string(),
                "Plan items with status blocked, counted as postponed".to_string(),
            ),
            (
                "plan_cancelled".to_string(),
                "Plan items with status declined, counted as cancelled".to_string(),
            ),
            (
                "plan_carry_over".to_string(),
                "Plan items flagged carry_over".to_string(),
            ),
            ("plan_total".to_string(), "All plan items of the month".to_string()),
            (
                "worklog_hours".to_string(),
                "Sum of worklog hours by work_date in the month, cancelled entries excluded".to_string(),
            ),
        ];
        for kind in NOTE_KINDS {
            columns.push((
                format!("notes_{kind}"),
                format!("Verified notes of kind {kind} occurring in the month"),
            ));
        }
        for dimension in ASSESSMENT_DIMENSIONS {
            columns.push((
                format!("{dimension}_positive"),
                format!("Positive feedback for {dimension}"),
            ));
            columns.push((format!("{dimension}_total"), format!("Total feedback for {dimension}")));
        }
        columns
    }

    fn cells(&self) -> Vec<String> {
        let mut cells = vec![
            self.employee_id.to_string(),
            self.employee.clone(),
            self.plan.done.to_string(),
            self.plan.postponed.to_string(),
            self.plan.cancelled.to_string(),
            self.plan.carry_over.to_string(),
            self.plan.total.to_string(),
            self.worklog_hours.clone(),
        ];
        for kind in NOTE_KINDS {
            cells.push(self.notes.get(kind).copied().unwrap_or(0).to_string());
        }
        for dimension in ASSESSMENT_DIMENSIONS {
            let score = self.assessments.get(*dimension).cloned().unwrap_or_default();
            cells.push(score.positive.to_string());
            cells.push(score.total.to_string());
        }
        cells
    }
}

fn plan_counts(rows: &[&PlanItem]) -> PlanCounts {
    let mut counts = PlanCounts {
        total: rows.len() as i64,
        ..PlanCounts::default()
    };
    for row in rows {
        match row.status.as_str() {
            "done" => counts.done += 1,
            "blocked" => counts.postponed += 1,
            "declined" => counts.cancelled += 1,
            _ => {}
        }
        if row.carry_over {
            counts.carry_over += 1;
        }
    }
    counts
}

/// One row per employee for `period`, ordered by name then id. `employee_ids` narrows the rows to the
/// viewer's scope; `None` means every staff member. Feeds the page, the CSV and the JSON.
pub async fn period_summary(period: &str, employee_ids: Option<&[i64]>) -> Result<Vec<EmployeeSummary>> {
    let start = period_start(period)?;
    let end = period_end(start)?;

    let mut users_query = User::query().order_by(User::name).order_by(User::id);
    if let Some(ids) = employee_ids {
        users_query = users_query.filter(User::id.is_in(user_ids(ids)));
    }
    let users = users_query.get().await?;
    let plans = PlanItem::query()
        .filter(PlanItem::week.ge(start))
        .filter(PlanItem::week.lt(end))
        .get()
        .await?;
    let worklogs = WorklogEntry::query()
        .filter(WorklogEntry::work_date.ge(start))
        .filter(WorklogEntry::work_date.lt(end))
        .filter(WorklogEntry::status.ne(CANCELLED))
        .get()
        .await?;
    let notes = verified_notes(start, end, employee_ids).await?;
    let assessments = Assessment::query().filter(Assessment::period.eq(period)).get().await?;

    Ok(users
        .into_iter()
        .map(|user| {
            let id = user.id as i64;
            let own_plans: Vec<&PlanItem> = plans.iter().filter(|row| row.employee_id == id).collect();
            let hours = worklogs
                .iter()
                .filter(|row| row.employee_id == id)
                .fold("0.00".parse::<Decimal>().expect("zero decimal"), |sum, row| {
                    sum + &row.hours
                });

            let mut note_counts: BTreeMap<String, i64> = NOTE_KINDS.iter().map(|kind| (kind.to_string(), 0)).collect();
            for note in notes.iter().filter(|note| note.employee_id == id) {
                *note_counts.entry(note.kind.clone()).or_insert(0) += 1;
            }

            let mut scores: BTreeMap<String, Score> = BTreeMap::new();
            for dimension in ASSESSMENT_DIMENSIONS {
                scores.insert(dimension.to_string(), Score::default());
            }
            for row in assessments.iter().filter(|row| row.employee_id == id) {
                let score = scores.entry(row.dimension.clone()).or_default();
                score.positive += row.positive_feedback;
                score.total += row.total_feedback;
            }

            EmployeeSummary {
                employee_id: id,
                employee: user.name,
                plan: plan_counts(&own_plans),
                worklog_hours: hours.to_string(),
                notes: note_counts,
                assessments: scores,
            }
        })
        .collect())
}

async fn verified_notes(start: Date, end: Date, employee_ids: Option<&[i64]>) -> Result<Vec<Note>> {
    let mut query = Note::query()
        .filter(Note::status.eq(VERIFIED))
        .filter(Note::occurred_at.ge(start))
        .filter(Note::occurred_at.lt(end));
    if let Some(ids) = employee_ids {
        query = query.filter(Note::employee_id.is_in(ids.to_vec()));
    }
    query.order_by(Note::id).get().await
}

/// Evidence of the month's verified notes, ordered by note then evidence id.
pub async fn evidence_index(period: &str, employee_ids: Option<&[i64]>) -> Result<Vec<EvidenceRef>> {
    let start = period_start(period)?;
    let notes = verified_notes(start, period_end(start)?, employee_ids).await?;
    let ids: Vec<i64> = notes.iter().map(|note| note.id).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let evidences = Evidence::query()
        .filter(Evidence::note_id.is_in(&ids))
        .order_by(Evidence::note_id)
        .order_by(Evidence::id)
        .get()
        .await?;

    Ok(evidences
        .into_iter()
        .filter_map(|evidence| {
            let note = notes.iter().find(|note| note.id == evidence.note_id)?;
            Some(EvidenceRef {
                note_id: note.id,
                employee_id: note.employee_id,
                note_kind: note.kind.clone(),
                title: note.title.clone(),
                evidence_kind: evidence.kind,
                path_or_url: evidence.path_or_url,
                label: evidence.label,
            })
        })
        .collect())
}

pub fn legend() -> Vec<Legend> {
    EmployeeSummary::columns()
        .into_iter()
        .map(|(key, description)| Legend { key, description })
        .collect()
}

/// Quote a field per RFC 4180 when it holds a comma, quote or line break.
fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn csv_line(cells: &[String]) -> String {
    cells.iter().map(|cell| csv_field(cell)).collect::<Vec<_>>().join(",")
}

/// `(filename, body)` for the period CSV: summary, then evidence index, then column legend.
pub async fn period_csv(period: &str, employee_ids: Option<&[i64]>) -> Result<(String, String)> {
    let summary = period_summary(period, employee_ids).await?;
    let evidence = evidence_index(period, employee_ids).await?;

    let header: Vec<String> = EmployeeSummary::columns().into_iter().map(|(key, _)| key).collect();
    let mut lines = vec![csv_line(&header)];
    lines.extend(summary.iter().map(|row| csv_line(&row.cells())));

    lines.push(String::new());
    lines.push("evidence_index".to_string());
    lines.push(csv_line(
        &[
            "note_id",
            "employee_id",
            "note_kind",
            "title",
            "evidence_kind",
            "path_or_url",
            "label",
        ]
        .map(String::from),
    ));
    for item in &evidence {
        lines.push(csv_line(&[
            item.note_id.to_string(),
            item.employee_id.to_string(),
            item.note_kind.clone(),
            item.title.clone(),
            item.evidence_kind.clone(),
            item.path_or_url.clone(),
            item.label.clone().unwrap_or_default(),
        ]));
    }

    lines.push(String::new());
    lines.push("legend".to_string());
    lines.push(csv_line(&["key".to_string(), "description".to_string()]));
    for item in legend() {
        lines.push(csv_line(&[item.key, item.description]));
    }

    Ok((format!("kpi-period_{period}.csv"), lines.join("\r\n") + "\r\n"))
}

/// `(filename, body)` for the period JSON. `generated_at` and the scope live only in `meta`.
pub async fn period_json(period: &str, employee_ids: Option<&[i64]>) -> Result<(String, String)> {
    let body = json!({
        "meta": {
            "period": period,
            "scope": team::scope_name(employee_ids),
            "generated_at": laravel::now().timestamp().to_string(),
        },
        "summary": period_summary(period, employee_ids).await?,
        "evidence_index": evidence_index(period, employee_ids).await?,
        "legend": legend(),
    });

    Ok((
        format!("kpi-period_{period}.json"),
        serde_json::to_string_pretty(&body)?,
    ))
}

/// Build the export, record the run, and return `(filename, content_type, body)`.
pub async fn export_period(
    period: &str,
    format: &str,
    employee_ids: Option<&[i64]>,
    actor_employee_id: i64,
) -> Result<(String, &'static str, String)> {
    let (filename, content_type, body) = match format {
        "csv" => {
            let (name, body) = period_csv(period, employee_ids).await?;
            (name, "text/csv; charset=utf-8", body)
        }
        "json" => {
            let (name, body) = period_json(period, employee_ids).await?;
            (name, "application/json", body)
        }
        _ => {
            invalid!(format => "Format harus csv atau json.");
        }
    };

    create!(ExportRun {
        kind: "period".to_string(),
        period: period.to_string(),
        format: format.to_string(),
        scope: Some(team::scope_name(employee_ids).to_string()),
        path: None::<String>,
        created_by_employee_id: actor_employee_id,
    })
    .await?;

    Ok((filename, content_type, body))
}

pub async fn recent_exports(limit: u64) -> Result<Vec<ExportRun>> {
    ExportRun::query()
        .filter(ExportRun::kind.eq("period"))
        .order_by(ExportRun::id.desc())
        .limit(limit)
        .get()
        .await
}
