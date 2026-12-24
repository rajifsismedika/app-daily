//! Domain actions for notes (Catatan) and evidences (Bukti).

use crate::actions::periods::ensure_date_open;
use crate::models::evidence::EVIDENCE_KINDS;
use crate::models::note::{DRAFT, REJECTED, SUBMITTED, VERIFIED};
use crate::models::{AuditEvent, Evidence, Note, User};
use laravel::auth::Authorizable;
use laravel::model::{create, update};
use laravel::validation::invalid;
use laravel::{Error, Result};
use serde_json::{Value, json};
use std::collections::HashMap;

/// Kinds of notes allowed.
pub const NOTE_KINDS_LIST: [&str; 5] = [
    "training",
    "documentation",
    "sharing",
    "code_review",
    "process_improvement",
];

/// Create a new note (draft).
pub async fn create_note(
    employee_id: i64,
    kind: String,
    title: String,
    detail: String,
    occurred_at: Option<laravel::time::civil::Date>,
) -> Result<Note> {
    if !NOTE_KINDS_LIST.contains(&kind.as_str()) {
        invalid!(kind => "Jenis catatan tidak valid");
    }
    if title.trim().is_empty() {
        invalid!(title => "Judul tidak boleh kosong");
    }
    if detail.trim().is_empty() {
        invalid!(detail => "Detail tidak boleh kosong");
    }

    let occurred = occurred_at.unwrap_or_else(laravel::time::today);
    ensure_date_open(occurred).await?;

    let note = create!(Note {
        employee_id,
        kind,
        title,
        detail,
        occurred_at: occurred,
        status: DRAFT.to_string(),
        reviewed_by_employee_id: None,
        reviewed_at: None,
        reject_reason: None,
        backfilled_at: None,
        backfilled_by_employee_id: None,
    })
    .await?;

    // Audit log
    log_audit(
        employee_id,
        "create",
        "note",
        note.id,
        None,
        Some(json!({
            "kind": note.kind,
            "title": note.title,
            "status": note.status,
        })),
    )
    .await?;

    Ok(note)
}

/// Submit a draft note for verification (by owner).
pub async fn submit_note(note_id: i64, employee_id: i64) -> Result<Note> {
    let mut note = Note::find(note_id)
        .await?
        .ok_or_else(|| Error::msg("Catatan tidak ditemukan"))?;
    ensure_date_open(note.occurred_at).await?;

    if note.status != DRAFT {
        invalid!(status => "Hanya catatan draft yang bisa disubmit");
    }

    let before = json!({"status": note.status});
    update! {
        note {
            status: SUBMITTED.to_string(),
        }
    }
    .await?;

    log_audit(
        employee_id,
        "submit",
        "note",
        note.id,
        Some(before),
        Some(json!({"status": note.status})),
    )
    .await?;

    Ok(note)
}

/// Verify a submitted note (by Lead).
pub async fn verify_note(note_id: i64, lead_id: i64) -> Result<Note> {
    let mut note = Note::find(note_id)
        .await?
        .ok_or_else(|| Error::msg("Catatan tidak ditemukan"))?;
    ensure_date_open(note.occurred_at).await?;

    if note.status != SUBMITTED {
        invalid!(status => "Hanya catatan submitted yang bisa diverifikasi");
    }

    let before = json!({"status": note.status});
    update! {
        note {
            status: VERIFIED.to_string(),
            reviewed_by_employee_id: lead_id,
            reviewed_at: Some(laravel::now()),
        }
    }
    .await?;

    log_audit(
        lead_id,
        "verify",
        "note",
        note.id,
        Some(before),
        Some(json!({"status": note.status})),
    )
    .await?;

    Ok(note)
}

/// Reject a submitted note (by Lead).
pub async fn reject_note(note_id: i64, lead_id: i64, reason: String) -> Result<Note> {
    let mut note = Note::find(note_id)
        .await?
        .ok_or_else(|| Error::msg("Catatan tidak ditemukan"))?;
    ensure_date_open(note.occurred_at).await?;

    if note.status != SUBMITTED {
        invalid!(status => "Hanya catatan submitted yang bisa ditolak");
    }
    if reason.trim().is_empty() {
        invalid!(reject_reason => "Alasan penolakan wajib diisi");
    }

    let before = json!({"status": note.status});
    update! {
        note {
            status: REJECTED.to_string(),
            reviewed_by_employee_id: lead_id,
            reviewed_at: Some(laravel::now()),
            reject_reason: Some(reason.clone()),
        }
    }
    .await?;

    log_audit(
        lead_id,
        "reject",
        "note",
        note.id,
        Some(before),
        Some(json!({
            "status": note.status,
            "reject_reason": reason,
        })),
    )
    .await?;

    Ok(note)
}

