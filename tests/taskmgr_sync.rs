use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;

use app::config::services::TaskMgr;
use app::integration::taskmgr::{
    TaskMgrModule, TaskMgrProduct, TasksPage, fetch_modules, fetch_products, fetch_tasks, upsert_modules, upsert_tasks,
};
use app::models::TaskCache;

fn taskmgr_config() -> TaskMgr {
    TaskMgr {
        base_url: "https://taskmgr.test".to_string(),
        api_token: None,
        service_user: Some("kpi-service".to_string()),
        service_password: Some("service-secret".to_string()),
    }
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

fn products_payload() -> serde_json::Value {
    json!([{
        "code": "APEMv2",
        "name": "APEM v2",
        "description": "",
        "active": true,
        "allowAnyUserTask": false,
        "defaultModuleCode": "",
        "odooProjectID": "",
        "outsourceTeamID": "",
        "outsourceTeamName": "",
        "picID": "",
        "picName": "",
        "createdAt": "2026-05-29T22:52:03Z",
        "updatedAt": "2026-05-29T22:52:03Z"
    }])
}

fn products_payload_with(count: usize) -> serde_json::Value {
    let products: Vec<serde_json::Value> = (1..=count)
        .map(|n| {
            json!({
                "code": format!("PRD-{n}"),
                "name": format!("Product {n}"),
                "description": "",
                "active": true,
                "allowAnyUserTask": false,
                "defaultModuleCode": "",
                "picID": "",
                "createdAt": "2026-05-29T22:52:03Z",
                "updatedAt": "2026-05-29T22:52:03Z"
            })
        })
        .collect();

    serde_json::Value::Array(products)
}

fn tasks_payload() -> serde_json::Value {
    json!({
        "items": [{
            "taskID": "TSK-1",
            "title": "Fix login",
            "status": "open",
            "productCode": "HISv3",
            "moduleCode": "AUTH",
            "typeCode": "BUG",
            "severityCode": "HIGH",
            "devDoneAt": "2026-05-29T22:52:03Z",
            "preAssignedUserID": "u-1",
            "isOnHold": false,
            "isDeleted": false,
            "updatedAt": "2026-05-29T22:52:03Z",
            "discussionCount": 3
        }],
        "total": 4688,
        "page": 1,
        "pageSize": 5
    })
}

fn modules_payload() -> serde_json::Value {
    json!([{
        "code": "MOD-001",
        "name": "Authentication",
        "productCode": "PRD-001",
        "parentCode": "",
        "level": 1,
        "active": true,
        "createdAt": "2026-05-29T22:52:03Z",
        "updatedAt": "2026-05-29T22:52:03Z"
    }, {
        "code": "MOD-002",
        "name": "Authorization",
        "productCode": "PRD-001",
        "parentCode": "MOD-001",
        "level": 2,
        "active": true,
        "createdAt": "2026-05-29T22:52:03Z",
        "updatedAt": "2026-05-29T22:52:03Z"
    }, {
        "code": "MOD-003",
        "name": "Reporting",
        "productCode": "PRD-002",
        "parentCode": null,
        "level": 1,
        "active": false,
        "createdAt": "2026-05-29T22:52:03Z",
        "updatedAt": "2026-05-29T22:52:03Z"
    }])
}

fn held_and_deleted_tasks_payload() -> serde_json::Value {
    json!({
        "items": [
            { "taskID": "TSK-2", "title": "Waiting on vendor", "status": "open", "isOnHold": true },
            { "taskID": "TSK-3", "title": "Removed", "status": "open", "isDeleted": true }
        ],
        "total": 2,
        "page": 1,
        "pageSize": 100
    })
}

#[laravel::test]
fn the_products_payload_parses_into_products_and_ignores_unknown_fields() {
    let products: Vec<TaskMgrProduct> = serde_json::from_value(products_payload()).expect("products payload parses");

    assert_eq!(products.len(), 1);
    assert_eq!(products[0].code, "APEMv2");
    assert_eq!(products[0].name, "APEM v2");
    assert_eq!(products[0].description.as_deref(), Some(""));
    assert!(products[0].active);
}

#[laravel::test]
fn the_tasks_payload_parses_into_a_page_with_absent_optional_fields() {
    let page: TasksPage = serde_json::from_value(tasks_payload()).expect("tasks payload parses");

    assert_eq!(page.total, 4688);
    assert_eq!(page.page, 1);
    assert_eq!(page.page_size, 5);
    assert_eq!(page.items.len(), 1);

    let task = &page.items[0];
    assert_eq!(task.task_id, "TSK-1");
    assert_eq!(task.product_code.as_deref(), Some("HISv3"));
    assert!(task.pre_assigned_user_id.is_some());
    assert!(task.taken_by_user_id.is_none());
    assert!(task.qc_done_at.is_none());
}

#[laravel::test]
async fn upserting_the_same_task_twice_updates_one_row(_app: Application) -> laravel::Result<()> {
    let page: TasksPage = serde_json::from_value(tasks_payload())?;
    upsert_tasks(page.items).await?;

    let mut revised: TasksPage = serde_json::from_value(tasks_payload())?;
    revised.items[0].title = Some("Fix login (revised)".to_string());
    revised.items[0].status = Some("done".to_string());
    upsert_tasks(revised.items).await?;

    let tasks = TaskCache::query().filter(TaskCache::system.eq("taskmgr")).get().await?;

    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].external_id, "TSK-1");
    assert_eq!(tasks[0].product_code, "HISv3");
    assert_eq!(tasks[0].title, "Fix login (revised)");
    assert_eq!(tasks[0].status, "done");
    assert!(tasks[0].dev_done_at.is_some());

    Ok(())
}

