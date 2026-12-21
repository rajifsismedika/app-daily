//! HTTP handlers for Notes (Catatan) and Evidences (Bukti).

use crate::actions::notes::{
    add_evidence as add_evidence_action, backfill_note, count_notes_for_review, create_note,
    delete_evidence as delete_evidence_action, employee_options, get_notes_for_review, note_detail, note_rows,
    reject_note, submit_note, verify_note,
};
use crate::actions::team;
use crate::models::note::{NOTE_KINDS, STATUSES};
use crate::models::{AuditEvent, Evidence, Note, PeriodPolicy};
use laravel::Error;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::Valid;
use serde_json::json;

#[laravel::query]
pub struct NoteScope {
    pub status: Option<String>,
    pub kind: Option<String>,
    pub employee_id: Option<i64>,
    pub scope: Option<String>,
    pub page: Option<u32>,
}

#[laravel::query]
pub struct AuditEventScope {
    pub target_type: Option<String>,
    pub target_id: Option<i64>,
    pub actor_id: Option<i64>,
    pub page: Option<u32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateNoteInput {
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub occurred_at: Option<laravel::time::civil::Date>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SubmitNoteInput {
    pub note_id: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct VerifyNoteInput {
    pub note_id: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RejectNoteInput {
    pub note_id: i64,
    pub reject_reason: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AddEvidenceInput {
    pub note_id: i64,
    pub kind: String,
    pub path_or_url: String,
    pub label: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BackfillNoteInput {
    pub employee_id: i64,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub occurred_at: laravel::time::civil::Date,
}

/// GET /notes — daftar catatan user login (Anggota: milik sendiri; Lead: Tim saya, `?scope=all` semua)
pub async fn index(
    user: laravel::auth::Authenticated<crate::models::User>,
    Query(scope): Query<NoteScope>,
) -> laravel::Result<Page> {
    let viewer = team::scope_view(&user, scope.scope.as_deref()).await?;

    // The page sends empty/0 for "all"; those must not become filters.
    let status = scope.status.filter(|value| !value.is_empty());
    let kind = scope.kind.filter(|value| !value.is_empty());
    let employee_id = if viewer.is_lead {
        scope.employee_id.filter(|id| *id > 0)
    } else {
        None
    };
    let page_num = scope.page.unwrap_or(1).max(1);
    let offset = ((page_num - 1) * 20) as u32;

    let notes = get_notes_for_review(
        status.clone(),
        kind.clone(),
        employee_id,
        viewer.visible.as_deref(),
        Some(20),
        Some(offset),
    )
    .await?;
    let total = count_notes_for_review(status.clone(), kind.clone(), employee_id, viewer.visible.as_deref()).await?;
    let notes = note_rows(notes).await?;
    let employees = if viewer.is_lead {
        employee_options(viewer.visible.as_deref()).await?
    } else {
        Vec::new()
    };

    head::merge(Head::new().title("Catatan"));
    Ok(inertia::render(
        "Notes/Index",
        props! {
            notes,
            total => total,
            page => page_num,
            page_size => 20,
            status_filter => status.unwrap_or_default(),
            kind_filter => kind.unwrap_or_default(),
            employee_id => employee_id.unwrap_or(0),
            can_manage => viewer.is_lead,
            scope => viewer.name,
            team_size => viewer.team_size,
            employees,
            kinds => NOTE_KINDS.to_vec(),
            statuses => STATUSES.to_vec(),
        },
    ))
}

/// GET /notes/{id} — detail catatan + bukti
pub async fn show(
    user: laravel::auth::Authenticated<crate::models::User>,
    Params(id): Params<i64>,
) -> laravel::Result<Page> {
    let note = Note::find(id).await?.ok_or_else(|| laravel::abort(404))?;

    crate::models::note::NotePolicy::view(&user, &note).await.authorize()?;

    let (note_json, evidences, audit_events) = note_detail(&note).await?;
    let can_edit_evidence = crate::models::note::NotePolicy::manage_evidence(&user, &note)
        .await
        .allowed();

    head::merge(Head::new().title(&note.title));
    Ok(inertia::render(
        "Notes/Show",
        json!({
            "note": note_json,
            "evidences": evidences,
            "audit_events": audit_events,
            "can_submit": crate::models::note::NotePolicy::submit(&user, &note).await.allowed(),
            "can_verify": crate::models::note::NotePolicy::verify(&user, &note).await.allowed(),
            "can_edit_evidence": can_edit_evidence,
        }),
    ))
}

/// POST /notes — buat catatan baru (draft)
pub async fn store(
    user: laravel::auth::Authenticated<crate::models::User>,
    Valid(input): Valid<CreateNoteInput>,
) -> laravel::Result<Redirect> {
    let note = create_note(user.id as i64, input.kind, input.title, input.detail, input.occurred_at).await?;
    Ok(Redirect::to(&format!("/notes/{}", note.id)).with("success", "Catatan berhasil dibuat"))
}

/// POST /notes/{id}/submit — submit draft untuk verifikasi (pemilik)
pub async fn submit(
    user: laravel::auth::Authenticated<crate::models::User>,
    Valid(input): Valid<SubmitNoteInput>,
) -> laravel::Result<Redirect> {
    let note = Note::find(input.note_id).await?.ok_or_else(|| laravel::abort(404))?;
    crate::models::note::NotePolicy::submit(&user, &note)
        .await
        .authorize()?;

    let note = submit_note(input.note_id, user.id as i64).await?;
    Ok(Redirect::to(&format!("/notes/{}", note.id)).with("success", "Catatan disubmit untuk verifikasi"))
}

/// POST /notes/{id}/verify — verifikasi catatan (Lead)
pub async fn verify(
    user: laravel::auth::Authenticated<crate::models::User>,
    Valid(input): Valid<VerifyNoteInput>,
) -> laravel::Result<Redirect> {
    let note = Note::find(input.note_id).await?.ok_or_else(|| laravel::abort(404))?;
    crate::models::note::NotePolicy::verify(&user, &note)
        .await
        .authorize()?;

    let note = verify_note(input.note_id, user.id as i64).await?;
    Ok(Redirect::to(&format!("/notes/{}", note.id)).with("success", "Catatan diverifikasi"))
}

/// POST /notes/{id}/reject — tolak catatan (Lead)
pub async fn reject(
    user: laravel::auth::Authenticated<crate::models::User>,
    Valid(input): Valid<RejectNoteInput>,
) -> laravel::Result<Redirect> {
    let note = Note::find(input.note_id).await?.ok_or_else(|| laravel::abort(404))?;
    crate::models::note::NotePolicy::verify(&user, &note)
        .await
        .authorize()?;

    let note = reject_note(input.note_id, user.id as i64, input.reject_reason).await?;
    Ok(Redirect::to(&format!("/notes/{}", note.id)).with("success", "Catatan ditolak"))
}

/// POST /notes/{id}/evidences — tambah bukti
pub async fn add_evidence(
    user: laravel::auth::Authenticated<crate::models::User>,
    Valid(input): Valid<AddEvidenceInput>,
) -> laravel::Result<Redirect> {
    let note = Note::find(input.note_id).await?.ok_or_else(|| laravel::abort(404))?;
    crate::models::note::NotePolicy::manage_evidence(&user, &note)
        .await
        .authorize()?;

    add_evidence_action(
        input.note_id,
        user.id as i64,
        input.kind,
        input.path_or_url,
        input.label,
    )
    .await?;
    Ok(Redirect::to(&format!("/notes/{}", input.note_id)).with("success", "Bukti ditambahkan"))
}

/// DELETE /notes/{id}/evidences/{evidence_id} — hapus bukti
pub async fn delete_evidence(
    user: laravel::auth::Authenticated<crate::models::User>,
    Params((_id, evidence_id)): Params<(i64, i64)>,
) -> laravel::Result<Redirect> {
    let evidence = Evidence::find(evidence_id).await?.ok_or_else(|| laravel::abort(404))?;
    let note = Note::find(evidence.note_id).await?.ok_or_else(|| laravel::abort(404))?;
    crate::models::note::NotePolicy::manage_evidence(&user, &note)
        .await
        .authorize()?;

    delete_evidence_action(evidence_id, user.id as i64).await?;
    Ok(Redirect::back().with("success", "Bukti dihapus"))
}

/// POST /notes/backfill — backfill catatan untuk tanggal lampau (Lead only)
#[laravel::routing::debug_handler]
pub async fn backfill(
    user: laravel::auth::Authenticated<crate::models::User>,
    Valid(input): Valid<BackfillNoteInput>,
) -> laravel::Result<Redirect> {
    PeriodPolicy::manage(&user).await.authorize()?;

    let note = backfill_note(
        user.id as i64,
        input.employee_id,
        input.kind,
        input.title,
        input.detail,
        input.occurred_at,
    )
    .await?;
    Ok(Redirect::to(&format!("/notes/{}", note.id)).with("success", "Catatan backfill dibuat"))
}

/// GET /notes/kinds — list jenis catatan (untuk dropdown)
pub async fn kinds() -> laravel::Result<Json<serde_json::Value>> {
    Ok(Json(json!(NOTE_KINDS.to_vec())))
}

/// GET /notes/statuses — list status catatan (untuk dropdown/filter)
pub async fn statuses() -> laravel::Result<Json<serde_json::Value>> {
    Ok(Json(json!(STATUSES.to_vec())))
}

/// GET /audit-events — riwayat audit (Lead only)
pub async fn audit_events(
    user: laravel::auth::Authenticated<crate::models::User>,
    Query(scope): Query<AuditEventScope>,
) -> laravel::Result<Page> {
    if user.level != "lead" {
        return Err(Error::msg("Hanya Lead yang bisa melihat audit log"));
    }

    let target_type = scope.target_type;
    let target_id = scope.target_id;
    let actor_id = scope.actor_id;
    let page_num = scope.page.unwrap_or(1).max(1);
    let offset = ((page_num - 1) * 20) as u32;

    let mut query = AuditEvent::query().order_by(AuditEvent::created_at.desc());

    if let Some(ref t) = target_type {
        query = query.filter(AuditEvent::target_type.eq(t.clone()));
    }
    if let Some(t) = target_id {
        query = query.filter(AuditEvent::target_id.eq(t));
    }
    if let Some(a) = actor_id {
        query = query.filter(AuditEvent::actor_employee_id.eq(a));
    }

    let total = query.count().await?;
    let items = query.limit(20).offset(offset as u64).get().await?;

    head::merge(Head::new().title("Audit Log"));
    Ok(inertia::render(
        "Notes/AuditEvents",
        props! {
            events => items,
            total => total,
            page => page_num,
            page_size => 20,
            target_type => target_type.unwrap_or_default(),
            target_id => target_id.unwrap_or(0),
            actor_id => actor_id.unwrap_or(0),
        },
    ))
}
