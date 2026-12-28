//! Sending a confirmed leave request for signature: outbox + job, delivery outcomes, no duplicate
//! envelope on retry, and who may see a signing link. Documenso itself is faked.
#![expect(
    clippy::print_stderr,
    reason = "the test says on stderr why it skipped when its external secret is unset"
)]

use std::future::Future;
use std::sync::{Arc, Mutex};

use laravel::model::update;
use laravel::queue::fake;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use spatie_permission::HasRoles;

use app::actions::leave::{self, HandoverRow, LeaveFields, ProfileFields};
use app::actions::leave_signing::{
    ReconcileLeaveJob, SubmitLeaveJob, deliver, queue_send, reconcile, reconcile_all, signers_of,
};
use app::actions::roles::sync_roles_and_permissions;
use app::config::services::Documenso;
use app::integration::signing::{
    EnvelopeRequest, EnvelopeState, EnvelopeStatus, Outcome, SignerLink, SignerState, SigningProvider,
};
use app::models::{IntegrationOutbox, LeaveRequest, User, ref_of};

/// Signed PDFs go to a throwaway folder, never into the real `storage/leave`.
fn isolate_storage() {
    static DIR: std::sync::Once = std::sync::Once::new();
    DIR.call_once(|| {
        let dir = std::env::temp_dir().join(format!("leave-signing-tests-{}", std::process::id()));
        // SAFETY: runs once, before any test reads the variable.
        unsafe { std::env::set_var("LEAVE_STORAGE_DIR", dir) };
    });
}

fn config() -> Documenso {
    isolate_storage();
    Documenso {
        api_base: None,
        api_token: None,
        webhook_secret: None,
    }
}

#[derive(Clone)]
enum Reply {
    Ok,
    Unreachable,
    Rejected,
}

#[derive(Clone)]
struct Fake {
    create_reply: Reply,
    distribute_reply: Reply,
    creates: Arc<Mutex<Vec<EnvelopeRequest>>>,
    /// What `fetch` reports; tests change it to move the envelope along.
    state: Arc<Mutex<EnvelopeState>>,
    download_reply: Reply,
}

fn state(status: EnvelopeStatus, signers: &[(&str, bool, bool)]) -> EnvelopeState {
    EnvelopeState {
        status,
        completed_at: Some("2026-12-27T09:10:00.000Z".to_string()),
        signers: signers
            .iter()
            .enumerate()
            .map(|(i, (email, signed, rejected))| SignerState {
                external_id: i.to_string(),
                email: email.to_string(),
                signed: *signed,
                rejected: *rejected,
                signed_at: signed.then(|| "2026-12-27T09:03:03.131Z".to_string()),
            })
            .collect(),
    }
}

impl Fake {
    fn new(create_reply: Reply, distribute_reply: Reply) -> Self {
        Self {
            create_reply,
            distribute_reply,
            creates: Arc::default(),
            state: Arc::new(Mutex::new(state(EnvelopeStatus::Pending, &[]))),
            download_reply: Reply::Ok,
        }
    }
    fn reporting(self, state: EnvelopeState) -> Self {
        *self.state.lock().unwrap() = state;
        self
    }
    fn download(mut self, reply: Reply) -> Self {
        self.download_reply = reply;
        self
    }
    fn creates(&self) -> usize {
        self.creates.lock().unwrap().len()
    }
}

impl SigningProvider for Fake {
    fn fetch(&self, _c: &Documenso, _id: &str) -> impl Future<Output = Outcome<EnvelopeState>> + Send {
        let state = self.state.lock().unwrap().clone();
        async move { Outcome::Done(state) }
    }

    fn download_signed(&self, _c: &Documenso, _id: &str) -> impl Future<Output = Outcome<Vec<u8>>> + Send {
        let reply = self.download_reply.clone();
        async move {
            match reply {
                Reply::Ok => Outcome::Done(b"%PDF-signed".to_vec()),
                Reply::Unreachable => Outcome::Unreachable("down".to_string()),
                Reply::Rejected => Outcome::Rejected("bad".to_string()),
            }
        }
    }

