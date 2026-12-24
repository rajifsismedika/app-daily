//! Editing a worklog: date, hours and description, for the owner only, in every delivery state.
//! TaskMgr is faked either at the HTTP client (what the handler really sends) or at the gateway
//! seam (what the delivery job decides from the card).

use laravel::http::client;
use laravel::model::update;
use laravel::queue::fake;
use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::worklog::{SendWorklogJob, deliver_worklog, queue_entry, store_web_session, trx_of};
use app::config::services::TaskMgr;
use app::integration::taskmgr::{CardOutcome, WebSession, WorklogOutcome};
use app::models::{IntegrationOutbox, NEEDS_CHECK, QUEUED, SENT, TaskCache, User, WorklogEntry, ref_of};

mod common;
use common::{FakeGateway, Reply, card_html, row};

const TASK: &str = "T-1";
const AUTHOR: &str = "dev.user";

fn today() -> String {
    laravel::time::today().to_string()
}

fn yesterday() -> String {
    laravel::time::today().yesterday().expect("yesterday").to_string()
}

fn tomorrow() -> String {
    laravel::time::today().tomorrow().expect("tomorrow").to_string()
}

fn taskmgr() -> TaskMgr {
    TaskMgr {
        base_url: "https://taskmgr.test".to_string(),
        api_token: None,
        service_user: Some("kpi-service".to_string()),
        service_password: Some("service-secret".to_string()),
    }
}

async fn user(username: &str, role: &str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let user = User::factory().taskmgr(username).create().await.expect("user created");
    user.assign_role(role).await.expect("role assigned");
    user
}

async fn mirrored_task() {
    let mut task = TaskCache::factory().create().await.expect("task");
    update!(task {
        external_id: TASK.to_string()
    })
    .await
    .expect("task shaped");
}

async fn login(user: &User) {
    store_web_session(
        user.id as i64,
        &WebSession {
            cookie: "taskmgn_session=abc; taskmgn_csrf=def".to_string(),
            csrf_token: "def".to_string(),
        },
    )
    .await
    .expect("session stored");
}

fn form(date: &str, hours: &str, description: &str) -> Vec<(String, String)> {
    vec![
        ("work_date".to_string(), date.to_string()),
        ("hours".to_string(), hours.to_string()),
        ("description".to_string(), description.to_string()),
    ]
}

/// A queued entry of `owner` (2.00h today, "Tulis laporan") for the mirrored task.
async fn queued(owner: &User) -> WorklogEntry {
    queue_entry(
        owner,
        &taskmgr(),
        TASK,
        laravel::time::today(),
        "2.00".parse().expect("decimal"),
        "Tulis laporan",
    )
    .await
    .expect("entry queued")
}

/// An entry delivered through the fake gateway, so it is sent and its trx id is stored.
async fn delivered(owner: &User, gateway: &FakeGateway) -> WorklogEntry {
    let entry = queued(owner).await;
    login(owner).await;
    deliver_worklog(entry.id, &taskmgr(), gateway).await.expect("delivered");
    WorklogEntry::find_or_fail(entry.id).await.expect("entry")
}

/// A sent entry from before trx ids were stored: sent status, no trx reference.
async fn legacy_sent(owner: &User) -> WorklogEntry {
    let mut entry = queued(owner).await;
    update!(entry {
        status: SENT.to_string()
    })
    .await
    .expect("marked sent");
    entry
}

async fn outbox_rows(entry: &WorklogEntry) -> Vec<IntegrationOutbox> {
    IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq("worklog_entry"))
        .filter(IntegrationOutbox::entity_id.eq(entry.id))
        .order_by(IntegrationOutbox::id)
        .get()
        .await
        .expect("outbox rows")
}

async fn reload(entry: &WorklogEntry) -> WorklogEntry {
    WorklogEntry::find_or_fail(entry.id).await.expect("reloaded")
}

