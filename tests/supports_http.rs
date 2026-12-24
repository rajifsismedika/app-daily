use laravel::model::{create, update};
use laravel::queue::fake;
use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::support::PublishSupportJob;
use app::models::support_capture::{PUBLISHED, QUEUED};
use app::models::{IntegrationOutbox, Module, PlanItem, Product, SupportCapture, User, WorklogEntry, ref_of};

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