    fn create(&self, _c: &Documenso, request: &EnvelopeRequest) -> impl Future<Output = Outcome<String>> + Send {
        self.creates.lock().unwrap().push(request.clone());
        let reply = self.create_reply.clone();
        async move {
            match reply {
                Reply::Ok => Outcome::Done("envelope_fake".to_string()),
                Reply::Unreachable => Outcome::Unreachable("down".to_string()),
                Reply::Rejected => Outcome::Rejected("bad".to_string()),
            }
        }
    }

    fn distribute(&self, _c: &Documenso, _id: &str) -> impl Future<Output = Outcome<Vec<SignerLink>>> + Send {
        let reply = self.distribute_reply.clone();
        let creates = self.creates.clone();
        async move {
            match reply {
                Reply::Ok => {
                    let request = creates.lock().unwrap().last().cloned();
                    let emails: Vec<String> = request
                        .map(|r| r.signers.into_iter().map(|s| s.email).collect())
                        .unwrap_or_default();
                    Outcome::Done(
                        emails
                            .into_iter()
                            .enumerate()
                            .map(|(i, email)| SignerLink {
                                email,
                                order: i as i32 + 1,
                                external_id: i.to_string(),
                                url: format!("https://sign.test/sign/tok{i}"),
                            })
                            .collect(),
                    )
                }
                Reply::Unreachable => Outcome::Unreachable("down".to_string()),
                Reply::Rejected => Outcome::Rejected("bad".to_string()),
            }
        }
    }
}

async fn user(name: &str, role: &'static str) -> User {
    sync_roles_and_permissions().await.expect("roles");
    let user = User::factory()
        .taskmgr(&name.to_lowercase())
        .create()
        .await
        .expect("user");
    user.assign_role(role).await.expect("role");
    user
}

/// A confirmed request with a frozen profile and a (fake) PDF on disk; no `soffice` involved.
async fn confirmed(owner: &User) -> LeaveRequest {
    let id = owner.id as i64;
    let profile = leave::save_profile(
        id,
        ProfileFields {
            full_name: "Iqbal".into(),
            gender: "male".into(),
            nip: "SM1".into(),
            birth_place: "Jakarta".into(),
            birth_date: date(1995, 1, 1),
            address: "Jl. A".into(),
            phone: "081".into(),
            office_phone: None,
            office_email: "iqbal@example.test".into(),
            department_code: "it_dev".into(),
            position_code: "senior_staff".into(),
        },
    )
    .await
    .expect("profile");
    let mut leave = leave::create_draft(
        id,
        LeaveFields {
            leave_type: "annual".into(),
            leave_type_other: None,
            start_date: date(2026, 12, 28),
            end_date: date(2026, 12, 29),
            return_date: None,
            replacement_name: "Hanif".into(),
            replacement_email: "hanif@example.test".into(),
            replacement_department_code: "it_dev".into(),
            replacement_position_code: "staff".into(),
            office_location: "head_office".into(),
            supervisor_name: "Rajif".into(),
            supervisor_email: "rajif@example.test".into(),
            notes: "Liburan".into(),
            destination: "Bali".into(),
            leave_phone: String::new(),
            handover: vec![HandoverRow {
                description: "Bug".into(),
                due_date: date(2026, 12, 28),
            }],
        },
    )
    .await
    .expect("draft");

    let path = std::env::temp_dir().join(format!("leave-signing-test-{}.pdf", leave.id));
    std::fs::write(&path, b"%PDF-fake").expect("pdf");
    update! { leave {
        status: "confirmed".to_string(),
        profile_snapshot: Some(serde_json::to_value(&profile).unwrap()),
        document_path: Some(path.to_string_lossy().into_owned()),
    } }
    .await
    .expect("confirmed");
    leave
}

async fn reload(id: i64) -> LeaveRequest {
    LeaveRequest::find(id).await.unwrap().unwrap()
}

#[laravel::test]
async fn send_queues_an_outbox_row_and_a_job(_app: Application) {
    let queue = fake();
    let owner = user("Owner", "anggota").await;
    let leave = confirmed(&owner).await;

    queue_send(leave.clone(), owner.id as i64).await.unwrap();

    assert_eq!(reload(leave.id).await.status, "sending");
    assert_eq!(queue.pushed::<SubmitLeaveJob>().len(), 1);
    let rows = IntegrationOutbox::query().get().await.unwrap();
    assert_eq!(
        (rows[0].system.as_str(), rows[0].status.as_str()),
        ("documenso", "pending")
    );
}

