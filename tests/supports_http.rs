use laravel::http::client;
use laravel::model::{create, update};
use laravel::queue::fake;
use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::support::PublishSupportJob;
use app::actions::worklog::{deliver_worklog, store_web_session, trx_of};
use app::config::services::TaskMgr;
use app::integration::taskmgr::WebSession;
use app::models::support_capture::{PUBLISHED, QUEUED};
use app::models::{IntegrationOutbox, Module, PlanItem, Product, SupportCapture, User, WorklogEntry, ref_of};

mod common;
use common::{FakeGateway, card_html, row};

async fn user_with_taskmgr_id(username: &str, taskmgr_user_id: &str, is_lead: bool) -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let mut user = User::factory().taskmgr(username).create().await.expect("user created");
    update!(user {
        taskmgr_user_id: Some(taskmgr_user_id.to_string()),
    })
    .await
    .expect("taskmgr id stored");
    if is_lead {
        user.assign_role("lead").await.expect("assign lead role");
    } else {
        user.assign_role("anggota").await.expect("assign anggota role");
    }
    user
}

async fn product(code: &str) -> Product {
    let mut product = Product::factory().create().await.expect("product created");
    update!(product {
        product_code: code.to_string(),
        name: format!("{} Product", code),
        is_synced: true,
    })
    .await
    .expect("product updated");
    product
}

async fn module(code: &str, product_code: &str, is_active: bool) -> Module {
    create!(Module {
        code: code.to_string(),
        name: format!("{} Module", code),
        product_code: product_code.to_string(),
        parent_code: None,
        level: Some(1),
        is_active,
    })
    .await
    .expect("module created")
}

async fn capture_for(employee_id: i64, product_code: &str) -> SupportCapture {
    let mut capture = SupportCapture::factory().create().await.expect("capture created");
    update!(capture {
        employee_id,
        product_code: product_code.to_string(),
    })
    .await
    .expect("capture shaped");
    capture
}

fn today() -> String {
    laravel::time::today().to_string()
}

fn tomorrow() -> String {
    laravel::time::today().tomorrow().expect("a valid tomorrow").to_string()
}

#[laravel::test]
async fn guest_blocked_on_index(app: Application) {
    app.get("/supports").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn guest_blocked_on_store(app: Application) {
    app.post("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-1"),
            ("problem", "Test"),
            ("source", "qa"),
            ("hours", "1.00"),
            ("work_date", &today()),
        ])
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn guest_blocked_on_show(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let capture = capture_for(user.id as i64, "PRD-1").await;

    app.get(format!("/supports/{}", capture.id))
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn owner_submits_valid_capture_creates_rows_and_dispatches_job(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product = product("PRD-1").await;
    let _module = module("MOD-1", "PRD-1", true).await;

    let queue_fake = fake();
    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-1"),
            ("problem", "Printer macet di loket 2"),
            ("source", "qa"),
            ("hours", "1.50"),
            ("work_date", &today()),
            ("reported_by", "QA Rani"),
            ("existing_task_id", ""),
        ])
        .await
        .assert_redirect_back()
        .assert_session_has("success", "Dicatat, diproses di background.");

    assert_eq!(SupportCapture::query().count().await.expect("count"), 1);
    let capture = SupportCapture::query()
        .first()
        .await
        .expect("query")
        .expect("capture exists");
    assert_eq!(capture.status, QUEUED);
    assert!(capture.correlation_id.starts_with("support-"));
    assert_eq!(capture.reported_by, Some("QA Rani".to_string()));
    assert_eq!(capture.module_code, Some("MOD-1".to_string()));

    let plan = PlanItem::query().first().await.expect("query").expect("plan exists");
    assert_eq!(plan.employee_id, user.id as i64);
    assert_eq!(plan.product_code, "PRD-1");
    assert_eq!(plan.title, "Printer macet di loket 2");
    assert_eq!(plan.exec_date, Some(capture.work_date));
    assert_eq!(plan.origin, "support");
    assert!(plan.is_adhoc);
    assert_eq!(plan.status, "not_started");
    assert_eq!(PlanItem::query().count().await.expect("count"), 1);

    let outbox = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq("support_capture"))
        .filter(IntegrationOutbox::entity_id.eq(capture.id))
        .filter(IntegrationOutbox::event_type.eq("task.create"))
        .first()
        .await
        .expect("outbox query")
        .expect("outbox row");
    assert_eq!(outbox.system, "taskmgr");
    assert_eq!(outbox.status, "pending");
    assert_eq!(outbox.payload["product_code"], "PRD-1");
    assert_eq!(outbox.payload["source"], "qa");
    assert_eq!(IntegrationOutbox::query().count().await.expect("count"), 1);

    let pushed = queue_fake.pushed::<PublishSupportJob>();
    assert_eq!(pushed.len(), 1, "the publish job is dispatched once");
    assert_eq!(pushed[0].job().capture_id, capture.id);
}

