use laravel::model::update;
use laravel::queue::fake;
use laravel::testing::prelude::*;
use laravel::time::Span;
use laravel::time::civil::Date;
use spatie_permission::HasRoles;

use app::actions::plan::week_start;
use app::actions::roles::sync_roles_and_permissions;
use app::actions::worklog::SendWorklogJob;
use app::models::{
    Assessment, AuditEvent, IntegrationOutbox, Note, PlanItem, Product, QUEUED, TaskCache, User, WorklogEntry, ref_of,
};

const TASK: &str = "T-1";
const PRODUCT: &str = "PRD-1";

fn date(value: &str) -> Date {
    value.parse().expect("valid calendar date")
}

async fn user_with_role(username: &str, role: &str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let factory = User::factory().taskmgr(username);
    let user = if role == "lead" {
        factory
            .state(|user, _| user.level("lead"))
            .create()
            .await
            .expect("user created")
    } else {
        factory.create().await.expect("user created")
    };
    user.assign_role(role).await.expect("role assigned");
    user
}

async fn product() -> Product {
    let mut product = Product::factory()
        .is_synced(true)
        .create()
        .await
        .expect("product created");

    update!(product {
        product_code: PRODUCT.to_string(),
        name: "Produk Satu".to_string(),
    })
    .await
    .expect("product shaped");

    product
}

/// A task in the local mirror; a worklog backfill only accepts tasks that exist there.
async fn mirrored_task(external_id: &str) -> TaskCache {
    let mut task = TaskCache::factory().create().await.expect("task created");
    update!(task {
        external_id: external_id.to_string(),
    })
    .await
    .expect("external id set");
    task
}

fn last_week_monday() -> Date {
    week_start(laravel::time::today())
        .checked_sub(Span::new().days(7))
        .expect("a monday last week")
}

fn last_week_midweek() -> String {
    last_week_monday()
        .checked_add(Span::new().days(2))
        .expect("a wednesday last week")
        .to_string()
}

fn yesterday() -> String {
    laravel::time::today().yesterday().expect("yesterday").to_string()
}

fn previous_month() -> String {
    chrono::Utc::now()
        .date_naive()
        .checked_sub_months(chrono::Months::new(1))
        .expect("a previous month")
        .format("%Y-%m")
        .to_string()
}

fn with(mut pairs: Vec<(String, String)>, key: &str, value: &str) -> Vec<(String, String)> {
    pairs.retain(|(existing, _)| existing != key);
    pairs.push((key.to_string(), value.to_string()));
    pairs
}

fn plan_form(employee_id: i64, week: &str) -> Vec<(String, String)> {
    vec![
        ("employee_id".to_string(), employee_id.to_string()),
        ("week".to_string(), week.to_string()),
        ("product_code".to_string(), PRODUCT.to_string()),
        ("title".to_string(), "Menutup plan minggu lalu".to_string()),
        ("exec_date".to_string(), String::new()),
        ("priority".to_string(), "high".to_string()),
        ("status".to_string(), "done".to_string()),
        ("blocker".to_string(), String::new()),
        ("done_date".to_string(), String::new()),
        ("is_adhoc".to_string(), "false".to_string()),
    ]
}

fn worklog_form(employee_id: i64, task: &str, work_date: &str) -> Vec<(String, String)> {
    vec![
        ("employee_id".to_string(), employee_id.to_string()),
        ("task_external_id".to_string(), task.to_string()),
        ("work_date".to_string(), work_date.to_string()),
        ("hours".to_string(), "1.50".to_string()),
        ("description".to_string(), "Rapikan form worklog".to_string()),
    ]
}

fn assessment_form(employee_id: i64, period: &str, positive: i64, total: i64) -> Vec<(String, String)> {
    vec![
        ("employee_id".to_string(), employee_id.to_string()),
        ("period".to_string(), period.to_string()),
        ("dimension".to_string(), "team_communication".to_string()),
        ("positive_feedback".to_string(), positive.to_string()),
        ("total_feedback".to_string(), total.to_string()),
        ("note".to_string(), String::new()),
        ("source".to_string(), "manual".to_string()),
    ]
}

