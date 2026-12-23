use laravel::http::client;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;

use app::actions::roles::sync_roles_and_permissions;
use app::models::{Product, TaskAssignmentEvent, TaskCache, TaskDetailCache, User};
use spatie_permission::HasRoles;

async fn member() -> User {
    User::factory()
        .taskmgr("member.user")
        .create()
        .await
        .expect("user created")
}

async fn synced_product(code: &str, name: &str) -> Product {
    let now: Timestamp = laravel::now().into();

    Product::create()
        .product_code(code.to_string())
        .name(name.to_string())
        .is_synced(true)
        .created_at(now)
        .updated_at(now)
        .await
        .expect("product created")
}

async fn task_row(product_code: &str, external_id: &str, status: &str, title: &str) -> TaskCache {
    task_row_at(product_code, external_id, status, title, laravel::now().into()).await
}

async fn task_row_at(
    product_code: &str,
    external_id: &str,
    status: &str,
    title: &str,
    reported_at: Timestamp,
) -> TaskCache {
    TaskCache::create()
        .system("taskmgr".to_string())
        .external_id(external_id.to_string())
        .product_code(product_code.to_string())
        .title(title.to_string())
        .status(status.to_string())
        .synced_at(reported_at)
        .created_at(reported_at)
        .updated_at(reported_at)
        .reported_at(reported_at)
        .blocked(false)
        .is_subtask(false)
        .await
        .expect("task created")
}

async fn task_row_with_dates(
    product_code: &str,
    external_id: &str,
    title: &str,
    created_at: Timestamp,
    reported_at: Timestamp,
) -> TaskCache {
    TaskCache::create()
        .system("taskmgr".to_string())
        .external_id(external_id.to_string())
        .product_code(product_code.to_string())
        .title(title.to_string())
        .status("OPEN".to_string())
        .synced_at(reported_at)
        .created_at(created_at)
        .updated_at(created_at)
        .reported_at(reported_at)
        .blocked(false)
        .is_subtask(false)
        .await
        .expect("task created")
}

async fn task_row_with_parent(
    product_code: &str,
    external_id: &str,
    parent_external_id: &str,
    status: &str,
    title: &str,
) -> TaskCache {
    TaskCache::create()
        .system("taskmgr".to_string())
        .external_id(external_id.to_string())
        .product_code(product_code.to_string())
        .title(title.to_string())
        .status(status.to_string())
        .parent_external_id(parent_external_id.to_string())
        .is_subtask(true)
        .synced_at(laravel::now())
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .blocked(false)
        .await
        .expect("task created")
}

async fn task_taken_by(product_code: &str, external_id: &str, user_id: &str) -> TaskCache {
    let now: Timestamp = laravel::now().into();

    TaskCache::create()
        .system("taskmgr".to_string())
        .external_id(external_id.to_string())
        .product_code(product_code.to_string())
        .title(format!("Task {external_id}"))
        .status("OPEN".to_string())
        .taken_by_user_id(user_id.to_string())
        .synced_at(now)
        .created_at(now)
        .updated_at(now)
        .blocked(false)
        .is_subtask(false)
        .await
        .expect("task created")
}

fn service_login_payload() -> serde_json::Value {
    json!({
        "accessToken": "service-token",
        "tokenType": "Bearer",
        "expiresAt": "2026-12-31T00:00:00Z",
        "user": { "id": "svc-1", "username": "kpi-service" },
        "permissions": {}
    })
}

fn task_payload() -> serde_json::Value {
    json!({
        "taskID": "TSK-1", "title": "Printer rilis", "description": "Setup APM KIOSK ke AppStore",
        "status": "IN_DEV", "productCode": "MelawaiProduct", "moduleCode": "MlwAnjunganMandiri",
        "typeCode": "IMPROVEMENT", "severityCode": "LOW", "priorityCode": "NORMAL",
        "complexityCode": "UNKNOWN", "iterationCount": 1, "discussionCount": 3,
        "releaseStatus": "RELEASED",
        "reportedAt": "2026-12-15T09:35:25Z", "takenAt": "2026-12-15T09:38:28Z",
        "timeline": [
            { "type": "REPORTED", "at": "2026-12-15T09:35:25Z", "iteration": 0, "byUserID": "u-1", "byName": "Ani Lestari" },
            { "type": "TAKEN", "at": "2026-12-15T09:38:28Z", "iteration": 1 }
        ]
    })
}