#[laravel::test]
async fn a_delivered_worklog_keeps_its_trx_id_apart_from_the_task_reference(_app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    let gateway = FakeGateway::new(AUTHOR).with_rows(vec![row("100", "2026-01-01", "1", "Lama", AUTHOR)]);

    let entry = delivered(&owner, &gateway).await;

    assert_eq!(entry.status, SENT);
    assert_eq!(trx_of(entry.id).await.expect("trx").as_deref(), Some("152100"));
    let task = ref_of("worklog_entry", entry.id, "taskmgr")
        .await
        .expect("ref")
        .expect("task ref");
    assert_eq!(task.external_id, TASK, "the task reference is untouched");
    assert_eq!(gateway.calls_of("create").len(), 1);
    assert_eq!(
        gateway.calls_of("create")[0].hours,
        "2.00",
        "hours go out as a two-place decimal"
    );
}

#[laravel::test]
async fn a_create_answered_without_proof_in_the_card_is_never_marked_sent(_app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();

    for reply in [
        Reply::Unchanged,
        Reply::Raw(WorklogOutcome::NeedsCheck("2xx tanpa kartu".to_string())),
    ] {
        let entry = queued(&owner).await;
        login(&owner).await;
        let gateway = FakeGateway::new(AUTHOR).creating(reply);

        deliver_worklog(entry.id, &taskmgr(), &gateway).await.expect("recorded");

        let entry = reload(&entry).await;
        assert_eq!(entry.status, NEEDS_CHECK);
        assert!(trx_of(entry.id).await.expect("trx").is_none());
        assert_eq!(outbox_rows(&entry).await[0].status, "needs_check");

        WorklogEntry::query().delete().await.expect("cleanup");
    }
}

#[laravel::test]
async fn a_row_by_another_author_does_not_count_as_our_new_worklog(_app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    let entry = queued(&owner).await;
    login(&owner).await;
    let gateway = FakeGateway::new("Orang Lain");

    deliver_worklog(entry.id, &taskmgr(), &gateway).await.expect("recorded");

    assert_eq!(reload(&entry).await.status, NEEDS_CHECK);
}

#[laravel::test]
async fn a_resend_after_needs_check_reads_the_card_first_and_never_posts_a_duplicate(_app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    let entry = queued(&owner).await;
    login(&owner).await;
    // The first post timed out, but TaskMgr had stored the row.
    let timed_out = FakeGateway::new(AUTHOR).creating(Reply::Raw(WorklogOutcome::NeedsCheck("timeout".to_string())));
    deliver_worklog(entry.id, &taskmgr(), &timed_out)
        .await
        .expect("recorded");
    assert_eq!(reload(&entry).await.status, NEEDS_CHECK);

    let landed = row("777", &today(), "2.00", "Tulis laporan", AUTHOR);
    let gateway = FakeGateway::new(AUTHOR).with_rows(vec![landed]);
    let mut again = reload(&entry).await;
    update!(again {
        status: QUEUED.to_string()
    })
    .await
    .expect("resend");
    deliver_worklog(entry.id, &taskmgr(), &gateway)
        .await
        .expect("delivered");

    assert!(gateway.calls_of("create").is_empty(), "no second create");
    assert_eq!(gateway.calls_of("read").len(), 1);
    assert_eq!(reload(&entry).await.status, SENT);
    assert_eq!(trx_of(entry.id).await.expect("trx").as_deref(), Some("777"));
}

#[laravel::test]
async fn a_resend_posts_once_when_the_card_shows_the_worklog_never_landed(_app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    let entry = queued(&owner).await;
    login(&owner).await;
    let timed_out = FakeGateway::new(AUTHOR).creating(Reply::Raw(WorklogOutcome::NeedsCheck("timeout".to_string())));
    deliver_worklog(entry.id, &taskmgr(), &timed_out)
        .await
        .expect("recorded");

    let gateway = FakeGateway::new(AUTHOR);
    let mut again = reload(&entry).await;
    update!(again {
        status: QUEUED.to_string()
    })
    .await
    .expect("resend");
    deliver_worklog(entry.id, &taskmgr(), &gateway)
        .await
        .expect("delivered");

    assert_eq!(gateway.calls_of("create").len(), 1);
    assert_eq!(reload(&entry).await.status, SENT);
}

