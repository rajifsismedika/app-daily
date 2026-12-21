//! Notes detail page: Inertia props shape, access rules and evidence management.

use laravel::model::create;
use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::notes::{create_note, submit_note};
use app::actions::roles::sync_roles_and_permissions;
use app::models::{Evidence, User};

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

async fn draft(owner: &User) -> i64 {
    create_note(
        owner.id as i64,
        "sharing".to_string(),
        "Sharing rutin".to_string(),
        "Detail".to_string(),
        None,
    )
    .await
    .expect("note")
    .id
}

fn evidence_form(kind: &str, path: &str) -> Vec<(String, String)> {
    vec![
        ("note_id".to_string(), String::new()),
        ("kind".to_string(), kind.to_string()),
        ("path_or_url".to_string(), path.to_string()),
        ("label".to_string(), "Slide".to_string()),
    ]
}

fn with_note(mut form: Vec<(String, String)>, id: i64) -> Vec<(String, String)> {
    form[0].1 = id.to_string();
    form
}

#[laravel::test]
async fn the_owner_sees_names_evidences_and_audit_events(app: Application) {
    let owner = user_with_role("Owner", "anggota").await;
    let id = draft(&owner).await;
    create!(Evidence {
        note_id: id,
        kind: "link".to_string(),
        path_or_url: "https://example.test/a".to_string(),
        label: None::<String>,
        uploaded_by_employee_id: owner.id as i64,
    })
    .await
    .expect("evidence");

    app.get(format!("/notes/{id}"))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("note.id", id)
        .equals("note.employee_name", "Owner")
        .equals("note.reviewed_by_name", serde_json::Value::Null)
        .equals("note.backfilled_by_name", serde_json::Value::Null)
        .has_count("evidences", 1)
        .equals("evidences.0.uploaded_by_name", "Owner")
        .has_count("audit_events", 1)
        .equals("audit_events.0.actor_name", "Owner")
        .equals("audit_events.0.action", "create")
        .equals("can_submit", true)
        .equals("can_edit_evidence", true)
        .equals("can_verify", false);

    submit_note(id, owner.id as i64).await.expect("submitted");

    app.get(format!("/notes/{id}"))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("audit_events", 2)
        .equals("audit_events.1.action", "submit")
        .equals("can_submit", false)
        .equals("can_edit_evidence", false);
}

#[laravel::test]
async fn a_lead_can_open_another_employees_note_and_verify_it(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let member = user_with_role("Member", "anggota").await;
    let id = draft(&member).await;
    submit_note(id, member.id as i64).await.expect("submitted");

    app.get(format!("/notes/{id}"))
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("note.employee_name", "Member")
        .equals("can_verify", true)
        .equals("can_edit_evidence", false);
}

#[laravel::test]
async fn an_unrelated_member_gets_not_found_and_a_guest_is_sent_to_login(app: Application) {
    let owner = user_with_role("Owner", "anggota").await;
    let stranger = user_with_role("Stranger", "anggota").await;
    let id = draft(&owner).await;

    app.get(format!("/notes/{id}"))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    app.get(format!("/notes/{id}")).await.assert_redirect_to("/login");
}

#[laravel::test]
async fn an_unknown_note_is_not_found(app: Application) {
    let owner = user_with_role("Owner", "anggota").await;

    app.get("/notes/9999").acting_as(&owner).await.assert_not_found();
}

#[laravel::test]
async fn the_owner_adds_and_deletes_evidence_while_the_note_is_draft(app: Application) {
    let owner = user_with_role("Owner", "anggota").await;
    let id = draft(&owner).await;

    app.post(format!("/notes/{id}/evidences"))
        .acting_as(&owner)
        .from(&format!("/notes/{id}"))
        .form(with_note(evidence_form("link", "https://example.test/slide"), id))
        .await
        .assert_redirect_to(format!("/notes/{id}"));

    let rows = Evidence::query().get().await.expect("rows");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].note_id, id);
    assert_eq!(rows[0].uploaded_by_employee_id, owner.id as i64);

    app.get(format!("/notes/{id}"))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("evidences", 1)
        .equals("evidences.0.path_or_url", "https://example.test/slide")
        .equals("evidences.0.uploaded_by_name", "Owner");

    app.delete(format!("/notes/{id}/evidences/{}", rows[0].id))
        .acting_as(&owner)
        .from(&format!("/notes/{id}"))
        .await
        .assert_redirect_back();
    assert_eq!(Evidence::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn evidence_is_refused_for_others_invalid_input_and_locked_notes(app: Application) {
    let owner = user_with_role("Owner", "anggota").await;
    let lead = user_with_role("Lead", "lead").await;
    let id = draft(&owner).await;
    let url = format!("/notes/{id}/evidences");

    app.post(&url)
        .form(with_note(evidence_form("link", "https://x.test"), id))
        .await
        .assert_redirect_to("/login");
    app.post(&url)
        .acting_as(&lead)
        .form(with_note(evidence_form("link", "https://x.test"), id))
        .await
        .assert_not_found();
    app.post(&url)
        .acting_as(&owner)
        .from(&format!("/notes/{id}"))
        .form(with_note(evidence_form("link", "  "), id))
        .await
        .assert_redirect_back_with_errors(&["path_or_url"]);

    submit_note(id, owner.id as i64).await.expect("submitted");
    app.post(&url)
        .acting_as(&owner)
        .form(with_note(evidence_form("link", "https://x.test"), id))
        .await
        .assert_forbidden();
    assert_eq!(Evidence::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn the_index_rows_carry_employee_names_and_a_lead_gets_the_employee_options(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let member = user_with_role("Member", "anggota").await;
    draft(&member).await;

    // Empty filter values are what the page sends for "all"; they must not filter anything out.
    app.get("/notes?scope=all&status=&kind=&employee_id=0")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("total", 1)
        .first("notes", |row| row.equals("employee_name", "Member").etc())
        .has_count("employees", 2);
}
