//! Sending a confirmed leave request for digital signature (Documenso) and recording the signers.
//!
//! Flow: `queue_send` (status `sending` + outbox row + job) -> `SubmitLeaveJob` -> `deliver`.
//! A provider that cannot be reached keeps the request `sending` and the job retries; the input is
//! never lost. A refusal ends in `failed` with the reason, and the owner may press retry.

use laravel::mail;
use laravel::model::{create, update};
use laravel::queue::job;
use laravel::time::ToSpan;
use laravel::{Error, Result, db};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

use crate::actions::leave_document::storage_dir;
use crate::config::services::Documenso;
use crate::integration::signing::{
    DocumensoSigning, EnvelopeRequest, EnvelopeState, EnvelopeStatus, Outcome, SignatureBox, Signer, SignerLink,
    SigningProvider,
};
use crate::mail::LeaveSignatureRequested;
use crate::models::leave_request::{CANCELLED, COMPLETED, DECLINED, FAILED, PENDING_SIGNATURE, SENDING};
use crate::models::leave_signer::{ATASAN, DECLINED as SIGNER_DECLINED, PEMOHON, PENDING, PENGGANTI, SIGNED};
use crate::models::{
    AuditEvent, EmployeeProfile, ExternalRef, IntegrationOutbox, LeaveHandoverTask, LeaveRequest, LeaveSigner, link,
    ref_of,
};

const SYSTEM: &str = "documenso";
const ENTITY: &str = "leave_request";
const EVENT: &str = "leave.submitted";
/// One outbox row per signer mailed by this app; `payload.signing_order` says which.
const INVITED: &str = "leave.signer_invited";

/// Where each role signs on the generated A4 PDF, in percent of the page.
/// Page 2 boxes fill the space between the column headings and the printed names. `leave_document` keeps the
/// vertical positions the same on every machine; re-measure if the template or its print scale changes.
fn boxes(role: &str) -> Vec<SignatureBox> {
    let b = |page, x, y, width, height| SignatureBox {
        page,
        x,
        y,
        width,
        height,
    };
    match role {
        PEMOHON => vec![b(1, 26.4, 70.7, 14.6, 5.1), b(2, 8.4, 75.8, 18.1, 7.5)],
        PENGGANTI => vec![b(2, 28.0, 75.8, 20.2, 7.5)],
        ATASAN => vec![b(1, 5.4, 70.7, 14.6, 5.1)],
        _ => Vec::new(),
    }
}

/// Pemohon signs first, then the replacement, then the supervisor.
pub fn signers_for(leave: &LeaveRequest, profile: &EmployeeProfile) -> Vec<(String, Signer)> {
    let make = |role: &str, name: &str, email: &str, order| {
        (
            role.to_string(),
            Signer {
                name: name.to_string(),
                email: email.trim().to_string(),
                order,
                boxes: boxes(role),
            },
        )
    };
    vec![
        make(PEMOHON, &profile.full_name, &profile.office_email, 1),
        make(PENGGANTI, &leave.replacement_name, &leave.replacement_email, 2),
        make(ATASAN, &leave.supervisor_name, &leave.supervisor_email, 3),
    ]
}

async fn find(leave_id: i64) -> Result<LeaveRequest> {
    LeaveRequest::find(leave_id)
        .await?
        .ok_or_else(|| Error::msg("Pengajuan cuti tidak ditemukan"))
}

async fn outbox_of(leave_id: i64) -> Result<Option<IntegrationOutbox>> {
    IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq(ENTITY))
        .filter(IntegrationOutbox::entity_id.eq(leave_id))
        .filter(IntegrationOutbox::event_type.eq(EVENT))
        .order_by(IntegrationOutbox::id.desc())
        .first()
        .await
}

