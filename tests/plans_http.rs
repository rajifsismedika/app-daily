use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::civil::Date;
use spatie_permission::HasRoles;

use app::actions::plan::{PlanFields, create_item};
use app::actions::roles::sync_roles_and_permissions;
use app::models::{PlanItem, Product, User};

const WEEK: &str = "2026-12-14";
const PRIOR_WEEK: &str = "2026-12-07";
const PRODUCT: &str = "PRD-1";

fn date(value: &str) -> Date {
    value.parse().expect("valid calendar date")
}

async fn user_with_role(username: &str, role: &str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let user = User::factory().taskmgr(username).create().await.expect("user created");
    user.assign_role(role).await.expect("role assigned");
    user
}

async fn member_with_plan_create(username: &str) -> User {
    let user = user_with_role(username, "anggota").await;
    let registrar = laravel::resolve::<spatie_permission::PermissionRegistrar>()
        .await
        .expect("registrar");
    let perm = registrar
        .find_permission("plans.create", "web")
        .await
        .expect("permission found");
    user.give_permission_to(&perm).await.expect("permission given");
    user
}

async fn product() -> Product {
    let mut product = Product::factory()
        .is_synced(true)
        .create()
        .await
        .expect("product created");

    update!(product {
        product_code: PRODUCT.to_string(),
        name: "Produk Satu".to_string(),
    })
    .await
    .expect("product named");

    product
}

fn fields(title: &str, status: &str) -> PlanFields {
    PlanFields {
        product_code: PRODUCT.to_string(),
        title: title.to_string(),
        exec_date: None,
        priority: "medium".to_string(),
        is_adhoc: false,
        blocker: None,
        status: status.to_string(),
        done_date: None,
    }
}

async fn plan_row(employee_id: i64, week: &str, title: &str, status: &str) -> PlanItem {
    create_item(employee_id, employee_id, date(week), fields(title, status))
        .await
        .expect("plan row created")
}

fn form(extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = vec![
        ("product_code".to_string(), PRODUCT.to_string()),
        ("title".to_string(), "Rapikan login".to_string()),
        ("exec_date".to_string(), "2026-12-16".to_string()),
        ("priority".to_string(), "high".to_string()),
        ("status".to_string(), "in_progress".to_string()),
        ("blocker".to_string(), String::new()),
        ("done_date".to_string(), String::new()),
        ("is_adhoc".to_string(), "false".to_string()),
    ];
    for (key, value) in extra {
        pairs.retain(|(existing, _)| existing != key);
        pairs.push((key.to_string(), value.to_string()));
    }
    pairs
}

async fn week_rows(employee_id: i64, week: &str) -> Vec<PlanItem> {
    PlanItem::query()
        .filter(PlanItem::employee_id.eq(employee_id))
        .filter(PlanItem::week.eq(date(week)))
        .order_by(PlanItem::id)
        .get()
        .await
        .expect("plan queried")
}

#[laravel::test]
async fn guests_are_sent_to_the_login_page_and_cannot_write(app: Application) {
    app.get("/plans").await.assert_redirect_to("/login");

    app.post("/plans")
        .json(serde_json::json!({ "title": "Rapikan login", "priority": "high", "status": "not_started" }))
        .await
        .assert_status(401);

    assert!(week_rows(1, WEEK).await.is_empty(), "no row written for a guest");
}

#[laravel::test]
async fn a_member_only_sees_their_own_week(app: Application) {
    let member = user_with_role("dev.user", "anggota").await;
    let other = user_with_role("other.user", "anggota").await;
    let employee_id = member.id as i64;
    product().await;

    plan_row(employee_id, WEEK, "Punya sendiri", "not_started").await;
    plan_row(other.id as i64, WEEK, "Punya orang lain", "not_started").await;

    app.get(format!("/plans?week={WEEK}"))
        .acting_as(&member)
        .await
        .assert_inertia()
        .component("Plans/Index")
        .has_count("plan", 1)
        .first("plan", |row| row.equals("title", "Punya sendiri").etc())
        .equals("week", WEEK)
        .equals("employee_id", employee_id)
        .equals("can_manage", false);
}

#[laravel::test]
async fn a_member_asking_for_someone_elses_week_is_not_found(app: Application) {
    let member = user_with_role("dev.user", "anggota").await;
    let other = user_with_role("other.user", "anggota").await;

    app.get(format!("/plans?week={WEEK}&employee={}", other.id))
        .acting_as(&member)
        .await
        .assert_not_found();
}

