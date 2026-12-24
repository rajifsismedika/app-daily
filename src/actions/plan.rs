use crate::actions::periods::ensure_date_open;
use crate::models::{
    AuditEvent, ExternalRef, PlanItem, TaskCache, User,
    plan_item::{OPEN_STATUSES, ORIGINS, PRIORITIES, STATUSES},
};
use laravel::Result;
use laravel::time::{Dates, Span, Timestamp, civil::Date};
use serde::Serialize;

/// Fields a plan row can be created or edited with. Codes are validated here so handlers stay lean.
#[derive(Clone, Debug, Default)]
pub struct PlanFields {
    pub product_code: String,
    pub title: String,
    pub exec_date: Option<Date>,
    pub priority: String,
    pub is_adhoc: bool,
    pub blocker: Option<String>,
    pub status: String,
    pub done_date: Option<Date>,
}

/// Normalize any date to the Monday of its week. The single place weeks are aligned.
pub fn week_start(date: Date) -> Date {
    let offset = i64::from(date.weekday().to_monday_zero_offset());
    date.checked_sub(Span::new().days(offset)).unwrap_or(date)
}

/// Sunday closing the week that starts on `week`.
fn week_end(week: Date) -> Date {
    week.checked_add(Span::new().days(6)).unwrap_or(week)
}

fn day_start(date: Date) -> Result<Timestamp> {
    Ok(format!("{date}T00:00:00Z").parse()?)
}

fn utc_date(timestamp: Timestamp) -> Result<Date> {
    Ok(timestamp.in_tz("UTC")?.date())
}

fn date_cell(date: Date) -> String {
    date.format("%Y-%m-%d")
}

fn optional_date_cell(date: Option<Date>) -> String {
    date.map(date_cell).unwrap_or_default()
}

fn yn(value: bool) -> String {
    if value { "Y" } else { "N" }.to_string()
}

/// TSV cells must never contain a tab or a line break.
fn cell(value: &str) -> String {
    value.replace(['\t', '\n', '\r'], " ")
}

fn optional_cell(value: &Option<String>) -> String {
    value.as_deref().map(cell).unwrap_or_default()
}

fn code(allowed: &[&str], value: &str, field: &str) -> Result<String> {
    if allowed.contains(&value) {
        Ok(value.to_string())
    } else {
        Err(laravel::Error::msg(format!("{field} tidak dikenal: {value}")))
    }
}

/// Create a plan row. The week is normalized, the origin follows `is_adhoc`, and `first_planned`
/// records the first day the work entered a plan.
pub async fn create_item(
    employee_id: i64,
    created_by_employee_id: i64,
    week: Date,
    fields: PlanFields,
) -> Result<PlanItem> {
    let week = week_start(week);
    // A plan week belongs to the month of its Monday, for every plan lock check and for the summary.
    // `backfill_item` and support captures create through here, so they inherit the lock.
    ensure_date_open(week).await?;
    let priority = code(&PRIORITIES, &fields.priority, "priority")?;
    let status = code(&STATUSES, &fields.status, "status")?;
    let origin = if fields.is_adhoc { "adhoc" } else { "planned" };
    let first_planned = fields.exec_date.unwrap_or(week);

    laravel::model::create!(PlanItem {
        week,
        employee_id,
        product_code: fields.product_code,
        title: fields.title,
        exec_date: fields.exec_date,
        priority,
        is_adhoc: fields.is_adhoc,
        carry_over: false,
        first_planned,
        blocker: fields.blocker,
        status,
        done_date: fields.done_date,
        origin: origin.to_string(),
        created_by_employee_id,
        backfilled_at: None::<Timestamp>,
        backfilled_by_employee_id: None::<i64>,
    })
    .await
}

/// Create a plan row for a past week on someone's behalf and stamp it as a backfill. The row follows
/// the same rules as `create_item`, so the week is still normalized and `first_planned` stays history.
pub async fn backfill_item(employee_id: i64, lead_id: i64, week: Date, fields: PlanFields) -> Result<PlanItem> {
    let mut item = create_item(employee_id, lead_id, week, fields).await?;

    laravel::model::update! {
        item {
            backfilled_at: Some(laravel::now().timestamp()),
            backfilled_by_employee_id: Some(lead_id),
        }
    }
    .await?;

    laravel::model::create!(AuditEvent {
        actor_employee_id: lead_id,
        action: "backfill".to_string(),
        target_type: "plan_item".to_string(),
        target_id: item.id,
        before: None,
        after: Some(serde_json::json!({
            "employee_id": employee_id,
            "week": item.week.to_string(),
            "title": item.title.clone(),
        })),
    })
    .await?;

    Ok(item)
}