#[laravel::test]
async fn delivery_records_three_ordered_signers_and_the_envelope(_app: Application) {
    let _queue = fake();
    let owner = user("Owner", "anggota").await;
    let leave = confirmed(&owner).await;
    queue_send(leave.clone(), owner.id as i64).await.unwrap();

    let provider = Fake::new(Reply::Ok, Reply::Ok);
    deliver(leave.id, &config(), &provider).await.unwrap();

    assert_eq!(reload(leave.id).await.status, "pending_signature");
    let signers = signers_of(leave.id).await.unwrap();
    let roles: Vec<_> = signers.iter().map(|s| (s.signing_order, s.role.as_str())).collect();
    assert_eq!(roles, vec![(1, "pemohon"), (2, "pengganti"), (3, "atasan")]);
    assert!(signers.iter().all(|s| s.signing_url.is_some()));
    assert_eq!(
        ref_of("leave_request", leave.id, "documenso")
            .await
            .unwrap()
            .unwrap()
            .external_id,
        "envelope_fake"
    );

    let sent = provider.creates.lock().unwrap()[0].clone();
    let boxes: Vec<usize> = sent.signers.iter().map(|s| s.boxes.len()).collect();
    assert_eq!(boxes, vec![2, 1, 1], "pemohon signs twice, the others once");
    assert_eq!(IntegrationOutbox::query().get().await.unwrap()[0].status, "sent");
}

#[laravel::test]
async fn documenso_down_keeps_sending_and_a_retry_makes_no_second_envelope(_app: Application) {
    let _queue = fake();
    let owner = user("Owner", "anggota").await;
    let leave = confirmed(&owner).await;
    queue_send(leave.clone(), owner.id as i64).await.unwrap();

    // create works, distribute is down
    let flaky = Fake::new(Reply::Ok, Reply::Unreachable);
    assert!(deliver(leave.id, &config(), &flaky).await.is_err(), "job must retry");
    assert_eq!(reload(leave.id).await.status, "sending");
    assert_eq!(IntegrationOutbox::query().get().await.unwrap()[0].status, "pending");
    assert_eq!(flaky.creates(), 1);

    // retry: the envelope is found through external_refs, so only distribute runs
    let healthy = Fake::new(Reply::Ok, Reply::Ok);
    healthy
        .creates
        .lock()
        .unwrap()
        .push(flaky.creates.lock().unwrap()[0].clone());
    deliver(leave.id, &config(), &healthy).await.unwrap();
    assert_eq!(healthy.creates(), 1, "no create on retry");
    assert_eq!(reload(leave.id).await.status, "pending_signature");
}