#[laravel::test]
async fn a_member_cannot_edit_or_delete_another_employees_row(app: Application) {
    let member = user_with_role("dev.user", "anggota").await;
    let other = user_with_role("other.user", "anggota").await;
    let row = plan_row(other.id as i64, WEEK, "Punya orang lain", "not_started").await;

    app.put(format!("/plans/{}", row.id))
        .acting_as(&member)
        .from("/plans")
        .form(form(&[]))
        .await
        .assert_not_found();

    app.delete(format!("/plans/{}", row.id))
        .acting_as(&member)
        .await
        .assert_not_found();

    let untouched = PlanItem::find_or_fail(row.id).await.expect("reloaded");
    assert_eq!(untouched.title, "Punya orang lain");
    assert_eq!(untouched.priority, "medium");
}

#[laravel::test]
async fn a_member_creates_and_edits_their_own_row(app: Application) {
    let member = member_with_plan_create("dev.user").await;
    let employee_id = member.id as i64;
    product().await;

    app.post("/plans")
        .acting_as(&member)
        .from("/plans")
        .form(form(&[("week", WEEK)]))
        .await
        .assert_redirect_back();

    // A member cannot write on someone else's plan, not even by naming another employee.
    let other = user_with_role("other.user", "anggota").await;
    app.post("/plans")
        .acting_as(&member)
        .from("/plans")
        .form(form(&[("week", WEEK), ("employee_id", &other.id.to_string())]))
        .await
        .assert_not_found();

    let rows = week_rows(employee_id, WEEK).await;
    assert_eq!(rows.len(), 1, "only the member's own row was written");
    assert_eq!(rows[0].title, "Rapikan login");
    assert_eq!(rows[0].priority, "high");
    assert_eq!(rows[0].status, "in_progress");
    assert_eq!(rows[0].exec_date, Some(date("2026-12-16")));
    assert_eq!(rows[0].week, date(WEEK));

    app.put(format!("/plans/{}", rows[0].id))
        .acting_as(&member)
        .from("/plans")
        .form(form(&[
            ("title", "Rapikan login dan logout"),
            ("status", "done"),
            ("done_date", "2026-12-17"),
        ]))
        .await
        .assert_redirect_back();

    let updated = PlanItem::find_or_fail(rows[0].id).await.expect("reloaded");
    assert_eq!(updated.title, "Rapikan login dan logout");
    assert_eq!(updated.status, "done");
    assert_eq!(updated.done_date, Some(date("2026-12-17")));
    assert_eq!(updated.week, date(WEEK), "an edit keeps the row's week");

    app.delete(format!("/plans/{}", updated.id))
        .acting_as(&member)
        .from("/plans")
        .await
        .assert_redirect_back();

    assert!(week_rows(employee_id, WEEK).await.is_empty(), "row deleted");
}

#[laravel::test]
async fn a_lead_creates_a_plan_for_another_employee(app: Application) {
    let lead = user_with_role("lead.user", "lead").await;
    let member = user_with_role("dev.user", "anggota").await;
    product().await;

    app.post("/plans")
        .acting_as(&lead)
        .from("/plans")
        .form(form(&[("week", WEEK), ("employee_id", &member.id.to_string())]))
        .await
        .assert_redirect_back();

    let rows = week_rows(member.id as i64, WEEK).await;
    assert_eq!(rows.len(), 1, "lead wrote on the chosen employee");
    assert_eq!(rows[0].created_by_employee_id, lead.id as i64);
    assert!(
        week_rows(lead.id as i64, WEEK).await.is_empty(),
        "lead's own week stays empty"
    );

    app.get(format!("/plans?week={WEEK}&employee={}", member.id))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Plans/Index")
        .has_count("plan", 1)
        .equals("can_manage", true)
        .has_count_in("employees", 2..=3);
}

#[laravel::test]
async fn an_unknown_priority_or_status_is_rejected_without_writing(app: Application) {
    let member = member_with_plan_create("dev.user").await;
    let employee_id = member.id as i64;
    product().await;
    let row = plan_row(employee_id, WEEK, "Baris awal", "not_started").await;

    app.post("/plans")
        .acting_as(&member)
        .from("/plans")
        .form(form(&[("week", WEEK), ("priority", "urgent")]))
        .await
        .assert_redirect_back_with_errors(&["priority"]);

    app.post("/plans")
        .acting_as(&member)
        .from("/plans")
        .form(form(&[("week", WEEK), ("status", "selesai")]))
        .await
        .assert_redirect_back_with_errors(&["status"]);

    app.post("/plans")
        .acting_as(&member)
        .from("/plans")
        .form(form(&[("week", WEEK), ("title", "")]))
        .await
        .assert_redirect_back_with_errors(&["title"]);

    app.put(format!("/plans/{}", row.id))
        .acting_as(&member)
        .from("/plans")
        .form(form(&[("priority", "urgent")]))
        .await
        .assert_redirect_back_with_errors(&["priority"]);

    assert_eq!(week_rows(employee_id, WEEK).await.len(), 1, "no row added");
    let unchanged = PlanItem::find_or_fail(row.id).await.expect("reloaded");
    assert_eq!(unchanged.priority, "medium");
    assert_eq!(unchanged.title, "Baris awal");
}