#[laravel::test]
async fn invalid_product_code_rejected_without_writing(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;

    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "INVALID"),
            ("module_code", "MOD-1"),
            ("problem", "Test"),
            ("source", "qa"),
            ("hours", "1.00"),
            ("work_date", &today()),
        ])
        .await
        .assert_redirect_back_with_errors(&["product_code"]);

    assert_eq!(SupportCapture::query().count().await.expect("count"), 0);
    assert_eq!(PlanItem::query().count().await.expect("count"), 0);
    assert_eq!(IntegrationOutbox::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn unknown_module_rejected_without_writing(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product = product("PRD-1").await;
    let _module = module("MOD-1", "PRD-1", true).await;

    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-UNKNOWN"),
            ("problem", "Test"),
            ("source", "qa"),
            ("hours", "1.00"),
            ("work_date", &today()),
        ])
        .await
        .assert_redirect_back_with_errors(&["module_code"]);

    assert_eq!(SupportCapture::query().count().await.expect("count"), 0);
    assert_eq!(PlanItem::query().count().await.expect("count"), 0);
    assert_eq!(IntegrationOutbox::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn module_of_another_product_rejected_without_writing(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product1 = product("PRD-1").await;
    let _product2 = product("PRD-2").await;
    let _module1 = module("MOD-1", "PRD-1", true).await;
    let _module2 = module("MOD-2", "PRD-2", true).await;

    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-2"),
            ("problem", "Test"),
            ("source", "qa"),
            ("hours", "1.00"),
            ("work_date", &today()),
        ])
        .await
        .assert_redirect_back_with_errors(&["module_code"]);

    assert_eq!(SupportCapture::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn inactive_module_rejected_without_writing(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product = product("PRD-1").await;
    let _module = module("MOD-OLD", "PRD-1", false).await;

    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-OLD"),
            ("problem", "Test"),
            ("source", "qa"),
            ("hours", "1.00"),
            ("work_date", &today()),
        ])
        .await
        .assert_redirect_back_with_errors(&["module_code"]);

    assert_eq!(SupportCapture::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn missing_module_rejected_without_writing(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product = product("PRD-1").await;
    let _module = module("MOD-1", "PRD-1", true).await;

    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("problem", "Test"),
            ("source", "qa"),
            ("hours", "1.00"),
            ("work_date", &today()),
        ])
        .await
        .assert_redirect_back_with_errors(&["module_code"]);

    assert_eq!(SupportCapture::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn blank_module_rejected_without_writing(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product = product("PRD-1").await;
    let _module = module("MOD-1", "PRD-1", true).await;

    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "   "),
            ("problem", "Test"),
            ("source", "qa"),
            ("hours", "1.00"),
            ("work_date", &today()),
        ])
        .await
        .assert_redirect_back_with_errors(&["module_code"]);

    assert_eq!(SupportCapture::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn invalid_source_rejected_without_writing(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product = product("PRD-1").await;

    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-1"),
            ("problem", "Test"),
            ("source", "email"),
            ("hours", "1.00"),
            ("work_date", &today()),
        ])
        .await
        .assert_redirect_back_with_errors(&["source"]);

    assert_eq!(SupportCapture::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn invalid_hours_rejected_without_writing(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product = product("PRD-1").await;

    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-1"),
            ("problem", "Test"),
            ("source", "qa"),
            ("hours", "25.00"),
            ("work_date", &today()),
        ])
        .await
        .assert_redirect_back_with_errors(&["hours"]);

    assert_eq!(SupportCapture::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn future_work_date_rejected_without_writing(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product = product("PRD-1").await;

    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-1"),
            ("problem", "Test"),
            ("source", "qa"),
            ("hours", "1.00"),
            ("work_date", &tomorrow()),
        ])
        .await
        .assert_redirect_back_with_errors(&["work_date"]);

    assert_eq!(SupportCapture::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn anggota_sees_only_own_captures_404_for_others(app: Application) {
    let user1 = user_with_taskmgr_id("dev.one", "tm-1", false).await;
    let user2 = user_with_taskmgr_id("dev.two", "tm-2", false).await;

    let capture = capture_for(user2.id as i64, "PRD-1").await;

    app.get(format!("/supports/{}", capture.id))
        .acting_as(&user1)
        .await
        .assert_status(404);
}

#[laravel::test]
async fn index_passes_active_modules_grouped_by_product(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product1 = product("PRD-1").await;
    let _product2 = product("PRD-2").await;
    let _module1 = module("MOD-1", "PRD-1", true).await;
    let _module2 = module("MOD-2", "PRD-1", true).await;
    let _module3 = module("MOD-3", "PRD-2", true).await;
    let _module_old = module("MOD-OLD", "PRD-1", false).await;

    let response = app.get("/supports").acting_as(&user).await;
    assert_eq!(response.status(), 200);
    response
        .assert_inertia()
        .component("Supports/Index")
        .has_count("modulesByProduct.PRD-1", 2)
        .equals("modulesByProduct.PRD-1.0.code", "MOD-1")
        .equals("modulesByProduct.PRD-1.0.name", "MOD-1 Module")
        .equals("modulesByProduct.PRD-1.1.code", "MOD-2")
        .has_count("modulesByProduct.PRD-2", 1)
        .equals("modulesByProduct.PRD-2.0.code", "MOD-3");
}

#[laravel::test]
async fn lead_sees_all_captures_and_can_filter_by_employee(app: Application) {
    let lead = user_with_taskmgr_id("lead.one", "tm-lead", true).await;
    let member1 = user_with_taskmgr_id("dev.one", "tm-1", false).await;
    let member2 = user_with_taskmgr_id("dev.two", "tm-2", false).await;

    let _c1 = capture_for(member1.id as i64, "PRD-1").await;
    let _c2 = capture_for(member2.id as i64, "PRD-1").await;

    let response = app.get("/supports").acting_as(&lead).await;
    assert_eq!(response.status(), 200);
    response
        .assert_inertia()
        .component("Supports/Index")
        .has_count("captures", 2);

    let response = app
        .get(&format!("/supports?employee={}", member1.id))
        .acting_as(&lead)
        .await;
    assert_eq!(response.status(), 200);
    response
        .assert_inertia()
        .component("Supports/Index")
        .has_count("captures", 1)
        .first("captures", |row| row.equals("employee_id", member1.id as i64).etc());
}

#[laravel::test]
async fn existing_task_id_skips_creation_links_refs_queues_worklog_marks_published(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product = product("PRD-1").await;
    let _module = module("MOD-1", "PRD-1", true).await;

    let _queue = fake();
    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-1"),
            ("problem", "Printer macet di loket 2"),
            ("source", "qa"),
            ("hours", "1.50"),
            ("work_date", &today()),
            ("reported_by", "QA Rani"),
            ("existing_task_id", "T-9"),
        ])
        .await
        .assert_redirect_back()
        .assert_session_has("success", "Dicatat dan dipublikasikan (task sudah ada).");

    let capture = SupportCapture::query()
        .first()
        .await
        .expect("query")
        .expect("capture exists");
    assert_eq!(capture.status, PUBLISHED);
    assert!(capture.published_at.is_some());

    let capture_ref = ref_of("support_capture", capture.id, "taskmgr")
        .await
        .expect("ref query")
        .expect("capture ref");
    assert_eq!(capture_ref.external_id, "T-9");

    let plan_ref = ref_of("plan_item", capture.plan_item_id.expect("plan id"), "taskmgr")
        .await
        .expect("ref query")
        .expect("plan ref");
    assert_eq!(plan_ref.external_id, "T-9");

    let entries = WorklogEntry::query().get().await.expect("worklog query");
    assert_eq!(entries.len(), 1);
    let worklog_ref = ref_of("worklog_entry", entries[0].id, "taskmgr")
        .await
        .expect("ref query")
        .expect("worklog ref");
    assert_eq!(worklog_ref.external_id, "T-9");

    let outbox = IntegrationOutbox::query()
        .filter(IntegrationOutbox::event_type.eq("task.create"))
        .first()
        .await
        .expect("outbox query");
    assert!(
        outbox.is_none(),
        "no task creation is queued when the ticket already exists"
    );
}

