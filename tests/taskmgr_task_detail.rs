use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;

use app::config::services::TaskMgr;
use app::integration::taskmgr::{fetch_task_detail, fetch_task_discussion};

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

/// A keyword search is fuzzy, so the payload puts a near miss first: the caller has to pick the
/// item whose `taskID` matches exactly instead of trusting the first row.
fn search_payload() -> serde_json::Value {
    json!({
        "items": [
            { "taskID": "TSK-10", "title": "Near miss", "description": "not this one" },
            { "taskID": "TSK-1", "title": "Printer rilis", "description": "Setup APM KIOSK ke AppStore",
              "status": "IN_DEV", "productCode": "MelawaiProduct", "moduleCode": "MlwAnjunganMandiri",
              "typeCode": "IMPROVEMENT", "severityCode": "LOW", "priorityCode": "NORMAL",
              "complexityCode": "UNKNOWN", "iterationCount": 1, "discussionCount": 3,
              "reportedAt": "2026-12-15T09:35:25Z", "takenAt": "2026-12-15T09:38:28Z" }
        ],
        "total": 2,
        "page": 1,
        "pageSize": 5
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
async fn task_detail_returns_the_exact_task_from_a_fuzzy_search(_app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks*", search_payload());

    let task = fetch_task_detail(&taskmgr_config(), "TSK-1")
        .await?
        .expect("task found");

    assert_eq!(task.task_id, "TSK-1");
    assert_eq!(task.description.as_deref(), Some("Setup APM KIOSK ke AppStore"));
    assert_eq!(task.priority_code.as_deref(), Some("NORMAL"));
    assert_eq!(task.complexity_code.as_deref(), Some("UNKNOWN"));
    assert_eq!(task.iteration_count, 1);
    assert_eq!(task.discussion_count, 3);

    http.assert_sent(|request| request.url().contains("search=TSK-1"));

    Ok(())
}

#[laravel::test]
async fn task_detail_reports_none_when_the_search_has_no_exact_match(_app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks*", search_payload());

    let task = fetch_task_detail(&taskmgr_config(), "TSK-404").await?;

    assert!(
        task.is_none(),
        "a fuzzy hit for another task must not be treated as this task"
    );

    Ok(())
}

#[laravel::test]
async fn task_discussion_parses_the_thread_with_authors(_app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/TSK-1/discussion*", discussion_payload());

    let messages = fetch_task_discussion(&taskmgr_config(), "TSK-1").await?;

    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].author_display_name.as_deref(), Some("Ani Lestari"));
    assert_eq!(messages[0].created_at.as_deref(), Some("2026-06-02T09:15:00Z"));
    assert_eq!(messages[0].text.as_deref(), Some("Sudah saya cek di AppStore Connect"));

    Ok(())
}

#[laravel::test]
async fn a_missing_discussion_backend_reads_as_an_empty_thread(_app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/tasks/TSK-1/discussion*", 503u16);

    let messages = fetch_task_discussion(&taskmgr_config(), "TSK-1").await?;

    assert!(
        messages.is_empty(),
        "503 means TaskMgr has no discussion backend, not a failure"
    );

    Ok(())
}