fn discussion_payload() -> serde_json::Value {
    json!({
        "taskID": "TSK-1",
        "total": 1,
        "loaded": 1,
        "limit": 100,
        "items": [{
            "id": "msg-1",
            "taskID": "TSK-1",
            "authorUserID": "u-1",
            "authorUsername": "ani",
            "authorDisplayName": "Ani Lestari",
            "text": "Sudah saya cek di AppStore Connect",
            "createdAt": "2026-06-02T09:15:00Z"
        }]
    })
}

#[laravel::test]
async fn guests_are_redirected_to_login(app: Application) {
    app.get("/tasks").await.assert_redirect_to("/login");
    app.get("/tasks/export").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn the_task_page_renders_synced_tasks_for_members(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    synced_product("PRD-BETA", "Beta").await;
    task_row(&alpha.product_code, "TSK-1", "OPEN", "Login gagal").await;

    let now: Timestamp = laravel::now().into();
    Product::create()
        .product_code("PRD-OFF".to_string())
        .name("Off".to_string())
        .is_synced(false)
        .created_at(now)
        .updated_at(now)
        .await
        .expect("product created");
    task_row("PRD-OFF", "TSK-OFF", "OPEN", "Tidak boleh tampil").await;

    let name = laravel::config().app.name.clone();
    app.get("/tasks")
        .acting_as(&user)
        .await
        .assert_head()
        .title(&format!("Task · {name}"));

    app.get("/tasks")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Tasks/Index")
        .has_count("tasks", 1)
        .has_count("options.products", 2)
        .equals("tasks.0.external_id", "TSK-1");
}

#[laravel::test]
async fn parent_included_when_child_matches_status_filter(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    // Parent with QC_DONE (not matching filter)
    task_row(&alpha.product_code, "TSK-PARENT", "QC_DONE", "Parent Task").await;
    // Child with HOLD (matching filter)
    task_row_with_parent(&alpha.product_code, "TSK-CHILD", "TSK-PARENT", "HOLD", "Child Task").await;

    // Filter by HOLD only
    app.get("/tasks?status=HOLD")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Tasks/Index")
        .has_count("tasks", 2) // Both parent and child should be present
        .equals("tasks.0.parent_external_id", "TSK-PARENT") // Child first (newer)
        .equals("tasks.1.parent_external_id", Option::<String>::None);
}

#[laravel::test]
async fn the_product_filter_narrows_to_the_selected_products(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    let beta = synced_product("PRD-BETA", "Beta").await;
    task_row(&alpha.product_code, "TSK-A", "OPEN", "Alpha satu").await;
    task_row(&beta.product_code, "TSK-B", "OPEN", "Beta satu").await;

    app.get(format!("/tasks?product={}", alpha.product_code))
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Tasks/Index")
        .has_count("tasks", 1)
        .equals("tasks.0.external_id", "TSK-A")
        .has_count("filters.product", 1);

    app.get(format!("/tasks?product={},{}", alpha.product_code, beta.product_code))
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Tasks/Index")
        .has_count("tasks", 2);
}

#[laravel::test]
async fn the_search_matches_titles_and_task_ids(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    task_row(&alpha.product_code, "TSK-1", "OPEN", "Ekspor laporan bulanan").await;
    task_row(&alpha.product_code, "TSK-2", "OPEN", "Login gagal").await;

    app.get("/tasks?q=laporan")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 1)
        .equals("tasks.0.external_id", "TSK-1");

    app.get("/tasks?q=TSK-2")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 1)
        .equals("tasks.0.external_id", "TSK-2");
}