#[laravel::test]
async fn duplicate_correlation_returns_existing_row_idempotent(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product = product("PRD-1").await;
    let _module = module("MOD-1", "PRD-1", true).await;

    let queue_fake = fake();
    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-1"),
            ("problem", "Printer macet di loket 2"),
            ("source", "qa"),
            ("hours", "1.50"),
            ("work_date", &today()),
        ])
        .await
        .assert_redirect_back();

    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-1"),
            ("problem", "Printer  macet  di loket 2"),
            ("source", "qa"),
            ("hours", "1.50"),
            ("work_date", &today()),
        ])
        .await
        .assert_redirect_back();

    assert_eq!(SupportCapture::query().count().await.expect("count"), 1);
    assert_eq!(PlanItem::query().count().await.expect("count"), 1);
    assert_eq!(IntegrationOutbox::query().count().await.expect("count"), 1);
    assert_eq!(
        queue_fake.pushed::<PublishSupportJob>().len(),
        1,
        "the publish job is not queued twice"
    );
}

#[laravel::test]
async fn detail_page_shows_plan_worklog_task_links_when_published(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let _product = product("PRD-1").await;
    let _module = module("MOD-1", "PRD-1", true).await;

    let _queue = fake();
    app.post("/supports")
        .acting_as(&user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-1"),
            ("problem", "Printer macet di loket 2"),
            ("source", "qa"),
            ("hours", "1.50"),
            ("work_date", &today()),
            ("existing_task_id", "T-77"),
        ])
        .await
        .assert_redirect_back();

    let capture = SupportCapture::query()
        .first()
        .await
        .expect("query")
        .expect("capture exists");

    let response = app.get(format!("/supports/{}", capture.id)).acting_as(&user).await;
    assert_eq!(response.status(), 200);

    response
        .assert_inertia()
        .component("Supports/Show")
        .equals("detail.capture.task_external_id", "T-77")
        .has("detail.plan_item")
        .has("detail.worklog")
        .has("detail.status_history");
}