#[laravel::test]
async fn cached_status_reports_held_and_deleted_tasks(_app: Application) -> laravel::Result<()> {
    let page: TasksPage = serde_json::from_value(held_and_deleted_tasks_payload())?;
    upsert_tasks(page.items).await?;

    let held = TaskCache::first_where(TaskCache::external_id.eq("TSK-2"))
        .await?
        .expect("held task cached");
    let deleted = TaskCache::first_where(TaskCache::external_id.eq("TSK-3"))
        .await?
        .expect("deleted task cached");

    assert_eq!(held.status, "HOLD");
    assert_eq!(deleted.status, "DELETED");

    Ok(())
}

#[laravel::test]
async fn fetch_products_mirrors_the_master_list(_app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/master/products", products_payload_with(66));

    let products = fetch_products(&taskmgr_config()).await?;

    assert_eq!(products.len(), 66);
    http.assert_sent(|request| request.has_header("authorization", "Bearer service-token"));

    Ok(())
}

#[laravel::test]
async fn fetch_tasks_asks_for_one_product_page(_app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks*", tasks_payload());

    let page = fetch_tasks(&taskmgr_config(), "HISv3", 1, 5).await?;

    assert_eq!(page.total, 4688);
    assert_eq!(page.items.len(), 1);

    http.assert_sent(|request| request.url().contains("/api/v1/tasks?"));
    http.assert_sent(|request| request.url().contains("product=HISv3"));
    http.assert_sent(|request| request.url().contains("pageSize=5"));
    http.assert_not_sent(|request| request.url().contains("productCode=") || request.url().contains("limit="));

    Ok(())
}

#[laravel::test]
fn the_modules_payload_parses_camel_case_fields_and_null_parents() {
    let modules: Vec<TaskMgrModule> = serde_json::from_value(modules_payload()).expect("modules payload parses");

    assert_eq!(modules.len(), 3);
    assert_eq!(modules[0].code, "MOD-001");
    assert_eq!(modules[0].name, "Authentication");
    assert_eq!(modules[0].product_code, "PRD-001");
    assert_eq!(modules[0].parent_code, Some("".to_string())); // empty string, will be converted to NULL
    assert_eq!(modules[0].level, Some(1));
    assert!(modules[0].active);

    assert_eq!(modules[1].code, "MOD-002");
    assert_eq!(modules[1].parent_code, Some("MOD-001".to_string()));
    assert_eq!(modules[1].level, Some(2));

    assert_eq!(modules[2].code, "MOD-003");
    assert_eq!(modules[2].parent_code, None); // null in JSON becomes None
    assert!(!modules[2].active);
}