/// Add evidence to a note.
pub async fn add_evidence(
    note_id: i64,
    employee_id: i64,
    kind: String,
    path_or_url: String,
    label: Option<String>,
) -> Result<Evidence> {
    let note = Note::find(note_id)
        .await?
        .ok_or_else(|| Error::msg("Catatan tidak ditemukan"))?;
    ensure_date_open(note.occurred_at).await?;

    if !EVIDENCE_KINDS.contains(&kind.as_str()) {
        invalid!(kind => "Jenis bukti tidak valid (file atau link)");
    }
    if path_or_url.trim().is_empty() {
        invalid!(path_or_url => "Path/URL tidak boleh kosong");
    }

    let evidence = create!(Evidence {
        note_id,
        kind,
        path_or_url,
        label,
        uploaded_by_employee_id: employee_id,
    })
    .await?;

    log_audit(
        employee_id,
        "create",
        "evidence",
        evidence.id,
        None,
        Some(json!({
            "note_id": note_id,
            "kind": evidence.kind,
            "label": evidence.label,
        })),
    )
    .await?;

    Ok(evidence)
}

/// Delete evidence.
pub async fn delete_evidence(evidence_id: i64, employee_id: i64) -> Result<()> {
    let evidence = Evidence::find(evidence_id)
        .await?
        .ok_or_else(|| Error::msg("Bukti tidak ditemukan"))?;

    let note = Note::find(evidence.note_id)
        .await?
        .ok_or_else(|| Error::msg("Catatan tidak ditemukan"))?;
    ensure_date_open(note.occurred_at).await?;

    log_audit(
        employee_id,
        "delete",
        "evidence",
        evidence.id,
        Some(json!({
            "note_id": evidence.note_id,
            "kind": evidence.kind,
        })),
        None,
    )
    .await?;

    evidence.delete().await?;
    Ok(())
}

/// Backfill a note for a past date (Lead only).
pub async fn backfill_note(
    lead_id: i64,
    employee_id: i64,
    kind: String,
    title: String,
    detail: String,
    occurred_at: laravel::time::civil::Date,
) -> Result<Note> {
    let lead = User::find(lead_id as u64)
        .await?
        .ok_or_else(|| Error::msg("Pengguna tidak ditemukan"))?;
    let allowed = lead
        .can(spatie_permission::permission_to("notes.backfill"), ())
        .await
        .unwrap_or(false);
    if !allowed {
        return Err(Error::msg("Butuh izin notes.backfill untuk backfill catatan"));
    }
    ensure_date_open(occurred_at).await?;

    let note = create!(Note {
        employee_id,
        kind,
        title,
        detail,
        occurred_at,
        status: VERIFIED.to_string(), // Backfilled notes are auto-verified
        reviewed_by_employee_id: Some(lead_id),
        reviewed_at: Some(laravel::now()),
        reject_reason: None,
        backfilled_at: Some(laravel::now()),
        backfilled_by_employee_id: Some(lead_id),
    })
    .await?;

    log_audit(
        lead_id,
        "backfill",
        "note",
        note.id,
        None,
        Some(json!({
            "employee_id": employee_id,
            "kind": note.kind,
            "title": note.title,
            "occurred_at": occurred_at.to_string(),
        })),
    )
    .await?;

    Ok(note)
}

/// Log audit event.
async fn log_audit(
    actor_id: i64,
    action: &str,
    target_type: &str,
    target_id: i64,
    before: Option<serde_json::Value>,
    after: Option<serde_json::Value>,
) -> Result<()> {
    create!(AuditEvent {
        actor_employee_id: actor_id,
        action: action.to_string(),
        target_type: target_type.to_string(),
        target_id,
        before,
        after,
    })
    .await?;
    Ok(())
}

/// Get the notes a viewer may read (with filters). `employee_ids` is the viewer's scope: `Some` keeps
/// only those employees, `None` keeps all staff.
pub async fn get_notes_for_review(
    status: Option<String>,
    kind: Option<String>,
    employee_id: Option<i64>,
    employee_ids: Option<&[i64]>,
    limit: Option<u32>,
    offset: Option<u32>,
) -> Result<Vec<Note>> {
    let mut query = Note::query();

    if let Some(s) = status {
        query = query.filter(Note::status.eq(s));
    }
    if let Some(k) = kind {
        query = query.filter(Note::kind.eq(k));
    }
    if let Some(e) = employee_id {
        query = query.filter(Note::employee_id.eq(e));
    }
    if let Some(ids) = employee_ids {
        query = query.filter(Note::employee_id.is_in(ids.to_vec()));
    }

    query = query.order_by(Note::occurred_at.desc()).order_by(Note::id.desc());

    if let Some(l) = limit {
        query = query.limit(l as u64);
    }
    if let Some(o) = offset {
        query = query.offset(o as u64);
    }

    query.get().await
}