fn yesterday() -> String {
    laravel::time::today()
        .yesterday()
        .expect("a valid yesterday")
        .to_string()
}

fn taskmgr() -> TaskMgr {
    TaskMgr {
        base_url: "https://taskmgr.test".to_string(),
        api_token: None,
        service_user: Some("kpi-service".to_string()),
        service_password: Some("service-secret".to_string()),
    }
}

fn edit_form(problem: &str, hours: &str, work_date: &str) -> Vec<(String, String)> {
    vec![
        ("problem".to_string(), problem.to_string()),
        ("hours".to_string(), hours.to_string()),
        ("work_date".to_string(), work_date.to_string()),
        // Locked fields: submitting them must change nothing.
        ("product_code".to_string(), "PRD-2".to_string()),
        ("module_code".to_string(), "MOD-2".to_string()),
        ("source".to_string(), "client".to_string()),
    ]
}

/// A published capture on the existing ticket T-9, so it has a plan row and a queued worklog.
async fn published_capture(app: &Application, user: &User) -> SupportCapture {
    app.post("/supports")
        .acting_as(user)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-1"),
            ("problem", "Printer macet di loket 2"),
            ("source", "qa"),
            ("hours", "1.50"),
            ("work_date", &today()),
            ("existing_task_id", "T-9"),
        ])
        .await
        .assert_redirect_back();

    SupportCapture::query()
        .first()
        .await
        .expect("query")
        .expect("capture exists")
}

async fn setup() -> (User, User) {
    let owner = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let lead = user_with_taskmgr_id("lead.support", "tm-lead-1", true).await;
    product("PRD-1").await;
    product("PRD-2").await;
    module("MOD-1", "PRD-1", true).await;
    module("MOD-2", "PRD-2", true).await;
    (owner, lead)
}

