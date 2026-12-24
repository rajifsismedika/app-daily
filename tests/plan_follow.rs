use laravel::testing::prelude::*;
use laravel::time::{Span, Timestamp, civil::Date};

use app::actions::plan::{PlanFields, carry_over, create_item, week_start};
use app::actions::plan_follow::task_status_changed;
use app::models::{PlanItem, TaskStatusEvent, User, link};

const PRODUCT: &str = "PRD-1";

async fn employee(username: &str, taskmgr_user_id: &str) -> User {
    let mut user = User::factory().taskmgr(username).create().await.expect("user created");
    laravel::model::update! {
        user { taskmgr_user_id: Some(taskmgr_user_id.to_string()) }
    }
    .await
    .expect("taskmgr id stored");
    user
}

async fn task(external_id: &str, status: &str, taken_by: &str) {
    laravel::model::create!(app::models::TaskCache {
        system: "taskmgr".to_string(),
        external_id: external_id.to_string(),
        product_code: PRODUCT.to_string(),
        module_code: None::<String>,
        title: format!("Task {external_id}"),
        type_code: None::<String>,
        severity_code: None::<String>,
        status: status.to_string(),
        pre_assigned_user_id: None::<String>,
        taken_by_user_id: Some(taken_by.to_string()),
        dev_done_at: None::<Timestamp>,
        qc_done_at: None::<Timestamp>,
        synced_at: Some(laravel::now()),
        blocked: false,
        parent_external_id: None::<String>,
        is_subtask: false,
    })
    .await
    .expect("task mirrored");
}

async fn planned(user: &User, week: Date, external_id: &str, status: &str) -> PlanItem {
    let item = create_item(
        user.id as i64,
        user.id as i64,
        week,
        PlanFields {
            product_code: PRODUCT.to_string(),
            title: format!("Task {external_id}"),
            exec_date: None,
            priority: "medium".to_string(),
            is_adhoc: false,
            blocker: Some("menunggu akses".to_string()),
            status: status.to_string(),
            done_date: None,
        },
    )
    .await
    .expect("plan row created");
    link("plan_item", item.id, "taskmgr", external_id, None, None)
        .await
        .expect("linked");
    item
}

async fn reload(id: i64) -> PlanItem {
    PlanItem::query()
        .filter(PlanItem::id.eq(id))
        .first()
        .await
        .expect("query")
        .expect("row")
}

fn this_week() -> Date {
    week_start(laravel::time::today())
}

#[laravel::test]
async fn handing_a_task_over_marks_this_weeks_row_done_and_clears_the_blocker(_app: Application) {
    let dev = employee("dev.one", "tm-1").await;
    task("T-1", "DEV_DONE", "tm-1").await;
    let item = planned(&dev, this_week(), "T-1", "in_progress").await;

    let done_at: Timestamp = "2026-12-23T08:00:00Z".parse().unwrap();
    task_status_changed("T-1", Some("IN_DEV"), "DEV_DONE", Some(done_at), Some("tm-1"))
        .await
        .unwrap();

    let item = reload(item.id).await;
    assert_eq!(item.status, "done");
    assert_eq!(item.done_date, Some("2026-12-23".parse().unwrap()));
    assert!(item.blocker.is_none());
}

#[laravel::test]
async fn starting_work_marks_the_row_in_progress_and_fills_only_an_empty_exec_date(_app: Application) {
    let dev = employee("dev.one", "tm-1").await;
    task("T-2", "IN_DEV", "tm-1").await;
    let item = planned(&dev, this_week(), "T-2", "not_started").await;

    task_status_changed("T-2", Some("REPORTED"), "IN_DEV", None, Some("tm-1"))
        .await
        .unwrap();

    let item = reload(item.id).await;
    assert_eq!(item.status, "in_progress");
    assert_eq!(item.exec_date, Some(laravel::time::today()));
}