#[laravel::test]
async fn the_status_filter_hides_deleted_tasks_until_they_are_asked_for(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    task_row(&alpha.product_code, "TSK-1", "OPEN", "Masih hidup").await;
    task_row(&alpha.product_code, "TSK-2", "DELETED", "Sudah dihapus").await;

    app.get("/tasks")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 1)
        .equals("tasks.0.external_id", "TSK-1");

    app.get("/tasks?status=DELETED")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 1)
        .equals("tasks.0.external_id", "TSK-2");

    app.get("/tasks?status=__all__")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 2);
}

#[laravel::test]
async fn the_assignee_filter_accepts_user_ids_and_the_unassigned_token(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    task_taken_by(&alpha.product_code, "TSK-1", "user-taken").await;
    task_row(&alpha.product_code, "TSK-2", "OPEN", "Belum diambil").await;

    app.get("/tasks?assignee=user-taken")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 1)
        .equals("tasks.0.external_id", "TSK-1");

    app.get("/tasks?assignee=__unassigned__")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 1)
        .equals("tasks.0.external_id", "TSK-2");
}

#[laravel::test]
async fn the_reported_date_range_is_inclusive(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    let inside = "2026-12-05T10:00:00Z".parse::<Timestamp>().expect("timestamp");
    let outside = "2026-12-20T10:00:00Z".parse::<Timestamp>().expect("timestamp");
    task_row_at(&alpha.product_code, "TSK-IN", "OPEN", "Dalam rentang", inside).await;
    task_row_at(&alpha.product_code, "TSK-OUT", "OPEN", "Luar rentang", outside).await;

    app.get("/tasks?reported_from=2026-12-01&reported_to=2026-12-05")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 1)
        .equals("tasks.0.external_id", "TSK-IN");
}

#[laravel::test]
async fn the_reported_date_range_uses_reported_at_not_created_at(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    let created_outside: Timestamp = "2026-11-01T10:00:00Z".parse().expect("timestamp");
    let reported_inside: Timestamp = "2026-12-04T10:00:00Z".parse().expect("timestamp");
    task_row_with_dates(
        &alpha.product_code,
        "TSK-REPORTED",
        "Dilaporkan Desember",
        created_outside,
        reported_inside,
    )
    .await;
    let created_inside: Timestamp = "2026-12-02T10:00:00Z".parse().expect("timestamp");
    let reported_outside: Timestamp = "2026-10-15T10:00:00Z".parse().expect("timestamp");
    task_row_with_dates(
        &alpha.product_code,
        "TSK-CREATED",
        "Dibuat Desember",
        created_inside,
        reported_outside,
    )
    .await;

    app.get("/tasks?reported_from=2026-12-01&reported_to=2026-12-05")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 1)
        .equals("tasks.0.external_id", "TSK-REPORTED");
}

#[laravel::test]
async fn the_default_sort_orders_by_reported_at_newest_first(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    let old_created: Timestamp = "2026-01-01T10:00:00Z".parse().expect("timestamp");
    let recent_reported: Timestamp = "2026-12-20T10:00:00Z".parse().expect("timestamp");
    task_row_with_dates(
        &alpha.product_code,
        "TSK-OLD-CREATED",
        "Lama dibuat",
        old_created,
        recent_reported,
    )
    .await;
    let recent_created: Timestamp = "2026-12-31T10:00:00Z".parse().expect("timestamp");
    let older_reported: Timestamp = "2026-12-01T10:00:00Z".parse().expect("timestamp");
    task_row_with_dates(
        &alpha.product_code,
        "TSK-RECENT-CREATED",
        "Baru dibuat",
        recent_created,
        older_reported,
    )
    .await;

    app.get("/tasks")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 2)
        .equals("tasks.0.external_id", "TSK-OLD-CREATED")
        .equals("tasks.1.external_id", "TSK-RECENT-CREATED");
}

