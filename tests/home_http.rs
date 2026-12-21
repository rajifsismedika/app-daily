use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use spatie_permission::HasRoles;

use app::actions::plan::week_start;
use app::actions::roles::sync_roles_and_permissions;
use app::models::{IntegrationOutbox, Note, PlanItem, TeamMember, User, WorklogEntry};

async fn user_with_role(name: &str, role: &'static str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let user = User::factory()
        .taskmgr(&name.to_lowercase())
        .state(move |user, _| user.level(role))
        .create()
        .await
        .expect("user");
    user.assign_role(role).await.expect("role assigned");
    user
}

async fn plan(employee_id: i64, week: Date, status: &str, exec_date: Option<Date>) {
    create!(PlanItem {
        week,
        employee_id,
        product_code: "PRD-1".to_string(),
        title: format!("Plan {status}"),
        exec_date,
        priority: "medium".to_string(),
        is_adhoc: false,
        carry_over: false,
        first_planned: week,
        blocker: None::<String>,
        status: status.to_string(),
        done_date: None::<Date>,
        origin: "planned".to_string(),
        created_by_employee_id: employee_id,
        backfilled_at: None::<Timestamp>,
        backfilled_by_employee_id: None::<i64>,
    })
    .await
    .expect("plan row");
}

async fn worklog(employee_id: i64, day: Date, hours: &str, status: &str) -> WorklogEntry {
    create!(WorklogEntry {
        employee_id,
        work_date: day,
        hours: hours.parse::<laravel::numeric::Decimal>().expect("hours"),
        description: "Kerja".to_string(),
        idempotency_key: format!("{employee_id}-{day}-{hours}-{status}"),
        status: status.to_string(),
        attempts: 0,
        last_error: None::<String>,
        sent_at: None::<Timestamp>,
        resolved_by_employee_id: None::<i64>,
        resolved_at: None::<Timestamp>,
        backfilled_at: None::<Timestamp>,
        backfilled_by_employee_id: None::<i64>,
    })
    .await
    .expect("worklog row")
}

async fn note(employee_id: i64, status: &str) {
    create!(Note {
        employee_id,
        kind: "sharing".to_string(),
        title: "Catatan".to_string(),
        detail: "Detail".to_string(),
        occurred_at: laravel::time::today(),
        status: status.to_string(),
        reviewed_by_employee_id: None::<i64>,
        reviewed_at: None::<Timestamp>,
        reject_reason: None::<String>,
        backfilled_at: None::<Timestamp>,
        backfilled_by_employee_id: None::<i64>,
    })
    .await
    .expect("note row");
}

#[laravel::test]
async fn a_guest_is_sent_to_login(app: Application) {
    app.get("/").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn a_member_sees_only_their_own_numbers_and_no_lead_card(app: Application) {
    let me = user_with_role("Member", "anggota").await;
    let other = user_with_role("Other", "anggota").await;
    let (my_id, other_id) = (me.id as i64, other.id as i64);
    let today = laravel::time::today();
    let week = week_start(today);

    plan(my_id, week, "done", Some(today)).await;
    plan(my_id, week, "in_progress", Some(today)).await;
    plan(my_id, week, "blocked", None).await;
    plan(
        my_id,
        week_start(week.checked_sub(laravel::time::Span::new().days(7)).unwrap()),
        "done",
        None,
    )
    .await;
    plan(other_id, week, "done", Some(today)).await;
    plan(other_id, week, "not_started", Some(today)).await;

    worklog(my_id, today, "1.50", "sent").await;
    worklog(my_id, today, "2.00", "needs_check").await;
    let failing = worklog(my_id, today, "0.50", "queued").await;
    worklog(other_id, today, "8.00", "needs_check").await;
    create!(IntegrationOutbox {
        system: "taskmgr".to_string(),
        event_type: "worklog.created".to_string(),
        entity_type: "worklog_entry".to_string(),
        entity_id: failing.id,
        payload: serde_json::json!({}),
        status: "failed".to_string(),
        attempts: 1,
        last_error: None::<String>,
        next_attempt_at: None::<Timestamp>,
        sent_at: None::<Timestamp>,
    })
    .await
    .expect("outbox row");

    note(my_id, "draft").await;
    note(my_id, "submitted").await;
    note(other_id, "submitted").await;

    app.get("/")
        .acting_as(&me)
        .await
        .assert_inertia()
        .component("Home")
        .equals("is_lead", false)
        .equals("dashboard.plan.total", 3)
        .equals("dashboard.plan.done", 1)
        .equals("dashboard.plan.open", 1)
        .equals("dashboard.plan.blocked", 1)
        .has_count("dashboard.upcoming", 2)
        .equals("dashboard.hours_today", "4.00")
        .equals("dashboard.hours_week", "4.00")
        .equals("dashboard.worklog_queue.queued", 0)
        .equals("dashboard.worklog_queue.failed", 1)
        .equals("dashboard.worklog_queue.needs_check", 1)
        .equals("dashboard.notes.draft", 1)
        .equals("dashboard.notes.submitted", 1)
        .equals("dashboard.notes.verified", 0)
        .missing("dashboard.attention.submitted_notes");
}

#[laravel::test]
async fn a_lead_also_gets_the_attention_card(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let member = user_with_role("Member", "anggota").await;
    let today = laravel::time::today();

    note(member.id as i64, "submitted").await;
    note(member.id as i64, "submitted").await;
    note(member.id as i64, "draft").await;
    worklog(member.id as i64, today, "1.00", "needs_check").await;
    create!(TeamMember {
        lead_id: lead.id as i64,
        employee_id: member.id as i64,
    })
    .await
    .expect("team row");

    app.get("/")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Home")
        .equals("is_lead", true)
        .equals("scope", "team")
        .equals("team_size", 1)
        .equals("dashboard.attention.submitted_notes", 2)
        .equals("dashboard.attention.needs_check_worklogs", 1)
        .equals("dashboard.attention.period_locked", false)
        .has("dashboard.attention.cutover_total")
        .equals("dashboard.notes.submitted", 0);
}

#[laravel::test]
async fn a_new_user_with_no_rows_sees_zeros(app: Application) {
    let me = user_with_role("Fresh", "anggota").await;

    app.get("/")
        .acting_as(&me)
        .await
        .assert_inertia()
        .component("Home")
        .equals("dashboard.plan.total", 0)
        .has_count("dashboard.upcoming", 0)
        .equals("dashboard.hours_today", "0.00")
        .equals("dashboard.hours_week", "0.00")
        .equals("dashboard.worklog_queue.failed", 0)
        .equals("dashboard.notes.draft", 0);
}