/// Caller has authorized `LeaveRequestPolicy::send`. Marks the request `sending` and queues delivery.
pub async fn queue_send(mut leave: LeaveRequest, actor_id: i64) -> Result<LeaveRequest> {
    let id = leave.id;
    let leave = db::transaction(async move |_tx| {
        update! { leave { status: SENDING.to_string(), last_error: None::<String> } }.await?;

        // A retry reuses the open outbox row instead of piling up new ones.
        match outbox_of(id).await? {
            Some(mut row) if row.status != "sent" => {
                update! { row { status: "pending".to_string(), last_error: None::<String>, next_attempt_at: None::<laravel::time::Timestamp> } }
                    .await?;
            }
            _ => {
                create!(IntegrationOutbox {
                    system: SYSTEM.to_string(),
                    event_type: EVENT.to_string(),
                    entity_type: ENTITY.to_string(),
                    entity_id: id,
                    payload: json!({ "leave_request_id": id }),
                    status: "pending".to_string(),
                    attempts: 0,
                    last_error: None,
                    next_attempt_at: None,
                    sent_at: None,
                })
                .await?;
            }
        }
        Ok::<_, Error>(leave)
    })
    .await?;

    log_audit(actor_id, "send", id, json!({ "status": SENDING })).await?;
    SubmitLeaveJob { leave_id: id }.dispatch().await?;
    Ok(leave)
}

#[derive(Debug, Serialize, Deserialize, laravel::queue::Queueable)]
pub struct SubmitLeaveJob {
    pub leave_id: i64,
}

#[job(queue = "sync", tries = 3, backoff = [30.seconds(), 2.minutes(), 10.minutes()], timeout = 2.minutes())]
impl SubmitLeaveJob {
    async fn handle(self, documenso: laravel::config::Section<Documenso>) -> Result<()> {
        deliver(self.leave_id, &documenso, &DocumensoSigning).await
    }
}

fn backoff_delay(attempts: i32) -> i64 {
    match attempts {
        1 => 30,
        2 => 120,
        _ => 600,
    }
}

/// This app mails the signers once a real mailer is set. Until then (`MAIL_MAILER=log`) the provider does,
/// so an unconfigured server never leaves a signer without an invitation.
fn app_can_mail() -> bool {
    laravel::config().mail.default != "log"
}

/// One delivery attempt. Public so tests drive it with a fake provider.
pub async fn deliver<P: SigningProvider>(leave_id: i64, config: &Documenso, provider: &P) -> Result<()> {
    deliver_with(leave_id, config, provider, app_can_mail()).await
}

/// [`deliver`] with the choice of who mails the signers.
pub async fn deliver_with<P: SigningProvider>(
    leave_id: i64,
    config: &Documenso,
    provider: &P,
    app_invites: bool,
) -> Result<()> {
    let leave = find(leave_id).await?;
    if leave.status != SENDING {
        return Ok(());
    }
    let mut outbox = outbox_of(leave_id).await?;
    let attempts = outbox.as_ref().map(|row| row.attempts + 1).unwrap_or(1);

    let profile: EmployeeProfile = match &leave.profile_snapshot {
        Some(snapshot) => serde_json::from_value(snapshot.clone()).map_err(Error::from)?,
        None => {
            return fail(
                &leave,
                outbox,
                attempts,
                "Profil formulir belum dibekukan".into(),
                "failed",
                None,
                FAILED,
            )
            .await;
        }
    };
    let signers = signers_for(&leave, &profile);

    // Create the envelope once; a retry finds it again through `external_refs` and only distributes.
    let envelope_id = match ref_of(ENTITY, leave.id, SYSTEM).await? {
        Some(reference) => reference.external_id,
        None => {
            let pdf = match read_pdf(&leave).await {
                Ok(pdf) => pdf,
                Err(message) => return fail(&leave, outbox, attempts, message, "failed", None, FAILED).await,
            };
            // Kept with the envelope: a later change of mailer must not double or drop its invitations.
            if let Some(row) = &mut outbox {
                let payload = json!({ "leave_request_id": leave.id, "app_invites": app_invites });
                update! { row { payload } }.await?;
            }
            let request = EnvelopeRequest {
                external_ref: format!("leave-{}", leave.id),
                title: format!("Form Cuti - {} ({})", profile.full_name, leave.start_date),
                subject: format!("Tanda tangan Form Cuti {}", profile.full_name),
                message: format!(
                    "Mohon tanda tangani Form Cuti dan Form Pendelegasian Tugas atas nama {}.",
                    profile.full_name
                ),
                pdf,
                signers: signers.iter().map(|(_, s)| s.clone()).collect(),
                provider_invites: !app_invites,
            };
            match provider.create(config, &request).await {
                Outcome::Done(id) => {
                    link(ENTITY, leave.id, SYSTEM, &id, None, None).await?;
                    id
                }
                Outcome::Rejected(message) => {
                    return fail(&leave, outbox, attempts, message, "failed", None, FAILED).await;
                }
                // The envelope may exist: do not auto-retry, a human checks Documenso.
                Outcome::Unknown(message) => {
                    return fail(&leave, outbox, attempts, message, "needs_check", None, FAILED).await;
                }
                Outcome::Unreachable(message) => return retry_later(&leave, outbox, attempts, message).await,
            }
        }
    };

    let links = match provider.distribute(config, &envelope_id).await {
        Outcome::Done(links) => links,
        Outcome::Rejected(message) => return fail(&leave, outbox, attempts, message, "failed", None, FAILED).await,
        Outcome::Unknown(message) => return fail(&leave, outbox, attempts, message, "needs_check", None, FAILED).await,
        Outcome::Unreachable(message) => return retry_later(&leave, outbox, attempts, message).await,
    };

    record_sent(leave, outbox, signers, links).await?;
    invite_next(leave_id).await
}

