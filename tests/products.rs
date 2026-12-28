use laravel::http::client;
use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::sync::SyncProductJob;
use app::models::{Module, Product, SyncRun, TaskCache, User};

async fn create_lead_user() -> User {
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory()
        .taskmgr("lead.user")
        .create()
        .await
        .expect("user created");
    user.assign_role("lead").await.expect("role assigned");
    user
}

#[laravel::test]
async fn guests_cannot_see_products(app: Application) {
    app.get("/products").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn the_products_page_sets_its_title_on_the_server(app: Application) {
    let user = create_lead_user().await;

    let name = laravel::config().app.name.clone();

    app.get("/products")
        .acting_as(&user)
        .await
        .assert_head()
        .title(&format!("Produk · {name}"));
}

#[laravel::test]
async fn the_products_page_shares_the_flat_auth_user(app: Application) {
    let user = create_lead_user().await;
    Product::factory().create().await.expect("product created");

    app.get("/products")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Products/Index")
        .has_count("products", 1)
        .equals("auth.name", user.name.as_str())
        .missing("auth.user");
}

#[laravel::test]
async fn toggle_sync_enabling_dispatches_sync_job_and_creates_sync_run(app: Application) {
    let user = create_lead_user().await;
    let product = Product::create()
        .product_code("PRD-TEST-001".to_string())
        .name("Test Product".to_string())
        .is_synced(false)
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .await
        .expect("product created");

    // Fake the queue to prevent actual job execution
    let queue = laravel::queue::fake();

    // Enable sync via toggle
    app.post("/products/toggle-sync")
        .acting_as(&user)
        .json(serde_json::json!({
            "product_code": &product.product_code,
            "is_synced": true
        }))
        .await
        .assert_redirect();

    // Verify product is now synced
    let updated = Product::query()
        .filter(Product::product_code.eq(&product.product_code))
        .first()
        .await
        .expect("product found")
        .expect("product should exist");
    assert!(updated.is_synced, "product should be marked as synced");

    // Verify sync_run was created with status "running"
    let sync_run = SyncRun::query()
        .filter(SyncRun::product_code.eq(&product.product_code))
        .first()
        .await
        .expect("sync_run created")
        .expect("sync_run should exist");
    assert_eq!(sync_run.status, "running", "sync_run should be running");

    // Verify SyncProductJob was dispatched
    let pushed = queue.pushed::<SyncProductJob>();
    assert_eq!(pushed.len(), 1, "SyncProductJob should be dispatched");
    assert_eq!(
        pushed[0].job().product_code,
        product.product_code,
        "job should have correct product_code"
    );
}

#[laravel::test]
async fn toggle_sync_disabling_stops_future_syncs_but_keeps_existing_tasks(app: Application) {
    let user = create_lead_user().await;

    // Create a product with some cached tasks
    let product = Product::create()
        .product_code("PRD-TEST-002".to_string())
        .name("Test Product 2".to_string())
        .is_synced(true)
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .await
        .expect("product created");

    let now = laravel::now();
    let task = TaskCache::create()
        .system("taskmgr".to_string())
        .external_id("task-001".to_string())
        .product_code(product.product_code.clone())
        .title("Test Task".to_string())
        .status("open".to_string())
        .synced_at(now)
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .blocked(false)
        .is_subtask(false)
        .await
        .expect("task created");

    // Disable sync via toggle
    app.post("/products/toggle-sync")
        .acting_as(&user)
        .json(serde_json::json!({
            "product_code": &product.product_code,
            "is_synced": false
        }))
        .await
        .assert_redirect();

    // Verify product is no longer synced
    let updated = Product::query()
        .filter(Product::product_code.eq(&product.product_code))
        .first()
        .await
        .expect("product found")
        .expect("product should exist");
    assert!(!updated.is_synced, "product should be marked as not synced");

    // Verify existing task_cache data is preserved
    let tasks = TaskCache::query()
        .filter(TaskCache::product_code.eq(&product.product_code))
        .get()
        .await
        .expect("tasks found");
    assert_eq!(tasks.len(), 1, "existing tasks should remain");
    assert_eq!(tasks[0].id, task.id, "task should be the same");

    // Verify SyncAllProductsJob would not pick this product (tested via query)
    let synced_products = Product::query()
        .filter(Product::is_synced.eq(true))
        .get()
        .await
        .expect("synced products");
    assert!(
        !synced_products.iter().any(|p| p.product_code == product.product_code),
        "disabled product should not be in synced list"
    );
}

#[laravel::test]
async fn toggle_sync_on_one_product_does_not_affect_other_products(app: Application) {
    let user = create_lead_user().await;

    // Create two products, both initially not synced
    let product1 = Product::create()
        .product_code("PRD-TEST-003".to_string())
        .name("Test Product 3".to_string())
        .is_synced(false)
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .await
        .expect("product1 created");

    let product2 = Product::create()
        .product_code("PRD-TEST-004".to_string())
        .name("Test Product 4".to_string())
        .is_synced(false)
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .await
        .expect("product2 created");

    // Fake the queue to prevent actual job execution
    let _queue = laravel::queue::fake();

    // Enable sync only for product1
    app.post("/products/toggle-sync")
        .acting_as(&user)
        .json(serde_json::json!({
            "product_code": &product1.product_code,
            "is_synced": true
        }))
        .await
        .assert_redirect();

    // Verify product1 is synced, product2 is not
    let p1 = Product::query()
        .filter(Product::product_code.eq(&product1.product_code))
        .first()
        .await
        .expect("product1 found")
        .expect("product1 should exist");
    let p2 = Product::query()
        .filter(Product::product_code.eq(&product2.product_code))
        .first()
        .await
        .expect("product2 found")
        .expect("product2 should exist");

    assert!(p1.is_synced, "product1 should be synced");
    assert!(!p2.is_synced, "product2 should not be synced");

    // Verify only product1 has a sync_run
    let sync_runs = SyncRun::query()
        .filter(SyncRun::product_code.eq(&product1.product_code))
        .get()
        .await
        .expect("sync_runs found");
    assert_eq!(sync_runs.len(), 1, "product1 should have one sync_run");

    let sync_runs2 = SyncRun::query()
        .filter(SyncRun::product_code.eq(&product2.product_code))
        .get()
        .await
        .expect("sync_runs for product2");
    assert_eq!(sync_runs2.len(), 0, "product2 should have no sync_runs");
}

#[laravel::test]
async fn products_index_includes_last_synced_at_from_sync_runs(app: Application) {
    let user = create_lead_user().await;

    // Create a product with a completed sync run
    let product = Product::create()
        .product_code("PRD-TEST-005".to_string())
        .name("Test Product 5".to_string())
        .is_synced(true)
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .await
        .expect("product created");

    // Create a successful sync run
    let _sync_run = SyncRun::create()
        .product_code(product.product_code.clone())
        .scope("product".to_string())
        .status("success".to_string())
        .fetched_count(10)
        .upserted_count(8)
        .started_at(laravel::now())
        .finished_at(Some(laravel::now()))
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .await
        .expect("sync_run created");

    // Update product last_synced_at as finish_sync_run would do
    let now = laravel::now();
    let product_code = product.product_code.clone();
    laravel::db::query!(
        "UPDATE products SET last_synced_at = {now}, updated_at = {now} WHERE product_code = {product_code}"
    )
    .update()
    .await
    .expect("product updated");

    // Fetch products page
    let response = app.get("/products").acting_as(&user).await.assert_inertia();

    response.component("Products/Index").has_count("products", 1);

    // Verify the product has last_synced_at populated
    let page = response.page();
    let products = page.props.get("products").expect("products prop");
    let products: Vec<serde_json::Value> = serde_json::from_value(products.clone()).expect("products array");
    let product_data = &products[0];
    assert!(
        product_data["last_synced_at"].is_string(),
        "last_synced_at should be a timestamp string"
    );
    assert!(
        !product_data["last_synced_at"].as_str().unwrap().is_empty(),
        "last_synced_at should not be empty"
    );
}

#[laravel::test]
async fn products_pull_master_creates_catalog_sync_run(app: Application) {
    let user = create_lead_user().await;

    // Fake HTTP to avoid real network calls
    let http = client::fake()
        .with(
            "*/api/v1/auth/login",
            serde_json::json!({
                "accessToken": "fake-token",
                "tokenType": "Bearer",
                "expiresAt": "2026-12-31T00:00:00Z",
                "user": { "id": "1", "username": "service" }
            }),
        )
        .with(
            "*/api/v1/master/products",
            serde_json::json!([
                { "code": "PRD-001", "name": "Product 1", "active": true },
                { "code": "PRD-002", "name": "Product 2", "active": true }
            ]),
        )
        .with(
            "*/api/v1/master/modules",
            serde_json::json!([
                { "code": "MOD-001", "name": "Module 1", "productCode": "PRD-001", "parentCode": "", "level": 1, "active": true }
            ]),
        );

    // Call the pull master endpoint
    app.post("/products/pull")
        .acting_as(&user)
        .await
        .assert_redirect()
        .assert_session_has("success", "Berhasil menarik 2 produk, 2 disimpan, 1 modul disimpan.");

    // Verify products were created
    let products = Product::query()
        .order_by(Product::name)
        .get()
        .await
        .expect("products found");
    assert_eq!(products.len(), 2, "should have 2 products");
    assert_eq!(products[0].product_code, "PRD-001");
    assert_eq!(products[1].product_code, "PRD-002");

    // Verify module was mirrored
    let modules = Module::query()
        .order_by(Module::code)
        .get()
        .await
        .expect("modules found");
    assert_eq!(modules.len(), 1, "should have 1 module");
    assert_eq!(modules[0].code, "MOD-001");
    assert_eq!(modules[0].product_code, "PRD-001");

    // Verify a catalog sync_run was created with scope='catalog', product_code=NULL
    let sync_runs = SyncRun::query()
        .filter(SyncRun::scope.eq("catalog"))
        .get()
        .await
        .expect("sync_runs found");
    assert_eq!(sync_runs.len(), 1, "should have one catalog sync_run");

    let sync_run = &sync_runs[0];
    assert!(
        sync_run.product_code.is_none(),
        "product_code should be NULL for catalog sync"
    );
    assert_eq!(sync_run.scope, "catalog", "scope should be catalog");
    assert_eq!(sync_run.status, "success", "status should be success");
    assert_eq!(sync_run.fetched_count, 2, "fetched_count should match");
    assert_eq!(sync_run.upserted_count, 2, "upserted_count should match");
    assert!(sync_run.finished_at.is_some(), "finished_at should be set");
    assert!(sync_run.error_message.is_none(), "error_message should be None");

    // Verify HTTP calls were made (login, products, modules)
    http.assert_sent_count(3);
}

#[laravel::test]
async fn a_lead_pulls_only_the_module_master_and_a_member_cannot(app: Application) {
    let lead = create_lead_user().await;
    sync_roles_and_permissions().await.expect("roles synced");
    let member = User::factory()
        .taskmgr("member.user")
        .create()
        .await
        .expect("member created");

    let http = client::fake()
        .with(
            "*/api/v1/auth/login",
            serde_json::json!({
                "accessToken": "fake-token",
                "tokenType": "Bearer",
                "expiresAt": "2026-12-31T00:00:00Z",
                "user": { "id": "1", "username": "service" }
            }),
        )
        .with(
            "*/api/v1/master/modules",
            serde_json::json!([
                { "code": "HAB_NEW", "name": "Modul Baru", "productCode": "HAB_Apps", "parentCode": "", "level": 1, "active": true }
            ]),
        );

    app.post("/products/pull-modules")
        .acting_as(&member)
        .await
        .assert_status(404);
    http.assert_sent_count(0);

    app.post("/products/pull-modules")
        .acting_as(&lead)
        .from("/products")
        .await
        .assert_redirect_back()
        .assert_session_has("success", "Berhasil menarik 1 modul dari TaskMgr, 1 disimpan.");

    let module = Module::query()
        .filter(Module::code.eq("HAB_NEW"))
        .first()
        .await
        .expect("query")
        .expect("module mirrored");
    assert_eq!(module.product_code, "HAB_Apps");
    http.assert_not_sent(|request| request.url().contains("/master/products"));
}

#[laravel::test]
async fn products_pull_master_non_lead_gets_403(app: Application) {
    // Create a non-lead user (default role is anggota)
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory()
        .taskmgr("member.user")
        .create()
        .await
        .expect("user created");

    // Call the pull master endpoint - should get 404 (deny_as_not_found)
    app.post("/products/pull").acting_as(&user).await.assert_status(404);
}

#[laravel::test]
async fn a_member_batch_syncs_selected_products_but_cannot_use_the_lead_only_endpoints(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let queue = laravel::queue::fake();
    let user = User::factory()
        .taskmgr("member.user")
        .create()
        .await
        .expect("user created");
    user.assign_role("anggota").await.expect("role assigned");
    Product::create()
        .product_code("PRD-TEST".to_string())
        .name("Test Product".to_string())
        .is_synced(true)
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .await
        .expect("product created");

    app.post("/products/batch-sync")
        .acting_as(&user)
        .from("/tasks")
        .form([("product_codes[]", "PRD-TEST")])
        .await
        .assert_redirect_back()
        .assert_session_has("success", "Memulai sinkronisasi untuk 1 produk.");
    assert_eq!(
        queue.pushed::<SyncProductJob>().len(),
        1,
        "one sync job per selected product"
    );

    // The rest of the product management surface stays Lead-only.
    app.post("/products/pull").acting_as(&user).await.assert_status(404);
    app.post("/products/toggle-sync")
        .acting_as(&user)
        .form([("product_code", "PRD-TEST"), ("is_synced", "false")])
        .await
        .assert_status(404);
}

#[laravel::test]
async fn products_tasks_page_requires_authentication(app: Application) {
    app.get("/products/PRD-TEST/tasks").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn products_tasks_page_accessible_by_member(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory()
        .taskmgr("member.user")
        .create()
        .await
        .expect("user created");

    let product = Product::create()
        .product_code("PRD-TEST".to_string())
        .name("Test Product".to_string())
        .is_synced(true)
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .await
        .expect("product created");

    let reported_at: laravel::time::Timestamp = "2026-12-05T10:00:00Z".parse().expect("timestamp");
    let _task = TaskCache::create()
        .system("taskmgr".to_string())
        .external_id("TSK-001".to_string())
        .product_code(product.product_code.clone())
        .title("Test Task".to_string())
        .status("open".to_string())
        .synced_at(laravel::now())
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .reported_at(reported_at)
        .blocked(false)
        .is_subtask(false)
        .await
        .expect("task created");

    let _sync_run = SyncRun::create()
        .product_code(product.product_code.clone())
        .scope("product".to_string())
        .status("success".to_string())
        .fetched_count(1)
        .upserted_count(1)
        .started_at(laravel::now())
        .finished_at(Some(laravel::now()))
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .await
        .expect("sync_run created");

    let response = app
        .get("/products/PRD-TEST/tasks")
        .acting_as(&user)
        .await
        .assert_inertia();

    response.component("Products/Tasks").has_count("tasks", 1);
    response.has("product");
    response.has("sync_runs");

    let page = response.page();
    let tasks = page.props.get("tasks").expect("tasks prop");
    let tasks: Vec<serde_json::Value> = serde_json::from_value(tasks.clone()).expect("tasks array");
    let reported_at = tasks[0]["reported_at"].as_str().expect("reported_at in task JSON");
    assert!(
        reported_at.starts_with("2026-12-05T10:00:00"),
        "product page exposes TaskMgr's reported date: {reported_at}"
    );
}

#[laravel::test]
async fn products_tasks_page_filters_by_product_code(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory()
        .taskmgr("member.user")
        .create()
        .await
        .expect("user created");

    let product1 = Product::create()
        .product_code("PRD-TEST-1".to_string())
        .name("Test Product 1".to_string())
        .is_synced(true)
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .await
        .expect("product1 created");

    let product2 = Product::create()
        .product_code("PRD-TEST-2".to_string())
        .name("Test Product 2".to_string())
        .is_synced(true)
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .await
        .expect("product2 created");

    TaskCache::create()
        .system("taskmgr".to_string())
        .external_id("TSK-001".to_string())
        .product_code(product1.product_code.clone())
        .title("Task for Product 1".to_string())
        .status("open".to_string())
        .synced_at(laravel::now())
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .blocked(false)
        .is_subtask(false)
        .await
        .expect("task1 created");

    TaskCache::create()
        .system("taskmgr".to_string())
        .external_id("TSK-002".to_string())
        .product_code(product2.product_code.clone())
        .title("Task for Product 2".to_string())
        .status("open".to_string())
        .synced_at(laravel::now())
        .created_at(laravel::now())
        .updated_at(laravel::now())
        .blocked(false)
        .is_subtask(false)
        .await
        .expect("task2 created");

    // Access product1 tasks page - should only see product1 tasks
    let response = app
        .get("/products/PRD-TEST-1/tasks")
        .acting_as(&user)
        .await
        .assert_inertia();

    response.component("Products/Tasks").has_count("tasks", 1);

    let page = response.page();
    let tasks = page.props.get("tasks").expect("tasks prop");
    let tasks: Vec<serde_json::Value> = serde_json::from_value(tasks.clone()).expect("tasks array");
    assert_eq!(tasks[0]["product_code"], "PRD-TEST-1");
}
