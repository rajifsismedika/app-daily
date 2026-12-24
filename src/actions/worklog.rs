use laravel::cache;
use laravel::crypt;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::queue::job;
use laravel::time::{Timestamp, ToSpan, civil::Date};
use laravel::validation::invalid;
use laravel::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::actions::periods::ensure_date_open;
use crate::config::services::TaskMgr;
use crate::integration::taskmgr::{TaskMgrWeb, WorklogGateway, WorklogOutcome, WorklogSubmission};
use crate::models::{
    AuditEvent, IntegrationOutbox, NEEDS_CHECK, QUEUED, SENDING, SENT, TaskCache, User, WorklogEntry, link,
};

const WEB_SESSION_KEY_PREFIX: &str = "taskmgr:web_session:";
const WEB_SESSION_TTL_HOURS: i64 = 24;

/// Cache key for a user's TaskMgr web session.
fn web_session_key(user_id: i64) -> String {
    format!("{WEB_SESSION_KEY_PREFIX}{user_id}")
}

/// Store an encrypted TaskMgr web session for a user.
pub async fn store_web_session(user_id: i64, session: &crate::integration::taskmgr::WebSession) -> Result<()> {
    let plaintext = serde_json::to_string(session)?;
    let encrypted = crypt::encrypt_string(&plaintext)?;
    cache::put(&web_session_key(user_id), &encrypted, WEB_SESSION_TTL_HOURS.hours()).await?;
    Ok(())
}

/// Load and decrypt a user's TaskMgr web session.
pub async fn load_web_session(user_id: i64) -> Result<Option<crate::integration::taskmgr::WebSession>> {
    let Some(encrypted) = cache::get::<String>(&web_session_key(user_id)).await? else {
        return Ok(None);
    };
    let plaintext = crypt::decrypt_string(&encrypted)?;
    let session = serde_json::from_str(&plaintext)?;
    Ok(Some(session))
}

/// Forget a user's TaskMgr web session.
pub async fn forget_web_session(user_id: i64) -> Result<()> {
    cache::forget(&web_session_key(user_id)).await?;
    Ok(())
}