/// Mail the signer whose turn it is, once. Does nothing when the provider sends the invitations.
async fn invite_next(leave_id: i64) -> Result<()> {
    db::transaction(async move |_tx| {
        // The webhook, an open page and the sweep may get here together; the lock lets one of them mail.
        let leave = LeaveRequest::query()
            .filter(LeaveRequest::id.eq(leave_id))
            .lock_for_update()
            .first()
            .await?;
        let Some(leave) = leave.filter(|leave| leave.status == PENDING_SIGNATURE) else {
            return Ok(());
        };
        let app_invites = outbox_of(leave_id)
            .await?
            .is_some_and(|row| row.payload["app_invites"] == true);
        if !app_invites {
            return Ok(());
        }

        let signers = signers_of(leave_id).await?;
        let Some(next) = signers.iter().find(|s| s.status != SIGNED) else {
            return Ok(());
        };
        let (Some(url), Some(applicant)) = (&next.signing_url, signers.iter().find(|s| s.role == PEMOHON)) else {
            return Err(Error::msg(format!("Tautan tanda tangan {} tidak ada", next.name)));
        };
        let invited = IntegrationOutbox::query()
            .filter(IntegrationOutbox::entity_type.eq(ENTITY))
            .filter(IntegrationOutbox::entity_id.eq(leave_id))
            .filter(IntegrationOutbox::event_type.eq(INVITED))
            .get()
            .await?
            .iter()
            .any(|row| row.payload["signing_order"] == next.signing_order);
        if invited || next.status != PENDING {
            return Ok(());
        }

        create!(IntegrationOutbox {
            system: "mail".to_string(),
            event_type: INVITED.to_string(),
            entity_type: ENTITY.to_string(),
            entity_id: leave_id,
            payload: json!({ "signing_order": next.signing_order }),
            // Handed to the mail queue, which does its own retries.
            status: "sent".to_string(),
            attempts: 1,
            last_error: None,
            next_attempt_at: None,
            sent_at: Some(laravel::now().timestamp()),
        })
        .await?;
        mail::queue(LeaveSignatureRequested::new(&leave, applicant, next, url.clone())).await?;
        Ok::<_, Error>(())
    })
    .await
}

async fn read_pdf(leave: &LeaveRequest) -> std::result::Result<Vec<u8>, String> {
    let path = leave
        .document_path
        .as_deref()
        .ok_or("PDF belum dibuat, konfirmasi pengajuan dulu")?;
    tokio::fs::read(path)
        .await
        .map_err(|error| format!("PDF tidak bisa dibaca: {error}"))
}

