//! Cutover checklist §7 item 8: the team can keep writing while TaskMgr is unreachable, and the
//! queued work reaches TaskMgr once it is back. No real network: the HTTP client is faked.
//!
//! Existing coverage this file builds on instead of repeating: `tests/worklogs_http.rs` (queue row,
//! outbox, reference, flush, login flush, resolve) and `tests/worklog.rs` (per-outcome delivery).

use laravel::http::client;
use laravel::model::update;
use laravel::queue::fake;
use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::worklog::{deliver_worklog, store_web_session};
use app::config::services::TaskMgr;
use app::integration::taskmgr::{TaskMgrWeb, WebSession};
use app::models::{IntegrationOutbox, PlanItem, Product, QUEUED, SENT, TaskCache, User, WorklogEntry};

mod common;
use common::{card_html, row};

const TASK: &str = "T-1";
const PRODUCT: &str = "PRD-1";
const WORKLOG_PATH: &str = "*/tasks/T-1/worklogs";

fn today() -> String {
    laravel::time::today().to_string()
}

fn taskmgr() -> TaskMgr {
    TaskMgr {
        base_url: "https://taskmgr.test".to_string(),
        api_token: None,
        service_user: Some("kpi-service".to_string()),
        service_password: Some("service-secret".to_string()),
    }
}

async fn member() -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let user = User::factory()
        .taskmgr("dev.user")
        .state(|user, _| user.level("anggota"))
        .create()
        .await
        .expect("user created");
    user.assign_role("anggota").await.expect("role assigned");
    user
}

async fn product() {
    let mut product = Product::factory().create().await.expect("product");
    update!(product {
        product_code: PRODUCT.to_string(),
    })
    .await
    .expect("product shaped");
}

/// A task in the local mirror; the worklog form only accepts tasks that exist there.
async fn mirrored_task() {
    let mut task = TaskCache::factory().create().await.expect("task");
    update!(task {
        external_id: TASK.to_string(),
    })
    .await
    .expect("task shaped");
}

fn plan_form(title: &str, status: &str) -> Vec<(String, String)> {
    vec![
        ("product_code".to_string(), PRODUCT.to_string()),
        ("title".to_string(), title.to_string()),
        ("priority".to_string(), "high".to_string()),
        ("status".to_string(), status.to_string()),
    ]
}

fn worklog_form() -> Vec<(String, String)> {
    vec![
        ("work_date".to_string(), today()),
        ("hours".to_string(), "2.50".to_string()),
        ("description".to_string(), "Tulis worklog saat TaskMgr mati".to_string()),
    ]
}

async fn outbox_of(entry: &WorklogEntry) -> IntegrationOutbox {
    IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq("worklog_entry"))
        .filter(IntegrationOutbox::entity_id.eq(entry.id))
        .first()
        .await
        .expect("outbox query")
        .expect("outbox row")
}

#[laravel::test]
async fn a_plan_and_a_worklog_are_written_while_no_external_call_is_made(app: Application) {
    let lead = lead_user().await;
    product().await;
    mirrored_task().await;
    let _queue = fake();
    let offline = client::fake();

    app.post("/plans")
        .acting_as(&lead)
        .from("/plans")
        .form(plan_form("Plan saat TaskMgr mati", "not_started"))
        .await
        .assert_redirect_back()
        .assert_session_has("success", "Rencana ditambahkan.");

    let plan = PlanItem::query()
        .filter(PlanItem::employee_id.eq(lead.id as i64))
        .first()
        .await
        .expect("plan query")
        .expect("plan written");
    assert_eq!(plan.title, "Plan saat TaskMgr mati");

    app.put(format!("/plans/{}", plan.id))
        .acting_as(&lead)
        .from("/plans")
        .form(plan_form("Plan saat TaskMgr mati", "in_progress"))
        .await
        .assert_redirect_back();

    let updated = PlanItem::find_or_fail(plan.id).await.expect("reloaded plan");
    assert_eq!(
        updated.status, "in_progress",
        "the plan edit landed while TaskMgr is away"
    );

    app.post(format!("/tasks/{TASK}/worklogs"))
        .acting_as(&lead)
        .from("/tasks")
        .form(worklog_form())
        .await
        .assert_redirect_back()
        .assert_session_has(
            "success",
            "Worklog masuk antrean. Status kirimnya bisa dipantau di halaman Worklog.",
        );

    let entry = WorklogEntry::query()
        .first()
        .await
        .expect("entry query")
        .expect("entry written");
    assert_eq!(entry.status, QUEUED, "the entry waits instead of failing");
    assert_eq!(outbox_of(&entry).await.status, "pending");

    offline.assert_sent_count(0);
}

#[laravel::test]
async fn a_worklog_queued_while_taskmgr_is_down_is_sent_once_it_recovers(app: Application) {
    let lead = lead_user().await;
    mirrored_task().await;
    let _queue = fake();
    let offline = client::fake();

    app.post(format!("/tasks/{TASK}/worklogs"))
        .acting_as(&lead)
        .from("/tasks")
        .form(worklog_form())
        .await
        .assert_redirect_back();

    let entry = WorklogEntry::query()
        .first()
        .await
        .expect("entry query")
        .expect("entry written");
    assert_eq!(outbox_of(&entry).await.status, "pending");
    offline.assert_sent_count(0);

    store_web_session(
        lead.id as i64,
        &WebSession {
            cookie: "taskmgn_session=abc; taskmgn_csrf=def".to_string(),
            csrf_token: "def".to_string(),
        },
    )
    .await
    .expect("session stored");

    let _down = client::fake().with(WORKLOG_PATH, client::failed_connection());
    let failed = deliver_worklog(entry.id, &taskmgr(), &TaskMgrWeb).await;
    assert!(failed.is_err(), "the queue retries while TaskMgr is unreachable");

    let waiting = WorklogEntry::find_or_fail(entry.id).await.expect("reloaded entry");
    assert_eq!(waiting.status, QUEUED, "the entry stays in the queue");
    assert!(waiting.last_error.is_some());
    let retry = outbox_of(&entry).await;
    assert_eq!(retry.status, "failed");
    assert!(retry.next_attempt_at.is_some(), "a retry is scheduled");

    let card = card_html(&[row(
        "152043",
        &today(),
        "2.5",
        "Tulis worklog saat TaskMgr mati",
        "lead.user",
    )]);
    let up = client::fake().with(WORKLOG_PATH, card);
    deliver_worklog(entry.id, &taskmgr(), &TaskMgrWeb)
        .await
        .expect("delivery succeeds after recovery");

    let delivered = WorklogEntry::find_or_fail(entry.id).await.expect("reloaded entry");
    assert_eq!(delivered.status, SENT);
    assert!(delivered.sent_at.is_some());
    assert!(delivered.last_error.is_none(), "the earlier error is cleared");

    let sent = outbox_of(&entry).await;
    assert_eq!(sent.status, "sent");
    assert!(sent.sent_at.is_some());
    up.assert_sent_count(1);
}

async fn lead_user() -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let user = User::factory()
        .taskmgr("lead.user")
        .state(|user, _| user.level("lead"))
        .create()
        .await
        .expect("user created");
    user.assign_role("lead").await.expect("role assigned");
    user
}