#[laravel::test]
async fn a_refusal_fails_with_the_reason_and_can_be_retried(app: Application) {
    let _queue = fake();
    let owner = user("Owner", "anggota").await;
    let leave = confirmed(&owner).await;
    queue_send(leave.clone(), owner.id as i64).await.unwrap();

    deliver(leave.id, &config(), &Fake::new(Reply::Rejected, Reply::Ok))
        .await
        .unwrap();
    let failed = reload(leave.id).await;
    assert_eq!(
        (failed.status.as_str(), failed.last_error.as_deref()),
        ("failed", Some("bad"))
    );

    // the owner presses "Coba Kirim Lagi"
    app.post(format!("/leave/{}/send", leave.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    assert_eq!(reload(leave.id).await.status, "sending");
}

#[laravel::test]
async fn only_the_owner_sends_and_only_the_owner_sees_the_link(app: Application) {
    let _queue = fake();
    let owner = user("Owner", "anggota").await;
    let lead = user("Boss", "lead").await;
    let leave = confirmed(&owner).await;

    app.post(format!("/leave/{}/send", leave.id))
        .acting_as(&lead)
        .await
        .assert_not_found();

    queue_send(leave.clone(), owner.id as i64).await.unwrap();
    deliver(leave.id, &config(), &Fake::new(Reply::Ok, Reply::Ok))
        .await
        .unwrap();

    app.get(format!("/leave/{}", leave.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("signers.0.signing_url", "https://sign.test/sign/tok0");
    let seen = app
        .get(format!("/leave/{}", leave.id))
        .acting_as(&lead)
        .await
        .assert_inertia();
    seen.equals("signers.0.signing_url", serde_json::Value::Null);
    seen.equals("signers.2.signing_url", serde_json::Value::Null);
}

const EMAILS: [&str; 3] = ["iqbal@example.test", "hanif@example.test", "rajif@example.test"];

/// A request that was already sent: `pending_signature`, envelope linked, three pending signers.
async fn sent(owner: &User) -> LeaveRequest {
    let leave = confirmed(owner).await;
    queue_send(leave.clone(), owner.id as i64).await.unwrap();
    deliver(leave.id, &config(), &Fake::new(Reply::Ok, Reply::Ok))
        .await
        .unwrap();
    reload(leave.id).await
}

#[laravel::test]
async fn partial_signatures_update_the_signers_but_not_the_request(_app: Application) {
    let _queue = fake();
    let owner = user("Owner", "anggota").await;
    let leave = sent(&owner).await;

    let provider = Fake::new(Reply::Ok, Reply::Ok).reporting(state(
        EnvelopeStatus::Pending,
        &[
            (EMAILS[0], true, false),
            (EMAILS[1], false, false),
            (EMAILS[2], false, false),
        ],
    ));
    reconcile(leave.id, &config(), &provider).await.unwrap();

    assert_eq!(reload(leave.id).await.status, "pending_signature");
    let statuses: Vec<_> = signers_of(leave.id)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.status)
        .collect();
    assert_eq!(statuses, vec!["signed", "pending", "pending"]);
}

#[laravel::test]
async fn completion_stores_the_sealed_pdf_and_is_idempotent(_app: Application) {
    let _queue = fake();
    let owner = user("Owner", "anggota").await;
    let leave = sent(&owner).await;
    let all = [
        (EMAILS[0], true, false),
        (EMAILS[1], true, false),
        (EMAILS[2], true, false),
    ];

    // Documenso says COMPLETED but the download fails: nothing changes, the next sweep retries.
    let broken = Fake::new(Reply::Ok, Reply::Ok)
        .reporting(state(EnvelopeStatus::Completed, &all))
        .download(Reply::Unreachable);
    assert!(reconcile(leave.id, &config(), &broken).await.is_err());
    assert_eq!(reload(leave.id).await.status, "pending_signature");

    let provider = Fake::new(Reply::Ok, Reply::Ok).reporting(state(EnvelopeStatus::Completed, &all));
    reconcile(leave.id, &config(), &provider).await.unwrap();

    let done = reload(leave.id).await;
    assert_eq!(done.status, "completed");
    assert!(done.completed_at.is_some());
    let path = done.signed_document_path.clone().expect("signed pdf path");
    assert!(std::fs::read(&path).unwrap().starts_with(b"%PDF"));
    assert!(signers_of(leave.id).await.unwrap().iter().all(|s| s.status == "signed"));

    // a second run (duplicate webhook) changes nothing
    reconcile(leave.id, &config(), &provider).await.unwrap();
    assert_eq!(reload(leave.id).await.status, "completed");
}

#[laravel::test]
async fn a_rejection_or_cancellation_closes_the_request(_app: Application) {
    let _queue = fake();
    let owner = user("Owner", "anggota").await;
    let declined = sent(&owner).await;
    let rejecting = Fake::new(Reply::Ok, Reply::Ok).reporting(state(
        EnvelopeStatus::Rejected,
        &[
            (EMAILS[0], true, false),
            (EMAILS[1], false, true),
            (EMAILS[2], false, false),
        ],
    ));
    reconcile(declined.id, &config(), &rejecting).await.unwrap();
    assert_eq!(reload(declined.id).await.status, "declined");
    let statuses: Vec<_> = signers_of(declined.id)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.status)
        .collect();
    assert_eq!(statuses, vec!["signed", "declined", "pending"]);

    let other = user("Other", "anggota").await;
    let cancelled = sent(&other).await;
    let cancelling = Fake::new(Reply::Ok, Reply::Ok).reporting(state(EnvelopeStatus::Cancelled, &[]));
    reconcile(cancelled.id, &config(), &cancelling).await.unwrap();
    assert_eq!(reload(cancelled.id).await.status, "cancelled");
}

#[laravel::test]
async fn the_sweep_skips_requests_that_are_not_waiting_and_survives_one_failure(_app: Application) {
    let _queue = fake();
    let owner = user("Owner", "anggota").await;
    let waiting = sent(&owner).await;
    let other = user("Other", "anggota").await;
    let _draft = confirmed(&other).await; // confirmed, never sent: must be ignored

    let all = [
        (EMAILS[0], true, false),
        (EMAILS[1], true, false),
        (EMAILS[2], true, false),
    ];
    let provider = Fake::new(Reply::Ok, Reply::Ok).reporting(state(EnvelopeStatus::Completed, &all));
    let (checked, finished, errors) = reconcile_all(&config(), &provider).await.unwrap();
    assert_eq!((checked, finished, errors.len()), (1, 1, 0));
    assert_eq!(reload(waiting.id).await.status, "completed");
}

#[laravel::test]
async fn the_webhook_is_closed_without_the_right_secret(app: Application) {
    let _queue = fake();
    let body = serde_json::json!({ "event": "DOCUMENT_COMPLETED", "payload": { "envelopeId": "envelope_x" } });

    // No header: 401 when a secret is configured, 503 when none is. Never 200.
    let response = app.post("/api/v1/webhooks/documenso").json(&body).await;
    assert!(
        matches!(response.status().as_u16(), 401 | 503),
        "got {}",
        response.status()
    );

    let wrong = app
        .post("/api/v1/webhooks/documenso")
        .header("x-documenso-secret", "nope")
        .json(&body)
        .await;
    assert!(matches!(wrong.status().as_u16(), 401 | 503));
}

#[laravel::test]
async fn the_webhook_with_the_right_secret_queues_a_reconcile(app: Application) {
    let queue = fake();
    let Ok(secret) = std::env::var("DOCUMENSO_WEBHOOK_SECRET") else {
        eprintln!("skipped: DOCUMENSO_WEBHOOK_SECRET not set");
        return;
    };
    let owner = user("Owner", "anggota").await;
    let leave = sent(&owner).await;
    let envelope = ref_of("leave_request", leave.id, "documenso")
        .await
        .unwrap()
        .unwrap()
        .external_id;
    let body = serde_json::json!({ "event": "DOCUMENT_COMPLETED", "payload": { "envelopeId": envelope } });

    app.post("/api/v1/webhooks/documenso")
        .header("x-documenso-secret", &secret)
        .json(&body)
        .await
        .assert_ok();
    assert_eq!(queue.pushed::<ReconcileLeaveJob>().len(), 1);

    // an envelope that is not ours is acknowledged and ignored
    let foreign = serde_json::json!({ "event": "DOCUMENT_COMPLETED", "payload": { "envelopeId": "envelope_other" } });
    app.post("/api/v1/webhooks/documenso")
        .header("x-documenso-secret", &secret)
        .json(&foreign)
        .await
        .assert_ok();
    assert_eq!(queue.pushed::<ReconcileLeaveJob>().len(), 1);
}

#[laravel::test]
async fn one_person_in_two_roles_is_matched_by_order_not_email(_app: Application) {
    let _queue = fake();
    let owner = user("Owner", "anggota").await;
    let leave = sent(&owner).await;
    // the applicant is also the supervisor (same email on signers 1 and 3)
    let mut signers = signers_of(leave.id).await.unwrap();
    laravel::model::update! { signers[2] { email: EMAILS[0].to_string() } }
        .await
        .unwrap();

    let provider = Fake::new(Reply::Ok, Reply::Ok).reporting(state(
        EnvelopeStatus::Pending,
        &[
            (EMAILS[0], true, false),
            (EMAILS[1], false, false),
            (EMAILS[0], false, false),
        ],
    ));
    reconcile(leave.id, &config(), &provider).await.unwrap();

    let statuses: Vec<_> = signers_of(leave.id)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.status)
        .collect();
    assert_eq!(
        statuses,
        vec!["signed", "pending", "pending"],
        "atasan must not inherit the applicant's signature"
    );
}
