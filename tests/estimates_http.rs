use laravel::model::create;
use laravel::numeric::Decimal;
use laravel::testing::prelude::*;
use serde_json::json;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::models::{
    ExternalRef, LEAD_SLOT, PlanItem, TaskCache, TaskEstimate, TaskEstimateRevision, User, WorklogEntry,
};

const TASK: &str = "task-1";
const WEEK: &str = "2026-12-14";

async fn user_with_role(username: &str, role: &str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory().taskmgr(username).create().await.expect("user");
    let mut user = user;
    laravel::model::update!(user {
        taskmgr_user_id: Some(format!("tm-{username}")),
    })
    .await
    .expect("taskmgr id");
    user.assign_role(role).await.expect("role");
    user
}

async fn task_held_by(developer: &User) {
    create!(TaskCache::factory() {
        external_id: TASK,
        pre_assigned_user_id: developer.taskmgr_user_id.clone(),
    })
    .await
    .expect("task");
}

async fn estimate_of(developer_id: i64) -> TaskEstimate {
    TaskEstimate::query()
        .filter(TaskEstimate::external_id.eq(TASK))
        .filter(TaskEstimate::developer_id.eq(developer_id))
        .first()
        .await
        .expect("query")
        .expect("estimate")
}

async fn estimate_count() -> u64 {
    TaskEstimate::query().count().await.expect("count")
}

async fn worklog(employee: &User, hours: u32) {
    let entry = create!(WorklogEntry::factory() {
        employee_id: employee.id as i64,
        hours: Decimal::from(hours).with_scale(2),
    })
    .await
    .expect("worklog");
    create!(ExternalRef::factory() {
        entity_type: "worklog_entry",
        entity_id: entry.id,
        external_id: TASK,
    })
    .await
    .expect("ref");
}

fn hours(value: &str) -> [(&str, &str); 1] {
    [("hours", value)]
}

#[laravel::test]
async fn guests_cannot_read_or_write_estimates(app: Application) {
    let developer = user_with_role("dev", "anggota").await;
    task_held_by(&developer).await;

    app.get("/tasks/task-1/estimate").await.assert_redirect_to("/login");
    app.post("/tasks/task-1/estimate")
        .form(hours("2"))
        .await
        .assert_redirect_to("/login");
    app.post("/tasks/task-1/lead-estimate")
        .form(hours("2"))
        .await
        .assert_redirect_to("/login");
    assert_eq!(estimate_count().await, 0);
}

#[laravel::test]
async fn only_the_holder_estimates_and_only_leads_manage(app: Application) {
    let developer = user_with_role("dev", "anggota").await;
    let other = user_with_role("other", "anggota").await;
    task_held_by(&developer).await;

    app.post("/tasks/task-1/estimate")
        .acting_as(&other)
        .form(hours("2"))
        .await
        .assert_not_found();
    app.post("/tasks/task-1/lead-estimate")
        .acting_as(&developer)
        .form(hours("2"))
        .await
        .assert_not_found();
    assert_eq!(estimate_count().await, 0);
}

#[laravel::test]
async fn invalid_hours_are_rejected(app: Application) {
    let developer = user_with_role("dev", "anggota").await;
    task_held_by(&developer).await;

    for value in ["0", "-1", "1.234", "200.01", "abc", ""] {
        app.post("/tasks/task-1/estimate")
            .acting_as(&developer)
            .from("/tasks")
            .form(hours(value))
            .await
            .assert_redirect_back_with_errors(&["hours"]);
    }
    assert_eq!(estimate_count().await, 0);
}

#[laravel::test]
async fn a_developer_estimate_locks_after_the_first_save(app: Application) {
    let developer = user_with_role("dev", "anggota").await;
    task_held_by(&developer).await;

    app.post("/tasks/task-1/estimate")
        .acting_as(&developer)
        .from("/tasks")
        .form(hours("2.5"))
        .await
        .assert_redirect_to("/tasks");
    app.post("/tasks/task-1/estimate")
        .acting_as(&developer)
        .from("/tasks")
        .form(hours("9"))
        .await
        .assert_redirect_back_with_errors(&["hours"]);

    let estimate = estimate_of(developer.id as i64).await;
    assert_eq!(estimate.hours.normalized().to_string(), "2.5");

    app.put(format!("/task-estimates/{}", estimate.id))
        .acting_as(&developer)
        .form([("hours", "9"), ("reason", "naik")])
        .await
        .assert_not_found();
    assert_eq!(
        estimate_of(developer.id as i64).await.hours.normalized().to_string(),
        "2.5"
    );
}

