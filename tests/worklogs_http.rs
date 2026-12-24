use laravel::http::client;
use laravel::model::update;
use laravel::queue::fake;
use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::worklog::{SendWorklogJob, idempotency_key_for};
use app::models::{
    ALREADY_EXISTS, IntegrationOutbox, NEEDS_CHECK, QUEUED, SENT, TaskCache, User, WorklogEntry, ref_of,
};

const TASK: &str = "T-1";

fn today() -> String {
    laravel::time::today().to_string()
}

fn yesterday() -> String {
    laravel::time::today()
        .yesterday()
        .expect("a valid yesterday")
        .to_string()
}

fn tomorrow() -> String {
    laravel::time::today().tomorrow().expect("a valid tomorrow").to_string()
}

async fn user_with_role(username: &str, taskmgr_user_id: &str, role: &str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let mut user = User::factory().taskmgr(username).create().await.expect("user created");
    update!(user {
        taskmgr_user_id: Some(taskmgr_user_id.to_string()),
    })
    .await
    .expect("taskmgr id stored");
    user.assign_role(role).await.expect("role assigned");
    user
}

/// A task in the local mirror; the worklog form only accepts tasks that exist there.
async fn mirrored_task(external_id: &str) -> TaskCache {
    let mut task = TaskCache::factory().create().await.expect("task created");
    update!(task {
        external_id: external_id.to_string(),
    })
    .await
    .expect("external id set");
    task
}

async fn entry_for(owner: &User, status: &str, description: &str) -> WorklogEntry {
    let mut entry = WorklogEntry::factory().create().await.expect("entry created");
    update!(entry {
        employee_id: owner.id as i64,
        status: status.to_string(),
        description: description.to_string(),
        last_error: Some("TaskMgr 500".to_string()),
        idempotency_key: format!("key-{description}-{status}"),
    })
    .await
    .expect("entry shaped");
    entry
}

fn form(extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = vec![
        ("work_date".to_string(), today()),
        ("hours".to_string(), "2.50".to_string()),
        ("description".to_string(), "Rapikan form worklog".to_string()),
    ];
    for (key, value) in extra {
        pairs.retain(|(existing, _)| existing != key);
        pairs.push((key.to_string(), value.to_string()));
    }
    pairs
}

#[laravel::test]
async fn guests_cannot_reach_any_worklog_route(app: Application) {
    app.get("/worklogs").await.assert_redirect_to("/login");

    app.post(format!("/tasks/{TASK}/worklogs"))
        .json(serde_json::json!({ "work_date": today(), "hours": "2.00", "description": "Guest" }))
        .await
        .assert_status(401);

    app.post("/worklogs/1/resolve")
        .json(serde_json::json!({ "resolution": "resend" }))
        .await
        .assert_status(401);

    app.post("/worklogs/flush")
        .json(serde_json::json!({}))
        .await
        .assert_status(401);

    assert_eq!(
        WorklogEntry::query().count().await.expect("count"),
        0,
        "nothing written for a guest"
    );
}

#[laravel::test]
async fn the_owner_queues_one_entry_with_its_outbox_row_and_task_reference(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let queue = fake();
    mirrored_task(TASK).await;

    app.post(format!("/tasks/{TASK}/worklogs"))
        .acting_as(&member)
        .from("/tasks")
        .form(form(&[]))
        .await
        .assert_redirect_back()
        .assert_session_has(
            "success",
            "Worklog masuk antrean. Status kirimnya bisa dipantau di halaman Worklog.",
        );

    let entries = WorklogEntry::query().get().await.expect("entries");
    assert_eq!(entries.len(), 1, "exactly one entry");
    assert_eq!(entries[0].employee_id, member.id as i64);
    assert_eq!(entries[0].status, QUEUED);
    assert_eq!(entries[0].hours.normalized().to_string(), "2.5");
    assert_eq!(entries[0].work_date.to_string(), today());
    assert_eq!(entries[0].attempts, 0);

    let outbox = app::models::IntegrationOutbox::query()
        .filter(app::models::IntegrationOutbox::entity_type.eq("worklog_entry"))
        .get()
        .await
        .expect("outbox rows");
    assert_eq!(outbox.len(), 1, "one outbox row");

    let reference = ref_of("worklog_entry", entries[0].id, "taskmgr")
        .await
        .expect("ext ref query")
        .expect("task reference");
    assert_eq!(reference.external_id, TASK);

    assert_eq!(queue.pushed::<SendWorklogJob>().len(), 1, "delivery dispatched once");
}