#[laravel::test]
async fn guests_are_sent_to_login_and_write_nothing(app: Application) {
    app.get("/backfill").await.assert_redirect_to("/login");

    for path in ["/backfill/plans", "/backfill/worklogs", "/backfill/assessments"] {
        app.post(path)
            .form(&[("employee_id", "1"), ("title", "Guest")])
            .await
            .assert_redirect_to("/login");
    }

    assert_eq!(PlanItem::query().count().await.expect("count"), 0, "no plan written");
    assert_eq!(
        WorklogEntry::query().count().await.expect("count"),
        0,
        "no worklog written"
    );
    assert_eq!(
        Assessment::query().count().await.expect("count"),
        0,
        "no assessment written"
    );
}

#[laravel::test]
async fn a_member_never_reaches_the_backfill_page_or_writes_anything(app: Application) {
    let member = user_with_role("dev.user", "anggota").await;
    let target = user_with_role("other.user", "anggota").await;
    let _product = product().await;
    let _queue = fake();

    app.get("/backfill").acting_as(&member).await.assert_not_found();

    app.post("/backfill/plans")
        .acting_as(&member)
        .from("/backfill")
        .form(plan_form(target.id as i64, &last_week_midweek()))
        .await
        .assert_not_found();

    app.post("/backfill/worklogs")
        .acting_as(&member)
        .from("/backfill")
        .form(worklog_form(target.id as i64, TASK, &yesterday()))
        .await
        .assert_not_found();

    app.post("/backfill/assessments")
        .acting_as(&member)
        .from("/backfill")
        .form(assessment_form(target.id as i64, &previous_month(), 3, 4))
        .await
        .assert_not_found();

    assert_eq!(PlanItem::query().count().await.expect("count"), 0, "no plan written");
    assert_eq!(
        WorklogEntry::query().count().await.expect("count"),
        0,
        "no worklog written"
    );
    assert_eq!(
        Assessment::query().count().await.expect("count"),
        0,
        "no assessment written"
    );
    assert_eq!(
        AuditEvent::query().count().await.expect("count"),
        0,
        "no audit trail either"
    );
}

#[laravel::test]
async fn a_lead_backfills_a_plan_week_that_is_normalized_stamped_and_audited(app: Application) {
    let lead = user_with_role("lead.user", "lead").await;
    let target = user_with_role("dev.user", "anggota").await;
    let _product = product().await;

    app.post("/backfill/plans")
        .acting_as(&lead)
        .from("/backfill")
        .form(plan_form(target.id as i64, &last_week_midweek()))
        .await
        .assert_redirect_to("/backfill")
        .assert_session_has("success", "Plan backfill tersimpan.");

    let rows = PlanItem::query().get().await.expect("plan rows");
    assert_eq!(rows.len(), 1, "one row written");
    let row = &rows[0];
    assert_eq!(row.employee_id, target.id as i64, "the chosen employee owns the row");
    assert_eq!(row.week, last_week_monday(), "the week is normalized to its Monday");
    assert_eq!(row.created_by_employee_id, lead.id as i64);
    assert_eq!(row.backfilled_by_employee_id, Some(lead.id as i64));
    assert!(row.backfilled_at.is_some(), "the row carries its backfill stamp");
    assert_eq!(
        row.first_planned,
        last_week_monday(),
        "history starts at the planned week"
    );

    let audit = AuditEvent::query()
        .filter(AuditEvent::target_type.eq("plan_item"))
        .get()
        .await
        .expect("audit rows");
    assert_eq!(audit.len(), 1, "one audit row");
    assert_eq!(audit[0].action, "backfill");
    assert_eq!(audit[0].actor_employee_id, lead.id as i64);
    assert_eq!(audit[0].target_id, row.id);

    // A bad code and a future week are field errors, and neither writes a second row.
    app.post("/backfill/plans")
        .acting_as(&lead)
        .from("/backfill")
        .form(with(
            plan_form(target.id as i64, &last_week_midweek()),
            "priority",
            "urgent",
        ))
        .await
        .assert_redirect_back_with_errors(&["priority"]);

    let next_week = last_week_monday()
        .checked_add(Span::new().days(14))
        .expect("next monday")
        .to_string();
    app.post("/backfill/plans")
        .acting_as(&lead)
        .from("/backfill")
        .form(plan_form(target.id as i64, &next_week))
        .await
        .assert_redirect_back_with_errors(&["week"]);

    assert_eq!(
        PlanItem::query().count().await.expect("count"),
        1,
        "nothing else written"
    );
}