#[laravel::test]
async fn a_resend_that_cannot_read_the_card_stays_needs_check_and_posts_nothing(_app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    let entry = queued(&owner).await;
    login(&owner).await;
    let timed_out = FakeGateway::new(AUTHOR).creating(Reply::Raw(WorklogOutcome::NeedsCheck("timeout".to_string())));
    deliver_worklog(entry.id, &taskmgr(), &timed_out)
        .await
        .expect("recorded");

    let gateway = FakeGateway::new(AUTHOR).reading(CardOutcome::Unavailable("halaman error".to_string()));
    let mut again = reload(&entry).await;
    update!(again {
        status: QUEUED.to_string()
    })
    .await
    .expect("resend");
    deliver_worklog(entry.id, &taskmgr(), &gateway).await.expect("recorded");

    assert!(gateway.calls_of("create").is_empty());
    assert_eq!(reload(&entry).await.status, NEEDS_CHECK);
}

#[laravel::test]
async fn guests_cannot_edit_worklogs(app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    mirrored_task().await;
    let entry = queued(&owner).await;

    app.get(format!("/worklogs/{}/edit", entry.id))
        .await
        .assert_redirect_to("/login");
    app.put(format!("/worklogs/{}", entry.id))
        .form(form(&today(), "1.00", "Tanpa login"))
        .await
        .assert_redirect_to("/login");

    assert_eq!(reload(&entry).await.description, "Tulis laporan");
}

#[laravel::test]
async fn neither_another_member_nor_a_lead_may_edit_someone_elses_worklog(app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let member = user("other.user", "anggota").await;
    let lead = user("lead.user", "lead").await;
    let _queue = fake();
    let http = client::fake();
    mirrored_task().await;
    let entry = queued(&owner).await;

    for stranger in [&member, &lead] {
        app.get(format!("/worklogs/{}/edit", entry.id))
            .acting_as(stranger)
            .await
            .assert_not_found();
        app.put(format!("/worklogs/{}", entry.id))
            .acting_as(stranger)
            .form(form(&yesterday(), "1.00", "Dibajak"))
            .await
            .assert_not_found();
    }

    let untouched = reload(&entry).await;
    assert_eq!(untouched.description, "Tulis laporan");
    assert_eq!(untouched.work_date.to_string(), today());
    http.assert_nothing_sent();
}

#[laravel::test]
async fn invalid_input_writes_nothing_and_sends_nothing(app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    let http = client::fake();
    mirrored_task().await;
    let entry = queued(&owner).await;
    let gateway = FakeGateway::new(AUTHOR);
    login(&owner).await;
    deliver_worklog(entry.id, &taskmgr(), &gateway)
        .await
        .expect("delivered");

    for (date, hours, description, field) in [
        (tomorrow(), "1.00", "Besok", "work_date"),
        (today(), "0", "Nol jam", "hours"),
        (today(), "24.5", "Kebanyakan", "hours"),
        (today(), "1.005", "Tiga desimal", "hours"),
        (today(), "1.00", "ab", "description"),
    ] {
        app.put(format!("/worklogs/{}", entry.id))
            .acting_as(&owner)
            .from(&format!("/worklogs/{}/edit", entry.id))
            .form(form(&date, hours, description))
            .await
            .assert_redirect_back_with_errors(&[field]);
    }

    let untouched = reload(&entry).await;
    assert_eq!(untouched.description, "Tulis laporan");
    assert_eq!(untouched.status, SENT);
    assert_eq!(outbox_rows(&entry).await.len(), 1, "no edit row was written");
    http.assert_nothing_sent();
}