#[laravel::test]
async fn a_repeated_submission_flashes_instead_of_writing_a_second_row(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let _queue = fake();
    mirrored_task(TASK).await;

    for _ in 0..2 {
        app.post(format!("/tasks/{TASK}/worklogs"))
            .acting_as(&member)
            .from("/tasks")
            .form(form(&[]))
            .await
            .assert_redirect_back();
    }

    let duplicate = app
        .post(format!("/tasks/{TASK}/worklogs"))
        .acting_as(&member)
        .from("/tasks")
        .form(form(&[]))
        .await;

    duplicate.assert_session_has(
        "success",
        "Worklog ini sudah pernah dicatat, jadi tidak dikirim dua kali.",
    );
    assert_eq!(
        WorklogEntry::query().count().await.expect("count"),
        1,
        "no duplicate row"
    );
}

#[laravel::test]
async fn invalid_hours_a_future_date_and_an_empty_description_write_nothing(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let _queue = fake();
    mirrored_task(TASK).await;

    for hours in ["0", "25", "1.234"] {
        app.post(format!("/tasks/{TASK}/worklogs"))
            .acting_as(&member)
            .from("/tasks")
            .form(form(&[("hours", hours)]))
            .await
            .assert_redirect_back_with_errors(&["hours"]);
    }

    app.post(format!("/tasks/{TASK}/worklogs"))
        .acting_as(&member)
        .from("/tasks")
        .form(form(&[("work_date", &tomorrow())]))
        .await
        .assert_redirect_back_with_errors(&["work_date"]);

    app.post(format!("/tasks/{TASK}/worklogs"))
        .acting_as(&member)
        .from("/tasks")
        .form(form(&[("description", "")]))
        .await
        .assert_redirect_back_with_errors(&["description"]);

    assert_eq!(
        WorklogEntry::query().count().await.expect("count"),
        0,
        "nothing written"
    );
}

#[laravel::test]
async fn a_worklog_for_an_unmirrored_task_is_not_found(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let _queue = fake();

    app.post("/tasks/UNKNOWN/worklogs")
        .acting_as(&member)
        .from("/tasks")
        .form(form(&[]))
        .await
        .assert_not_found();

    assert_eq!(WorklogEntry::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn a_member_only_sees_their_own_entries(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let other = user_with_role("other.user", "tm-other", "anggota").await;
    entry_for(&member, QUEUED, "punya sendiri").await;
    entry_for(&other, SENT, "punya orang lain").await;

    app.get("/worklogs")
        .acting_as(&member)
        .await
        .assert_inertia()
        .component("Worklogs/Index")
        .has_count("entries", 1)
        .first("entries", |row| row.equals("description", "punya sendiri").etc())
        .equals("can_view_team", false)
        .equals("session_ready", false);
}

#[laravel::test]
async fn a_member_cannot_see_or_resolve_another_employees_entry(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let other = user_with_role("other.user", "tm-other", "anggota").await;
    let foreign = entry_for(&other, NEEDS_CHECK, "punya orang lain").await;

    app.get(format!("/worklogs?employee={}", other.id))
        .acting_as(&member)
        .await
        .assert_not_found();

    app.post(format!("/worklogs/{}/resolve", foreign.id))
        .acting_as(&member)
        .from("/worklogs")
        .form(vec![("resolution", "already_exists")])
        .await
        .assert_not_found();

    let untouched = WorklogEntry::find_or_fail(foreign.id).await.expect("reloaded");
    assert_eq!(untouched.status, NEEDS_CHECK);
    assert!(untouched.resolved_by_employee_id.is_none());
}

#[laravel::test]
async fn a_lead_sees_the_team_and_can_filter_by_employee(app: Application) {
    let lead = user_with_role("lead.user", "tm-lead", "lead").await;
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    entry_for(&lead, QUEUED, "punya lead").await;
    entry_for(&member, NEEDS_CHECK, "punya anggota").await;

    app.get("/worklogs?scope=all")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Worklogs/Index")
        .has_count("entries", 2)
        .equals("can_view_team", true)
        .has_count_in("employees", 2..=3);

    app.get(format!("/worklogs?scope=all&employee={}", member.id))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .has_count("entries", 1)
        .first("entries", |row| {
            row.equals("description", "punya anggota")
                .equals("status", NEEDS_CHECK)
                .etc()
        })
        .equals("employee_id", member.id as i64);

    app.get("/worklogs?scope=all&status=sent")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .has_count("entries", 0);

    app.get("/worklogs?scope=all&status=selesai")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .has_count("entries", 2)
        .equals("status_filter", "");
}

#[laravel::test]
async fn marking_already_exists_records_who_resolved_it_and_when(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let entry = entry_for(&member, NEEDS_CHECK, "sudah ada di taskmgr").await;

    app.post(format!("/worklogs/{}/resolve", entry.id))
        .acting_as(&member)
        .from("/worklogs")
        .form(vec![("resolution", "already_exists")])
        .await
        .assert_redirect_back();

    let resolved = WorklogEntry::find_or_fail(entry.id).await.expect("reloaded");
    assert_eq!(resolved.status, ALREADY_EXISTS);
    assert_eq!(resolved.resolved_by_employee_id, Some(member.id as i64));
    assert!(resolved.resolved_at.is_some());
    assert!(resolved.last_error.is_none());
}

#[laravel::test]
async fn resending_requeues_an_entry_that_needs_a_check(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let queue = fake();
    let entry = entry_for(&member, NEEDS_CHECK, "perlu dicek ulang").await;

    app.post(format!("/worklogs/{}/resolve", entry.id))
        .acting_as(&member)
        .from("/worklogs")
        .form(vec![("resolution", "resend")])
        .await
        .assert_redirect_back();

    let requeued = WorklogEntry::find_or_fail(entry.id).await.expect("reloaded");
    assert_eq!(requeued.status, QUEUED);
    assert!(requeued.last_error.is_none(), "the previous error is cleared");

    let pushed = queue.pushed::<SendWorklogJob>();
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0].job().entry_id, entry.id);
}