/// Compute a stable FNV-1a 64-bit hash for the idempotency key.
fn fnv1a_64(data: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Normalize whitespace and case for description comparison.
fn normalize_description(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Compute the idempotency key for a worklog entry.
/// Hash(employee_id | task_external_id | work_date (YYYY-MM-DD) | hours (normalized) | description (normalized)).
fn compute_idempotency_key(
    employee_id: i64,
    task_external_id: &str,
    work_date: Date,
    hours: &laravel::numeric::Decimal,
    description: &str,
) -> String {
    let hour_str = hours.normalized().to_string();
    let date_str = work_date.format("%Y-%m-%d");
    let desc = normalize_description(description);
    let input = format!(
        "{}|{}|{}|{}|{}",
        employee_id, task_external_id, date_str, hour_str, desc
    );
    format!("{:016x}", fnv1a_64(input.as_bytes()))
}

/// The key a submission will get, so a handler can tell a duplicate from a fresh entry without
/// re-deriving the hash itself.
pub fn idempotency_key_for(
    employee_id: i64,
    task_external_id: &str,
    work_date: Date,
    hours: &laravel::numeric::Decimal,
    description: &str,
) -> String {
    compute_idempotency_key(employee_id, task_external_id, work_date, hours, description)
}

/// Change the description of a queued entry. The idempotency key is re-derived from the new text
/// (the same rule `queue_entry` uses), so an identical later submission still dedups; a clash with
/// another entry is reported on `description`. The entry's pending outbox payload follows along, so
/// the queued row and the payload TaskMgr receives tell the same story.
pub async fn update_description(mut entry: WorklogEntry, description: &str) -> Result<WorklogEntry> {
    let task_external_id = crate::models::external_ref::ref_of("worklog_entry", entry.id, "taskmgr")
        .await?
        .map(|reference| reference.external_id)
        .ok_or_else(|| Error::msg("Worklog tidak punya rujukan task TaskMgr"))?;

    let key = idempotency_key_for(entry.employee_id, &task_external_id, entry.work_date, &entry.hours, description);
    let duplicate = WorklogEntry::query()
        .filter(WorklogEntry::idempotency_key.eq(&key))
        .filter(WorklogEntry::id.ne(entry.id))
        .first()
        .await?;
    if let Some(other) = duplicate {
        invalid!(description => format!("Worklog dengan uraian yang sama sudah ada (status {}).", other.status));
    }

    update!(entry {
        description: description.to_string(),
        idempotency_key: key,
    })
    .await?;

    let pending = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq("worklog_entry"))
        .filter(IntegrationOutbox::entity_id.eq(entry.id))
        .filter(IntegrationOutbox::status.eq("pending"))
        .order_by(IntegrationOutbox::id.desc())
        .first()
        .await?;
    if let Some(mut outbox) = pending {
        let mut payload = outbox.payload.clone();
        payload["description"] = serde_json::json!(description);
        update!(outbox { payload }).await?;
    }

    Ok(entry)
}

/// Queue a worklog for delivery to TaskMgr.
/// Returns the existing entry if the idempotency key already exists.
pub async fn queue_entry(
    user: &User,
    taskmgr: &TaskMgr,
    task_external_id: &str,
    work_date: Date,
    hours: laravel::numeric::Decimal,
    description: &str,
) -> Result<WorklogEntry> {
    ensure_date_open(work_date).await?;
    let employee_id: i64 = user.id.try_into().expect("user id fits in i64");
    let idempotency_key = compute_idempotency_key(employee_id, task_external_id, work_date, &hours, description);

    // Check for existing entry with the same idempotency key.
    if let Some(existing) = WorklogEntry::query()
        .filter(WorklogEntry::idempotency_key.eq(&idempotency_key))
        .first()
        .await?
    {
        return Ok(existing);
    }

    // Capture base_url for the transaction closure.
    let base_url = taskmgr.base_url.clone();

    // Insert entry + outbox + external ref in a single transaction.
    let entry = db::transaction(async move |_tx| {
        // Create the worklog entry.
        let entry = create!(WorklogEntry {
            employee_id,
            work_date,
            hours: hours.clone(),
            description: description.to_string(),
            idempotency_key: idempotency_key.clone(),
            status: QUEUED.to_string(),
            attempts: 0,
            last_error: None,
            sent_at: None,
            resolved_by_employee_id: None,
            resolved_at: None,
            backfilled_at: None::<Timestamp>,
            backfilled_by_employee_id: None::<i64>,
        })
        .await?;

        // Create the outbox row.
        create!(IntegrationOutbox {
            system: "taskmgr".to_string(),
            event_type: "worklog.sent".to_string(),
            entity_type: "worklog_entry".to_string(),
            entity_id: entry.id,
            payload: serde_json::json!({
                "entry_id": entry.id,
                "employee_id": employee_id,
                "task_external_id": task_external_id,
                "description": description,
                "work_date": work_date.format("%Y-%m-%d"),
                "hours": hours.normalized().to_string(),
            }),
            status: "pending".to_string(),
            attempts: 0,
            last_error: None,
            next_attempt_at: None,
            sent_at: None,
        })
        .await?;

        // Link the task reference in external_refs.
        let _ = link(
            "worklog_entry",
            entry.id,
            "taskmgr",
            task_external_id,
            Some(format!("{}/tasks/{}", base_url, task_external_id)),
            None,
        )
        .await?;

        // Dispatch the delivery job.
        SendWorklogJob { entry_id: entry.id }.dispatch().await?;

        Ok::<_, Error>(entry)
    })
    .await?;

    Ok(entry)
}

/// Queue a worklog for another employee on a past date and stamp it as a backfill, so the row never
/// passes for something logged when the work happened. An entry that already exists keeps its
/// original history untouched. Returns the entry and whether it was newly queued.
pub async fn backfill_entry(
    employee: &User,
    taskmgr: &TaskMgr,
    task_external_id: &str,
    work_date: Date,
    hours: laravel::numeric::Decimal,
    description: &str,
    lead_id: i64,
) -> Result<(WorklogEntry, bool)> {
    if work_date > laravel::time::today() {
        invalid!(work_date => "Tanggal backfill harus hari ini atau sebelumnya.");
    }
    ensure_date_open(work_date).await?;

    let known_task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(task_external_id))
        .first()
        .await?
        .is_some();
    if !known_task {
        return Err(laravel::abort(404));
    }

    let employee_id: i64 = employee.id.try_into().expect("user id fits in i64");
    let key = idempotency_key_for(employee_id, task_external_id, work_date, &hours, description);
    let already_logged = WorklogEntry::query()
        .filter(WorklogEntry::idempotency_key.eq(&key))
        .first()
        .await?
        .is_some();

    let mut entry = queue_entry(employee, taskmgr, task_external_id, work_date, hours, description).await?;
    if already_logged {
        return Ok((entry, false));
    }

    update!(entry {
        backfilled_at: Some(laravel::now().timestamp()),
        backfilled_by_employee_id: Some(lead_id),
    })
    .await?;

    create!(AuditEvent {
        actor_employee_id: lead_id,
        action: "backfill".to_string(),
        target_type: "worklog_entry".to_string(),
        target_id: entry.id,
        before: None,
        after: Some(serde_json::json!({
            "employee_id": employee_id,
            "task_external_id": task_external_id,
            "work_date": work_date.format("%Y-%m-%d"),
            "hours": entry.hours.normalized().to_string(),
        })),
    })
    .await?;

    Ok((entry, true))
}

