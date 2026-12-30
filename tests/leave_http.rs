//! Cuti: reusable profile, draft validation, supervisor auto-fill and access rules.

use app::actions::leave::{self, HandoverRow, LeaveFields, ProfileFields, next_working_day, working_days};
use app::actions::roles::sync_roles_and_permissions;
use app::models::{LeaveRequest, TeamMember, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use spatie_permission::HasRoles;
use std::collections::HashSet;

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
        total_days: None,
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
    let none = HashSet::new();
    assert_eq!(working_days(date(2026, 12, 25), date(2026, 12, 28), &none), 2);
    assert_eq!(working_days(date(2026, 12, 26), date(2026, 12, 27), &none), 0);
    assert_eq!(next_working_day(date(2026, 12, 25), &none), date(2026, 12, 28));

    let holidays = HashSet::from([date(2026, 12, 25), date(2026, 12, 28)]);
    assert_eq!(working_days(date(2026, 12, 24), date(2026, 12, 29), &holidays), 2);
    assert_eq!(next_working_day(date(2026, 12, 24), &holidays), date(2026, 12, 29));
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

    let mut lead_profile = profile();
    lead_profile.full_name = "Rajif Lead".into();
    lead_profile.office_email = "lead@example.test".into();
    leave::save_profile(lead.id as i64, lead_profile).await.unwrap();
    let mut blank = fields();
    blank.supervisor_name = String::new();
    blank.supervisor_email = String::new();
    let draft = leave::create_draft(id, blank).await.unwrap();
    assert_eq!(
        (draft.supervisor_name, draft.supervisor_email),
        ("Rajif Lead".to_string(), "lead@example.test".to_string()),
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

#[laravel::test]
async fn one_sheet_saves_profile_supervisor_and_draft(app: Application) {
    let lead = user_with_role("Boss", "lead").await;
    let me = user_with_role("Me", "anggota").await;
    let id = me.id as i64;
    create!(TeamMember {
        lead_id: lead.id as i64,
        employee_id: id
    })
    .await
    .unwrap();
    let mut lead_profile = profile();
    lead_profile.full_name = "Rajif Lead".into();
    lead_profile.office_email = "lead@example.test".into();
    leave::save_profile(lead.id as i64, lead_profile).await.unwrap();
    let sheet = |supervisor: &str, email: &str| {
        serde_json::json!({
            "leave_type": "annual", "leave_type_other": null,
            "start_date": "2026-12-28", "end_date": "2026-12-29", "return_date": "2026-12-30",
            "replacement_name": "Hanif", "replacement_email": "hanif@example.test",
            "replacement_department_code": "it_dev", "replacement_position_code": "staff",
            "office_location": "head_office", "supervisor_name": supervisor, "supervisor_email": email,
            "notes": "Liburan", "destination": "Bali",
            "handover_tasks": [{ "description": "Handle bug", "due_date": "2026-12-28" }],
            "profile": {
                "full_name": "Iqbal", "gender": "male", "nip": "SM1", "birth_place": "Jakarta",
                "birth_date": "1995-01-01", "address": "Jl. A", "phone": "081", "office_phone": "",
                "office_email": "iqbal@example.test", "department_code": "it_dev", "position_code": "staff"
            }
        })
    };

    app.post("/leave")
        .acting_as(&me)
        .json(sheet("Rajif Lead", "lead@example.test"))
        .await
        .assert_redirect();
    let saved = leave::profile_for(id).await.unwrap().unwrap();
    assert_eq!(saved.nip, "SM1");
    assert_eq!(saved.supervisor_name, "", "the Lead is not pinned");

    let draft = LeaveRequest::query()
        .filter(LeaveRequest::employee_id.eq(id))
        .first()
        .await
        .unwrap()
        .unwrap();
    app.put(format!("/leave/{}", draft.id))
        .acting_as(&me)
        .json(sheet("Sari", "sari@example.test"))
        .await
        .assert_redirect();
    let saved = leave::profile_for(id).await.unwrap().unwrap();
    assert_eq!(saved.supervisor_name, "Sari", "a typed supervisor is remembered");
}

#[laravel::test]
async fn a_lead_without_a_profile_gives_no_placeholder_email(_app: Application) {
    let mut lead = user_with_role("Boss", "lead").await;
    laravel::model::update! { lead { email: "boss@taskmgr.local".to_string() } }
        .await
        .unwrap();
    let me = user_with_role("Me", "anggota").await;
    create!(TeamMember {
        lead_id: lead.id as i64,
        employee_id: me.id as i64
    })
    .await
    .unwrap();
    let default = leave::default_supervisor(me.id as i64).await.unwrap();
    assert_eq!(default, Some((lead.name.clone(), String::new())));
}

#[laravel::test]
async fn total_days_can_be_lowered_for_a_holiday(_app: Application) {
    let me = user_with_role("Me", "anggota").await;
    let id = me.id as i64;
    leave::save_profile(id, profile()).await.unwrap();

    let mut f = fields();
    f.total_days = Some(1);
    assert_eq!(leave::create_draft(id, f).await.unwrap().total_days, 1);

    for bad in [0, 3] {
        let mut f = fields();
        f.total_days = Some(bad);
        assert!(leave::create_draft(id, f).await.is_err(), "{bad} days in a 2-day range");
    }
}

#[laravel::test]
async fn without_a_team_the_only_lead_is_the_supervisor(_app: Application) {
    let me = user_with_role("Me", "anggota").await;
    let id = me.id as i64;
    assert!(leave::supervisor_for(id).await.unwrap().is_none(), "no Lead yet");

    let lead = user_with_role("Boss", "lead").await;
    let lead_id = lead.id as i64;
    assert_eq!(leave::supervisor_for(id).await.unwrap().unwrap().id, lead.id);
    assert!(leave::supervisor_for(lead_id).await.unwrap().is_none(), "not their own");

    let _ = user_with_role("Second", "lead").await;
    assert!(leave::supervisor_for(id).await.unwrap().is_none(), "two Leads: no guess");
}

#[laravel::test]
async fn the_leads_profile_replaces_a_copy_saved_under_their_account_name(_app: Application) {
    let me = user_with_role("Me", "anggota").await;
    let lead = user_with_role("Boss", "lead").await;
    let id = me.id as i64;
    leave::save_profile(id, profile()).await.unwrap();
    leave::remember_supervisor(id, &lead.name, "old@example.test")
        .await
        .unwrap();
    let email = async || leave::default_supervisor(id).await.unwrap().unwrap().1;
    assert_eq!(email().await, "old@example.test", "kept until the Lead has a profile");

    let mut lead_profile = profile();
    lead_profile.office_email = "lead@example.test".into();
    leave::save_profile(lead.id as i64, lead_profile).await.unwrap();
    assert_eq!(email().await, "lead@example.test");
}