#[laravel::test]
async fn a_lead_can_resend_or_resolve_a_teammates_entry_and_it_is_recorded(app: Application) {
    let lead = user_with_role("lead.user", "tm-lead-1", "lead").await;
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let queue = fake();
    let to_resend = entry_for(&member, NEEDS_CHECK, "kirim ulang oleh lead").await;
    let to_close = entry_for(&member, NEEDS_CHECK, "ditutup oleh lead").await;

    app.post(format!("/worklogs/{}/resolve", to_resend.id))
        .acting_as(&lead)
        .from("/worklogs?scope=all")
        .form(vec![("resolution", "resend")])
        .await
        .assert_redirect_back()
        .assert_session_has(
            "success",
            "Worklog masuk antrean. Pemiliknya belum punya sesi TaskMgr aktif, jadi akan terkirim saat ia login berikutnya.",
        );

    let requeued = WorklogEntry::find_or_fail(to_resend.id).await.expect("reloaded");
    assert_eq!(requeued.status, QUEUED);
    assert_eq!(requeued.employee_id, member.id as i64, "the entry stays the member's");
    assert_eq!(queue.pushed::<SendWorklogJob>().len(), 1);

    app.post(format!("/worklogs/{}/resolve", to_close.id))
        .acting_as(&lead)
        .from("/worklogs?scope=all")
        .form(vec![("resolution", "already_exists")])
        .await
        .assert_redirect_back();

    let closed = WorklogEntry::find_or_fail(to_close.id).await.expect("reloaded");
    assert_eq!(closed.status, ALREADY_EXISTS);
    assert_eq!(
        closed.resolved_by_employee_id,
        Some(lead.id as i64),
        "the audit trail names the Lead"
    );
}

#[laravel::test]
async fn an_entry_that_already_reached_taskmgr_is_not_resent_and_an_unknown_resolution_fails(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let _queue = fake();
    let sent = entry_for(&member, SENT, "sudah terkirim").await;
    let uncertain = entry_for(&member, NEEDS_CHECK, "perlu dicek").await;

    app.post(format!("/worklogs/{}/resolve", sent.id))
        .acting_as(&member)
        .from("/worklogs")
        .form(vec![("resolution", "resend")])
        .await
        .assert_redirect_back_with_errors(&["resolution"]);

    app.post(format!("/worklogs/{}/resolve", uncertain.id))
        .acting_as(&member)
        .from("/worklogs")
        .form(vec![("resolution", "hapus")])
        .await
        .assert_redirect_back_with_errors(&["resolution"]);

    let unchanged = WorklogEntry::find_or_fail(sent.id).await.expect("reloaded");
    assert_eq!(unchanged.status, SENT);
}

