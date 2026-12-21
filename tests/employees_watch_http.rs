//! Watch/unwatch endpoints behind the Karyawan "Pantau" toggle, and the scope props every
//! Lead-facing page hands to the "Tim saya / Semua staff" toggle.

use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::team::{team_ids, watch};
use app::models::{AuditEvent, TeamMember, User};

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

#[laravel::test]
async fn guests_are_sent_to_login_on_watch_and_unwatch(app: Application) {
    app.post("/employees/1/watch").await.assert_redirect_to("/login");
    app.delete("/employees/1/watch").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn a_member_gets_404_and_writes_nothing(app: Application) {
    let member = user_with_role("Member", "anggota").await;
    let other = user_with_role("Other", "anggota").await;

    app.post(format!("/employees/{}/watch", other.id))
        .acting_as(&member)
        .await
        .assert_not_found();
    app.delete(format!("/employees/{}/watch", other.id))
        .acting_as(&member)
        .await
        .assert_not_found();

    assert_eq!(TeamMember::query().count().await.expect("count"), 0);
    assert_eq!(AuditEvent::query().count().await.expect("count"), 0);
}

#[laravel::test]
async fn a_lead_watches_unwatches_and_repeats_are_idempotent(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let staff = user_with_role("Staff", "anggota").await;
    let (lead_id, staff_id) = (lead.id as i64, staff.id as i64);
    let url = format!("/employees/{staff_id}/watch");

    for _ in 0..2 {
        app.post(&url)
            .acting_as(&lead)
            .from("/employees")
            .await
            .assert_redirect_back();
    }
    assert_eq!(team_ids(lead_id).await.expect("team"), vec![staff_id]);
    assert_eq!(TeamMember::query().count().await.expect("count"), 1);

    for _ in 0..2 {
        app.delete(&url)
            .acting_as(&lead)
            .from("/employees")
            .await
            .assert_redirect_back();
    }
    assert!(team_ids(lead_id).await.expect("team").is_empty());

    let audits = AuditEvent::query().order_by(AuditEvent::id).get().await.expect("audit");
    let actions: Vec<&str> = audits.iter().map(|row| row.action.as_str()).collect();
    assert_eq!(actions, ["watch", "unwatch"]);
}

#[laravel::test]
async fn a_lead_can_watch_themselves_idempotently(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let id = lead.id as i64;
    let url = format!("/employees/{id}/watch");

    for _ in 0..2 {
        app.post(&url)
            .acting_as(&lead)
            .from("/employees")
            .await
            .assert_redirect_back();
    }
    assert_eq!(team_ids(id).await.expect("team"), vec![id]);
    assert_eq!(TeamMember::query().count().await.expect("count"), 1);
    assert_eq!(AuditEvent::query().count().await.expect("count"), 1);

    app.delete(&url)
        .acting_as(&lead)
        .from("/employees")
        .await
        .assert_redirect_back();
    assert!(team_ids(id).await.expect("team").is_empty());
}

#[laravel::test]
async fn employees_index_exposes_watching_and_team_size(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let watched = user_with_role("Watched", "anggota").await;
    let _other = user_with_role("Other", "anggota").await;
    watch(lead.id as i64, watched.id as i64).await.expect("watched");

    app.get("/employees")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Employees/Index")
        .equals("team_size", 1)
        .has_count("employees", 3)
        .equals("employees.0.name", "Lead")
        .equals("employees.0.watching", false)
        .equals("employees.1.name", "Other")
        .equals("employees.1.watching", false)
        .equals("employees.2.name", "Watched")
        .equals("employees.2.watching", true);
}

#[laravel::test]
async fn lead_pages_expose_the_resolved_scope_and_team_size(app: Application) {
    let lead = user_with_role("Lead", "lead").await;
    let staff = user_with_role("Staff", "anggota").await;
    watch(lead.id as i64, staff.id as i64).await.expect("watched");

    for (url, component) in [
        ("/", "Home"),
        ("/notes", "Notes/Index"),
        ("/assessments", "Assessments/Index"),
        ("/worklogs", "Worklogs/Index"),
        ("/backfill", "Backfill/Index"),
        ("/periods?period=2026-05", "Periods/Index"),
    ] {
        app.get(url)
            .acting_as(&lead)
            .await
            .assert_inertia()
            .component(component)
            .equals("scope", "team")
            .equals("team_size", 1);
    }

    app.get("/notes?scope=all")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .equals("scope", "all")
        .equals("team_size", 1);
}