#[laravel::test]
async fn carrying_over_twice_does_not_duplicate_rows(app: Application) {
    let member = user_with_role("dev.user", "anggota").await;
    let employee_id = member.id as i64;

    plan_row(employee_id, PRIOR_WEEK, "Belum mulai", "not_started").await;
    plan_row(employee_id, PRIOR_WEEK, "Sudah selesai", "done").await;

    app.post("/plans/carry-over")
        .acting_as(&member)
        .from("/plans")
        .form(vec![("week", WEEK)])
        .await
        .assert_redirect_back();

    assert_eq!(week_rows(employee_id, WEEK).await.len(), 1, "only open work is carried");

    app.post("/plans/carry-over")
        .acting_as(&member)
        .from("/plans")
        .form(vec![("week", WEEK)])
        .await
        .assert_redirect_back()
        .assert_session_has("success", "Tidak ada rencana minggu lalu yang perlu dibawa.");

    let rows = week_rows(employee_id, WEEK).await;
    assert_eq!(rows.len(), 1, "a second carry over adds nothing");
    assert!(rows[0].carry_over);
}

#[laravel::test]
async fn the_export_returns_the_weekly_tsv(app: Application) {
    let member = user_with_role("dev.user", "anggota").await;
    let employee_id = member.id as i64;
    product().await;
    plan_row(employee_id, WEEK, "Rapikan login", "done").await;

    let response = app.get(format!("/plans/export?week={WEEK}")).acting_as(&member).await;

    response
        .assert_header_contains("content-type", "text/tab-separated-values")
        .assert_header(
            "content-disposition",
            "attachment; filename=\"weekly-plan_2026-12-14.tsv\"",
        )
        .assert_ok();

    let body = response.text();
    assert!(
        body.contains("Project\tTask\tExecution Date\tPriority\tIs AdHoc\tCarry Over\tFirst Planned\tBlocker / Issue\tStatus\tDone Date\tPIC"),
        "header row: {body}"
    );
    assert!(body.contains("Rapikan login"), "row exported: {body}");
}

#[laravel::test]
async fn the_page_normalizes_any_day_of_the_week_to_its_monday(app: Application) {
    let member = user_with_role("dev.user", "anggota").await;

    app.get("/plans?week=2026-12-16")
        .acting_as(&member)
        .await
        .assert_inertia()
        .component("Plans/Index")
        .equals("week", "2026-12-14");
}

async fn task_cache(_app: &Application, product_code: &str, external_id: &str, title: &str) {
    let mut task = app::models::TaskCache::factory().create().await.expect("task created");
    update!(task {
        product_code: product_code.to_string(),
        external_id: external_id.to_string(),
        title: title.to_string(),
        status: "open".to_string(),
    })
    .await
    .expect("task updated");
}

#[laravel::test]
async fn a_member_creates_plan_from_task(app: Application) {
    let member = member_with_plan_create("dev.user").await;
    let employee_id = member.id as i64;
    product().await;
    task_cache(&app, PRODUCT, "TASK-123", "Rapikan login").await;

    app.post("/plans/from-task/TASK-123")
        .acting_as(&member)
        .from("/plans")
        .json(serde_json::json!({
            "week": "2026-12-14",
            "exec_date": "2026-12-16",
            "priority": "high",
        }))
        .await
        .assert_redirect_back()
        .assert_session_has("success", "Ditambahkan ke plan minggu 2026-12-14");

    let rows = week_rows(employee_id, WEEK).await;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.title, "Rapikan login");
    assert_eq!(row.product_code, PRODUCT);
    assert_eq!(row.priority, "high");
    assert_eq!(row.exec_date, Some(date("2026-12-16")));
    assert_eq!(row.status, "not_started");
    assert!(!row.is_adhoc);
    assert_eq!(row.employee_id, employee_id);

    // external_refs linked
    let ext = app::models::ExternalRef::query()
        .filter(app::models::ExternalRef::system.eq("taskmgr"))
        .filter(app::models::ExternalRef::entity_type.eq("plan_item"))
        .filter(app::models::ExternalRef::entity_id.eq(row.id))
        .first()
        .await
        .expect("ext queried")
        .expect("external ref exists");
    assert_eq!(ext.external_id, "TASK-123");
    assert!(ext.external_url.as_ref().unwrap().contains("TASK-123"));
    assert_eq!(ext.meta.as_ref().unwrap().get("source").unwrap(), "from_task");
}