#[laravel::test]
async fn flush_dispatches_only_the_signed_in_employees_queue(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let other = user_with_role("other.user", "tm-other", "anggota").await;
    let queue = fake();

    let first = entry_for(&member, QUEUED, "antrean satu").await;
    let second = entry_for(&member, QUEUED, "antrean dua").await;
    entry_for(&other, QUEUED, "antrean orang lain").await;
    entry_for(&member, SENT, "sudah terkirim").await;

    app.post("/worklogs/flush")
        .acting_as(&member)
        .from("/worklogs")
        .form(Vec::<(String, String)>::new())
        .await
        .assert_redirect_back()
        .assert_session_has("success", "2 worklog masuk antrean pengiriman.");

    let mut dispatched: Vec<i64> = queue
        .pushed::<SendWorklogJob>()
        .iter()
        .map(|pushed| pushed.job().entry_id)
        .collect();
    dispatched.sort_unstable();
    assert_eq!(
        dispatched,
        vec![first.id, second.id],
        "only the viewer's queued entries"
    );
}

#[laravel::test]
async fn flush_is_bounded_to_twenty_entries_oldest_first(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let queue = fake();

    let mut ids = Vec::new();
    for index in 0..25 {
        ids.push(entry_for(&member, QUEUED, &format!("antrean {index}")).await.id);
    }

    app.post("/worklogs/flush")
        .acting_as(&member)
        .from("/worklogs")
        .form(Vec::<(String, String)>::new())
        .await
        .assert_redirect_back();

    let mut dispatched: Vec<i64> = queue
        .pushed::<SendWorklogJob>()
        .iter()
        .map(|pushed| pushed.job().entry_id)
        .collect();
    dispatched.sort_unstable();
    assert_eq!(dispatched.len(), 20, "a flush never fans out unbounded work");
    assert_eq!(dispatched, ids[..20].to_vec(), "the oldest entries go first");
}

fn taskmgr_login_response() -> serde_json::Value {
    serde_json::json!({
        "accessToken": "token-abc",
        "tokenType": "Bearer",
        "expiresAt": "2026-12-31T00:00:00Z",
        "user": { "id": "tm-dev-1", "username": "dev.user" },
        "permissions": {}
    })
}

#[laravel::test]
async fn a_successful_login_flushes_the_queue_the_employee_left_behind(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let queue = fake();
    let entry = entry_for(&member, QUEUED, "ditulis saat taskmgr mati").await;

    let _http = client::fake()
        .with("*/api/v1/auth/login", taskmgr_login_response())
        .with(
            "*/auth/login",
            client::response()
                .status(200)
                .header("set-cookie", "taskmgn_session=abc; Path=/; Max-Age=3600"),
        );

    app.post("/login")
        .from("/login")
        .form([("username", "dev.user"), ("password", "secret")])
        .await
        .assert_redirect_to("/");

    assert!(
        app::actions::worklog::load_web_session(member.id as i64)
            .await
            .expect("session load")
            .is_some(),
        "the web session was stored before the flush"
    );

    let pushed = queue.pushed::<SendWorklogJob>();
    assert_eq!(pushed.len(), 1, "the queued entry was dispatched by the login");
    assert_eq!(pushed[0].job().entry_id, entry.id);
}

#[laravel::test]
async fn a_login_without_a_taskmgr_web_session_still_succeeds(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let queue = fake();
    entry_for(&member, QUEUED, "tetap menunggu").await;

    let _http = client::fake()
        .with("*/api/v1/auth/login", taskmgr_login_response())
        .with("*/auth/login", 401);

    app.post("/login")
        .from("/login")
        .form([("username", "dev.user"), ("password", "secret")])
        .await
        .assert_redirect_to("/");

    assert!(
        queue.pushed::<SendWorklogJob>().is_empty(),
        "no session, so nothing is flushed"
    );
    assert_eq!(
        WorklogEntry::query().count().await.expect("count"),
        1,
        "the entry stays queued for a later login"
    );
}