#[laravel::test]
async fn a_lead_backfills_a_worklog_with_its_outbox_row_reference_and_stamp(app: Application) {
    let lead = user_with_role("lead.user", "lead").await;
    let target = user_with_role("dev.user", "anggota").await;
    let queue = fake();
    mirrored_task(TASK).await;

    app.post("/backfill/worklogs")
        .acting_as(&lead)
        .from("/backfill")
        .form(worklog_form(target.id as i64, TASK, &yesterday()))
        .await
        .assert_redirect_to("/backfill")
        .assert_session_has("success", "Worklog backfill masuk antrean pengiriman.");

    let entries = WorklogEntry::query().get().await.expect("entries");
    assert_eq!(entries.len(), 1, "exactly one entry");
    let entry = &entries[0];
    assert_eq!(
        entry.employee_id, target.id as i64,
        "the worklog belongs to the chosen employee"
    );
    assert_eq!(entry.work_date, date(&yesterday()));
    assert_eq!(entry.status, QUEUED);
    assert_eq!(entry.backfilled_by_employee_id, Some(lead.id as i64));
    assert!(entry.backfilled_at.is_some(), "the entry carries its backfill stamp");

    let outbox = IntegrationOutbox::query()
        .filter(IntegrationOutbox::entity_type.eq("worklog_entry"))
        .get()
        .await
        .expect("outbox rows");
    assert_eq!(outbox.len(), 1, "one outbox row");
    assert_eq!(outbox[0].entity_id, entry.id);

    let reference = ref_of("worklog_entry", entry.id, "taskmgr")
        .await
        .expect("ref query")
        .expect("task reference");
    assert_eq!(reference.external_id, TASK);

    assert_eq!(queue.pushed::<SendWorklogJob>().len(), 1, "delivery dispatched once");

    let audit = AuditEvent::query()
        .filter(AuditEvent::target_type.eq("worklog_entry"))
        .first()
        .await
        .expect("audit query")
        .expect("audit row");
    assert_eq!(audit.action, "backfill");
    assert_eq!(audit.actor_employee_id, lead.id as i64);
    assert_eq!(audit.target_id, entry.id);
}

#[laravel::test]
async fn a_worklog_backfill_rejects_an_unknown_task_a_future_date_and_bad_hours(app: Application) {
    let lead = user_with_role("lead.user", "lead").await;
    let target = user_with_role("dev.user", "anggota").await;
    let _queue = fake();
    mirrored_task(TASK).await;

    app.post("/backfill/worklogs")
        .acting_as(&lead)
        .from("/backfill")
        .form(worklog_form(target.id as i64, "UNKNOWN", &yesterday()))
        .await
        .assert_not_found();

    for hours in ["0", "25"] {
        app.post("/backfill/worklogs")
            .acting_as(&lead)
            .from("/backfill")
            .form(with(worklog_form(target.id as i64, TASK, &yesterday()), "hours", hours))
            .await
            .assert_redirect_back_with_errors(&["hours"]);
    }

    app.post("/backfill/worklogs")
        .acting_as(&lead)
        .from("/backfill")
        .form(worklog_form(
            target.id as i64,
            TASK,
            &laravel::time::today().tomorrow().expect("tomorrow").to_string(),
        ))
        .await
        .assert_redirect_back_with_errors(&["work_date"]);

    assert_eq!(
        WorklogEntry::query().count().await.expect("count"),
        0,
        "nothing written"
    );
    assert_eq!(
        IntegrationOutbox::query().count().await.expect("count"),
        0,
        "nothing queued"
    );
}