#[laravel::test]
async fn the_export_reports_the_taskmgr_reported_date(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    let created: Timestamp = "2026-01-15T10:00:00Z".parse().expect("timestamp");
    let reported: Timestamp = "2026-12-05T10:00:00Z".parse().expect("timestamp");
    task_row_with_dates(&alpha.product_code, "TSK-EXP", "Ekspor tanggal", created, reported).await;
    let created_in_range: Timestamp = "2026-12-02T10:00:00Z".parse().expect("timestamp");
    let reported_outside: Timestamp = "2026-10-15T10:00:00Z".parse().expect("timestamp");
    task_row_with_dates(
        &alpha.product_code,
        "TSK-EXP-OUT",
        "Dibuat dalam rentang",
        created_in_range,
        reported_outside,
    )
    .await;

    let body = app
        .get(format!(
            "/tasks/export?product={}&reported_from=2026-12-01&reported_to=2026-12-05",
            alpha.product_code
        ))
        .acting_as(&user)
        .await
        .text();

    assert!(body.contains("2026-12-05"), "export uses reported_at: {body}");
    assert!(
        !body.contains("2026-01-15"),
        "export ignores created_at when reported_at is set: {body}"
    );
    assert!(
        !body.contains("TSK-EXP-OUT"),
        "export date filter uses reported_at: {body}"
    );
}

#[laravel::test]
async fn the_export_downloads_the_filtered_rows_as_tab_separated_values(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    let beta = synced_product("PRD-BETA", "Beta").await;
    task_row(&alpha.product_code, "TSK-A", "OPEN", "Alpha satu").await;
    task_row(&beta.product_code, "TSK-B", "OPEN", "Beta satu").await;

    let response = app
        .get(format!("/tasks/export?product={}", alpha.product_code))
        .acting_as(&user)
        .await;

    response
        .assert_header("content-type", "text/tab-separated-values; charset=utf-8")
        .assert_header_contains("content-disposition", "attachment; filename=\"tasks-");

    let body = response.text();
    let mut lines = body.lines();

    assert_eq!(
        lines.next().expect("header row"),
        "Status\tTask ID\tTitle\tProduct\tModule\tType\tSeverity\tAssignee\tReported\tDev Done\tQC Done\tSynced",
        "export starts with a header row"
    );
    assert_eq!(lines.count(), 1, "export holds the filtered task only");
    assert!(
        body.contains("TSK-A\tAlpha satu"),
        "export holds the filtered task: {body}"
    );
    assert!(!body.contains("TSK-B"), "export leaves other products out: {body}");
}

#[laravel::test]
async fn child_tasks_appear_under_parent_in_tree(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    // Create parent and child tasks
    task_row(&alpha.product_code, "TSK-PARENT", "OPEN", "Parent Task").await;
    task_row_with_parent(&alpha.product_code, "TSK-CHILD", "TSK-PARENT", "OPEN", "Child Task").await;

    // Debug - use a simple test to verify tree structure
    let response = app.get("/tasks").acting_as(&user).await;

    // Get the raw response body for debugging
    let text = response.text();
    eprintln!("Raw response: {}", text);

    response
        .assert_inertia()
        .component("Tasks/Index")
        .has_count("tasks", 2)
        // Newest first (created_at desc): the child is created after its parent.
        .equals("tasks.0.parent_external_id", "TSK-PARENT")
        .equals("tasks.1.parent_external_id", Option::<String>::None);
}

#[laravel::test]
async fn clicking_parent_column_opens_parent_detail(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    task_row(&alpha.product_code, "TSK-PARENT", "OPEN", "Parent Task").await;
    task_row_with_parent(&alpha.product_code, "TSK-CHILD", "TSK-PARENT", "OPEN", "Child Task").await;

    // The child task should have parent_external_id that can be used to open parent
    app.get("/tasks")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Tasks/Index")
        .has_count("tasks", 2)
        .equals("tasks.0.parent_external_id", "TSK-PARENT");
}