#[laravel::test]
async fn editing_a_queued_entry_changes_the_row_payload_and_key_without_sending(app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let queue = fake();
    let http = client::fake();
    mirrored_task().await;
    let entry = queued(&owner).await;

    app.put(format!("/worklogs/{}", entry.id))
        .acting_as(&owner)
        .from("/worklogs")
        .form(form(&yesterday(), "3.50", "Laporan direvisi"))
        .await
        .assert_redirect_to("/worklogs");

    let updated = reload(&entry).await;
    assert_eq!(updated.status, QUEUED);
    assert_eq!(updated.work_date.to_string(), yesterday());
    assert_eq!(updated.hours.normalized().to_string(), "3.5");
    assert_eq!(updated.description, "Laporan direvisi");
    assert_ne!(updated.idempotency_key, entry.idempotency_key);

    let outbox = outbox_rows(&entry).await;
    assert_eq!(outbox.len(), 1, "still one create, no edit row");
    assert_eq!(outbox[0].event_type, "worklog.sent");
    assert_eq!(outbox[0].payload["hours"], "3.50");
    assert_eq!(outbox[0].payload["work_date"], yesterday());
    assert_eq!(outbox[0].payload["description"], "Laporan direvisi");
    http.assert_nothing_sent();
    assert_eq!(
        queue.pushed::<SendWorklogJob>().len(),
        1,
        "only the original delivery job"
    );
}

#[laravel::test]
async fn editing_a_sent_worklog_posts_the_edit_to_its_trx_and_proves_it_in_the_card(app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    mirrored_task().await;
    let entry = delivered(&owner, &FakeGateway::new(AUTHOR)).await;
    let trx = trx_of(entry.id).await.expect("trx").expect("stored");

    let edited = {
        let mut edited = row(&trx, &yesterday(), "3.50", "Laporan direvisi", AUTHOR);
        edited.edited = true;
        edited
    };
    let http = client::fake().with(&format!("*/tasks/{TASK}/worklogs/{trx}"), card_html(&[edited]));

    app.put(format!("/worklogs/{}", entry.id))
        .acting_as(&owner)
        .from("/worklogs")
        .form(form(&yesterday(), "3.50", "Laporan direvisi"))
        .await
        .assert_redirect_to("/worklogs")
        .assert_session_has("success", "Worklog diperbarui di TaskMgr.");

    http.assert_sent_count(1);
    http.assert_sent(|request| {
        request.url().ends_with(&format!("/tasks/{TASK}/worklogs/{trx}"))
            && request.has_header("X-CSRF-Token", "def")
            && request.data()["hours"] == "3.50"
            && request.data()["date"] == yesterday().as_str()
            && request.data()["description"] == "Laporan direvisi"
    });

    let updated = reload(&entry).await;
    assert_eq!(updated.status, SENT);
    assert_eq!(updated.description, "Laporan direvisi");
    assert_eq!(updated.work_date.to_string(), yesterday());
    assert!(updated.last_error.is_none());
    let outbox = outbox_rows(&entry).await;
    assert_eq!(outbox.len(), 2);
    assert_eq!(outbox[1].event_type, "worklog.updated");
    assert_eq!(outbox[1].status, "sent");
    assert_eq!(trx_of(entry.id).await.expect("trx").as_deref(), Some(trx.as_str()));
}

#[laravel::test]
async fn an_edit_answered_with_the_old_values_is_not_marked_sent(app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    mirrored_task().await;
    let entry = delivered(&owner, &FakeGateway::new(AUTHOR)).await;
    let trx = trx_of(entry.id).await.expect("trx").expect("stored");
    let _http = client::fake().with(
        &format!("*/tasks/{TASK}/worklogs/{trx}"),
        card_html(&[row(&trx, &today(), "2.00", "Tulis laporan", AUTHOR)]),
    );

    app.put(format!("/worklogs/{}", entry.id))
        .acting_as(&owner)
        .from("/worklogs")
        .form(form(&yesterday(), "3.50", "Laporan direvisi"))
        .await
        .assert_redirect_to("/worklogs");

    let updated = reload(&entry).await;
    assert_ne!(updated.status, SENT, "TaskMgr did not show the change");
    assert!(updated.last_error.expect("reason kept").contains("tidak menerapkan"));
    let pending = outbox_rows(&entry).await.pop().expect("edit row");
    assert_eq!(pending.event_type, "worklog.updated");
    assert_ne!(pending.status, "sent");
    assert_eq!(pending.payload["description"], "Laporan direvisi");
}