#[laravel::test]
async fn a_lead_backfills_an_assessment_and_a_second_post_updates_the_same_row(app: Application) {
    let lead = user_with_role("lead.user", "lead").await;
    let target = user_with_role("dev.user", "anggota").await;
    let period = previous_month();

    app.post("/backfill/assessments")
        .acting_as(&lead)
        .from("/backfill")
        .form(assessment_form(target.id as i64, &period, 3, 4))
        .await
        .assert_redirect_to("/backfill")
        .assert_session_has("success", "Penilaian backfill tersimpan.");

    let rows = Assessment::query().get().await.expect("assessments");
    assert_eq!(rows.len(), 1, "one row written");
    let row = rows[0].clone();
    assert_eq!(row.employee_id, target.id as i64);
    assert_eq!(row.period, period);
    assert_eq!(row.dimension, "team_communication");
    assert_eq!(row.positive_feedback, 3);
    assert_eq!(row.backfilled_by_employee_id, Some(lead.id as i64));
    assert!(row.backfilled_at.is_some(), "the row carries its backfill stamp");

    app.post("/backfill/assessments")
        .acting_as(&lead)
        .from("/backfill")
        .form(assessment_form(target.id as i64, &period, 5, 6))
        .await
        .assert_redirect_to("/backfill");

    let rows = Assessment::query().get().await.expect("assessments");
    assert_eq!(
        rows.len(),
        1,
        "the unique key updates the same row instead of adding one"
    );
    assert_eq!(rows[0].id, row.id);
    assert_eq!(rows[0].positive_feedback, 5);
    assert_eq!(
        rows[0].backfilled_by_employee_id,
        Some(lead.id as i64),
        "the stamp survives"
    );
    assert!(rows[0].backfilled_at.is_some());

    let audit = AuditEvent::query()
        .filter(AuditEvent::target_type.eq("assessment"))
        .get()
        .await
        .expect("audit rows");
    assert_eq!(audit.len(), 2, "every write is audited");
    assert!(
        audit.iter().all(|event| event.action == "backfill"),
        "both writes are logged as backfills"
    );
}

#[laravel::test]
async fn the_backfill_page_lists_every_backfilled_kind_for_a_lead(app: Application) {
    let lead = user_with_role("lead.user", "lead").await;
    let target = user_with_role("dev.user", "anggota").await;
    let _product = product().await;
    let _queue = fake();
    mirrored_task(TASK).await;
    let occurred_at = yesterday();

    // Notes keep using their own endpoint; the page's note form posts there too.
    let _ = app
        .post("/notes/backfill")
        .acting_as(&lead)
        .from("/backfill")
        .form(with(
            with(
                with(
                    with(
                        vec![("employee_id".to_string(), target.id.to_string())],
                        "kind",
                        "sharing",
                    ),
                    "title",
                    "Sharing rutin",
                ),
                "detail",
                "Belajar modul baru",
            ),
            "occurred_at",
            &occurred_at,
        ))
        .await;

    app.post("/backfill/plans")
        .acting_as(&lead)
        .from("/backfill")
        .form(plan_form(target.id as i64, &last_week_midweek()))
        .await
        .assert_redirect_to("/backfill");

    app.post("/backfill/worklogs")
        .acting_as(&lead)
        .from("/backfill")
        .form(worklog_form(target.id as i64, TASK, &occurred_at))
        .await
        .assert_redirect_to("/backfill");

    app.post("/backfill/assessments")
        .acting_as(&lead)
        .from("/backfill")
        .form(assessment_form(target.id as i64, &previous_month(), 4, 5))
        .await
        .assert_redirect_to("/backfill");

    assert_eq!(
        Note::query().count().await.expect("count"),
        1,
        "the note endpoint still writes"
    );

    app.get("/backfill?scope=all")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Backfill/Index")
        .has_count_in("employees", 2..=2)
        .has_count_in("products", 1..=1)
        .has_count_in("plan_items", 1..=1)
        .has_count_in("notes", 1..=1)
        .has_count_in("worklogs", 1..=1)
        .has_count_in("assessments", 1..=1)
        .first("plan_items", |row| {
            row.equals("employee", target.name.as_str())
                .equals("backfilled_by", lead.name.as_str())
                .has("backfilled_at")
                .etc()
        })
        .first("notes", |row| {
            row.equals("summary", "Sharing rutin")
                .equals("occurred_on", occurred_at.as_str())
                .equals("backfilled_by", lead.name.as_str())
                .etc()
        });
}