/// Apply an edit to an existing row. `first_planned` is history, so it is never recomputed here.
pub async fn update_item(item: &mut PlanItem, week: Date, fields: PlanFields) -> Result<()> {
    ensure_date_open(item.week).await?;
    ensure_date_open(week_start(week)).await?;
    let priority = code(&PRIORITIES, &fields.priority, "priority")?;
    let status = code(&STATUSES, &fields.status, "status")?;
    let origin = code(&ORIGINS, &item.origin, "origin")?;

    laravel::model::update! {
        item {
            week: week_start(week),
            product_code: fields.product_code,
            title: fields.title,
            exec_date: fields.exec_date,
            priority,
            is_adhoc: fields.is_adhoc,
            blocker: fields.blocker,
            status,
            done_date: fields.done_date,
            origin,
        }
    }
    .await
}

/// Delete a plan row unless its month is locked.
pub async fn delete_item(item: PlanItem) -> Result<()> {
    ensure_date_open(item.week).await?;
    item.delete().await?;
    Ok(())
}

/// Copy last week's still-open rows into `week`. Rows already present in the target week (same
/// product and title) are skipped, so calling this twice never duplicates a plan.
pub async fn carry_over(week: Date, employee_id: i64) -> Result<Vec<PlanItem>> {
    let target = week_start(week);
    ensure_date_open(target).await?;
    let previous = target.checked_sub(Span::new().days(7))?;

    let sources = PlanItem::query()
        .filter(PlanItem::week.eq(previous))
        .filter(PlanItem::employee_id.eq(employee_id))
        .filter(PlanItem::status.is_in(OPEN_STATUSES))
        .order_by(PlanItem::id)
        .get()
        .await?;

    let mut seen: Vec<(String, String)> = PlanItem::query()
        .filter(PlanItem::week.eq(target))
        .filter(PlanItem::employee_id.eq(employee_id))
        .get()
        .await?
        .into_iter()
        .map(|row| (row.product_code, row.title))
        .collect();

    let mut created = Vec::new();

    for source in sources {
        let source_id = source.id;
        let key = (source.product_code.clone(), source.title.clone());
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);

        // The carried row is re-planned in the new week, so its execution and done dates start empty.
        let carried = 
            laravel::model::create!(PlanItem {
                week: target,
                employee_id,
                product_code: source.product_code,
                title: source.title,
                exec_date: None::<Date>,
                priority: source.priority,
                is_adhoc: source.is_adhoc,
                carry_over: true,
                first_planned: source.first_planned,
                blocker: source.blocker,
                status: source.status,
                done_date: None::<Date>,
                origin: source.origin,
                created_by_employee_id: source.created_by_employee_id,
                backfilled_at: None::<Timestamp>,
                backfilled_by_employee_id: None::<i64>,
            })
            .await?;

        // The carried row stays the same piece of work, so it keeps following the same task.
        for reference in ExternalRef::query()
            .filter(ExternalRef::entity_type.eq("plan_item"))
            .filter(ExternalRef::entity_id.eq(source_id))
            .get()
            .await?
        {
            crate::models::external_ref::link(
                "plan_item",
                carried.id,
                &reference.system,
                &reference.external_id,
                reference.external_url,
                reference.meta,
            )
            .await?;
        }
        created.push(carried);
    }

    Ok(created)
}

/// Work that finished in `week` without ever being planned, read straight from the task mirror.
#[derive(Clone, Debug, Serialize)]
pub struct UnplannedDone {
    pub external_id: String,
    pub title: String,
    pub product_code: String,
    pub done_date: Date,
}

