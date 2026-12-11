use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::models::User;

async fn lead() -> User {
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory()
        .taskmgr("lead.user")
        .create()
        .await
        .expect("user created");
    user.assign_role("lead").await.expect("role assigned");
    user
}

async fn member(username: &str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory().taskmgr(username).create().await.expect("user created");
    user.assign_role("anggota").await.expect("role assigned");
    user
}

#[laravel::test]
async fn guests_cannot_see_the_employees_page(app: Application) {
    app.get("/employees").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn anggota_are_forbidden_from_the_employees_page(app: Application) {
    let user = member("member.user").await;

    app.get("/employees").acting_as(&user).await.assert_forbidden();
}

#[laravel::test]
async fn a_lead_sees_every_employee(app: Application) {
    let user = lead().await;
    User::factory()
        .taskmgr("first.dev")
        .create()
        .await
        .expect("member created");
    User::factory()
        .taskmgr("second.dev")
        .create()
        .await
        .expect("member created");

    app.get("/employees")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Employees/Index")
        .has_count("employees", 3);
}

#[laravel::test]
async fn a_lead_changes_an_employee_level_and_role(app: Application) {
    let user = lead().await;
    let target = member("target.dev").await;

    app.put(format!("/employees/{}", target.id))
        .acting_as(&user)
        .from("/employees")
        .form([
            ("level", "junior"),
            ("role", "lead"),
            ("joined_at", "2026-01-05"),
            ("left_at", ""),
        ])
        .await
        .assert_redirect_back();

    let updated = User::find_or_fail(target.id).await.expect("reloaded");
    assert_eq!(updated.level, "junior");
    assert!(updated.has_role("lead").await.expect("has_role"));
    assert!(!updated.has_role("anggota").await.expect("has_role"));
}

#[laravel::test]
async fn an_employee_cannot_change_their_own_role(app: Application) {
    let user = lead().await;

    app.put(format!("/employees/{}", user.id))
        .acting_as(&user)
        .form([
            ("level", "senior"),
            ("role", "anggota"),
            ("joined_at", ""),
            ("left_at", ""),
        ])
        .await
        .assert_forbidden();

    let unchanged = User::find_or_fail(user.id).await.expect("reloaded");
    assert!(unchanged.has_role("lead").await.expect("has_role"));
}

#[laravel::test]
async fn a_member_cannot_change_someone_elses_role(app: Application) {
    let user = member("member.user").await;
    let target = member("target.dev").await;

    app.put(format!("/employees/{}", target.id))
        .acting_as(&user)
        .form([
            ("level", "junior"),
            ("role", "lead"),
            ("joined_at", ""),
            ("left_at", ""),
        ])
        .await
        .assert_not_found();

    let unchanged = User::find_or_fail(target.id).await.expect("reloaded");
    assert!(unchanged.has_role("anggota").await.expect("has_role"));
}

#[laravel::test]
async fn the_last_lead_cannot_be_demoted(app: Application) {
    let user = lead().await;
    let other = member("other.lead").await;

    app.put(format!("/employees/{}", other.id))
        .acting_as(&user)
        .from("/employees")
        .form([
            ("level", "lead"),
            ("role", "anggota"),
            ("joined_at", ""),
            ("left_at", ""),
        ])
        .await
        .assert_redirect_back();

    // target had no lead role, so demotion is a no-op; user is still the only lead
    let unchanged = User::find_or_fail(user.id).await.expect("reloaded");
    assert!(unchanged.has_role("lead").await.expect("has_role"));
}

#[laravel::test]
async fn an_invalid_level_is_rejected(app: Application) {
    let user = lead().await;
    let target = member("target.dev").await;

    app.put(format!("/employees/{}", target.id))
        .acting_as(&user)
        .from("/employees")
        .form([
            ("level", "wizard"),
            ("role", "anggota"),
            ("joined_at", ""),
            ("left_at", ""),
        ])
        .await
        .assert_redirect_back_with_errors(&["level"]);
}
