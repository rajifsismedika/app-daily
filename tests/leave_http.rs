//! Cuti: reusable profile, draft validation, supervisor auto-fill and access rules.

use app::actions::leave::{self, HandoverRow, LeaveFields, ProfileFields, next_working_day, working_days};
use app::actions::roles::sync_roles_and_permissions;
use app::models::{LeaveRequest, TeamMember, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use spatie_permission::HasRoles;

async fn user_with_role(name: &str, role: &'static str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory()
        .taskmgr(&name.to_lowercase())
        .create()
        .await
        .expect("user");
    user.assign_role(role).await.expect("role assigned");
    user
}

fn profile() -> ProfileFields {
    ProfileFields {
        full_name: "Iqbal".into(),
        gender: "male".into(),
        nip: "SM1".into(),
        birth_place: "Jakarta".into(),
        birth_date: date(1995, 1, 1),
        address: "Jl. A".into(),
        phone: "081".into(),
        office_phone: None,
        office_email: "iqbal@example.test".into(),
        department_code: "it_dev".into(),
        position_code: "senior_staff".into(),
    }
}

fn fields() -> LeaveFields {
    LeaveFields {
        leave_type: "annual".into(),
        leave_type_other: None,
        // Mon 2026-12-28 .. Tue 2026-12-29
        start_date: date(2026, 12, 28),
        end_date: date(2026, 12, 29),
        return_date: None,
        replacement_name: "Hanif".into(),
        replacement_email: "hanif@example.test".into(),
        replacement_department_code: "it_dev".into(),
        replacement_position_code: "staff".into(),
        office_location: "head_office".into(),
        supervisor_name: "Rajif".into(),
        supervisor_email: "rajif@example.test".into(),
        notes: "Liburan".into(),
        destination: "Bali".into(),
        leave_phone: "081".into(),
        handover: vec![HandoverRow {
            description: "Handle bug".into(),
            due_date: date(2026, 12, 28),
        }],
    }
}

#[test]
fn working_days_skip_weekends() {
    // Fri .. Mon = 2 working days; Sat..Sun = 0.
    assert_eq!(working_days(date(2026, 12, 25), date(2026, 12, 28)), 2);
    assert_eq!(working_days(date(2026, 12, 26), date(2026, 12, 27)), 0);
    assert_eq!(next_working_day(date(2026, 12, 25)), date(2026, 12, 28));
}

#[laravel::test]
async fn profile_is_created_once_then_updated(_app: Application) {
    let me = user_with_role("Me", "anggota").await;
    let id = me.id as i64;
    assert!(leave::profile_for(id).await.unwrap().is_none());

    leave::save_profile(id, profile()).await.unwrap();
    let mut changed = profile();
    changed.nip = "SM2".into();
    leave::save_profile(id, changed).await.unwrap();

    assert_eq!(leave::profile_for(id).await.unwrap().unwrap().nip, "SM2");
}

#[laravel::test]
async fn draft_needs_profile_and_uses_team_lead_as_supervisor(_app: Application) {
    let lead = user_with_role("Boss", "lead").await;
    let me = user_with_role("Me", "anggota").await;
    let id = me.id as i64;
    create!(TeamMember {
        lead_id: lead.id as i64,
        employee_id: id
    })
    .await
    .unwrap();

    assert!(leave::create_draft(id, fields()).await.is_err(), "no profile yet");

    leave::save_profile(id, profile()).await.unwrap();
    let draft = leave::create_draft(id, fields()).await.unwrap();
    assert_eq!(draft.supervisor_name, "Rajif", "typed value is kept");

    let mut blank = fields();
    blank.supervisor_name = String::new();
    blank.supervisor_email = String::new();
    let draft = leave::create_draft(id, blank).await.unwrap();
    assert_eq!(
        (draft.supervisor_name, draft.supervisor_email),
        (lead.name.clone(), lead.email.clone()),
        "blank falls back to Lead"
    );
    assert_eq!(leave::supervisor_for(id).await.unwrap().unwrap().id, lead.id);
    assert_eq!(draft.total_days, 2);
    assert_eq!(draft.return_date, date(2026, 12, 30));
    assert_eq!(leave::handover_rows(draft.id).await.unwrap().len(), 1);
}

#[laravel::test]
async fn notes_and_destination_are_required_but_phone_is_not(_app: Application) {
    let me = user_with_role("Me", "anggota").await;
    let id = me.id as i64;
    leave::save_profile(id, profile()).await.unwrap();

    let mut f = fields();
    f.notes = " ".into();
    assert!(leave::create_draft(id, f).await.is_err(), "notes required");

    let mut f = fields();
    f.destination = String::new();
    assert!(leave::create_draft(id, f).await.is_err(), "destination required");

    let mut f = fields();
    f.leave_phone = String::new();
    assert!(leave::create_draft(id, f).await.is_ok(), "phone optional");
}

#[laravel::test]
async fn bad_input_is_rejected(_app: Application) {
    let me = user_with_role("Me", "anggota").await;
    let id = me.id as i64;
    leave::save_profile(id, profile()).await.unwrap();

    let mut f = fields();
    f.end_date = date(2026, 12, 27);
    assert!(leave::create_draft(id, f).await.is_err(), "end before start");

    let mut f = fields();
    f.replacement_email = "IQBAL@example.test".into();
    assert!(leave::create_draft(id, f).await.is_err(), "self replacement");

    let mut f = fields();
    f.handover.clear();
    assert!(leave::create_draft(id, f).await.is_err(), "no Form PTK rows");

    let mut f = fields();
    f.leave_type = "other".into();
    assert!(leave::create_draft(id, f).await.is_err(), "other needs text");
}

#[laravel::test]
async fn only_owner_or_lead_sees_a_request_and_sent_drafts_are_locked(app: Application) {
    let lead = user_with_role("Boss", "lead").await;
    let me = user_with_role("Me", "anggota").await;
    let other = user_with_role("Other", "anggota").await;
    leave::save_profile(me.id as i64, profile()).await.unwrap();
    let draft = leave::create_draft(me.id as i64, fields()).await.unwrap();
    let url = format!("/leave/{}", draft.id);

    app.get(&url).acting_as(&me).await.assert_ok();
    app.get(&url).acting_as(&lead).await.assert_ok();
    app.get(&url).acting_as(&other).await.assert_not_found();

    let mut sent = LeaveRequest::find(draft.id).await.unwrap().unwrap();
    laravel::model::update! { sent { status: "pending_signature".to_string() } }
        .await
        .unwrap();
    app.get(format!("{url}/edit")).acting_as(&me).await.assert_forbidden();
}

#[laravel::test]
async fn supervisor_and_replacement_are_free_text(_app: Application) {
    let me = user_with_role("Me", "anggota").await;
    let id = me.id as i64;
    leave::save_profile(id, profile()).await.unwrap();

    let mut f = fields();
    f.supervisor_name = "Siapa Saja".into();
    assert_eq!(leave::create_draft(id, f).await.unwrap().supervisor_name, "Siapa Saja");

    let mut f = fields();
    f.supervisor_email = "bukan-email".into();
    assert!(leave::create_draft(id, f).await.is_err(), "bad supervisor email");

    let mut f = fields();
    f.replacement_name = " ".into();
    assert!(leave::create_draft(id, f).await.is_err(), "empty replacement name");
}

#[laravel::test]
async fn saved_supervisor_prefills_later_requests(app: Application) {
    let lead = user_with_role("Boss", "lead").await;
    let me = user_with_role("Me", "anggota").await;
    let id = me.id as i64;
    create!(TeamMember {
        lead_id: lead.id as i64,
        employee_id: id
    })
    .await
    .unwrap();
    leave::save_profile(id, profile()).await.unwrap();
    let old = leave::create_draft(id, fields()).await.unwrap();

    app.put("/leave/profile/supervisor")
        .acting_as(&me)
        .json(serde_json::json!({ "supervisor_name": "Sari", "supervisor_email": "sari@example.test" }))
        .await;
    assert_eq!(leave::profile_for(id).await.unwrap().unwrap().supervisor_name, "Sari");

    let mut blank = fields();
    blank.supervisor_name = String::new();
    blank.supervisor_email = String::new();
    let draft = leave::create_draft(id, blank).await.unwrap();
    assert_eq!(draft.supervisor_email, "sari@example.test");
    let old = LeaveRequest::find(old.id).await.unwrap().unwrap();
    assert_eq!(old.supervisor_name, "Rajif", "existing request is untouched");

    leave::save_profile(id, profile()).await.unwrap();
    assert_eq!(
        leave::profile_for(id).await.unwrap().unwrap().supervisor_name,
        "Sari",
        "profile save keeps it"
    );
}

#[laravel::test]
async fn supervisor_needs_a_profile_and_a_valid_email(_app: Application) {
    let me = user_with_role("Me", "anggota").await;
    let id = me.id as i64;
    let save = |email: &str| leave::save_supervisor(id, "Sari".into(), email.into());
    assert!(save("sari@example.test").await.is_err(), "no profile yet");
    leave::save_profile(id, profile()).await.unwrap();
    assert!(save("bukan-email").await.is_err(), "bad email");
}
