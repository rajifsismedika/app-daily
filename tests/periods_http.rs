use laravel::model::{create, update};
use laravel::queue::fake;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use spatie_permission::HasRoles;

use app::actions::periods::{ensure_period_open, lock_period, period_summary, unlock_period};
use app::actions::roles::sync_roles_and_permissions;
use app::models::{
    Assessment, AuditEvent, ExportRun, Module, Note, Period, PlanItem, Product, SupportCapture, TaskCache, User,
    WorklogEntry,
};

const PAST: &str = "2026-03";
const OPEN: &str = "2026-04";
const TASK: &str = "T-1";

fn date(value: &str) -> Date {
    value.parse().expect("valid calendar date")
}

async fn user_with_role(name: &str, role: &str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let factory = User::factory().taskmgr(&name.to_lowercase());
    let mut user = if role == "lead" {
        factory
            .state(|user, _| user.level("lead"))
            .create()
            .await
            .expect("user")
    } else {
        factory.create().await.expect("user")
    };
    update!(user {
        name: name.to_string(),
        taskmgr_user_id: Some(format!("tm-{name}")),
    })
    .await
    .expect("user shaped");
    user.assign_role(role).await.expect("role assigned");
    user
}

async fn plan(employee_id: i64, week: &str, status: &str, carry_over: bool) {
    create!(PlanItem {
        week: date(week),
        employee_id,
        product_code: "PRD-1".to_string(),
        title: format!("Plan {week} {status}"),
        exec_date: None::<Date>,
        priority: "medium".to_string(),
        is_adhoc: false,
        carry_over,
        first_planned: date(week),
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

async fn worklog(employee_id: i64, day: &str, hours: &str, status: &str) {
    create!(WorklogEntry {
        employee_id,
        work_date: date(day),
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
    .expect("worklog row");
}

async fn note(employee_id: i64, kind: &str, status: &str, day: &str) -> Note {
    create!(Note {
        employee_id,
        kind: kind.to_string(),
        title: format!("Catatan {day}, \"{kind}\""),
        detail: "Detail".to_string(),
        occurred_at: date(day),
        status: status.to_string(),
        reviewed_by_employee_id: None::<i64>,
        reviewed_at: None::<Timestamp>,
        reject_reason: None::<String>,
        backfilled_at: None::<Timestamp>,
        backfilled_by_employee_id: None::<i64>,
    })
    .await
    .expect("note row")
}

async fn assessment(employee_id: i64, period: &str, positive: i64, total: i64) {
    create!(Assessment {
        employee_id,
        period: period.to_string(),
        dimension: "team_communication".to_string(),
        positive_feedback: positive,
        total_feedback: total,
        note: None::<String>,
        source: Some("manual".to_string()),
        backfilled_at: None::<Timestamp>,
        backfilled_by_employee_id: None::<i64>,
    })
    .await
    .expect("assessment row");
}

/// Alice has data inside March and outside it; Bob has nothing.
async fn seed(alice: &User) {
    let id = alice.id as i64;
    plan(id, "2026-03-02", "done", false).await;
    plan(id, "2026-03-09", "blocked", false).await;
    plan(id, "2026-03-16", "declined", false).await;
    plan(id, "2026-03-16", "not_started", true).await;
    plan(id, "2026-02-23", "done", false).await; // Monday in February
    plan(id, "2026-04-06", "done", false).await;

    worklog(id, "2026-03-10", "1.50", "sent").await;
    worklog(id, "2026-03-20", "2.00", "queued").await;
    worklog(id, "2026-03-21", "9.00", "cancelled").await;
    worklog(id, "2026-04-01", "5.00", "sent").await;
    worklog(id, "2026-02-28", "4.00", "sent").await;

    let verified = note(id, "sharing", "verified", "2026-03-12").await;
    note(id, "training", "draft", "2026-03-12").await;
    note(id, "sharing", "verified", "2026-04-02").await;
    create!(app::models::Evidence {
        note_id: verified.id,
        kind: "link".to_string(),
        path_or_url: "https://example.test/doc".to_string(),
        label: Some("Slide".to_string()),
        uploaded_by_employee_id: id,
    })
    .await
    .expect("evidence");

    assessment(id, PAST, 3, 4).await;
    assessment(id, OPEN, 9, 9).await;
}

#[laravel::test]
async fn guests_are_sent_to_login(app: Application) {
    app.get("/periods").await.assert_redirect_to("/login");
    app.get("/periods/export?period=2026-03&format=csv")
        .await
        .assert_redirect_to("/login");
    for path in ["/periods/lock", "/periods/unlock"] {
        app.post(path)
            .form([("period", PAST)])
            .await
            .assert_redirect_to("/login");
    }
    assert_eq!(Period::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn a_member_gets_404_and_nothing_is_written(app: Application) {
    let member = user_with_role("Member", "anggota").await;

    app.get("/periods").acting_as(&member).await.assert_not_found();
    app.get("/periods/export?period=2026-03&format=csv")
        .acting_as(&member)
        .await
        .assert_not_found();
    for path in ["/periods/lock", "/periods/unlock"] {
        app.post(path)
            .acting_as(&member)
            .form([("period", PAST)])
            .await
            .assert_not_found();
    }

    assert_eq!(Period::query().count().await.expect("count"), 0, "no period row");
    assert_eq!(ExportRun::query().count().await.expect("count"), 0, "no export run");
    assert_eq!(AuditEvent::query().count().await.expect("count"), 0, "no audit row");
}

#[laravel::test]
async fn the_summary_counts_only_the_month(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let alice = user_with_role("Alice", "anggota").await;
    let bob = user_with_role("Bob", "anggota").await;
    seed(&alice).await;

    let rows = period_summary(PAST, None).await.expect("summary");
    assert_eq!(rows.len(), 3, "lead, alice and bob");
    let row = rows
        .iter()
        .find(|row| row.employee_id == alice.id as i64)
        .expect("alice");
    assert_eq!(
        (
            row.plan.done,
            row.plan.postponed,
            row.plan.cancelled,
            row.plan.carry_over,
            row.plan.total
        ),
        (1, 1, 1, 1, 4)
    );
    assert_eq!(row.worklog_hours, "3.50", "cancelled and out-of-month hours excluded");
    assert_eq!(row.notes["sharing"], 1, "only the verified note of the month");
    assert_eq!(row.notes["training"], 0);
    assert_eq!(row.assessments["team_communication"].positive, 3);
    assert_eq!(row.assessments["team_communication"].total, 4);
    assert_eq!(row.assessments["stakeholder"].total, 0);
    let empty = rows.iter().find(|row| row.employee_id == bob.id as i64).expect("bob");
    assert_eq!((empty.plan.total, empty.worklog_hours.as_str()), (0, "0.00"));

    app.get(format!("/periods?period={PAST}&scope=all"))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Periods/Index")
        .equals("period", PAST)
        .equals("locked", false)
        .has_count("summary", 3);

    // A malformed month falls back to the current one instead of failing the page.
    app.get("/periods?period=nonsense")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Periods/Index");
}

fn csv_rows(body: &str) -> Vec<Vec<String>> {
    body.split("\r\n")
        .take_while(|line| !line.is_empty())
        .skip(1)
        .map(|line| line.split(',').map(str::to_string).collect())
        .collect()
}

#[laravel::test]
async fn csv_and_json_carry_the_same_numbers_and_repeat_exactly(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let alice = user_with_role("Alice", "anggota").await;
    seed(&alice).await;

    let csv = app
        .get(format!("/periods/export?period={PAST}&format=csv&scope=all"))
        .acting_as(&lead)
        .await;
    csv.assert_ok()
        .assert_header_contains("content-type", "text/csv")
        .assert_header("content-disposition", "attachment; filename=\"kpi-period_2026-03.csv\"");
    let csv_body = csv.text();

    let json = app
        .get(format!("/periods/export?period={PAST}&format=json&scope=all"))
        .acting_as(&lead)
        .await;
    json.assert_ok().assert_header(
        "content-disposition",
        "attachment; filename=\"kpi-period_2026-03.json\"",
    );
    let mut json_body: serde_json::Value = serde_json::from_str(&json.text()).expect("json body");

    let rows = csv_rows(&csv_body);
    let summary = json_body["summary"].as_array().expect("summary array");
    assert_eq!(rows.len(), summary.len());
    for (cells, item) in rows.iter().zip(summary) {
        // Columns: id, name, done, postponed, cancelled, carry_over, total, hours, notes x5, tc +/-, stakeholder +/-.
        assert_eq!(cells[0], item["employee_id"].to_string());
        assert_eq!(cells[1], item["employee"].as_str().unwrap());
        assert_eq!(cells[2], item["plan"]["done"].to_string());
        assert_eq!(cells[3], item["plan"]["postponed"].to_string());
        assert_eq!(cells[4], item["plan"]["cancelled"].to_string());
        assert_eq!(cells[5], item["plan"]["carry_over"].to_string());
        assert_eq!(cells[6], item["plan"]["total"].to_string());
        assert_eq!(cells[7], item["worklog_hours"].as_str().unwrap());
        assert_eq!(cells[10], item["notes"]["sharing"].to_string());
        assert_eq!(
            cells[13],
            item["assessments"]["team_communication"]["positive"].to_string()
        );
        assert_eq!(
            cells[14],
            item["assessments"]["team_communication"]["total"].to_string()
        );
    }
    assert!(!json_body["legend"].as_array().expect("legend").is_empty());
    assert_eq!(
        json_body["evidence_index"][0]["path_or_url"],
        "https://example.test/doc"
    );
    assert!(csv_body.contains("\r\nlegend\r\n"), "legend section");
    assert!(
        csv_body.contains("\"Catatan 2026-03-12, \"\"sharing\"\"\""),
        "RFC 4180 quoting: {csv_body}"
    );

    let csv_again = app
        .get(format!("/periods/export?period={PAST}&format=csv&scope=all"))
        .acting_as(&lead)
        .await
        .text();
    assert_eq!(csv_body, csv_again, "csv is reproducible");

    let json_again = app
        .get(format!("/periods/export?period={PAST}&format=json&scope=all"))
        .acting_as(&lead)
        .await
        .text();
    let mut json_again: serde_json::Value = serde_json::from_str(&json_again).expect("json body");
    json_body["meta"].as_object_mut().unwrap().remove("generated_at");
    json_again["meta"].as_object_mut().unwrap().remove("generated_at");
    assert_eq!(json_body, json_again, "json is reproducible apart from generated_at");

    assert_eq!(
        ExportRun::query().count().await.expect("count"),
        4,
        "one run per download"
    );
    let runs = ExportRun::query().order_by(ExportRun::id).get().await.expect("runs");
    assert_eq!(
        (runs[0].kind.as_str(), runs[0].format.as_str(), runs[0].period.as_str()),
        ("period", "csv", PAST)
    );
    assert!(runs[0].path.is_none());
    assert_eq!(
        runs[0].scope.as_deref(),
        Some("all"),
        "the export records the scope it covered"
    );
    assert_eq!(runs[0].created_by_employee_id, lead.id as i64);
}

#[laravel::test]
async fn an_invalid_period_or_format_is_rejected_without_an_export_run(app: Application) {
    let lead = user_with_role("Lead", "lead").await;

    for query in [
        "period=2026-03&format=xlsx",
        "period=2026-03",
        "period=2026-13&format=csv",
        "period=abc&format=csv",
        "format=csv",
    ] {
        app.get(format!("/periods/export?{query}"))
            .acting_as(&lead)
            .from("/periods")
            .await
            .assert_redirect_back_with_errors(&[if query.contains("format=csv") {
                "period"
            } else {
                "format"
            }]);
    }
    assert_eq!(ExportRun::query().count().await.expect("count"), 0);

    app.post("/periods/lock")
        .acting_as(&lead)
        .from("/periods")
        .form([("period", "2026-3")])
        .await
        .assert_redirect_back_with_errors(&["period"]);
}

#[laravel::test]
async fn lock_and_unlock_are_audited_and_toggle_the_flag(app: Application) {
    let lead = user_with_role("Lead", "lead").await;

    app.post("/periods/lock")
        .acting_as(&lead)
        .form([("period", PAST)])
        .await
        .assert_redirect_to("/periods?period=2026-03");
    let row = Period::query().first().await.expect("query").expect("period row");
    assert!(row.is_locked());
    assert_eq!(row.locked_by_employee_id, Some(lead.id as i64));

    app.get(format!("/periods?period={PAST}"))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("locked", true);

    app.post("/periods/unlock")
        .acting_as(&lead)
        .form([("period", PAST)])
        .await
        .assert_redirect_to("/periods?period=2026-03");
    assert!(!Period::query().first().await.expect("query").expect("row").is_locked());

    let audit = AuditEvent::query()
        .filter(AuditEvent::target_type.eq("period"))
        .order_by(AuditEvent::id)
        .get()
        .await
        .expect("audit");
    let actions: Vec<&str> = audit.iter().map(|row| row.action.as_str()).collect();
    assert_eq!(actions, ["lock", "unlock"]);
    assert!(audit.iter().all(|row| row.actor_employee_id == lead.id as i64));
}

fn locked_message(period: &str) -> String {
    format!("Periode {period} sudah dikunci")
}

#[laravel::test]
async fn a_locked_month_rejects_every_write_while_another_month_still_works(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let member = user_with_role("Member", "anggota").await;
    // Grant plans.create to member so we test period locking, not permissions
    let registrar = laravel::resolve::<spatie_permission::PermissionRegistrar>()
        .await
        .expect("registrar");
    let perm = registrar
        .find_permission("plans.create", "web")
        .await
        .expect("permission found");
    member.give_permission_to(&perm).await.expect("permission given");
    let _queue = fake();
    let mut product = Product::factory().is_synced(true).create().await.expect("product");
    update!(product {
        product_code: "PRD-1".to_string(),
        name: "Produk".to_string(),
    })
    .await
    .expect("product shaped");
    create!(Module {
        code: "MOD-1".to_string(),
        name: "Modul".to_string(),
        product_code: "PRD-1".to_string(),
        parent_code: None::<String>,
        level: Some(1),
        is_active: true,
    })
    .await
    .expect("module seeded");
    let mut task = TaskCache::factory().create().await.expect("task");
    update!(task {
        external_id: TASK.to_string()
    })
    .await
    .expect("task shaped");

    lock_period(PAST, lead.id as i64).await.expect("locked");
    let message = locked_message(PAST);
    let err = ensure_period_open(PAST).await.expect_err("locked");
    assert!(format!("{err:?}").contains(&message), "message: {err:?}");

    let plan_form = |week: &str| {
        vec![
            ("week".to_string(), week.to_string()),
            ("product_code".to_string(), "PRD-1".to_string()),
            ("title".to_string(), "Rencana".to_string()),
            ("priority".to_string(), "high".to_string()),
            ("status".to_string(), "not_started".to_string()),
        ]
    };
    let member_id = member.id.to_string();

    // Plan create (Monday of 2026-03-02 is in the locked month).
    app.post("/plans")
        .acting_as(&member)
        .from("/plans")
        .form(plan_form("2026-03-04"))
        .await
        .assert_redirect_back_with_errors(&["period"]);
    // Worklog queue.
    app.post(format!("/tasks/{TASK}/worklogs"))
        .acting_as(&member)
        .from("/tasks")
        .form([
            ("work_date", "2026-03-10"),
            ("hours", "1.00"),
            ("description", "Kerja keras"),
        ])
        .await
        .assert_redirect_back_with_errors(&["period"]);
    // Note create.
    app.post("/notes")
        .acting_as(&member)
        .from("/notes")
        .form([
            ("kind", "sharing"),
            ("title", "Judul"),
            ("detail", "Isi"),
            ("occurred_at", "2026-03-12"),
        ])
        .await
        .assert_redirect_back_with_errors(&["period"]);
    // Assessment upsert.
    app.post("/assessments")
        .acting_as(&lead)
        .from("/assessments")
        .form([
            ("employee_id", member_id.as_str()),
            ("period", PAST),
            ("dimension", "team_communication"),
            ("positive_feedback", "1"),
            ("total_feedback", "2"),
        ])
        .await
        .assert_redirect_back_with_errors(&["period"]);
    // Backfills.
    app.post("/backfill/plans")
        .acting_as(&lead)
        .from("/backfill")
        .form([
            ("employee_id", member_id.as_str()),
            ("week", "2026-03-04"),
            ("product_code", "PRD-1"),
            ("title", "Lama"),
            ("priority", "high"),
            ("status", "done"),
        ])
        .await
        .assert_redirect_back_with_errors(&["period"]);
    app.post("/backfill/worklogs")
        .acting_as(&lead)
        .from("/backfill")
        .form([
            ("employee_id", member_id.as_str()),
            ("task_external_id", TASK),
            ("work_date", "2026-03-10"),
            ("hours", "1.00"),
            ("description", "Kerja lama"),
        ])
        .await
        .assert_redirect_back_with_errors(&["period"]);
    app.post("/backfill/assessments")
        .acting_as(&lead)
        .from("/backfill")
        .form([
            ("employee_id", member_id.as_str()),
            ("period", PAST),
            ("dimension", "stakeholder"),
            ("positive_feedback", "1"),
            ("total_feedback", "2"),
        ])
        .await
        .assert_redirect_back_with_errors(&["period"]);
    app.post("/notes/backfill")
        .acting_as(&lead)
        .from("/backfill")
        .form([
            ("employee_id", member_id.as_str()),
            ("kind", "sharing"),
            ("title", "Lama"),
            ("detail", "Isi"),
            ("occurred_at", "2026-03-12"),
        ])
        .await
        .assert_redirect_back_with_errors(&["period"]);
    // A support capture writes plan + worklog in one transaction, so it fails as a whole.
    app.post("/supports")
        .acting_as(&member)
        .from("/supports")
        .form([
            ("product_code", "PRD-1"),
            ("module_code", "MOD-1"),
            ("problem", "Printer macet"),
            ("source", "qa"),
            ("hours", "1.00"),
            ("work_date", "2026-03-10"),
            ("reported_by", "QA"),
            ("existing_task_id", ""),
        ])
        .await
        .assert_redirect_back_with_errors(&["period"]);

    assert_eq!(PlanItem::query().count().await.expect("count"), 0, "no plan");
    assert_eq!(WorklogEntry::query().count().await.expect("count"), 0, "no worklog");
    assert_eq!(Note::query().count().await.expect("count"), 0, "no note");
    assert_eq!(Assessment::query().count().await.expect("count"), 0, "no assessment");
    assert_eq!(SupportCapture::query().count().await.expect("count"), 0, "no capture");
    assert_eq!(
        AuditEvent::query()
            .filter(AuditEvent::target_type.ne("period"))
            .count()
            .await
            .expect("count"),
        0
    );

    // A different month is untouched by the lock.
    app.post("/plans")
        .acting_as(&member)
        .from("/plans")
        .form(plan_form("2026-04-08"))
        .await
        .assert_redirect_back();
    app.post("/notes")
        .acting_as(&member)
        .from("/notes")
        .form([
            ("kind", "sharing"),
            ("title", "Judul"),
            ("detail", "Isi"),
            ("occurred_at", "2026-04-12"),
        ])
        .await;
    app.post("/assessments")
        .acting_as(&lead)
        .from("/assessments")
        .form([
            ("employee_id", member_id.as_str()),
            ("period", OPEN),
            ("dimension", "team_communication"),
            ("positive_feedback", "1"),
            ("total_feedback", "2"),
        ])
        .await;
    assert_eq!(PlanItem::query().count().await.expect("count"), 1);
    assert_eq!(Note::query().count().await.expect("count"), 1);
    assert_eq!(Assessment::query().count().await.expect("count"), 1);

    // Unlocking re-allows writes to the month.
    unlock_period(PAST, lead.id as i64).await.expect("unlocked");
    app.post("/plans")
        .acting_as(&member)
        .from("/plans")
        .form(plan_form("2026-03-04"))
        .await
        .assert_redirect_back();
    assert_eq!(PlanItem::query().count().await.expect("count"), 2);
}