/// Submit the standard form so the entry has its outbox row and task reference, then return it.
async fn queued_entry(app: &Application, owner: &User) -> WorklogEntry {
    mirrored_task(TASK).await;
    app.post(format!("/tasks/{TASK}/worklogs"))
        .acting_as(owner)
        .from("/tasks")
        .form(form(&[]))
        .await
        .assert_redirect_back();
    let entries = WorklogEntry::query().get().await.expect("entries");
    assert_eq!(entries.len(), 1);
    entries.into_iter().next().expect("entry")
}

#[laravel::test]
async fn the_owner_edits_a_queued_entry_and_its_key_and_outbox_follow(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let _queue = fake();
    let entry = queued_entry(&app, &member).await;
    let revised = "Rapikan form dan validasi worklog";

    app.get(format!("/worklogs/{}/edit", entry.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .component("Worklogs/Edit")
        .equals("entry.id", entry.id)
        .equals("entry.description", "Rapikan form worklog")
        .equals("entry.status", QUEUED);

    app.put(format!("/worklogs/{}", entry.id))
        .acting_as(&member)
        .from("/worklogs")
        .form(form(&[
            ("description", revised),
            ("hours", "3.25"),
            ("work_date", &yesterday()),
        ]))
        .await
        .assert_redirect_to("/worklogs");

    let updated = WorklogEntry::find_or_fail(entry.id).await.expect("reloaded");
    assert_eq!(updated.description, revised);
    assert_eq!(updated.hours.normalized().to_string(), "3.25");
    assert_eq!(updated.work_date.to_string(), yesterday());
    assert_eq!(updated.status, QUEUED, "editing does not send the entry");
    assert_eq!(
        updated.idempotency_key,
        idempotency_key_for(updated.employee_id, TASK, updated.work_date, &updated.hours, revised)
    );

    let outbox = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq("worklog_entry"))
        .first()
        .await
        .expect("outbox query")
        .expect("outbox row");
    assert_eq!(outbox.payload["description"], revised);
    assert_eq!(outbox.payload["hours"], "3.25");
    assert_eq!(outbox.payload["work_date"], yesterday());
    assert_eq!(outbox.status, "pending");

    // The revised text now dedups like any other submission.
    app.post(format!("/tasks/{TASK}/worklogs"))
        .acting_as(&member)
        .from("/tasks")
        .form(form(&[
            ("description", revised),
            ("hours", "3.25"),
            ("work_date", &yesterday()),
        ]))
        .await
        .assert_redirect_back();
    assert_eq!(WorklogEntry::query().count().await.expect("count"), 1);
}

#[laravel::test]
async fn editing_is_limited_to_the_owner_and_a_known_description(app: Application) {
    let member = user_with_role("dev.user", "tm-dev-1", "anggota").await;
    let other = user_with_role("other.user", "tm-other", "anggota").await;
    let _queue = fake();
    let entry = queued_entry(&app, &member).await;

    app.get(format!("/worklogs/{}/edit", entry.id))
        .await
        .assert_redirect_to("/login");
    app.get(format!("/worklogs/{}/edit", entry.id))
        .acting_as(&other)
        .await
        .assert_not_found();
    app.put(format!("/worklogs/{}", entry.id))
        .acting_as(&other)
        .form(form(&[("description", "Dibajak orang lain")]))
        .await
        .assert_not_found();

    app.put(format!("/worklogs/{}", entry.id))
        .acting_as(&member)
        .from(&format!("/worklogs/{}/edit", entry.id))
        .form(form(&[("description", "ab")]))
        .await
        .assert_redirect_back_with_errors(&["description"]);

    // Same text as another queued entry of the same employee/task/date/hours would collide.
    app.post(format!("/tasks/{TASK}/worklogs"))
        .acting_as(&member)
        .from("/tasks")
        .form(form(&[("description", "Uraian kedua yang berbeda")]))
        .await
        .assert_redirect_back();
    let second = WorklogEntry::query()
        .filter(WorklogEntry::description.eq("Uraian kedua yang berbeda"))
        .first()
        .await
        .expect("query")
        .expect("second entry");
    app.put(format!("/worklogs/{}", second.id))
        .acting_as(&member)
        .from(&format!("/worklogs/{}/edit", second.id))
        .form(form(&[("description", "Rapikan form worklog")]))
        .await
        .assert_redirect_back_with_errors(&["description"]);

    let untouched = WorklogEntry::find_or_fail(entry.id).await.expect("reloaded");
    assert_eq!(untouched.description, "Rapikan form worklog");
    assert_eq!(untouched.idempotency_key, entry.idempotency_key);
}