#[laravel::test]
async fn a_lead_revises_with_a_reason_and_history_is_appended(app: Application) {
    let developer = user_with_role("dev", "anggota").await;
    let lead = user_with_role("lead", "lead").await;
    task_held_by(&developer).await;
    app.post("/tasks/task-1/estimate")
        .acting_as(&developer)
        .from("/tasks")
        .form(hours("2"))
        .await
        .assert_redirect_to("/tasks");
    let id = estimate_of(developer.id as i64).await.id;
    let url = format!("/task-estimates/{id}");

    app.put(url.as_str())
        .acting_as(&lead)
        .from("/tasks")
        .form([("hours", "3"), ("reason", "  ")])
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    app.put(url.as_str())
        .acting_as(&lead)
        .from("/tasks")
        .form([("hours", "3"), ("reason", "scope bertambah")])
        .await
        .assert_redirect_to("/tasks");

    let estimate = estimate_of(developer.id as i64).await;
    assert_eq!(estimate.hours.normalized().to_string(), "3");
    assert_eq!(estimate.initial_hours.normalized().to_string(), "2");
    let history = TaskEstimateRevision::query()
        .order_by(TaskEstimateRevision::id)
        .get()
        .await
        .expect("history");
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].old_hours, None);
    assert_eq!(history[0].changed_by_employee_id, developer.id as i64);
    assert_eq!(
        history[1].old_hours.as_ref().map(|h| h.normalized().to_string()),
        Some("2".to_string())
    );
    assert_eq!(history[1].new_hours.normalized().to_string(), "3");
    assert_eq!(history[1].reason.as_deref(), Some("scope bertambah"));
    assert_eq!(history[1].changed_by_employee_id, lead.id as i64);
}

#[laravel::test]
async fn a_developer_never_receives_lead_data(app: Application) {
    let developer = user_with_role("dev", "anggota").await;
    let colleague = user_with_role("colleague", "anggota").await;
    let lead = user_with_role("lead", "lead").await;
    task_held_by(&developer).await;
    app.post("/tasks/task-1/lead-estimate")
        .acting_as(&lead)
        .from("/plans")
        .form(hours("7"))
        .await
        .assert_redirect_to("/plans");
    worklog(&developer, 1).await;
    worklog(&colleague, 2).await;

    let body: serde_json::Value = app
        .get("/tasks/task-1/estimate")
        .acting_as(&developer)
        .await
        .assert_ok()
        .json();
    assert_eq!(body["own"], json!(null));
    assert_eq!(body["can_estimate"], json!(true));
    assert_eq!(body["worklog_hours"], json!("1"));
    for key in ["lead", "developers", "history"] {
        assert!(body.get(key).is_none(), "{key} leaked: {body}");
    }

    let body: serde_json::Value = app
        .get("/tasks/task-1/estimate")
        .acting_as(&lead)
        .await
        .assert_ok()
        .json();
    assert_eq!(body["lead"]["hours"], json!("7"));
    assert_eq!(body["developers"], json!([]));
    assert_eq!(body["history"].as_array().map(Vec::len), Some(1));
    assert_eq!(body["worklog_hours"], json!("3"));
}

#[laravel::test]
async fn a_second_lead_estimate_is_refused(app: Application) {
    let developer = user_with_role("dev", "anggota").await;
    let lead = user_with_role("lead", "lead").await;
    task_held_by(&developer).await;
    for value in ["4", "8"] {
        app.post("/tasks/task-1/lead-estimate")
            .acting_as(&lead)
            .from("/plans")
            .form(hours(value))
            .await;
    }

    assert_eq!(estimate_count().await, 1);
    assert_eq!(estimate_of(LEAD_SLOT).await.hours.normalized().to_string(), "4");
}

#[laravel::test]
async fn plan_rows_hide_the_lead_estimate_from_the_developer(app: Application) {
    let developer = user_with_role("dev", "anggota").await;
    let lead = user_with_role("lead", "lead").await;
    task_held_by(&developer).await;
    let item = create!(PlanItem::factory() {
        employee_id: developer.id as i64,
        week: WEEK.parse::<laravel::time::civil::Date>().expect("date"),
    })
    .await
    .expect("plan item");
    create!(ExternalRef::factory() {
        entity_type: "plan_item",
        entity_id: item.id,
        external_id: TASK,
    })
    .await
    .expect("ref");
    create!(TaskEstimate::factory() { external_id: TASK })
        .await
        .expect("lead estimate");

    let url = format!("/plans?week={WEEK}");
    app.get(url.as_str())
        .acting_as(&developer)
        .await
        .assert_inertia()
        .component("Plans/Index")
        .equals("can_manage_estimates", false)
        .equals("plan.0.task_external_id", TASK)
        .equals("plan.0.estimate", json!({ "developers": [] }));

    app.get(format!("{url}&employee={}", developer.id))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("can_manage_estimates", true)
        .equals("plan.0.estimate", json!({ "developers": [], "lead_hours": "4" }));
}

