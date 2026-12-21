//! Per-Lead team scoping: watch/unwatch, the scope every Lead-facing read defaults to, and the
//! `scope=all` escape hatch. Members never see other employees.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::team::{team_ids, unwatch, visible_employee_ids, watch};
use app::models::{Assessment, AuditEvent, Evidence, ExportRun, Note, TeamMember, User, WorklogEntry};

const PERIOD: &str = "2026-05";

fn date(value: &str) -> Date {
    value.parse().expect("valid calendar date")
}

async fn user_with_role(name: &str, role: &'static str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let shaped = name.to_string();
    let user = User::factory()
        .taskmgr(&name.to_lowercase())
        .state(move |user, _| user.name(shaped.clone()).level(role))
        .create()
        .await
        .expect("user");
    user.assign_role(role).await.expect("role assigned");
    user
}

async fn note(employee_id: i64, status: &str, day: &str) -> Note {
    create!(Note {
        employee_id,
        kind: "sharing".to_string(),
        title: format!("Catatan {employee_id}"),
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

async fn evidence(note_id: i64, uploaded_by: i64, path: &str) {
    create!(Evidence {
        note_id,
        kind: "link".to_string(),
        path_or_url: path.to_string(),
        label: None::<String>,
        uploaded_by_employee_id: uploaded_by,
    })
    .await
    .expect("evidence row");
}

async fn worklog(employee_id: i64, day: &str, hours: &str, status: &str) {
    create!(WorklogEntry {
        employee_id,
        work_date: date(day),
        hours: hours.parse::<laravel::numeric::Decimal>().expect("hours"),
        description: format!("Kerja {employee_id}"),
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

async fn assessment(employee_id: i64, period: &str) {
    create!(Assessment {
        employee_id,
        period: period.to_string(),
        dimension: "team_communication".to_string(),
        positive_feedback: 3,
        total_feedback: 4,
        note: None::<String>,
        source: Some("manual".to_string()),
        backfilled_at: None::<Timestamp>,
        backfilled_by_employee_id: None::<i64>,
    })
    .await
    .expect("assessment row");
}

/// Employee rows of a period CSV: every line before the first blank one, without the header.
fn csv_rows(body: &str) -> Vec<Vec<String>> {
    body.split("\r\n")
        .take_while(|line| !line.is_empty())
        .skip(1)
        .map(|line| line.split(',').map(str::to_string).collect())
        .collect()
}

#[laravel::test]
async fn a_lead_watches_and_unwatches_an_employee_with_audit_rows(app: Application) {
    let _ = app;
    let lead = user_with_role("Lead", "lead").await;
    let member = user_with_role("Member", "anggota").await;
    let (lead_id, member_id) = (lead.id as i64, member.id as i64);

    let row = watch(lead_id, member_id).await.expect("watched");
    assert_eq!(team_ids(lead_id).await.expect("team"), vec![member_id]);
    assert_eq!(TeamMember::query().count().await.expect("count"), 1);

    // A repeated watch keeps the single row and writes no second audit entry.
    let again = watch(lead_id, member_id).await.expect("watched again");
    assert_eq!(again.id, row.id);
    assert_eq!(TeamMember::query().count().await.expect("count"), 1);

    let audits = AuditEvent::query().order_by(AuditEvent::id).get().await.expect("audit");
    assert_eq!(audits.len(), 1, "only the real change is audited");
    assert_eq!(audits[0].action, "watch");
    assert_eq!(audits[0].target_type, "team_member");
    assert_eq!(audits[0].target_id, row.id);
    assert_eq!(audits[0].actor_employee_id, lead_id);

    unwatch(lead_id, member_id).await.expect("unwatched");
    assert!(team_ids(lead_id).await.expect("team").is_empty());
    assert_eq!(TeamMember::query().count().await.expect("count"), 0);
    // Removing a pair that is not there is a no-op, not an error and not an audit row.
    unwatch(lead_id, member_id).await.expect("unwatched again");

    let audits = AuditEvent::query().order_by(AuditEvent::id).get().await.expect("audit");
    let actions: Vec<&str> = audits.iter().map(|row| row.action.as_str()).collect();
    assert_eq!(actions, ["watch", "unwatch"]);
    assert!(audits.iter().all(|row| row.target_type == "team_member"));
    assert_eq!(audits[1].actor_employee_id, lead_id);
}

#[laravel::test]
async fn a_lead_can_watch_and_unwatch_themselves(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let id = lead.id as i64;
    note(id, "submitted", "2026-05-10").await;
    worklog(id, "2026-05-10", "1.00", "needs_check").await;

    // Explicit-empty semantics: an empty team does not include the lead's own rows.
    app.get("/notes")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("total", 0);

    let row = watch(id, id).await.expect("self watch");
    assert_eq!(row.lead_id, id);
    assert_eq!(row.employee_id, id);
    assert_eq!(watch(id, id).await.expect("repeat").id, row.id);
    assert_eq!(TeamMember::query().count().await.expect("count"), 1);
    assert_eq!(AuditEvent::query().count().await.expect("count"), 1);
    assert_eq!(team_ids(id).await.expect("team"), vec![id]);

    app.get("/notes")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("total", 1)
        .first("notes", |row| row.equals("employee_id", id).etc());
    app.get("/worklogs")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("scope", "team");

    unwatch(id, id).await.expect("self unwatch");
    assert_eq!(TeamMember::query().count().await.expect("count"), 0);
    app.get("/notes")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("total", 0);
}

#[laravel::test]
async fn scope_semantics_stay_inside_the_leads_team(app: Application) {
    let _ = app;
    let lead = user_with_role("Lead", "lead").await;
    let first = user_with_role("First", "anggota").await;
    let second = user_with_role("Second", "anggota").await;
    let lead_id = lead.id as i64;
    let (first_id, second_id) = (first.id as i64, second.id as i64);

    // An empty team is an explicit empty result, never "all staff".
    assert_eq!(
        visible_employee_ids(&lead, None).await.expect("visible"),
        Some(Vec::<i64>::new())
    );
    assert_eq!(
        visible_employee_ids(&lead, Some("team")).await.expect("visible"),
        Some(Vec::<i64>::new())
    );

    // A member never widens, whatever scope is asked for.
    assert_eq!(
        visible_employee_ids(&first, None).await.expect("visible"),
        Some(vec![first_id])
    );
    assert_eq!(
        visible_employee_ids(&first, Some("all")).await.expect("visible"),
        Some(vec![first_id])
    );

    // Watched out of order, the team still comes back ordered by employee id.
    watch(lead_id, second_id).await.expect("watch second");
    watch(lead_id, first_id).await.expect("watch first");
    let mut expected = vec![first_id, second_id];
    expected.sort_unstable();
    assert_eq!(
        visible_employee_ids(&lead, None).await.expect("visible"),
        Some(expected.clone())
    );
    assert_eq!(
        visible_employee_ids(&lead, Some("team")).await.expect("visible"),
        Some(expected.clone())
    );
    // An unknown scope value stays on the team instead of failing or widening.
    assert_eq!(
        visible_employee_ids(&lead, Some("nonsense")).await.expect("visible"),
        Some(expected)
    );
    // Only scope=all lifts the restriction.
    assert_eq!(visible_employee_ids(&lead, Some("all")).await.expect("visible"), None);
}

#[laravel::test]
async fn a_lead_only_sees_their_team_on_notes_assessments_worklogs_and_beranda(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let mine = user_with_role("Mine", "anggota").await;
    let stranger = user_with_role("Stranger", "anggota").await;
    let (lead_id, mine_id, stranger_id) = (lead.id as i64, mine.id as i64, stranger.id as i64);
    watch(lead_id, mine_id).await.expect("watch");

    note(mine_id, "submitted", "2026-05-10").await;
    note(stranger_id, "submitted", "2026-05-11").await;
    worklog(mine_id, "2026-05-10", "1.00", "needs_check").await;
    worklog(stranger_id, "2026-05-10", "2.00", "needs_check").await;
    assessment(mine_id, PERIOD).await;
    assessment(stranger_id, PERIOD).await;

    // Beranda: the attention card counts only the team by default.
    app.get("/")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Home")
        .equals("scope", "team")
        .equals("team_size", 1)
        .equals("dashboard.attention.submitted_notes", 1)
        .equals("dashboard.attention.needs_check_worklogs", 1);
    app.get("/?scope=all")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("scope", "all")
        .equals("team_size", 1)
        .equals("dashboard.attention.submitted_notes", 2)
        .equals("dashboard.attention.needs_check_worklogs", 2);

    // Notes
    app.get("/notes")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Notes/Index")
        .equals("total", 1)
        .equals("scope", "team")
        .first("notes", |row| row.equals("employee_id", mine_id).etc());
    app.get("/notes?scope=all")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("total", 2)
        .equals("scope", "all");

    // Assessments
    app.get(format!("/assessments?period={PERIOD}"))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Assessments/Index")
        .equals("total", 1)
        .first("assessments", |row| row.equals("employee_id", mine_id).etc());
    app.get(format!("/assessments?period={PERIOD}&scope=all"))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("total", 2);

    // Worklogs
    app.get("/worklogs")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Worklogs/Index")
        .has_count("entries", 1)
        .first("entries", |row| row.equals("employee_id", mine_id).etc());
    app.get("/worklogs?scope=all")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .has_count("entries", 2);
}

#[laravel::test]
async fn a_member_only_ever_sees_their_own_rows_even_with_scope_all(app: Application) {
    let me = user_with_role("Me", "anggota").await;
    let other = user_with_role("Other", "anggota").await;
    let (my_id, other_id) = (me.id as i64, other.id as i64);

    note(my_id, "submitted", "2026-05-10").await;
    note(other_id, "submitted", "2026-05-10").await;
    worklog(my_id, "2026-05-10", "1.00", "sent").await;
    worklog(other_id, "2026-05-10", "2.00", "sent").await;
    assessment(my_id, PERIOD).await;
    assessment(other_id, PERIOD).await;

    app.get("/notes?scope=all")
        .acting_as(&me)
        .await
        .assert_inertia()
        .component("Notes/Index")
        .equals("total", 1)
        .equals("can_manage", false)
        .first("notes", |row| row.equals("employee_id", my_id).etc());
    app.get(format!("/assessments?period={PERIOD}&scope=all"))
        .acting_as(&me)
        .await
        .assert_inertia()
        .component("Assessments/Index")
        .equals("total", 1)
        .first("assessments", |row| row.equals("employee_id", my_id).etc());
    app.get("/worklogs?scope=all")
        .acting_as(&me)
        .await
        .assert_inertia()
        .component("Worklogs/Index")
        .has_count("entries", 1)
        .first("entries", |row| row.equals("employee_id", my_id).etc());
    app.get("/?scope=all")
        .acting_as(&me)
        .await
        .assert_inertia()
        .equals("scope", "team")
        .equals("team_size", 0)
        .equals("dashboard.notes.submitted", 1)
        .missing("dashboard.attention.submitted_notes");
}

#[laravel::test]
async fn an_empty_team_renders_zeros_without_widening(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let member = user_with_role("Member", "anggota").await;
    let member_id = member.id as i64;

    note(member_id, "submitted", "2026-05-10").await;
    worklog(member_id, "2026-05-10", "1.00", "needs_check").await;
    assessment(member_id, PERIOD).await;

    app.get("/")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Home")
        .equals("scope", "team")
        .equals("team_size", 0)
        .equals("dashboard.attention.submitted_notes", 0)
        .equals("dashboard.attention.needs_check_worklogs", 0);
    app.get("/notes")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("total", 0)
        .has_count("notes", 0);
    app.get(format!("/assessments?period={PERIOD}"))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("total", 0)
        .has_count("assessments", 0);
    app.get("/worklogs")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .has_count("entries", 0);
    app.get(format!("/periods?period={PERIOD}"))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Periods/Index")
        .equals("scope", "team")
        .equals("team_size", 0)
        .has_count("summary", 0);
    app.get("/backfill")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Backfill/Index")
        .has_count("employees", 0);

    let csv = app
        .get(format!("/periods/export?period={PERIOD}&format=csv"))
        .acting_as(&lead)
        .await;
    csv.assert_ok();
    assert!(csv_rows(&csv.text()).is_empty(), "no employee rows for an empty team");
}

#[laravel::test]
async fn periods_page_and_export_follow_the_scope_and_record_it(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let mine = user_with_role("Mine", "anggota").await;
    let stranger = user_with_role("Stranger", "anggota").await;
    let (lead_id, mine_id, stranger_id) = (lead.id as i64, mine.id as i64, stranger.id as i64);
    watch(lead_id, mine_id).await.expect("watch");

    worklog(mine_id, "2026-05-10", "2.00", "sent").await;
    worklog(stranger_id, "2026-05-10", "5.00", "sent").await;
    let mine_note = note(mine_id, "verified", "2026-05-10").await;
    let stranger_note = note(stranger_id, "verified", "2026-05-10").await;
    evidence(mine_note.id, mine_id, "https://example.test/mine").await;
    evidence(stranger_note.id, stranger_id, "https://example.test/stranger").await;

    app.get(format!("/periods?period={PERIOD}"))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Periods/Index")
        .equals("scope", "team")
        .equals("team_size", 1)
        .has_count("summary", 1)
        .first("summary", |row| row.equals("employee_id", mine_id).etc());
    app.get(format!("/periods?period={PERIOD}&scope=all"))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("scope", "all")
        .has_count("summary", 3);

    // Default (team) scope: one row, one evidence, and the same bytes on a second call.
    let team_csv = app
        .get(format!("/periods/export?period={PERIOD}&format=csv"))
        .acting_as(&lead)
        .await
        .text();
    let team_csv_again = app
        .get(format!("/periods/export?period={PERIOD}&format=csv"))
        .acting_as(&lead)
        .await
        .text();
    assert_eq!(team_csv, team_csv_again, "team csv is reproducible");
    let rows = csv_rows(&team_csv);
    assert_eq!(rows.len(), 1, "only the watched employee");
    assert_eq!(rows[0][0], mine_id.to_string());
    assert_eq!(rows[0][1], "Mine");
    assert_eq!(rows[0][7], "2.00", "only the team's hours");
    assert!(team_csv.contains("https://example.test/mine"));
    assert!(!team_csv.contains("https://example.test/stranger"));

    let team_json = app
        .get(format!("/periods/export?period={PERIOD}&format=json"))
        .acting_as(&lead)
        .await
        .text();
    let team_json_again = app
        .get(format!("/periods/export?period={PERIOD}&format=json"))
        .acting_as(&lead)
        .await
        .text();
    let mut team_json: serde_json::Value = serde_json::from_str(&team_json).expect("json body");
    let mut team_json_again: serde_json::Value = serde_json::from_str(&team_json_again).expect("json body");
    assert_eq!(team_json["meta"]["scope"], "team");
    assert_eq!(team_json["meta"]["period"], PERIOD);
    assert_eq!(team_json["summary"].as_array().expect("summary").len(), 1);
    assert_eq!(team_json["evidence_index"].as_array().expect("evidence").len(), 1);
    assert_eq!(team_json["evidence_index"][0]["employee_id"], mine_id);
    team_json["meta"].as_object_mut().unwrap().remove("generated_at");
    team_json_again["meta"].as_object_mut().unwrap().remove("generated_at");
    assert_eq!(
        team_json, team_json_again,
        "team json is reproducible apart from generated_at"
    );

    // scope=all: everyone, still reproducible.
    let all_csv = app
        .get(format!("/periods/export?period={PERIOD}&format=csv&scope=all"))
        .acting_as(&lead)
        .await
        .text();
    let all_csv_again = app
        .get(format!("/periods/export?period={PERIOD}&format=csv&scope=all"))
        .acting_as(&lead)
        .await
        .text();
    assert_eq!(all_csv, all_csv_again, "all-staff csv is reproducible");
    assert_eq!(csv_rows(&all_csv).len(), 3, "lead, mine and stranger");
    assert!(all_csv.contains("https://example.test/stranger"));

    let all_json = app
        .get(format!("/periods/export?period={PERIOD}&format=json&scope=all"))
        .acting_as(&lead)
        .await
        .text();
    let all_json: serde_json::Value = serde_json::from_str(&all_json).expect("json body");
    assert_eq!(all_json["meta"]["scope"], "all");
    assert_eq!(all_json["summary"].as_array().expect("summary").len(), 3);
    assert_eq!(all_json["evidence_index"].as_array().expect("evidence").len(), 2);

    let runs = ExportRun::query().order_by(ExportRun::id).get().await.expect("runs");
    let scopes: Vec<Option<&str>> = runs.iter().map(|run| run.scope.as_deref()).collect();
    assert_eq!(
        scopes,
        [
            Some("team"),
            Some("team"),
            Some("team"),
            Some("team"),
            Some("all"),
            Some("all"),
            Some("all")
        ],
        "every download records the scope it covered"
    );
}