#[laravel::test]
async fn switching_status_filters_returns_only_matches_plus_their_ancestors(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    let code = &alpha.product_code;
    let now = laravel::now();
    task_row_at(code, "TSK-ROOT", "QC_DONE", "Root", (now.clone() - 3.hours()).into()).await;
    task_row_with_parent(code, "TSK-HOLD", "TSK-ROOT", "HOLD", "Child hold").await;
    task_row_with_parent(code, "TSK-DEV", "TSK-ROOT", "IN_DEV", "Child dev").await;
    task_row_at(code, "TSK-LONE", "IN_DEV", "Lone", (now.clone() - 2.hours()).into()).await;
    task_row_at(code, "TSK-GONE", "DELETED", "Gone", (now.clone() - 1.hours()).into()).await;

    app.get("/tasks?status=HOLD")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 2)
        .equals("filters.status", vec!["HOLD"]);

    app.get("/tasks?status=IN_DEV")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 3); // TSK-DEV, TSK-LONE and ancestor TSK-ROOT

    app.get("/tasks?status=HOLD,IN_DEV")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 4);

    app.get("/tasks?status=QC_DONE")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 1)
        .equals("tasks.0.external_id", "TSK-ROOT");

    app.get("/tasks?status=__all__")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 5)
        .equals("filters.status", vec!["__all__"]);

    app.get("/tasks")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks", 4);
}

#[laravel::test]
async fn the_task_page_exposes_the_reporter_and_leaves_unassigned_tasks_blank(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    let now: Timestamp = laravel::now().into();
    TaskCache::create()
        .system("taskmgr".to_string())
        .external_id("TSK-1".to_string())
        .product_code(alpha.product_code.clone())
        .title("Login gagal".to_string())
        .status("OPEN".to_string())
        .reported_by_name("Ani Lestari".to_string())
        .synced_at(now)
        .created_at(now)
        .updated_at(now)
        .reported_at(now)
        .blocked(false)
        .is_subtask(false)
        .await
        .expect("task created");

    app.get("/tasks")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("tasks.0.reported_by_name", "Ani Lestari")
        .equals("tasks.0.assignee_name", serde_json::Value::Null);
}

#[laravel::test]
async fn can_add_to_plan_prop_follows_the_plans_create_permission(app: Application) {
    let outsider = member().await;
    app.get("/tasks")
        .acting_as(&outsider)
        .await
        .assert_inertia()
        .component("Tasks/Index")
        .equals("can_add_to_plan", false);

    sync_roles_and_permissions().await.expect("roles synced");
    let planner = User::factory().taskmgr("planner").create().await.expect("user created");
    planner.assign_role("anggota").await.expect("role assigned");
    app.get("/tasks")
        .acting_as(&planner)
        .await
        .assert_inertia()
        .component("Tasks/Index")
        .equals("can_add_to_plan", false);

    let lead = User::factory().taskmgr("lead.user").create().await.expect("user created");
    lead.assign_role("lead").await.expect("role assigned");
    app.get("/tasks")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Tasks/Index")
        .equals("can_add_to_plan", true);
}

#[laravel::test]
async fn the_task_page_only_offers_takeover_to_users_who_may_use_it(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    task_row(&alpha.product_code, "TSK-TAKEN", "IN_DEV", "Taken task").await;

    let member = member().await;
    app.get("/tasks")
        .acting_as(&member)
        .await
        .assert_inertia()
        .component("Tasks/Index")
        .equals("can_take_over", false);

    let lead = User::factory()
        .taskmgr("lead.user")
        .create()
        .await
        .expect("lead created");
    lead.assign_role("lead").await.expect("role assigned");
    app.get("/tasks")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Tasks/Index")
        .equals("can_take_over", true);
}

