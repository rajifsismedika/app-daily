use laravel::model::update;
use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::cutover::checklist;
use app::actions::plan::week_start;
use app::actions::roles::sync_roles_and_permissions;
use app::models::{
    Assessment, ExportRun, Module, Note, PlanItem, Product, SupportCapture, User, VERIFIED, WorklogEntry,
};

const KEYS: [&str; 9] = [
    "employees",
    "products",
    "modules",
    "weekly_plan",
    "worklog",
    "support",
    "notes",
    "assessments",
    "period_export",
];

async fn user_with_role(username: &str, role: &str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let factory = User::factory().taskmgr(username);
    let user = if role == "lead" {
        factory
            .state(|user, _| user.level("lead"))
            .create()
            .await
            .expect("user")
    } else {
        factory.create().await.expect("user")
    };
    user.assign_role(role).await.expect("role assigned");
    user
}

async fn weekly_plan(employee_id: i64) {
    let mut item = PlanItem::factory().create().await.expect("plan row");
    update!(item {
        employee_id,
        week: week_start(laravel::time::today()),
    })
    .await
    .expect("plan shaped");
}

async fn verified_note(employee_id: i64) {
    let mut note = Note::factory().create().await.expect("note row");
    update!(note {
        employee_id,
        status: VERIFIED.to_string(),
        reviewed_by_employee_id: Some(employee_id),
        reviewed_at: Some(laravel::now().timestamp()),
    })
    .await
    .expect("note verified");
}

/// One row of each kind the checklist asks about, so every item can flip.
async fn seed_everything(lead_id: i64) {
    Product::factory().create().await.expect("product");
    Module::factory().create().await.expect("module");
    weekly_plan(lead_id).await;
    let mut entry = WorklogEntry::factory().create().await.expect("worklog");
    update!(entry { employee_id: lead_id }).await.expect("worklog shaped");
    SupportCapture::factory().create().await.expect("support");
    verified_note(lead_id).await;
    Assessment::factory().create().await.expect("assessment");
    ExportRun::factory().create().await.expect("export run");
}

#[laravel::test]
async fn guests_are_sent_to_the_login_page_and_members_see_nothing(app: Application) {
    app.get("/cutover").await.assert_redirect_to("/login");

    let member = user_with_role("dev.user", "anggota").await;
    app.get("/cutover").acting_as(&member).await.assert_not_found();
}

#[laravel::test]
async fn a_lead_sees_the_nine_items_in_cutover_order_and_the_eight_section_guide(app: Application) {
    let lead = user_with_role("lead.user", "lead").await;

    app.get("/cutover")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Cutover/Index")
        .has_count("items", KEYS.len())
        .satisfies("items", |items: Vec<serde_json::Value>| {
            let keys: Vec<String> = items
                .iter()
                .map(|item| item["key"].as_str().unwrap_or_default().to_string())
                .collect();
            keys == KEYS
        })
        .has_count("guide", 8)
        .first("guide", |section| {
            section
                .has("title")
                .satisfies("steps", |steps: Vec<String>| !steps.is_empty())
                .etc()
        });
}

#[laravel::test]
async fn every_item_is_not_ok_until_the_rows_exist_and_flips_once_they_do(app: Application) {
    let lead = user_with_role("lead.user", "lead").await;

    let before = checklist().await.expect("checklist");
    assert_eq!(
        before.iter().map(|item| item.key.as_str()).collect::<Vec<_>>(),
        KEYS,
        "the headless checklist keeps the same keys and order as the page"
    );
    let not_ready: Vec<&str> = before
        .iter()
        .filter(|item| !item.ok)
        .map(|item| item.key.as_str())
        .collect();
    assert_eq!(
        not_ready,
        KEYS[1..],
        "only the lead's linked account is ready on a fresh database"
    );

    seed_everything(lead.id as i64).await;

    let after = checklist().await.expect("checklist");
    assert_eq!(after.iter().map(|item| item.key.as_str()).collect::<Vec<_>>(), KEYS);
    for item in &after {
        assert!(item.ok, "{} should be ready: {}", item.key, item.detail);
    }

    app.get("/cutover")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Cutover/Index")
        .each("items", |item| item.equals("ok", true).etc())
        .first("items", |item| item.equals("key", "employees").etc());
}

#[laravel::test]
async fn an_outbox_row_waiting_for_a_human_keeps_the_worklog_item_not_ok(_app: Application) {
    let lead = user_with_role("lead.user", "lead").await;
    seed_everything(lead.id as i64).await;

    let mut failed = app::models::IntegrationOutbox::factory()
        .create()
        .await
        .expect("outbox");
    update!(failed {
        status: "needs_check".to_string(),
        last_error: Some("TaskMgr 500".to_string()),
    })
    .await
    .expect("outbox shaped");

    let items = checklist().await.expect("checklist");
    let worklog = items
        .iter()
        .find(|item| item.key == "worklog")
        .expect("worklog item present");
    assert!(!worklog.ok, "a worklog needing a check is not a finished cutover");
    assert!(
        worklog.detail.contains("1 gagal"),
        "detail counts the failures: {}",
        worklog.detail
    );
}

#[laravel::test]
async fn the_command_prints_the_checklist_and_exits_one_until_everything_is_ready(app: Application) {
    let lead = user_with_role("lead.user", "lead").await;

    app.command("kpi:cutover")
        .await
        .assert_exit_code(1)
        .assert_output_contains("[OK] employees")
        .assert_output_contains("[BELUM] products")
        .assert_output_contains("period_export");

    seed_everything(lead.id as i64).await;

    app.command("kpi:cutover")
        .await
        .assert_exit_code(0)
        .assert_output_contains("[OK] employees")
        .assert_output_missing("[BELUM]");
}

#[laravel::test]
async fn the_current_week_and_month_are_the_ones_counted(_app: Application) {
    let lead = user_with_role("lead.user", "lead").await;
    let employee_id = lead.id as i64;

    let mut old_plan = PlanItem::factory().create().await.expect("plan row");
    update!(old_plan {
        employee_id,
        week: week_start(laravel::time::today())
            .checked_sub(laravel::time::Span::new().days(7))
            .expect("last week"),
    })
    .await
    .expect("old plan shaped");

    let mut old_assessment = Assessment::factory().create().await.expect("assessment");
    update!(old_assessment {
        employee_id,
        period: "2020-01".to_string(),
    })
    .await
    .expect("old assessment shaped");

    let items = checklist().await.expect("checklist");
    for key in ["weekly_plan", "assessments"] {
        let item = items.iter().find(|item| item.key == key).expect("item present");
        assert!(
            !item.ok,
            "{key} ignores rows from another week or month: {}",
            item.detail
        );
    }
}
