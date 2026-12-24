//! Keeps plan rows in step with the TaskMgr mirror, one way: TaskMgr to plan.
//!
//! A plan row is a weekly commitment. While its week is still running it follows the task; once
//! the week has ended (or its period is locked) it is frozen, so a QA rejection weeks later never
//! rewrites a reviewed result. Work that comes back after the freeze is planned again as a
//! `rework` row in the current week.

use crate::actions::periods::ensure_date_open;
use crate::actions::plan::{PlanFields, create_item, week_start};
use crate::models::{ExternalRef, PlanItem, TaskCache, TaskStatusEvent, User};
use laravel::Result;
use laravel::model::{create, update};
use laravel::time::{Timestamp, civil::Date};

const SYSTEM: &str = "taskmgr";

/// Statuses after the developer handed the task over; the developer's part is finished.
const HANDED_OVER: [&str; 4] = ["DEV_DONE", "QA_IN_PROGRESS", "QA_DONE", "QC_DONE"];

fn handed_over(status: &str) -> bool {
    HANDED_OVER.contains(&status)
}

/// React to a mirrored task changing status. Called from every place that rewrites `tasks_cache`.
pub async fn task_status_changed(
    external_id: &str,
    from: Option<&str>,
    to: &str,
    dev_done_at: Option<Timestamp>,
    holder_user_id: Option<&str>,
) -> Result<()> {
    if from == Some(to) {
        return Ok(());
    }

    create!(TaskStatusEvent {
        system: SYSTEM.to_string(),
        external_id: external_id.to_string(),
        from_status: from.map(str::to_string),
        to_status: to.to_string(),
        holder_user_id: holder_user_id.map(str::to_string),
        detected_at: laravel::now().timestamp(),
    })
    .await?;

    let today = laravel::time::today();
    let this_week = week_start(today);
    let items = linked_items(external_id).await?;
    let mut followed = false;

    for mut item in items {
        if item.week < this_week || item.status == "declined" || ensure_date_open(item.week).await.is_err() {
            continue;
        }
        followed = true;

        if to == "IN_DEV" {
            update! {
                item {
                    status: "in_progress".to_string(),
                    done_date: None::<Date>,
                    exec_date: item.exec_date.or(Some(today)),
                }
            }
            .await?;
        } else if handed_over(to) {
            let done = match dev_done_at {
                Some(at) => at.in_tz("UTC")?.date(),
                None => item.done_date.unwrap_or(today),
            };
            update! {
                item {
                    status: "done".to_string(),
                    done_date: Some(done),
                    blocker: None::<String>,
                }
            }
            .await?;
        }
    }

    let returned = to == "IN_DEV" && from.is_some_and(handed_over);
    if returned && !followed {
        plan_rework(external_id, holder_user_id, today).await?;
    }

    Ok(())
}

async fn linked_items(external_id: &str) -> Result<Vec<PlanItem>> {
    let ids: Vec<i64> = ExternalRef::query()
        .filter(ExternalRef::system.eq(SYSTEM))
        .filter(ExternalRef::entity_type.eq("plan_item"))
        .filter(ExternalRef::external_id.eq(external_id))
        .get()
        .await?
        .into_iter()
        .map(|row| row.entity_id)
        .collect();

    if ids.is_empty() {
        return Ok(Vec::new());
    }

    PlanItem::query().filter(PlanItem::id.is_in(&ids)).get().await
}

/// The task came back from QA after its plan rows were frozen: plan it again this week for whoever
/// holds it now, so the workload is visible without reopening a reviewed week.
async fn plan_rework(external_id: &str, holder_user_id: Option<&str>, today: Date) -> Result<()> {
    let Some(holder) = holder_user_id else {
        return Ok(());
    };
    let Some(employee) = User::query().filter(User::taskmgr_user_id.eq(holder)).first().await? else {
        return Ok(());
    };
    let Some(task) = TaskCache::query()
        .filter(TaskCache::system.eq(SYSTEM))
        .filter(TaskCache::external_id.eq(external_id))
        .first()
        .await?
    else {
        return Ok(());
    };

    let fields = PlanFields {
        product_code: task.product_code,
        title: task.title,
        exec_date: Some(today),
        priority: "medium".to_string(),
        is_adhoc: false,
        blocker: None,
        status: "in_progress".to_string(),
        done_date: None,
    };

    // A locked current period refuses the row; the status event is still recorded.
    let Ok(mut item) = create_item(employee.id as i64, employee.id as i64, today, fields).await else {
        return Ok(());
    };
    update! { item { origin: "rework".to_string() } }.await?;

    crate::models::external_ref::link(
        "plan_item",
        item.id,
        SYSTEM,
        external_id,
        None,
        Some(serde_json::json!({ "source": "rework" })),
    )
    .await?;

    Ok(())
}