#[laravel::test]
async fn the_task_page_offers_assignment_to_leads_with_employees_having_a_taskmgr_id(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    task_row(&alpha.product_code, "TSK-ASSIGN", "REPORTED", "Assignable task").await;

    let target = User::factory()
        .taskmgr("dev.target")
        .create()
        .await
        .expect("target created");
    let mut target = target;
    laravel::model::update!(target {
        taskmgr_user_id: Some("tm-target-1".to_string()),
    })
    .await
    .expect("target taskmgr id stored");
    User::factory()
        .taskmgr("no.taskmgr.id")
        .create()
        .await
        .expect("user without taskmgr id created");

    let member = member().await;
    app.get("/tasks")
        .acting_as(&member)
        .await
        .assert_inertia()
        .component("Tasks/Index")
        .equals("can_assign", false);

    let lead = User::factory()
        .taskmgr("lead.user")
        .create()
        .await
        .expect("lead created");
    lead.assign_role("lead").await.expect("role assigned");
    app.get("/tasks")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Tasks/Index")
        .equals("can_assign", true)
        .has_count("employees", 1)
        .equals("employees.0.name", target.name)
        .equals("employees.0.taskmgr_user_id", "tm-target-1");
}

/// Task detail endpoint tests

#[laravel::test]
async fn task_detail_endpoint_returns_live_data_and_writes_cache(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    task_row(&alpha.product_code, "TSK-1", "OPEN", "Test Task").await;

    let http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/TSK-1", task_payload())
        .with("*/api/v1/tasks/TSK-1/discussion*", discussion_payload());

    let response = app.get("/tasks/TSK-1/detail").acting_as(&user).await;

    response.assert_ok();
    let body: serde_json::Value = response.json();

    assert_eq!(body["available"], true);
    assert_eq!(body["stale"], false);
    assert!(body["cached_at"].is_null());
    assert_eq!(body["task"]["external_id"], "TSK-1");
    assert_eq!(body["task"]["title"], "Printer rilis");
    assert_eq!(body["discussion"].as_array().unwrap().len(), 1);

    // Verify cache was written
    let cache = TaskDetailCache::query()
        .filter(TaskDetailCache::system.eq("taskmgr"))
        .filter(TaskDetailCache::external_id.eq("TSK-1"))
        .first()
        .await
        .expect("query cache");
    assert!(cache.is_some(), "cache row should exist after live fetch");
    let cache = cache.unwrap();
    assert_eq!(cache.system, "taskmgr");
    assert_eq!(cache.external_id, "TSK-1");
    assert!(cache.task.get("external_id").unwrap().as_str().unwrap() == "TSK-1");
    assert_eq!(cache.discussion.as_array().unwrap().len(), 1);

    http.assert_sent(|request| request.url().ends_with("/api/v1/tasks/TSK-1"));
}

#[laravel::test]
async fn task_detail_endpoint_resolves_taken_by_and_pre_assigned_names(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    task_row(&alpha.product_code, "TSK-1", "IN_DEV", "Test Task").await;
    for (name, taskmgr_id) in [("dev.taker", "tm-taker"), ("dev.pre", "tm-pre")] {
        let created = User::factory().taskmgr(name).create().await.expect("user created");
        let mut created = created;
        laravel::model::update!(created {
            taskmgr_user_id: Some(taskmgr_id.to_string()),
        })
        .await
        .expect("taskmgr id stored");
    }
    let taker = User::query()
        .filter(User::taskmgr_user_id.eq("tm-taker"))
        .first()
        .await
        .expect("query")
        .expect("taker exists");
    let pre = User::query()
        .filter(User::taskmgr_user_id.eq("tm-pre"))
        .first()
        .await
        .expect("query")
        .expect("pre exists");

    let mut payload = task_payload();
    payload["takenByUserID"] = json!("tm-taker");
    payload["preAssignedUserID"] = json!("tm-pre");
    let _http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/TSK-1", payload)
        .with("*/api/v1/tasks/TSK-1/discussion*", discussion_payload());

    let body: serde_json::Value = app.get("/tasks/TSK-1/detail").acting_as(&user).await.json();

    assert_eq!(body["task"]["taken_by_user_id"], "tm-taker");
    assert_eq!(body["task"]["taken_by_name"], taker.name);
    assert_eq!(body["task"]["pre_assigned_user_id"], "tm-pre");
    assert_eq!(body["task"]["pre_assigned_name"], pre.name);
}