#[laravel::test]
async fn duplicate_plan_from_task_returns_409(app: Application) {
    let member = member_with_plan_create("dev.user").await;
    let employee_id = member.id as i64;
    product().await;
    task_cache(&app, PRODUCT, "TASK-123", "Rapikan login").await;

    // First creation
    app.post("/plans/from-task/TASK-123")
        .acting_as(&member)
        .from("/plans")
        .json(serde_json::json!({
            "week": "2026-12-14",
            "exec_date": "2026-12-16",
            "priority": "high",
        }))
        .await
        .assert_redirect_back();

    // Duplicate for same week
    let response = app
        .post("/plans/from-task/TASK-123")
        .acting_as(&member)
        .from("/plans")
        .json(serde_json::json!({
            "week": "2026-12-14",
            "exec_date": "2026-12-16",
            "priority": "high",
        }))
        .await;

    response.assert_status(409);
    let body: serde_json::Value = response.json();
    assert_eq!(body["message"], "Task sudah ada di plan minggu itu.");
    assert!(body["plan_item_id"].is_number());
    assert_eq!(body["week"], "2026-12-14");

    // Only one row exists
    assert_eq!(week_rows(employee_id, WEEK).await.len(), 1);
}

#[laravel::test]
async fn a_member_cannot_create_plan_from_task_for_another_employee(app: Application) {
    let member = member_with_plan_create("dev.user").await;
    let other = user_with_role("other.user", "anggota").await;
    product().await;
    task_cache(&app, PRODUCT, "TASK-456", "Task lain").await;

    // Member tries to set employee_id to another employee
    app.post("/plans/from-task/TASK-456")
        .acting_as(&member)
        .from("/plans")
        .json(serde_json::json!({
            "week": "2026-12-14",
            "priority": "medium",
            "employee_id": other.id,
        }))
        .await
        .assert_not_found();

    // No plan row for other employee
    assert!(week_rows(other.id as i64, WEEK).await.is_empty());
}

#[laravel::test]
async fn a_lead_creates_plan_from_task_for_another_employee(app: Application) {
    let lead = user_with_role("lead.user", "lead").await;
    let member = user_with_role("dev.user", "anggota").await;
    product().await;
    task_cache(&app, PRODUCT, "TASK-789", "Task untuk lead").await;

    app.post("/plans/from-task/TASK-789")
        .acting_as(&lead)
        .from("/plans")
        .json(serde_json::json!({
            "week": "2026-12-14",
            "priority": "medium",
            "employee_id": member.id,
        }))
        .await
        .assert_redirect_back()
        .assert_session_has("success", "Ditambahkan ke plan minggu 2026-12-14");

    let rows = week_rows(member.id as i64, WEEK).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].created_by_employee_id, lead.id as i64);
    assert_eq!(rows[0].employee_id, member.id as i64);
}

#[laravel::test]
async fn invalid_priority_or_week_is_rejected(app: Application) {
    let member = user_with_role("dev.user", "anggota").await;
    product().await;
    task_cache(&app, PRODUCT, "TASK-999", "Invalid test").await;

    app.post("/plans/from-task/TASK-999")
        .acting_as(&member)
        .from("/plans")
        .form(vec![("week", "not-a-date"), ("priority", "urgent")])
        .await
        .assert_redirect_back_with_errors(&["week", "priority"]);
}

#[laravel::test]
async fn a_user_without_plans_create_cannot_plan_from_a_task(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let outsider = User::factory().taskmgr("no.role").create().await.expect("user created");
    product().await;
    task_cache(&app, PRODUCT, "TASK-321", "Tanpa izin").await;

    app.post("/plans/from-task/TASK-321")
        .acting_as(&outsider)
        .from("/plans")
        .json(serde_json::json!({ "week": "2026-12-14", "priority": "medium" }))
        .await
        .assert_status(403);

    app.post("/plans")
        .acting_as(&outsider)
        .from("/plans")
        .form(form(&[("week", WEEK)]))
        .await
        .assert_status(403);

    assert!(week_rows(outsider.id as i64, WEEK).await.is_empty());
}
