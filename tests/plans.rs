use laravel::testing::prelude::*;
use laravel::time::{Timestamp, civil::Date};

use app::actions::plan::{PlanFields, carry_over, create_item, unplanned_done, week_start, weekly_plan_tsv};
use app::models::{PlanItem, TaskCache, User, link};

const PRODUCT: &str = "PRD-1";

fn date(value: &str) -> Date {
    value.parse().expect("valid calendar date")
}

fn timestamp(value: &str) -> Timestamp {
    value.parse().expect("valid timestamp")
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

async fn employee(username: &str, taskmgr_user_id: &str) -> User {
    let mut user = User::factory().taskmgr(username).create().await.expect("user created");

    laravel::model::update! {
        user {
            taskmgr_user_id: Some(taskmgr_user_id.to_string()),
        }
    }
    .await
    .expect("taskmgr id stored");

    user
}

async fn done_task(external_id: &str, taken_by: &str, done_at: &str) -> TaskCache {
    laravel::model::create!(TaskCache {
        system: "taskmgr".to_string(),
        external_id: external_id.to_string(),
        product_code: PRODUCT.to_string(),
        module_code: None::<String>,
        title: format!("Task {external_id}"),
        type_code: None::<String>,
        severity_code: None::<String>,
        status: "DEV_DONE".to_string(),
        pre_assigned_user_id: None::<String>,
        taken_by_user_id: Some(taken_by.to_string()),
        dev_done_at: Some(timestamp(done_at)),
        qc_done_at: None::<Timestamp>,
        synced_at: Some(laravel::now()),
        blocked: false,
        parent_external_id: None::<String>,
        is_subtask: false,
    })
    .await
    .expect("task cached")
}

async fn plan_titles(week: Date) -> Vec<String> {
    PlanItem::query()
        .filter(PlanItem::week.eq(week))
        .order_by(PlanItem::id)
        .get()
        .await
        .expect("plan queried")
        .into_iter()
        .map(|row| row.title)
        .collect()
}

#[laravel::test]
async fn any_day_of_the_week_normalizes_to_the_same_monday(_app: Application) {
    let monday = date("2026-12-14");

    assert_eq!(week_start(date("2026-12-16")), monday, "Wednesday");
    assert_eq!(week_start(date("2026-12-20")), monday, "Sunday");
    assert_eq!(week_start(monday), monday, "Monday stays put");
    assert_eq!(week_start(date("2026-12-21")), date("2026-12-21"));
}

#[laravel::test]
async fn carrying_over_open_rows_into_a_week_twice_creates_no_duplicates(_app: Application) {
    let user = employee("dev.user", "tm-dev-1").await;
    let employee_id = user.id as i64;
    let last_week = date("2026-12-07");
    let this_week = date("2026-12-14");

    create_item(
        employee_id,
        employee_id,
        last_week,
        fields("Belum mulai", "not_started"),
    )
    .await
    .expect("open row created");
    create_item(
        employee_id,
        employee_id,
        last_week,
        fields("Sedang jalan", "in_progress"),
    )
    .await
    .expect("open row created");
    create_item(employee_id, employee_id, last_week, fields("Sudah selesai", "done"))
        .await
        .expect("finished row created");

    let first = carry_over(this_week, employee_id).await.expect("carry over ran");
    assert_eq!(first.len(), 2, "only open rows are carried");

    let second = carry_over(this_week, employee_id).await.expect("carry over ran again");
    assert!(second.is_empty(), "already carried rows are skipped");

    assert_eq!(
        plan_titles(this_week).await,
        vec!["Belum mulai".to_string(), "Sedang jalan".to_string()]
    );

    let carried = PlanItem::query()
        .filter(PlanItem::week.eq(this_week))
        .filter(PlanItem::title.eq("Belum mulai"))
        .first()
        .await
        .expect("plan queried")
        .expect("carried row exists");
    assert!(carried.carry_over);
    assert_eq!(carried.status, "not_started");
    assert_eq!(carried.first_planned, last_week, "first planned is copied, not reset");
    assert!(carried.exec_date.is_none());
}

#[laravel::test]
async fn unplanned_done_skips_tasks_the_week_already_plans(_app: Application) {
    let user = employee("dev.user", "tm-dev-1").await;
    let employee_id = user.id as i64;
    let week = date("2026-12-14");

    done_task("T-1", "tm-dev-1", "2026-12-15T09:00:00Z").await;
    done_task("T-2", "tm-dev-1", "2026-12-16T09:00:00Z").await;
    done_task("T-3", "tm-dev-1", "2026-12-21T09:00:00Z").await;
    done_task("T-4", "tm-other", "2026-12-17T09:00:00Z").await;

    let planned = create_item(employee_id, employee_id, week, fields("Task T-1", "done"))
        .await
        .expect("planned row created");
    link("plan_item", planned.id, "taskmgr", "T-1", None, None)
        .await
        .expect("task reference stored");

    let rows = unplanned_done(week, employee_id).await.expect("unplanned work queried");

    assert_eq!(
        rows.len(),
        1,
        "planned, other people's and out-of-week tasks are excluded"
    );
    assert_eq!(rows[0].external_id, "T-2");
    assert_eq!(rows[0].done_date, date("2026-12-16"));
}

#[laravel::test]
async fn weekly_plan_tsv_keeps_the_legacy_columns_and_cleans_cells(_app: Application) {
    let user = employee("dev.user", "tm-dev-1").await;
    let employee_id = user.id as i64;
    let pic = user.name.clone();
    let last_week = date("2026-12-07");
    let week = date("2026-12-14");

    let mut planned = fields("Rapikan\tlogin\ndan logout", "done");
    planned.exec_date = Some(date("2026-12-16"));
    planned.priority = "high".to_string();
    planned.is_adhoc = true;
    planned.blocker = Some("Menunggu\tQA\nreview".to_string());
    planned.done_date = Some(date("2026-12-17"));
    create_item(employee_id, employee_id, week, planned)
        .await
        .expect("planned row created");

    let mut late = fields("Belum selesai", "in_progress");
    late.done_date = Some(date("2026-12-22"));
    create_item(employee_id, employee_id, week, late)
        .await
        .expect("open row created");

    create_item(employee_id, employee_id, last_week, fields("Dibawa", "blocked"))
        .await
        .expect("open row from last week created");
    carry_over(week, employee_id).await.expect("carry over ran");

    done_task("T-9", "tm-dev-1", "2026-12-15T09:00:00Z").await;

    let (filename, body) = weekly_plan_tsv(week, employee_id).await.expect("export built");

    assert_eq!(filename, "weekly-plan_2026-12-14.tsv");

    let lines: Vec<&str> = body.lines().collect();
    assert_eq!(
        lines[0],
        "Project\tTask\tExecution Date\tPriority\tIs AdHoc\tCarry Over\tFirst Planned\tBlocker / Issue\tStatus\tDone Date\tPIC"
    );
    for line in &lines {
        assert_eq!(line.split('\t').count(), 11, "every row has 11 columns: {line}");
    }

    assert!(
        body.contains(&format!(
            "{PRODUCT}\tRapikan login dan logout\t2026-12-16\tHigh\tY\tN\t2026-12-16\tMenunggu QA review\tDone\t2026-12-17\t{pic}"
        )),
        "planned row is exported with Y/N, cleaned cells and the in-week done date: {body}"
    );
    assert!(body.contains("\tBelum selesai\t\tMedium"), "open row: {body}");
    assert!(!body.contains("2026-12-22"), "out-of-week done date stays blank");

    assert!(
        body.contains(&format!(
            "{PRODUCT}\tDibawa\t\tMedium\tN\tY\t2026-12-07\t\tBlocked\t\t{pic}"
        )),
        "carried row keeps first planned and shows Carry Over = Y: {body}"
    );
    assert!(
        body.contains(&format!(
            "{PRODUCT}\tTask T-9\t\t\tN\tN\t\tNot planned\tDone\t2026-12-15\t{pic}"
        )),
        "unplanned done work is appended as Not planned / Done: {body}"
    );
}