async fn record_sent(
    mut leave: LeaveRequest,
    outbox: Option<IntegrationOutbox>,
    signers: Vec<(String, Signer)>,
    links: Vec<SignerLink>,
) -> Result<()> {
    let leave_id = leave.id;
    let actor = leave.employee_id;
    db::transaction(async move |_tx| {
        LeaveSigner::query()
            .filter(LeaveSigner::leave_request_id.eq(leave_id))
            .delete()
            .await?;
        for (role, signer) in signers {
            // By signing order, not email: the same person may hold two roles.
            let found = links.iter().find(|l| l.order == signer.order);
            create!(LeaveSigner {
                leave_request_id: leave_id,
                role,
                name: signer.name,
                email: signer.email,
                signing_order: signer.order,
                external_id: found.map(|l| l.external_id.clone()),
                signing_url: found.map(|l| l.url.clone()),
                status: PENDING.to_string(),
                signed_at: None,
            })
            .await?;
        }
        update! { leave { status: PENDING_SIGNATURE.to_string(), last_error: None::<String> } }.await?;
        if let Some(mut row) = outbox {
            update! { row {
                status: "sent".to_string(),
                last_error: None::<String>,
                next_attempt_at: None::<laravel::time::Timestamp>,
                sent_at: Some(laravel::now().timestamp()),
            } }
            .await?;
        }
        Ok::<_, Error>(())
    })
    .await?;
    log_audit(
        actor,
        "sent_for_signature",
        leave_id,
        json!({ "status": PENDING_SIGNATURE }),
    )
    .await
}

/// Unreachable: stay `sending`, remember why, and let the job retry.
async fn retry_later(
    leave: &LeaveRequest,
    outbox: Option<IntegrationOutbox>,
    attempts: i32,
    message: String,
) -> Result<()> {
    let next = laravel::now()
        .checked_add(backoff_delay(attempts).seconds())
        .ok()
        .map(|ts| ts.timestamp());
    fail(leave, outbox, attempts, message, "pending", next, SENDING).await?;
    Err(Error::msg("Documenso unreachable, leave request stays sending"))
}

async fn fail(
    leave: &LeaveRequest,
    outbox: Option<IntegrationOutbox>,
    attempts: i32,
    message: String,
    outbox_status: &str,
    next_attempt_at: Option<laravel::time::Timestamp>,
    status: &str,
) -> Result<()> {
    let mut current = find(leave.id).await?;
    update! { current { status: status.to_string(), last_error: Some(message.clone()) } }.await?;
    if let Some(mut row) = outbox {
        update! { row {
            status: outbox_status.to_string(),
            attempts,
            last_error: Some(message),
            next_attempt_at,
        } }
        .await?;
    }
    Ok(())
}

async fn log_audit(actor_id: i64, action: &str, target_id: i64, after: Value) -> Result<()> {
    create!(AuditEvent {
        actor_employee_id: actor_id,
        action: action.to_string(),
        target_type: "leave_request".to_string(),
        target_id,
        before: None::<Value>,
        after: Some(after),
    })
    .await?;
    Ok(())
}

pub async fn signers_of(leave_id: i64) -> Result<Vec<LeaveSigner>> {
    LeaveSigner::query()
        .filter(LeaveSigner::leave_request_id.eq(leave_id))
        .order_by(LeaveSigner::signing_order)
        .get()
        .await
}

// ---- status sync (C4) ---------------------------------------------------------------------------

/// Pull the envelope's real status and apply it. Safe to run any number of times: only a request
/// that is still `pending_signature` moves, so a webhook, the retry job and the scheduled sweep can
/// overlap without harm.
pub async fn reconcile<P: SigningProvider>(leave_id: i64, config: &Documenso, provider: &P) -> Result<()> {
    let leave = find(leave_id).await?;
    if leave.status != PENDING_SIGNATURE {
        return Ok(());
    }
    let Some(reference) = ref_of(ENTITY, leave.id, SYSTEM).await? else {
        return Ok(());
    };

    let state = match provider.fetch(config, &reference.external_id).await {
        Outcome::Done(state) => state,
        Outcome::Rejected(message) | Outcome::Unreachable(message) | Outcome::Unknown(message) => {
            return Err(Error::msg(message));
        }
    };

    let changed = apply_signers(leave_id, &state).await?;
    if state.status == EnvelopeStatus::Pending {
        keep_partial_pdf(leave_id, changed, &state, &reference.external_id, config, provider).await;
        invite_next(leave_id).await?;
    }

    match state.status {
        EnvelopeStatus::Pending => Ok(()),
        EnvelopeStatus::Completed => complete(leave, &reference.external_id, &state, config, provider).await,
        EnvelopeStatus::Rejected => finish(leave, DECLINED, "declined").await,
        EnvelopeStatus::Cancelled => finish(leave, CANCELLED, "cancelled").await,
    }
}