#[laravel::test]
async fn fetch_modules_mirrors_the_master_list(_app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/master/modules", modules_payload());

    let modules = fetch_modules(&taskmgr_config()).await?;

    assert_eq!(modules.len(), 3);
    http.assert_sent(|request| request.has_header("authorization", "Bearer service-token"));

    Ok(())
}

#[laravel::test]
async fn upserting_modules_inserts_new_rows_and_updates_changed_fields(_app: Application) -> laravel::Result<()> {
    // Initial upsert
    let modules: Vec<TaskMgrModule> = serde_json::from_value(modules_payload())?;
    let (fetched, upserted) = upsert_modules(modules).await?;
    assert_eq!(fetched, 3);
    assert_eq!(upserted, 3);

    // Verify initial state
    let all = app::models::Module::query()
        .order_by(app::models::Module::code)
        .get()
        .await?;
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].code, "MOD-001");
    assert_eq!(all[0].name, "Authentication");
    assert_eq!(all[0].product_code, "PRD-001");
    assert!(all[0].parent_code.is_none()); // empty string -> NULL
    assert_eq!(all[0].level, Some(1));
    assert!(all[0].is_active);

    assert_eq!(all[1].code, "MOD-002");
    assert_eq!(all[1].parent_code, Some("MOD-001".to_string()));
    assert_eq!(all[1].level, Some(2));

    assert_eq!(all[2].code, "MOD-003");
    assert_eq!(all[2].parent_code, None); // null in JSON -> NULL
    assert!(!all[2].is_active);

    // Second upsert with changes: MOD-001 name change, MOD-003 active->true, MOD-004 new
    let updated_payload = json!([
        { "code": "MOD-001", "name": "Auth v2", "productCode": "PRD-001", "parentCode": "", "level": 1, "active": true },
        { "code": "MOD-002", "name": "Authorization", "productCode": "PRD-001", "parentCode": "MOD-001", "level": 2, "active": true },
        { "code": "MOD-003", "name": "Reporting", "productCode": "PRD-002", "parentCode": null, "level": 1, "active": true },
        { "code": "MOD-004", "name": "New Module", "productCode": "PRD-003", "parentCode": "", "level": 1, "active": true }
    ]);
    let modules: Vec<TaskMgrModule> = serde_json::from_value(updated_payload)?;
    let (fetched2, upserted2) = upsert_modules(modules).await?;
    assert_eq!(fetched2, 4);
    assert_eq!(upserted2, 4);

    // Verify updates and new row, absent rows retained (none absent here)
    let all = app::models::Module::query()
        .order_by(app::models::Module::code)
        .get()
        .await?;
    assert_eq!(all.len(), 4);
    assert_eq!(all[0].name, "Auth v2"); // updated
    assert!(all[0].is_active);
    assert_eq!(all[1].name, "Authorization"); // unchanged
    assert_eq!(all[2].name, "Reporting");
    assert!(all[2].is_active); // updated from false to true
    assert_eq!(all[3].code, "MOD-004"); // new
    assert_eq!(all[3].name, "New Module");

    // Third upsert with only 2 modules - MOD-003 and MOD-004 should remain (no deletion)
    let partial_payload = json!([
        { "code": "MOD-001", "name": "Auth v3", "productCode": "PRD-001", "parentCode": "", "level": 1, "active": true },
        { "code": "MOD-002", "name": "Authorization", "productCode": "PRD-001", "parentCode": "MOD-001", "level": 2, "active": true }
    ]);
    let modules: Vec<TaskMgrModule> = serde_json::from_value(partial_payload)?;
    let (fetched3, upserted3) = upsert_modules(modules).await?;
    assert_eq!(fetched3, 2);
    assert_eq!(upserted3, 2);

    let all = app::models::Module::query()
        .order_by(app::models::Module::code)
        .get()
        .await?;
    assert_eq!(all.len(), 4); // MOD-003 and MOD-004 retained
    assert_eq!(all[0].name, "Auth v3"); // updated
    assert_eq!(all[2].name, "Reporting"); // retained
    assert!(all[2].is_active); // retained
    assert_eq!(all[3].code, "MOD-004"); // retained

    Ok(())
}