/// Entries a flush dispatches per call, so a login or a button press never fans out unbounded work.
const FLUSH_BATCH: u64 = 20;

/// Re-dispatch an employee's queued entries, oldest first, and report how many went to the queue.
/// The entries stay queued until TaskMgr gives a final answer, so a flush is always safe to repeat.
pub async fn flush_queued(employee_id: i64) -> Result<usize> {
    let entries = WorklogEntry::query()
        .filter(WorklogEntry::employee_id.eq(employee_id))
        .filter(WorklogEntry::status.eq(QUEUED))
        .order_by(WorklogEntry::work_date)
        .order_by(WorklogEntry::id)
        .limit(FLUSH_BATCH)
        .get()
        .await?;

    let count = entries.len();
    for entry in entries {
        SendWorklogJob { entry_id: entry.id }.dispatch().await?;
    }

    Ok(count)
}

/// Job to deliver one queued worklog to TaskMgr.
#[derive(Debug, Serialize, Deserialize, laravel::queue::Queueable)]
pub struct SendWorklogJob {
    pub entry_id: i64,
}

#[job(queue = "sync", tries = 3, backoff = [30.seconds(), 2.minutes(), 10.minutes()], timeout = 2.minutes())]
impl SendWorklogJob {
    async fn handle(self, taskmgr: laravel::config::Section<TaskMgr>) -> Result<()> {
        deliver_worklog(self.entry_id, &taskmgr, &TaskMgrWeb).await
    }
}

