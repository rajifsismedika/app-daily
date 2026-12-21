//! Beranda dashboard: counts and short lists for the signed-in user, from the local database only.

use crate::actions::cutover::checklist;
use crate::actions::periods::{current_period, is_locked};
use crate::actions::plan::week_start;
use crate::models::note::{DRAFT, REJECTED, SUBMITTED, VERIFIED};
use crate::models::plan_item::OPEN_STATUSES;
use crate::models::worklog_entry::{CANCELLED, NEEDS_CHECK, QUEUED};
use crate::models::{IntegrationOutbox, Note, PlanItem, WorklogEntry};
use laravel::Result;
use laravel::numeric::Decimal;
use laravel::time::{Span, civil::Date};
use serde::Serialize;

const FAILED: &str = "failed";
const UPCOMING_LIMIT: usize = 5;

#[derive(Serialize, Default)]
pub struct PlanSummary {
    pub done: i64,
    pub open: i64,
    pub blocked: i64,
    pub total: i64,
}

#[derive(Serialize)]
pub struct UpcomingItem {
    pub id: i64,
    pub title: String,
    pub product_code: String,
    pub exec_date: Option<Date>,
    pub status: String,
}

#[derive(Serialize, Default)]
pub struct WorklogQueue {
    pub queued: i64,
    pub failed: i64,
    pub needs_check: i64,
}

#[derive(Serialize, Default)]
pub struct NoteCounts {
    pub draft: i64,
    pub submitted: i64,
    pub verified: i64,
    pub rejected: i64,
}

#[derive(Serialize)]
pub struct Attention {
    pub submitted_notes: i64,
    pub needs_check_worklogs: i64,
    pub period: String,
    pub period_locked: bool,
    pub cutover_ready: i64,
    pub cutover_total: i64,
}

#[derive(Serialize)]
pub struct Dashboard {
    pub today: Date,
    pub week: Date,
    pub plan: PlanSummary,
    pub upcoming: Vec<UpcomingItem>,
    pub hours_week: String,
    pub hours_today: String,
    pub worklog_queue: WorklogQueue,
    pub notes: NoteCounts,
    pub attention: Option<Attention>,
}

/// `visible` narrows the Lead's attention card to the employees they monitor; `None` counts all staff.
pub async fn dashboard(employee_id: i64, is_lead: bool, visible: Option<&[i64]>) -> Result<Dashboard> {
    let today = laravel::time::today();
    let week = week_start(today);
    let next_week = week.checked_add(Span::new().days(7)).unwrap_or(week);

    let items = PlanItem::query()
        .filter(PlanItem::employee_id.eq(employee_id))
        .filter(PlanItem::week.eq(week))
        .order_by(PlanItem::id)
        .get()
        .await?;
    let count = |status: &[&str]| items.iter().filter(|row| status.contains(&row.status.as_str())).count() as i64;
    let plan = PlanSummary {
        done: count(&["done"]),
        open: count(&["not_started", "in_progress"]),
        blocked: count(&["blocked"]),
        total: items.len() as i64,
    };

    let mut unfinished: Vec<&PlanItem> = items
        .iter()
        .filter(|row| OPEN_STATUSES.contains(&row.status.as_str()))
        .collect();
    unfinished.sort_by_key(|row| (row.exec_date.is_none(), row.exec_date, row.id));
    let upcoming = unfinished
        .into_iter()
        .take(UPCOMING_LIMIT)
        .map(|row| UpcomingItem {
            id: row.id,
            title: row.title.clone(),
            product_code: row.product_code.clone(),
            exec_date: row.exec_date,
            status: row.status.clone(),
        })
        .collect();

    let worklogs = WorklogEntry::query()
        .filter(WorklogEntry::employee_id.eq(employee_id))
        .filter(WorklogEntry::work_date.ge(week))
        .filter(WorklogEntry::work_date.lt(next_week))
        .filter(WorklogEntry::status.ne(CANCELLED))
        .get()
        .await?;
    let zero = || "0.00".parse::<Decimal>().expect("zero decimal");
    let hours_week = worklogs.iter().fold(zero(), |sum, row| sum + &row.hours);
    let hours_today = worklogs
        .iter()
        .filter(|row| row.work_date == today)
        .fold(zero(), |sum, row| sum + &row.hours);

    let queued = WorklogEntry::query()
        .filter(WorklogEntry::employee_id.eq(employee_id))
        .filter(WorklogEntry::status.eq(QUEUED))
        .get()
        .await?;
    let queued_ids: Vec<i64> = queued.iter().map(|row| row.id).collect();
    // A rejected or unreachable send leaves the entry queued and marks its outbox row failed.
    let failed = if queued_ids.is_empty() {
        0
    } else {
        IntegrationOutbox::query()
            .filter(IntegrationOutbox::entity_type.eq("worklog_entry"))
            .filter(IntegrationOutbox::status.eq(FAILED))
            .filter(IntegrationOutbox::entity_id.is_in(&queued_ids))
            .count()
            .await? as i64
    };
    let worklog_queue = WorklogQueue {
        queued: queued.len() as i64 - failed,
        failed,
        needs_check: WorklogEntry::query()
            .filter(WorklogEntry::employee_id.eq(employee_id))
            .filter(WorklogEntry::status.eq(NEEDS_CHECK))
            .count()
            .await? as i64,
    };

    let mut notes = NoteCounts::default();
    for status in [DRAFT, SUBMITTED, VERIFIED, REJECTED] {
        let n = Note::query()
            .filter(Note::employee_id.eq(employee_id))
            .filter(Note::status.eq(status))
            .count()
            .await? as i64;
        match status {
            DRAFT => notes.draft = n,
            SUBMITTED => notes.submitted = n,
            VERIFIED => notes.verified = n,
            _ => notes.rejected = n,
        }
    }

    let attention = if is_lead { Some(attention(visible).await?) } else { None };

    Ok(Dashboard {
        today,
        week,
        plan,
        upcoming,
        hours_week: hours_week.to_string(),
        hours_today: hours_today.to_string(),
        worklog_queue,
        notes,
        attention,
    })
}

async fn attention(visible: Option<&[i64]>) -> Result<Attention> {
    let period = current_period();
    let items = checklist().await?;

    let mut notes = Note::query().filter(Note::status.eq(SUBMITTED));
    let mut worklogs = WorklogEntry::query().filter(WorklogEntry::status.eq(NEEDS_CHECK));
    if let Some(ids) = visible {
        notes = notes.filter(Note::employee_id.is_in(ids.to_vec()));
        worklogs = worklogs.filter(WorklogEntry::employee_id.is_in(ids.to_vec()));
    }

    Ok(Attention {
        submitted_notes: notes.count().await? as i64,
        needs_check_worklogs: worklogs.count().await? as i64,
        period_locked: is_locked(&period).await?,
        period,
        cutover_ready: items.iter().filter(|item| item.ok).count() as i64,
        cutover_total: items.len() as i64,
    })
}