#[laravel::test]
async fn task_detail_endpoint_returns_cached_data_when_taskmgr_unreachable(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    task_row(&alpha.product_code, "TSK-2", "OPEN", "Cached Task").await;

    // First call: live success to populate cache
    let _http1 = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/TSK-2", task_payload())
        .with("*/api/v1/tasks/TSK-2/discussion*", discussion_payload());

    let response1 = app.get("/tasks/TSK-2/detail").acting_as(&user).await;

    response1.assert_ok();
    let body1: serde_json::Value = response1.json();
    assert_eq!(body1["stale"], false);

    // Second call: TaskMgr returns error, should fall back to cache
    let http2 = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/TSK-2", 500u16);

    let response2 = app.get("/tasks/TSK-2/detail").acting_as(&user).await;

    response2.assert_ok();
    let body2: serde_json::Value = response2.json();

    assert_eq!(body2["available"], true);
    assert_eq!(body2["stale"], true);
    assert!(body2["cached_at"].is_string());
    assert!(
        body2["message"]
            .as_str()
            .unwrap()
            .contains("TaskManager tidak dapat dihubungi")
    );
    assert_eq!(body2["task"]["external_id"], "TSK-1"); // cached task_id from payload
    assert_eq!(body2["discussion"].as_array().unwrap().len(), 1);

    http2.assert_sent(|request| request.url().ends_with("/api/v1/tasks/TSK-2"));
}

#[laravel::test]
async fn task_detail_endpoint_does_not_fallback_when_taskmgr_returns_404(app: Application) {
    let user = member().await;
    let _alpha = synced_product("PRD-ALPHA", "Alpha").await;
    // Create cache entry first
    let now = laravel::now();
    TaskDetailCache::create()
        .system("taskmgr".to_string())
        .external_id("TSK-404".to_string())
        .task(json!({"external_id": "TSK-404", "title": "Cached"}))
        .discussion(json!([]))
        .fetched_at(now)
        .await
        .expect("cache created");

    let http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/TSK-404", 404u16);

    let response = app.get("/tasks/TSK-404/detail").acting_as(&user).await;

    response.assert_ok();
    let body: serde_json::Value = response.json();

    assert_eq!(body["available"], false);
    assert_eq!(body["message"], "Task tidak ditemukan di TaskManager");
    assert!(body["task"].is_null());

    http.assert_sent(|request| request.url().ends_with("/api/v1/tasks/TSK-404"));
}

#[laravel::test]
async fn task_detail_endpoint_returns_unavailable_when_no_cache_and_taskmgr_down(app: Application) {
    let user = member().await;

    let http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/TSK-NOCACHE", 503u16);

    let response = app.get("/tasks/TSK-NOCACHE/detail").acting_as(&user).await;

    response.assert_ok();
    let body: serde_json::Value = response.json();

    assert_eq!(body["available"], false);
    assert_eq!(body["message"], "Detail TaskManager tidak dapat dimuat");
    assert!(body["task"].is_null());
    assert_eq!(body["stale"], false);
    assert!(body["cached_at"].is_null());

    http.assert_sent(|request| request.url().ends_with("/api/v1/tasks/TSK-NOCACHE"));
}