/// Tasks the employee finished inside `week` that no plan row of that week references.
pub async fn unplanned_done(week: Date, employee_id: i64) -> Result<Vec<UnplannedDone>> {
    let target = week_start(week);
    let start = day_start(target)?;
    let end = day_start(week_end(target).checked_add(Span::new().days(1))?)?;

    let Some(taskmgr_user_id) = User::find(employee_id as u64)
        .await?
        .and_then(|user| user.taskmgr_user_id)
    else {
        return Ok(Vec::new());
    };

    let planned_ids: Vec<i64> = PlanItem::query()
        .filter(PlanItem::week.eq(target))
        .filter(PlanItem::employee_id.eq(employee_id))
        .get()
        .await?
        .into_iter()
        .map(|row| row.id)
        .collect();

    let mut referenced: Vec<String> = Vec::new();
    if !planned_ids.is_empty() {
        referenced = ExternalRef::query()
            .filter(ExternalRef::system.eq("taskmgr"))
            .filter(ExternalRef::entity_type.eq("plan_item"))
            .filter(ExternalRef::entity_id.is_in(&planned_ids))
            .get()
            .await?
            .into_iter()
            .map(|row| row.external_id)
            .collect();
    }

    let done = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::taken_by_user_id.eq(taskmgr_user_id.as_str()))
        .filter(TaskCache::dev_done_at.ge(start))
        .filter(TaskCache::dev_done_at.lt(end))
        .order_by(TaskCache::dev_done_at)
        .order_by(TaskCache::id)
        .get()
        .await?;

    done.into_iter()
        .filter(|task| !referenced.contains(&task.external_id))
        .filter_map(|task| {
            let done_at = task.dev_done_at?;
            Some((task, done_at))
        })
        .map(|(task, done_at)| {
            Ok(UnplannedDone {
                external_id: task.external_id,
                title: task.title,
                product_code: task.product_code,
                done_date: utc_date(done_at)?,
            })
        })
        .collect()
}

/// Legacy weekly plan spells these out; the app stores codes (rule 13).
fn priority_label(code: &str) -> &str {
    match code {
        "high" => "High",
        "medium" => "Medium",
        "low" => "Low",
        other => other,
    }
}

fn status_label(code: &str) -> &str {
    match code {
        "not_started" => "Not Started",
        "in_progress" => "In Progress",
        "blocked" => "Blocked",
        "done" => "Done",
        "declined" => "Declined",
        other => other,
    }
}

const WEEKLY_PLAN_HEADER: [&str; 11] = [
    "Project",
    "Task",
    "Execution Date",
    "Priority",
    "Is AdHoc",
    "Carry Over",
    "First Planned",
    "Blocker / Issue",
    "Status",
    "Done Date",
    "PIC",
];

/// Build the legacy weekly plan TSV: `(filename, body)`. Product codes and the PIC are resolved
/// from local tables only; no external call happens while a request is open.
pub async fn weekly_plan_tsv(week: Date, employee_id: i64) -> Result<(String, String)> {
    let target = week_start(week);
    let last_day = week_end(target);
    let pic = User::find(employee_id as u64)
        .await?
        .map(|user| user.name)
        .unwrap_or_default();

    let mut rows = PlanItem::query()
        .filter(PlanItem::week.eq(target))
        .filter(PlanItem::employee_id.eq(employee_id))
        .get()
        .await?;
    // Execution date first, then ID, matching the legacy export order.
    rows.sort_by_key(|row| (row.exec_date.is_none(), row.exec_date, row.id));

    let mut lines = vec![WEEKLY_PLAN_HEADER.join("\t")];

    for row in &rows {
        let done_date = row
            .done_date
            .filter(|date| *date >= target && *date <= last_day)
            .map(date_cell)
            .unwrap_or_default();

        lines.push(
            [
                cell(&row.product_code),
                cell(&row.title),
                optional_date_cell(row.exec_date),
                cell(priority_label(&row.priority)),
                yn(row.is_adhoc),
                yn(row.carry_over),
                date_cell(row.first_planned),
                optional_cell(&row.blocker),
                cell(status_label(&row.status)),
                done_date,
                cell(&pic),
            ]
            .join("\t"),
        );
    }

    for task in unplanned_done(target, employee_id).await? {
        lines.push(
            [
                cell(&task.product_code),
                cell(&task.title),
                String::new(),
                String::new(),
                yn(false),
                yn(false),
                String::new(),
                "Not planned".to_string(),
                "Done".to_string(),
                date_cell(task.done_date),
                cell(&pic),
            ]
            .join("\t"),
        );
    }

    let filename = format!("weekly-plan_{}.tsv", date_cell(target));
    Ok((filename, lines.join("\n")))
}