#[laravel::test]
async fn guests_cannot_edit_a_support_capture(app: Application) {
    let user = user_with_taskmgr_id("dev.support", "tm-dev-1", false).await;
    let capture = capture_for(user.id as i64, "PRD-1").await;

    app.get(format!("/supports/{}/edit", capture.id))
        .await
        .assert_redirect_to("/login");
    app.put(format!("/supports/{}", capture.id))
        .form(edit_form("Tanpa login", "1.00", &today()))
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn only_the_owner_edits_a_capture_not_another_member_and_not_a_lead(app: Application) {
    let (owner, lead) = setup().await;
    let member = user_with_taskmgr_id("other.support", "tm-dev-2", false).await;
    let _queue = fake();
    let capture = published_capture(&app, &owner).await;

    for stranger in [&member, &lead] {
        app.get(format!("/supports/{}/edit", capture.id))
            .acting_as(stranger)
            .await
            .assert_not_found();
        app.put(format!("/supports/{}", capture.id))
            .acting_as(stranger)
            .form(edit_form("Dibajak", "1.00", &today()))
            .await
            .assert_not_found();
    }

    let untouched = SupportCapture::find_or_fail(capture.id).await.expect("capture");
    assert_eq!(untouched.problem, "Printer macet di loket 2");
}

#[laravel::test]
async fn invalid_edit_input_writes_nothing(app: Application) {
    let (owner, _lead) = setup().await;
    let _queue = fake();
    let capture = published_capture(&app, &owner).await;

    for (problem, hours, date, field) in [
        ("ab", "1.00", today(), "problem"),
        ("Masalah valid", "0", today(), "hours"),
        ("Masalah valid", "25", today(), "hours"),
        ("Masalah valid", "1.234", today(), "hours"),
        ("Masalah valid", "1.00", tomorrow(), "work_date"),
    ] {
        app.put(format!("/supports/{}", capture.id))
            .acting_as(&owner)
            .from(&format!("/supports/{}/edit", capture.id))
            .form(edit_form(problem, hours, &date))
            .await
            .assert_redirect_back_with_errors(&[field]);
    }

    let untouched = SupportCapture::find_or_fail(capture.id).await.expect("capture");
    assert_eq!(untouched.problem, capture.problem);
    assert_eq!(untouched.hours.normalized().to_string(), "1.5");
    assert_eq!(
        WorklogEntry::query()
            .first()
            .await
            .expect("q")
            .expect("entry")
            .description,
        capture.problem
    );
}

#[laravel::test]
async fn the_owner_edits_note_hours_and_date_and_plan_and_queued_worklog_follow(app: Application) {
    let (owner, _lead) = setup().await;
    let _queue = fake();
    let http = client::fake();
    let capture = published_capture(&app, &owner).await;

    app.get(format!("/supports/{}/edit", capture.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Supports/Edit")
        .equals("detail.capture.problem", "Printer macet di loket 2");

    app.put(format!("/supports/{}", capture.id))
        .acting_as(&owner)
        .from("/supports")
        .form(edit_form(
            "Printer loket 2 diganti kabelnya\nDetail kedua",
            "2.25",
            &yesterday(),
        ))
        .await
        .assert_redirect_to(format!("/supports/{}", capture.id));

    let updated = SupportCapture::find_or_fail(capture.id).await.expect("capture");
    assert_eq!(updated.problem, "Printer loket 2 diganti kabelnya\nDetail kedua");
    assert_eq!(updated.hours.normalized().to_string(), "2.25");
    assert_eq!(updated.work_date.to_string(), yesterday());
    assert_ne!(updated.correlation_id, capture.correlation_id);
    assert_eq!(updated.product_code, "PRD-1", "product stays locked");
    assert_eq!(updated.module_code.as_deref(), Some("MOD-1"), "module stays locked");
    assert_eq!(updated.source, "qa", "source stays locked");

    let plan = PlanItem::find_or_fail(capture.plan_item_id.expect("plan"))
        .await
        .expect("plan");
    assert_eq!(plan.title, "Printer loket 2 diganti kabelnya");
    assert_eq!(plan.exec_date.map(|date| date.to_string()), Some(yesterday()));
    assert_eq!(plan.product_code, "PRD-1");

    let entry = WorklogEntry::query().first().await.expect("q").expect("entry");
    assert_eq!(entry.description, "Printer loket 2 diganti kabelnya\nDetail kedua");
    assert_eq!(entry.hours.normalized().to_string(), "2.25");
    assert_eq!(entry.work_date.to_string(), yesterday());
    http.assert_nothing_sent();

    app.get(format!("/supports/{}", capture.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Supports/Show")
        .equals("detail.can_edit", true)
        .equals("detail.worklog.hours", "2.25");
}

#[laravel::test]
async fn a_lead_sees_no_edit_on_someone_elses_capture(app: Application) {
    let (owner, lead) = setup().await;
    let _queue = fake();
    let capture = published_capture(&app, &owner).await;

    app.get(format!("/supports/{}", capture.id))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Supports/Show")
        .equals("detail.can_edit", false);
}

#[laravel::test]
async fn editing_a_capture_whose_worklog_is_sent_pushes_the_edit_to_taskmgr(app: Application) {
    let (owner, _lead) = setup().await;
    let _queue = fake();
    let capture = published_capture(&app, &owner).await;
    let entry = WorklogEntry::query().first().await.expect("q").expect("entry");
    store_web_session(
        owner.id as i64,
        &WebSession {
            cookie: "taskmgn_session=abc; taskmgn_csrf=def".to_string(),
            csrf_token: "def".to_string(),
        },
    )
    .await
    .expect("session");
    let gateway = FakeGateway::new("dev.support");
    deliver_worklog(entry.id, &taskmgr(), &gateway)
        .await
        .expect("delivered");
    let trx = trx_of(entry.id).await.expect("trx").expect("stored");

    let mut edited = row(&trx, &yesterday(), "2.25", "Printer sudah diganti", "dev.support");
    edited.edited = true;
    let http = client::fake().with(&format!("*/tasks/T-9/worklogs/{trx}"), card_html(&[edited]));

    app.put(format!("/supports/{}", capture.id))
        .acting_as(&owner)
        .from("/supports")
        .form(edit_form("Printer sudah diganti", "2.25", &yesterday()))
        .await
        .assert_redirect_to(format!("/supports/{}", capture.id));

    http.assert_sent_count(1);
    http.assert_sent(|request| request.data()["description"] == "Printer sudah diganti");
    let entry = WorklogEntry::find_or_fail(entry.id).await.expect("entry");
    assert_eq!(entry.status, "sent");
    assert_eq!(entry.description, "Printer sudah diganti");
    assert_eq!(
        SupportCapture::find_or_fail(capture.id).await.expect("capture").problem,
        "Printer sudah diganti"
    );
}

#[laravel::test]
async fn a_capture_still_waiting_for_its_task_is_edited_before_anything_is_created(app: Application) {
    let (owner, _lead) = setup().await;
    let _queue = fake();
    let http = client::fake();
    app.post("/supports")
        .acting_as(&owner)
        .from("/supports")
        .form(&[
            ("product_code", "PRD-1"),
            ("module_code", "MOD-1"),
            ("problem", "Printer macet di loket 2"),
            ("source", "qa"),
            ("hours", "1.50"),
            ("work_date", &today()),
        ])
        .await
        .assert_redirect_back();
    let capture = SupportCapture::query().first().await.expect("q").expect("capture");
    assert_eq!(capture.status, QUEUED);

    app.put(format!("/supports/{}", capture.id))
        .acting_as(&owner)
        .from("/supports")
        .form(edit_form("Printer macet, sudah dicek", "1.00", &today()))
        .await
        .assert_redirect_to(format!("/supports/{}", capture.id));

    let updated = SupportCapture::find_or_fail(capture.id).await.expect("capture");
    assert_eq!(updated.problem, "Printer macet, sudah dicek");
    assert_eq!(updated.status, QUEUED);
    let plan = PlanItem::find_or_fail(capture.plan_item_id.expect("plan"))
        .await
        .expect("plan");
    assert_eq!(plan.title, "Printer macet, sudah dicek");
    let intent = IntegrationOutbox::query()
        .filter(IntegrationOutbox::event_type.eq("task.create"))
        .first()
        .await
        .expect("q")
        .expect("intent row");
    assert_eq!(intent.payload["title"], "Printer macet, sudah dicek");
    assert_eq!(WorklogEntry::query().count().await.expect("count"), 0);
    http.assert_nothing_sent();
}