/// Returns whether any signer moved.
async fn apply_signers(leave_id: i64, state: &EnvelopeState) -> Result<bool> {
    let mut changed = false;
    for mut signer in signers_of(leave_id).await? {
        let seen = state
            .signers
            .iter()
            .find(|s| signer.external_id.as_deref() == Some(s.external_id.as_str()))
            .or_else(|| {
                state
                    .signers
                    .iter()
                    .find(|s| s.email.eq_ignore_ascii_case(&signer.email))
            });
        let Some(seen) = seen else {
            continue;
        };
        let wanted = if seen.signed {
            SIGNED
        } else if seen.rejected {
            SIGNER_DECLINED
        } else {
            PENDING
        };
        if signer.status != wanted {
            let signed_at: Option<laravel::time::Timestamp> = seen.signed_at.as_deref().and_then(|at| at.parse().ok());
            update! { signer { status: wanted.to_string(), signed_at } }.await?;
            changed = true;
        }
    }
    Ok(changed)
}

/// Local copy of the PDF with the signatures collected so far.
pub fn partial_path(leave_id: i64) -> PathBuf {
    storage_dir().join(format!("{leave_id}-partial.pdf"))
}

/// Best effort: without it the page shows the unsigned PDF, and the next check tries again.
async fn keep_partial_pdf<P: SigningProvider>(
    leave_id: i64,
    changed: bool,
    state: &EnvelopeState,
    envelope_id: &str,
    config: &Documenso,
    provider: &P,
) {
    let path = partial_path(leave_id);
    if !state.signers.iter().any(|s| s.signed) || (!changed && path.exists()) {
        return;
    }
    let saved = match provider.download_pending(config, envelope_id).await {
        Outcome::Done(pdf) => tokio::fs::write(&path, pdf).await.map_err(|e| e.to_string()),
        Outcome::Rejected(message) | Outcome::Unreachable(message) | Outcome::Unknown(message) => Err(message),
    };
    if let Err(error) = saved {
        // An older copy would lack the newest signature and stop the retry.
        let _ = tokio::fs::remove_file(&path).await;
        tracing::warn!(%error, leave_id, "Partly signed leave PDF could not be stored");
    }
}

/// Changes whenever `/leave/{id}/document` would serve a different file, so an open page reloads it.
pub async fn document_version(leave: &LeaveRequest) -> String {
    let partial = tokio::fs::metadata(partial_path(leave.id))
        .await
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_millis());
    format!("{}-{}-{partial}", leave.status, leave.updated_at.as_second())
}

/// [`reconcile`] against the real provider, for the open detail page.
pub async fn refresh(leave_id: i64, config: &Documenso) -> Result<()> {
    reconcile(leave_id, config, &DocumensoSigning).await
}

/// [`remove`] against the real provider.
pub async fn remove_request(leave: LeaveRequest, actor_id: i64, config: &Documenso) -> Result<()> {
    remove(leave, actor_id, config, &DocumensoSigning).await
}

/// Delete a request for good. Caller has authorized `LeaveRequestPolicy::delete`.
/// The envelope goes first: if that fails the request stays, so nobody signs a form we no longer know.
pub async fn remove<P: SigningProvider>(
    leave: LeaveRequest,
    actor_id: i64,
    config: &Documenso,
    provider: &P,
) -> Result<()> {
    let id = leave.id;
    let closed = leave.status == DECLINED || leave.status == CANCELLED;
    if let Some(reference) = ref_of(ENTITY, id, SYSTEM).await?.filter(|_| !closed) {
        match provider.delete(config, &reference.external_id).await {
            Outcome::Done(()) => {}
            Outcome::Rejected(message) | Outcome::Unreachable(message) | Outcome::Unknown(message) => {
                return Err(Error::msg(format!(
                    "Cuti belum dihapus karena dokumen di Documenso gagal dihapus: {message}"
                )));
            }
        }
    }

    let before = serde_json::to_value(&leave).map_err(Error::from)?;
    let files = [leave.document_path.clone().map(PathBuf::from), Some(partial_path(id))];
    db::transaction(async move |_tx| {
        LeaveHandoverTask::query()
            .filter(LeaveHandoverTask::leave_request_id.eq(id))
            .delete()
            .await?;
        LeaveSigner::query()
            .filter(LeaveSigner::leave_request_id.eq(id))
            .delete()
            .await?;
        IntegrationOutbox::query()
            .filter(IntegrationOutbox::entity_type.eq(ENTITY))
            .filter(IntegrationOutbox::entity_id.eq(id))
            .delete()
            .await?;
        ExternalRef::query()
            .filter(ExternalRef::entity_type.eq(ENTITY))
            .filter(ExternalRef::entity_id.eq(id))
            .delete()
            .await?;
        create!(AuditEvent {
            actor_employee_id: actor_id,
            action: "delete".to_string(),
            target_type: "leave_request".to_string(),
            target_id: id,
            before: Some(before),
            after: None::<Value>,
        })
        .await?;
        leave.delete().await?;
        Ok::<_, Error>(())
    })
    .await?;

    for path in files.into_iter().flatten() {
        let _ = tokio::fs::remove_file(path).await;
    }
    Ok(())
}