/// Deliver a queued worklog to TaskMgr using the provided gateway.
/// Public for direct testing without a queue worker.
pub async fn deliver_worklog<G: WorklogGateway>(entry_id: i64, taskmgr: &TaskMgr, gateway: &G) -> Result<()> {
    let Some(mut entry) = WorklogEntry::find(entry_id).await? else {
        return Err(Error::msg("Worklog entry not found"));
    };

    // Skip if already resolved.
    if entry.status != QUEUED {
        return Ok(());
    }

    // Find the linked task external id.
    let task_external_id = match crate::models::external_ref::ref_of("worklog_entry", entry.id, "taskmgr").await? {
        Some(r) => r.external_id,
        None => {
            // No task reference — cannot deliver.
            let msg = "Worklog entry has no TaskMgr task reference";
            update!(entry {
                status: NEEDS_CHECK.to_string(),
                last_error: Some(msg.to_string()),
            })
            .await?;
            return Ok(());
        }
    };

    // Load the outbox row for this entry.
    let mut outbox = match IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq("worklog_entry"))
        .filter(IntegrationOutbox::entity_id.eq(entry.id))
        .order_by(IntegrationOutbox::id.desc())
        .first()
        .await?
    {
        Some(o) => o,
        None => {
            // Should not happen if created via queue_entry, but guard anyway.
            return Err(Error::msg("Outbox row not found"));
        }
    };

    // Load the owner's web session.
    let session = match load_web_session(entry.employee_id).await? {
        Some(s) => s,
        None => {
            // No session cached = treat as expired.
            let msg = "Sesi TaskMgr kedaluwarsa atau tidak ditemukan. Silakan login ulang.";
            update!(entry {
                last_error: Some(msg.to_string()),
            })
            .await?;
            // Keep outbox pending with the error.
            update!(outbox {
                status: "pending".to_string(),
                last_error: Some(msg.to_string()),
                next_attempt_at: None,
            })
            .await?;
            return Ok(());
        }
    };

    // Mark sending and increment attempts.
    let attempts = entry.attempts + 1;
    update!(entry {
        status: SENDING.to_string(),
        attempts,
    })
    .await?;
    update!(outbox {
        status: "sending".to_string(),
        attempts,
    })
    .await?;

    // Submit the worklog.
    let submission = WorklogSubmission {
        task_external_id,
        description: entry.description.clone(),
        work_date: entry.work_date.format("%Y-%m-%d"),
        hours: entry.hours.normalized().to_string(),
    };

    let outcome = gateway.post_worklog(&taskmgr.base_url, &session, &submission).await;

    match outcome {
        WorklogOutcome::Sent => {
            update!(entry {
                status: SENT.to_string(),
                sent_at: Some(laravel::now().timestamp()),
                last_error: None,
            })
            .await?;
            update!(outbox {
                status: "sent".to_string(),
                sent_at: Some(laravel::now().timestamp()),
                last_error: None,
                next_attempt_at: None,
            })
            .await?;
            Ok(())
        }
        WorklogOutcome::SessionExpired => {
            // Entry stays queued with attempts unchanged; outbox pending with error.
            let msg = "Sesi TaskMgr kedaluwarsa. Silakan login ulang.";
            update!(entry {
                status: QUEUED.to_string(),
                attempts: entry.attempts - 1, // keep attempts unchanged
                last_error: Some(msg.to_string()),
            })
            .await?;
            update!(outbox {
                status: "pending".to_string(),
                attempts: outbox.attempts - 1,
                last_error: Some(msg.to_string()),
                next_attempt_at: None,
            })
            .await?;
            // Forget the expired session so we don't keep retrying it.
            forget_web_session(entry.employee_id).await?;
            Ok(())
        }
        WorklogOutcome::Rejected(msg) => {
            // Rejected is retryable per §4.3 (4xx yang jelas menolak).
            let next_attempt_at = laravel::now()
                .checked_add(backoff_delay(attempts).seconds())
                .ok()
                .map(|ts| ts.timestamp());
            update!(entry {
                status: QUEUED.to_string(),
                last_error: Some(msg.clone()),
            })
            .await?;
            update!(outbox {
                status: "failed".to_string(),
                last_error: Some(msg),
                next_attempt_at,
            })
            .await?;
            Err(Error::msg("TaskMgr rejected worklog"))
        }
        WorklogOutcome::NeedsCheck(msg) => {
            // Timeout/5xx after data may have been sent — no auto-retry.
            update!(entry {
                status: NEEDS_CHECK.to_string(),
                last_error: Some(msg.clone()),
            })
            .await?;
            update!(outbox {
                status: "needs_check".to_string(),
                last_error: Some(msg),
                next_attempt_at: None,
            })
            .await?;
            Ok(())
        }
        WorklogOutcome::Unreachable(msg) => {
            // Connection failure before data sent — retry with backoff.
            let next_attempt_at = laravel::now()
                .checked_add(backoff_delay(attempts).seconds())
                .ok()
                .map(|ts| ts.timestamp());
            update!(entry {
                status: QUEUED.to_string(),
                last_error: Some(msg.clone()),
            })
            .await?;
            update!(outbox {
                status: "failed".to_string(),
                last_error: Some(msg),
                next_attempt_at,
            })
            .await?;
            Err(Error::msg("TaskMgr unreachable"))
        }
    }
}

/// Backoff delays matching the job's backoff attribute: 30s, 2m, 10m.
fn backoff_delay(attempts: i32) -> i64 {
    match attempts {
        1 => 30,
        2 => 120,
        _ => 600,
    }
}