/// Total rows `get_notes_for_review` would page through, same filters and same scope.
pub async fn count_notes_for_review(
    status: Option<String>,
    kind: Option<String>,
    employee_id: Option<i64>,
    employee_ids: Option<&[i64]>,
) -> Result<i64> {
    let mut query = Note::query();

    if let Some(s) = status {
        query = query.filter(Note::status.eq(s));
    }
    if let Some(k) = kind {
        query = query.filter(Note::kind.eq(k));
    }
    if let Some(e) = employee_id {
        query = query.filter(Note::employee_id.eq(e));
    }
    if let Some(ids) = employee_ids {
        query = query.filter(Note::employee_id.is_in(ids.to_vec()));
    }

    Ok(query.count().await? as i64)
}

/// Get evidence for a note.
pub async fn get_evidence_for_note(note_id: i64) -> Result<Vec<Evidence>> {
    Evidence::query()
        .filter(Evidence::note_id.eq(note_id))
        .order_by(Evidence::created_at)
        .get()
        .await
}

/// Names of the given users keyed by id; unknown ids are simply absent.
pub async fn employee_names(ids: Vec<i64>) -> Result<HashMap<i64, String>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let ids: Vec<u64> = ids.into_iter().map(|id| id as u64).collect();
    let users = User::query().filter(User::id.is_in(ids)).get().await?;
    Ok(users.into_iter().map(|user| (user.id as i64, user.name)).collect())
}

/// `{id, name}` options for the employee filter, restricted to the viewer's scope (`None` = all staff).
pub async fn employee_options(visible: Option<&[i64]>) -> Result<Vec<Value>> {
    let mut query = User::query();
    if let Some(ids) = visible {
        query = query.filter(User::id.is_in(ids.iter().map(|id| *id as u64).collect::<Vec<_>>()));
    }
    let users = query.order_by(User::name).order_by(User::id).get().await?;
    Ok(users
        .into_iter()
        .map(|u| json!({ "id": u.id, "name": u.name }))
        .collect())
}

/// Adds `employee_name` to each note row for list pages.
pub async fn note_rows(notes: Vec<Note>) -> Result<Vec<Value>> {
    let names = employee_names(notes.iter().map(|n| n.employee_id).collect()).await?;
    notes
        .into_iter()
        .map(|note| {
            let name = names.get(&note.employee_id).cloned().unwrap_or_default();
            let mut row = serde_json::to_value(&note).map_err(Error::from)?;
            row["employee_name"] = json!(name);
            Ok(row)
        })
        .collect()
}

/// Everything `Notes/Show` renders: note with resolved names, evidences, and the note's audit trail
/// (oldest first). Evidence add/delete events target the evidence, so they are not part of the trail.
pub async fn note_detail(note: &Note) -> Result<(Value, Vec<Value>, Vec<Value>)> {
    let evidences = get_evidence_for_note(note.id).await?;
    let audits = AuditEvent::query()
        .filter(AuditEvent::target_type.eq("note"))
        .filter(AuditEvent::target_id.eq(note.id))
        .order_by(AuditEvent::created_at)
        .order_by(AuditEvent::id)
        .get()
        .await?;

    let mut ids = vec![note.employee_id];
    ids.extend(note.reviewed_by_employee_id);
    ids.extend(note.backfilled_by_employee_id);
    ids.extend(evidences.iter().map(|e| e.uploaded_by_employee_id));
    ids.extend(audits.iter().map(|a| a.actor_employee_id));
    let names = employee_names(ids).await?;
    let name_of = |id: i64| names.get(&id).cloned().unwrap_or_default();
    let optional_name = |id: Option<i64>| id.map(&name_of);

    let mut note_json = serde_json::to_value(note).map_err(Error::from)?;
    note_json["employee_name"] = json!(name_of(note.employee_id));
    note_json["reviewed_by_name"] = json!(optional_name(note.reviewed_by_employee_id));
    note_json["backfilled_by_name"] = json!(optional_name(note.backfilled_by_employee_id));

    let evidence_rows = evidences
        .iter()
        .map(|e| {
            let mut row = serde_json::to_value(e).map_err(Error::from)?;
            row["uploaded_by_name"] = json!(name_of(e.uploaded_by_employee_id));
            Ok(row)
        })
        .collect::<Result<Vec<_>>>()?;

    let audit_rows = audits
        .iter()
        .map(|a| {
            let mut row = serde_json::to_value(a).map_err(Error::from)?;
            row["actor_name"] = json!(name_of(a.actor_employee_id));
            Ok(row)
        })
        .collect::<Result<Vec<_>>>()?;

    Ok((note_json, evidence_rows, audit_rows))
}