#[laravel::test]
async fn lead_writes_reject_guests_and_invalid_input(app: Application) {
    let developer = user_with_role("dev", "anggota").await;
    let lead = user_with_role("lead", "lead").await;
    task_held_by(&developer).await;

    app.post("/tasks/task-1/lead-estimate")
        .acting_as(&lead)
        .from("/plans")
        .form(hours("200.01"))
        .await
        .assert_redirect_back_with_errors(&["hours"]);
    app.post("/tasks/unknown/lead-estimate")
        .acting_as(&lead)
        .form(hours("2"))
        .await
        .assert_not_found();
    assert_eq!(estimate_count().await, 0);

    let estimate = create!(TaskEstimate::factory() { external_id: TASK })
        .await
        .expect("lead estimate");
    let url = format!("/task-estimates/{}", estimate.id);
    app.put(url.as_str())
        .form([("hours", "9"), ("reason", "x")])
        .await
        .assert_redirect_to("/login");
    app.put(url.as_str())
        .acting_as(&lead)
        .from("/plans")
        .form([("hours", "0"), ("reason", "x")])
        .await
        .assert_redirect_back_with_errors(&["hours"]);
    assert_eq!(estimate_of(LEAD_SLOT).await.hours.normalized().to_string(), "4");
}

#[laravel::test]
async fn a_reassigned_task_takes_a_new_developer_estimate_and_keeps_the_old(app: Application) {
    let first = user_with_role("first", "anggota").await;
    let second = user_with_role("second", "anggota").await;
    task_held_by(&second).await;
    create!(TaskEstimate::factory() { external_id: TASK, developer_id: first.id as i64 })
        .await
        .expect("earlier estimate");

    app.post("/tasks/task-1/estimate")
        .acting_as(&second)
        .from("/tasks")
        .form(hours("6"))
        .await
        .assert_redirect_to("/tasks");

    assert_eq!(estimate_of(first.id as i64).await.hours.normalized().to_string(), "4");
    assert_eq!(estimate_of(second.id as i64).await.hours.normalized().to_string(), "6");
    let body: serde_json::Value = app
        .get("/tasks/task-1/estimate")
        .acting_as(&first)
        .await
        .assert_ok()
        .json();
    assert_eq!(body["own"]["hours"], json!("4"));
    assert_eq!(body["can_estimate"], json!(false));
}

async fn planned_task(employee: &User) {
    let item = create!(PlanItem::factory() {
        employee_id: employee.id as i64,
        week: WEEK.parse::<laravel::time::civil::Date>().expect("date"),
    })
    .await
    .expect("plan item");
    create!(ExternalRef::factory() {
        entity_type: "plan_item",
        entity_id: item.id,
        external_id: TASK,
    })
    .await
    .expect("ref");
}

async fn developer_estimate(developer: &User) {
    create!(TaskEstimate::factory() { external_id: TASK, developer_id: developer.id as i64 })
        .await
        .expect("developer estimate");
}

#[laravel::test]
async fn a_lead_sees_named_developer_estimates_on_their_own_plan_row(app: Application) {
    let first = user_with_role("first", "anggota").await;
    let second = user_with_role("second", "anggota").await;
    let lead = user_with_role("lead", "lead").await;
    planned_task(&lead).await;
    developer_estimate(&first).await;
    developer_estimate(&second).await;

    app.get(format!("/plans?week={WEEK}"))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals(
            "plan.0.estimate",
            json!({
                "developers": [
                    { "name": first.name, "hours": "4" },
                    { "name": second.name, "hours": "4" },
                ],
                "lead_hours": null,
            }),
        );
}

#[laravel::test]
async fn a_member_never_receives_another_developers_plan_estimate(app: Application) {
    let member = user_with_role("member", "anggota").await;
    let other = user_with_role("other", "anggota").await;
    planned_task(&member).await;
    developer_estimate(&other).await;
    let url = format!("/plans?week={WEEK}");

    app.get(url.as_str())
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("plan.0.estimate", json!({ "developers": [] }));

    developer_estimate(&member).await;

    app.get(url.as_str()).acting_as(&member).await.assert_inertia().equals(
        "plan.0.estimate",
        json!({ "developers": [{ "name": member.name, "hours": "4" }] }),
    );
}