#[laravel::test]
async fn an_edit_answered_without_a_card_needs_a_check(app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    mirrored_task().await;
    let entry = delivered(&owner, &FakeGateway::new(AUTHOR)).await;
    let trx = trx_of(entry.id).await.expect("trx").expect("stored");
    let _http = client::fake().with(&format!("*/tasks/{TASK}/worklogs/{trx}"), "<p>ok?</p>");

    app.put(format!("/worklogs/{}", entry.id))
        .acting_as(&owner)
        .from("/worklogs")
        .form(form(&yesterday(), "3.50", "Laporan direvisi"))
        .await
        .assert_redirect_to("/worklogs");

    let updated = reload(&entry).await;
    assert_eq!(updated.status, NEEDS_CHECK);
    assert_eq!(updated.description, "Laporan direvisi", "the owner's input is kept");
    assert_eq!(outbox_rows(&entry).await.pop().expect("edit row").status, "needs_check");
}

#[laravel::test]
async fn an_unreachable_taskmgr_keeps_the_edit_pending_and_the_retry_sends_the_edit_not_a_create(app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let queue = fake();
    mirrored_task().await;
    let gateway = FakeGateway::new(AUTHOR);
    let entry = delivered(&owner, &gateway).await;
    let trx = trx_of(entry.id).await.expect("trx").expect("stored");
    let _down = client::fake().with("*/tasks/*", client::failed_connection());

    app.put(format!("/worklogs/{}", entry.id))
        .acting_as(&owner)
        .from("/worklogs")
        .form(form(&yesterday(), "3.50", "Laporan direvisi"))
        .await
        .assert_redirect_to("/worklogs");

    let waiting = reload(&entry).await;
    assert_eq!(waiting.status, QUEUED);
    assert_eq!(waiting.description, "Laporan direvisi", "the local change is kept");
    let pending = outbox_rows(&entry).await.pop().expect("edit row");
    assert_eq!(pending.event_type, "worklog.updated");
    assert_eq!(pending.status, "failed");
    assert!(pending.next_attempt_at.is_some());
    assert_eq!(pending.payload["hours"], "3.50");
    assert_eq!(pending.payload["description"], "Laporan direvisi");
    assert!(!queue.pushed::<SendWorklogJob>().is_empty());

    deliver_worklog(entry.id, &taskmgr(), &gateway)
        .await
        .expect("retry delivers");

    assert_eq!(gateway.calls_of("create").len(), 1, "no second create");
    let edits = gateway.calls_of("update");
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].trx_id.as_deref(), Some(trx.as_str()));
    assert_eq!(edits[0].hours, "3.50");
    assert_eq!(reload(&entry).await.status, SENT);
}

