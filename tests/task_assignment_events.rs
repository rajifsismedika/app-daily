use laravel::testing::prelude::*;
use serde_json::json;

use app::actions::task_assignment_events::recent_for_task;
use app::integration::taskmgr::{TasksPage, upsert_tasks};
use app::models::{TaskAssignmentEvent, User};
use laravel::model::update;

fn page(taken_by: Option<&str>, pre_assigned: Option<&str>) -> TasksPage {
    let mut item = json!({ "taskID": "TSK-1", "title": "Fix login", "status": "open", "productCode": "PRD-1" });
    if let Some(id) = taken_by {
        item["takenByUserID"] = json!(id);
    }
    if let Some(id) = pre_assigned {
        item["preAssignedUserID"] = json!(id);
    }
    serde_json::from_value(json!({ "items": [item], "total": 1, "page": 1, "pageSize": 100 })).expect("page parses")
}

async fn events() -> Vec<TaskAssignmentEvent> {
    TaskAssignmentEvent::query()
        .order_by(TaskAssignmentEvent::id)
        .get()
        .await
        .expect("events queried")
}

#[laravel::test]
async fn first_sight_of_an_untaken_task_records_nothing(_app: Application) -> laravel::Result<()> {
    upsert_tasks(page(None, Some("u-pre")).items).await?;

    assert!(events().await.is_empty());
    Ok(())
}

#[laravel::test]
async fn first_sight_of_a_taken_task_records_one_event_from_nobody(_app: Application) -> laravel::Result<()> {
    upsert_tasks(page(Some("u-1"), Some("u-pre")).items).await?;

    let rows = events().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].field, "taken_by");
    assert_eq!(rows[0].from_user_id, None);
    assert_eq!(rows[0].to_user_id.as_deref(), Some("u-1"));
    assert_eq!(rows[0].source, "CHANGE_DETECTION");
    assert_eq!(rows[0].external_id, "TSK-1");
    Ok(())
}

#[laravel::test]
async fn a_changed_taker_writes_exactly_one_event_and_a_repeat_pull_writes_none(
    _app: Application,
) -> laravel::Result<()> {
    upsert_tasks(page(Some("u-1"), None).items).await?;
    upsert_tasks(page(Some("u-2"), None).items).await?;

    let rows = events().await;
    assert_eq!(rows.len(), 2, "initial taker + one change");
    assert_eq!(rows[1].from_user_id.as_deref(), Some("u-1"));
    assert_eq!(rows[1].to_user_id.as_deref(), Some("u-2"));
    assert_eq!(rows[1].source, "CHANGE_DETECTION");

    upsert_tasks(page(Some("u-2"), None).items).await?;
    assert_eq!(events().await.len(), 2, "unchanged re-pull adds nothing");
    Ok(())
}

#[laravel::test]
async fn a_changed_pre_assignee_is_recorded_separately(_app: Application) -> laravel::Result<()> {
    upsert_tasks(page(None, Some("u-a")).items).await?;
    upsert_tasks(page(None, Some("u-b")).items).await?;

    let rows = events().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].field, "pre_assigned");
    assert_eq!(rows[0].from_user_id.as_deref(), Some("u-a"));
    assert_eq!(rows[0].to_user_id.as_deref(), Some("u-b"));
    Ok(())
}

#[laravel::test]
async fn history_lists_newest_first_with_names_and_falls_back_to_the_id(_app: Application) -> laravel::Result<()> {
    let mut user = User::factory().taskmgr("ani").create().await?;
    update!(user {
        name: "Ani Lestari".to_string(),
        taskmgr_user_id: Some("u-1".to_string()),
    })
    .await?;

    assert!(recent_for_task("taskmgr", "TSK-1").await?.is_empty());

    upsert_tasks(page(Some("u-1"), None).items).await?;
    upsert_tasks(page(Some("u-unknown"), None).items).await?;

    let rows = recent_for_task("taskmgr", "TSK-1").await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].from_name.as_deref(), Some("Ani Lestari"));
    assert_eq!(rows[0].to_name.as_deref(), Some("u-unknown"));
    assert_eq!(rows[1].from_name, None);
    assert_eq!(rows[1].to_name.as_deref(), Some("Ani Lestari"));
    Ok(())
}
