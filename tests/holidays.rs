//! Master Holiday: access, one row per date, and its effect on a leave request.

use app::actions::holidays::add_holiday;
use app::actions::leave::{self, HandoverRow, LeaveFields, ProfileFields};
use app::actions::roles::sync_roles_and_permissions;
use app::models::{Holiday, User};
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use serde_json::json;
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

#[laravel::test]
async fn only_leads_manage_holidays(app: Application) {
    let member = user_with_role("Me", "anggota").await;
    app.get("/holidays").acting_as(&member).await.assert_forbidden();
    app.post("/holidays")
        .acting_as(&member)
        .json(json!({ "date": "2026-12-25", "name": "Natal" }))
        .await
        .assert_forbidden();
    assert_eq!(Holiday::query().count().await.unwrap(), 0);
}

#[laravel::test]
async fn a_lead_adds_changes_and_removes_a_holiday(app: Application) {
    let lead = user_with_role("Boss", "lead").await;
    app.post("/holidays")
        .acting_as(&lead)
        .json(json!({ "date": "2026-12-25", "name": "Natal" }))
        .await
        .assert_redirect_to("/holidays?year=2026");
    let holiday = Holiday::query().first().await.unwrap().expect("stored");

    app.put(&format!("/holidays/{}", holiday.id))
        .acting_as(&lead)
        .json(json!({ "date": "2027-01-01", "name": "Tahun Baru" }))
        .await
        .assert_redirect_to("/holidays?year=2027");
    let changed = Holiday::query().first().await.unwrap().expect("kept");
    assert_eq!((changed.date, changed.name.as_str()), (date(2027, 1, 1), "Tahun Baru"));

    app.delete(&format!("/holidays/{}", holiday.id))
        .acting_as(&lead)
        .await
        .assert_redirect_to("/holidays?year=2027");
    assert_eq!(Holiday::query().count().await.unwrap(), 0);
}

#[laravel::test]
async fn a_date_is_listed_once(_app: Application) {
    add_holiday(1, date(2026, 12, 25), "Natal").await.unwrap();
    assert!(add_holiday(1, date(2026, 12, 25), "Lain").await.is_err());
}

#[laravel::test]
async fn leave_skips_holidays_in_the_total_and_the_return_date(_app: Application) {
    let me = user_with_role("Me", "anggota").await;
    let id = me.id as i64;
    leave::save_profile(
        id,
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
        },
    )
    .await
    .unwrap();
    add_holiday(id, date(2026, 12, 30), "Libur kantor").await.unwrap();
    add_holiday(id, date(2027, 1, 1), "Tahun Baru").await.unwrap();

    // Tue 29 .. Thu 31 Dec with Wed off = 2 days; Fri 1 Jan is a holiday, so back on Mon 4 Jan.
    let draft = leave::create_draft(
        id,
        LeaveFields {
            leave_type: "annual".into(),
            leave_type_other: None,
            start_date: date(2026, 12, 29),
            end_date: date(2026, 12, 31),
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
            leave_phone: String::new(),
            handover: vec![HandoverRow {
                description: "Handle bug".into(),
                due_date: date(2026, 12, 28),
            }],
        },
    )
    .await
    .unwrap();
    assert_eq!((draft.total_days, draft.return_date), (2, date(2027, 1, 4)));
}