#[laravel::test]
async fn task_detail_endpoint_stores_cache_even_when_discussion_fails(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    task_row(&alpha.product_code, "TSK-3", "OPEN", "Discussion Fail Task").await;

    // Task detail succeeds, discussion fails
    let http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/TSK-3", task_payload())
        .with("*/api/v1/tasks/TSK-3/discussion*", 500u16);

    let response = app.get("/tasks/TSK-3/detail").acting_as(&user).await;

    response.assert_ok();
    let body: serde_json::Value = response.json();

    assert_eq!(body["available"], true);
    assert_eq!(body["stale"], false);
    assert_eq!(body["task"]["external_id"], "TSK-1");
    assert_eq!(body["discussion"].as_array().unwrap().len(), 0); // discussion failed, empty array

    // Cache should still be written with empty discussion
    let cache = TaskDetailCache::query()
        .filter(TaskDetailCache::system.eq("taskmgr"))
        .filter(TaskDetailCache::external_id.eq("TSK-3"))
        .first()
        .await
        .expect("query cache");
    assert!(cache.is_some());
    let cache = cache.unwrap();
    assert_eq!(cache.discussion.as_array().unwrap().len(), 0);

    http.assert_sent(|request| request.url().ends_with("/api/v1/tasks/TSK-3"));
}

#[laravel::test]
async fn task_detail_endpoint_refreshes_the_task_mirror_from_the_live_task(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    let old = "2026-01-01T00:00:00Z".parse::<Timestamp>().expect("timestamp");
    let mirror = task_row_at(&alpha.product_code, "TSK-1", "REPORTED", "Test Task", old).await;

    let mut payload = task_payload();
    payload["status"] = json!("IN_DEV");
    payload["takenByUserID"] = json!("tm-taker");
    payload["devDoneAt"] = json!("2026-12-16T10:00:00Z");

    let _http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/TSK-1", payload)
        .with("*/api/v1/tasks/TSK-1/discussion*", discussion_payload());

    app.get("/tasks/TSK-1/detail").acting_as(&user).await.assert_ok();

    let refreshed = TaskCache::find(mirror.id)
        .await
        .expect("query mirror")
        .expect("mirror exists");
    assert_eq!(refreshed.status, "IN_DEV");
    assert_eq!(refreshed.taken_by_user_id.as_deref(), Some("tm-taker"));
    assert!(refreshed.dev_done_at.is_some(), "devDoneAt from the live task");
    assert!(
        refreshed.synced_at.expect("synced_at") > old,
        "mirror marked freshly synced"
    );

    let events = TaskAssignmentEvent::query()
        .filter(TaskAssignmentEvent::external_id.eq("TSK-1"))
        .get()
        .await
        .expect("events queried");
    assert_eq!(events.len(), 1, "assignee change recorded");
    assert_eq!(events[0].source, "CHANGE_DETECTION");
    assert_eq!(events[0].field, "taken_by");
    assert_eq!(events[0].from_user_id, None);
    assert_eq!(events[0].to_user_id.as_deref(), Some("tm-taker"));
}

#[laravel::test]
async fn task_detail_endpoint_leaves_the_task_mirror_untouched_when_taskmgr_is_unreachable(app: Application) {
    let user = member().await;
    let alpha = synced_product("PRD-ALPHA", "Alpha").await;
    let old = "2026-01-01T00:00:00Z".parse::<Timestamp>().expect("timestamp");
    let mirror = task_row_at(&alpha.product_code, "TSK-5", "REPORTED", "Old Task", old).await;

    TaskDetailCache::create()
        .system("taskmgr".to_string())
        .external_id("TSK-5".to_string())
        .task(json!({"external_id": "TSK-5", "title": "Old Task"}))
        .discussion(json!([]))
        .fetched_at(laravel::now())
        .await
        .expect("cache created");

    let _http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/TSK-5", 500u16);

    let response = app.get("/tasks/TSK-5/detail").acting_as(&user).await;
    response.assert_ok();
    let body: serde_json::Value = response.json();
    assert_eq!(body["stale"], true, "cache fallback still answers");

    let unchanged = TaskCache::find(mirror.id)
        .await
        .expect("query mirror")
        .expect("mirror exists");
    assert_eq!(unchanged.status, "REPORTED");
    assert_eq!(unchanged.taken_by_user_id, None);
    assert_eq!(unchanged.synced_at, mirror.synced_at);
}
