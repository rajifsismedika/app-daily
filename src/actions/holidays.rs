//! Public holidays (Master Holiday). Leave requests read them to count working days.

use crate::models::{AuditEvent, Holiday};
use laravel::Result;
use laravel::model::{create, update};
use laravel::time::civil::{Date, date};
use laravel::validation::invalid;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

pub async fn holidays_in(year: i16) -> Result<Vec<Holiday>> {
    Holiday::query()
        .filter(Holiday::date.ge(date(year, 1, 1)))
        .filter(Holiday::date.le(date(year, 12, 31)))
        .order_by(Holiday::date)
        .get()
        .await
}

/// Holidays on or after `from`.
pub async fn holiday_dates(from: Date) -> Result<HashSet<Date>> {
    let rows = Holiday::query().filter(Holiday::date.ge(from)).get().await?;
    Ok(rows.into_iter().map(|holiday| holiday.date).collect())
}

/// Every holiday as ISO date -> name, for the leave form.
pub async fn holiday_names() -> Result<BTreeMap<String, String>> {
    let rows = Holiday::query().get().await?;
    Ok(rows
        .into_iter()
        .map(|holiday| (holiday.date.to_string(), holiday.name))
        .collect())
}

pub async fn add_holiday(actor_id: i64, day: Date, name: &str) -> Result<Holiday> {
    let name = checked_name(day, name, None).await?;
    let holiday = create!(Holiday { date: day, name }).await?;
    log_audit(actor_id, "create", holiday.id, None, Some(snapshot(&holiday))).await?;
    Ok(holiday)
}

pub async fn change_holiday(actor_id: i64, mut holiday: Holiday, day: Date, name: &str) -> Result<Holiday> {
    let name = checked_name(day, name, Some(holiday.id)).await?;
    let before = snapshot(&holiday);
    update! { holiday { date: day, name: name } }.await?;
    log_audit(actor_id, "update", holiday.id, Some(before), Some(snapshot(&holiday))).await?;
    Ok(holiday)
}

pub async fn remove_holiday(actor_id: i64, holiday: Holiday) -> Result<()> {
    let (id, before) = (holiday.id, snapshot(&holiday));
    holiday.delete().await?;
    log_audit(actor_id, "delete", id, Some(before), None).await
}

/// The trimmed name, once `day` is known to be free. `own_id` is the row being changed.
async fn checked_name(day: Date, name: &str, own_id: Option<i64>) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        invalid!(name => "Wajib diisi");
    }
    let taken = Holiday::query().filter(Holiday::date.eq(day)).first().await?;
    if let Some(other) = taken.filter(|other| Some(other.id) != own_id) {
        invalid!(date => format!("Tanggal ini sudah ada: {}", other.name));
    }
    Ok(name.to_string())
}

fn snapshot(holiday: &Holiday) -> Value {
    json!({ "date": holiday.date, "name": holiday.name })
}

async fn log_audit(
    actor_id: i64,
    action: &str,
    target_id: i64,
    before: Option<Value>,
    after: Option<Value>,
) -> Result<()> {
    create!(AuditEvent {
        actor_employee_id: actor_id,
        action: action.to_string(),
        target_type: "holiday".to_string(),
        target_id,
        before,
        after,
    })
    .await?;
    Ok(())
}
