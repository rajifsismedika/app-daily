use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;

use app::config::services::TaskMgr;
use app::integration::taskmgr::{TaskMgrProduct, TasksPage, fetch_products, fetch_tasks, upsert_tasks};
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