async fn complete<P: SigningProvider>(
    mut leave: LeaveRequest,
    envelope_id: &str,
    state: &EnvelopeState,
    config: &Documenso,
    provider: &P,
) -> Result<()> {
    let pdf = match provider.download_signed(config, envelope_id).await {
        Outcome::Done(pdf) => pdf,
        // Not downloadable yet: stay `pending_signature`, the next sweep or webhook tries again.
        Outcome::Rejected(message) | Outcome::Unreachable(message) | Outcome::Unknown(message) => {
            return Err(Error::msg(message));
        }
    };

    let path = storage_dir().join(format!("{}-signed.pdf", leave.id));
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(Error::from)?;
    }
    tokio::fs::write(&path, pdf).await.map_err(Error::from)?;

    let completed_at = state
        .completed_at
        .as_deref()
        .and_then(|at| at.parse().ok())
        .unwrap_or_else(|| laravel::now().timestamp());
    let id = leave.id;
    update! { leave {
        status: COMPLETED.to_string(),
        signed_document_path: Some(path.to_string_lossy().into_owned()),
        completed_at: Some(completed_at),
        last_error: None::<String>,
    } }
    .await?;
    log_audit(0, "completed", id, json!({ "status": COMPLETED })).await
}

async fn finish(mut leave: LeaveRequest, status: &str, action: &str) -> Result<()> {
    let id = leave.id;
    update! { leave { status: status.to_string() } }.await?;
    log_audit(0, action, id, json!({ "status": status })).await
}

/// Sweep every request still waiting for signatures. Returns `(checked, finished)`; one failing
/// envelope never stops the rest.
pub async fn reconcile_all<P: SigningProvider>(
    config: &Documenso,
    provider: &P,
) -> Result<(usize, usize, Vec<String>)> {
    let waiting = LeaveRequest::query()
        .filter(LeaveRequest::status.eq(PENDING_SIGNATURE))
        .order_by(LeaveRequest::id)
        .get()
        .await?;
    let (mut finished, mut errors) = (0, Vec::new());
    for leave in &waiting {
        match reconcile(leave.id, config, provider).await {
            Ok(()) => {
                if find(leave.id).await?.status != PENDING_SIGNATURE {
                    finished += 1;
                }
            }
            Err(error) => errors.push(format!("cuti #{}: {error}", leave.id)),
        }
    }
    Ok((waiting.len(), finished, errors))
}

/// The leave request an envelope belongs to, via `external_refs`.
pub async fn leave_id_for_envelope(envelope_id: &str) -> Result<Option<i64>> {
    let reference = ExternalRef::query()
        .filter(ExternalRef::system.eq(SYSTEM))
        .filter(ExternalRef::entity_type.eq(ENTITY))
        .filter(ExternalRef::external_id.eq(envelope_id))
        .first()
        .await?;
    Ok(reference.map(|r| r.entity_id))
}

/// Queued by the webhook: the body is only a nudge, the status is fetched from the provider.
#[derive(Debug, Serialize, Deserialize, laravel::queue::Queueable)]
pub struct ReconcileLeaveJob {
    pub leave_id: i64,
}

#[job(queue = "sync", tries = 5, backoff = [10.seconds(), 1.minutes(), 5.minutes(), 15.minutes()], timeout = 2.minutes())]
impl ReconcileLeaveJob {
    async fn handle(self, documenso: laravel::config::Section<Documenso>) -> Result<()> {
        reconcile(self.leave_id, &documenso, &DocumensoSigning).await
    }
}