#[laravel::test]
async fn an_expired_session_keeps_the_edit_pending_until_the_flush_sends_it(app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    mirrored_task().await;
    let gateway = FakeGateway::new(AUTHOR);
    let entry = delivered(&owner, &gateway).await;
    app::actions::worklog::forget_web_session(owner.id as i64)
        .await
        .expect("session gone");
    let http = client::fake();

    app.put(format!("/worklogs/{}", entry.id))
        .acting_as(&owner)
        .from("/worklogs")
        .form(form(&yesterday(), "3.50", "Laporan direvisi"))
        .await
        .assert_redirect_to("/worklogs");

    http.assert_nothing_sent();
    let waiting = reload(&entry).await;
    assert_eq!(waiting.status, QUEUED);
    assert!(waiting.last_error.expect("asks to log in").contains("kedaluwarsa"));
    let pending = outbox_rows(&entry).await.pop().expect("edit row");
    assert_eq!(
        (pending.event_type.as_str(), pending.status.as_str()),
        ("worklog.updated", "pending")
    );

    login(&owner).await;
    assert_eq!(
        app::actions::worklog::flush_queued(owner.id as i64)
            .await
            .expect("flush"),
        1
    );
    deliver_worklog(entry.id, &taskmgr(), &gateway)
        .await
        .expect("delivered");

    assert_eq!(
        gateway.calls_of("create").len(),
        1,
        "the flush sends the edit, not a create"
    );
    assert_eq!(gateway.calls_of("update").len(), 1);
    assert_eq!(reload(&entry).await.status, SENT);
}

#[laravel::test]
async fn a_legacy_sent_worklog_is_matched_once_by_its_values_and_then_edited(app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    mirrored_task().await;
    let entry = legacy_sent(&owner).await;
    login(&owner).await;
    let old = row("555", &today(), "2.00", "Tulis laporan", AUTHOR);
    let mut moved = old.clone();
    moved.date = yesterday();
    moved.hours = "3.50".to_string();
    moved.description = "Laporan direvisi".to_string();
    moved.edited = true;
    let http = client::fake()
        .with(&format!("*/tasks/{TASK}/worklogs/555"), card_html(&[moved]))
        .with(
            &format!("*/tasks/{TASK}"),
            card_html(&[row("1", &today(), "9", "Lain", "Orang Lain"), old]),
        );

    app.put(format!("/worklogs/{}", entry.id))
        .acting_as(&owner)
        .from("/worklogs")
        .form(form(&yesterday(), "3.50", "Laporan direvisi"))
        .await
        .assert_redirect_to("/worklogs");

    http.assert_sent(|request| request.url().ends_with(&format!("/tasks/{TASK}/worklogs/555")));
    assert_eq!(trx_of(entry.id).await.expect("trx").as_deref(), Some("555"));
    assert_eq!(reload(&entry).await.status, SENT);
}

#[laravel::test]
async fn a_legacy_worklog_with_no_or_several_matching_rows_is_blocked_and_nothing_changes(app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    mirrored_task().await;
    let entry = legacy_sent(&owner).await;
    login(&owner).await;
    let ours = row("555", &today(), "2.00", "Tulis laporan", AUTHOR);
    let twin = row("556", &today(), "2.00", "Tulis laporan", AUTHOR);

    for rows in [vec![row("1", &today(), "9", "Lain", AUTHOR)], vec![ours, twin]] {
        let http = client::fake().with(&format!("*/tasks/{TASK}"), card_html(&rows));

        app.put(format!("/worklogs/{}", entry.id))
            .acting_as(&owner)
            .from(&format!("/worklogs/{}/edit", entry.id))
            .form(form(&yesterday(), "3.50", "Laporan direvisi"))
            .await
            .assert_redirect_back_with_errors(&["description"]);

        http.assert_sent_count(1);
        http.assert_sent(|request| request.method() == "GET");
        let untouched = reload(&entry).await;
        assert_eq!(untouched.description, "Tulis laporan");
        assert_eq!(untouched.status, SENT);
        assert!(trx_of(entry.id).await.expect("trx").is_none(), "nothing was guessed");
        assert_eq!(outbox_rows(&entry).await.len(), 1);
    }
}

#[laravel::test]
async fn the_edit_page_shows_the_sync_state_of_any_status(app: Application) {
    let owner = user(AUTHOR, "anggota").await;
    let _queue = fake();
    mirrored_task().await;
    let entry = delivered(&owner, &FakeGateway::new(AUTHOR)).await;

    app.get(format!("/worklogs/{}/edit", entry.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Worklogs/Edit")
        .equals("entry.status", SENT)
        .equals("entry.attempts", 1);
}