#[laravel::test]
async fn a_return_from_qa_in_the_same_week_reopens_the_row(_app: Application) {
    let dev = employee("dev.one", "tm-1").await;
    task("T-3", "IN_DEV", "tm-1").await;
    let item = planned(&dev, this_week(), "T-3", "not_started").await;

    task_status_changed("T-3", Some("IN_DEV"), "DEV_DONE", None, Some("tm-1"))
        .await
        .unwrap();
    task_status_changed("T-3", Some("DEV_DONE"), "IN_DEV", None, Some("tm-1"))
        .await
        .unwrap();

    let item = reload(item.id).await;
    assert_eq!(item.status, "in_progress");
    assert!(item.done_date.is_none());
    assert_eq!(
        PlanItem::query().count().await.unwrap(),
        1,
        "no rework row inside the same week"
    );
}

#[laravel::test]
async fn a_finished_weeks_row_is_frozen_and_a_return_from_qa_becomes_a_rework_row_this_week(_app: Application) {
    let dev = employee("dev.one", "tm-1").await;
    task("T-4", "IN_DEV", "tm-1").await;
    let last_week = this_week().checked_sub(Span::new().days(7)).unwrap();
    let old = planned(&dev, last_week, "T-4", "done").await;

    task_status_changed("T-4", Some("DEV_DONE"), "IN_DEV", None, Some("tm-1"))
        .await
        .unwrap();

    let old = reload(old.id).await;
    assert_eq!(old.status, "done", "a reviewed week keeps its result");

    let rows = PlanItem::query()
        .filter(PlanItem::week.eq(this_week()))
        .get()
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].origin, "rework");
    assert_eq!(rows[0].status, "in_progress");
    assert_eq!(rows[0].employee_id, dev.id as i64);

    // The rework row follows the task from here on.
    task_status_changed("T-4", Some("IN_DEV"), "DEV_DONE", None, Some("tm-1"))
        .await
        .unwrap();
    assert_eq!(reload(rows[0].id).await.status, "done");
}

#[laravel::test]
async fn a_frozen_open_row_is_not_changed_by_a_later_handover(_app: Application) {
    let dev = employee("dev.one", "tm-1").await;
    task("T-5", "DEV_DONE", "tm-1").await;
    let last_week = this_week().checked_sub(Span::new().days(7)).unwrap();
    let old = planned(&dev, last_week, "T-5", "in_progress").await;

    task_status_changed("T-5", Some("IN_DEV"), "DEV_DONE", None, Some("tm-1"))
        .await
        .unwrap();

    assert_eq!(reload(old.id).await.status, "in_progress");
}

#[laravel::test]
async fn a_carried_over_row_keeps_following_the_same_task(_app: Application) {
    let dev = employee("dev.one", "tm-1").await;
    task("T-6", "IN_DEV", "tm-1").await;
    let last_week = this_week().checked_sub(Span::new().days(7)).unwrap();
    planned(&dev, last_week, "T-6", "in_progress").await;

    let carried = carry_over(this_week(), dev.id as i64).await.unwrap();
    task_status_changed("T-6", Some("IN_DEV"), "DEV_DONE", None, Some("tm-1"))
        .await
        .unwrap();

    assert_eq!(reload(carried[0].id).await.status, "done");
}

#[laravel::test]
async fn every_status_change_is_recorded_with_its_holder(_app: Application) {
    task("T-7", "IN_DEV", "tm-1").await;

    task_status_changed("T-7", Some("DEV_DONE"), "IN_DEV", None, Some("tm-1"))
        .await
        .unwrap();
    task_status_changed("T-7", Some("IN_DEV"), "IN_DEV", None, Some("tm-1"))
        .await
        .unwrap();

    let events = TaskStatusEvent::query().get().await.unwrap();
    assert_eq!(events.len(), 1, "an unchanged status is not an event");
    assert_eq!(events[0].from_status.as_deref(), Some("DEV_DONE"));
    assert_eq!(events[0].holder_user_id.as_deref(), Some("tm-1"));
}
