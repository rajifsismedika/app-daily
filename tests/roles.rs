use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::models::User;

#[laravel::test]
async fn users_role_promotes_a_member_to_lead(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory().taskmgr("rajif").create().await.expect("user created");
    user.assign_role("anggota").await.expect("role assigned");

    app.command_args(["users:role", "rajif", "lead"])
        .await
        .assert_successful();

    let promoted = User::find_or_fail(user.id).await.expect("reloaded");
    assert!(promoted.has_role("lead").await.expect("has_role"));
    assert!(!promoted.has_role("anggota").await.expect("has_role"));
}

#[laravel::test]
async fn users_role_rejects_an_unknown_username(app: Application) {
    app.command_args(["users:role", "nobody", "lead"])
        .await
        .assert_failed()
        .assert_error_output_contains("tidak ditemukan");
}

#[laravel::test]
async fn users_role_rejects_an_unknown_role(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    User::factory().taskmgr("rajif").create().await.expect("user created");

    app.command_args(["users:role", "rajif", "superadmin"])
        .await
        .assert_failed()
        .assert_error_output_contains("anggota");
}

#[laravel::test]
async fn users_role_will_not_demote_the_last_lead(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory().taskmgr("rajif").create().await.expect("user created");
    user.assign_role("lead").await.expect("role assigned");

    app.command_args(["users:role", "rajif", "anggota"])
        .await
        .assert_failed()
        .assert_error_output_contains("Lead terakhir");

    let unchanged = User::find_or_fail(user.id).await.expect("reloaded");
    assert!(unchanged.has_role("lead").await.expect("has_role"));
}

#[laravel::test]
async fn only_lead_holds_plans_create_after_the_sync(app: Application) {
    app.command_args(["roles:sync"]).await.assert_successful();

    let member = User::factory()
        .taskmgr("member.user")
        .create()
        .await
        .expect("user created");
    member.assign_role("anggota").await.expect("role assigned");
    let allowed = member
        .can(spatie_permission::permission_to("plans.create"), ())
        .await
        .expect("permission checked");
    assert!(!allowed, "anggota should NOT hold plans.create");

    let lead = User::factory()
        .taskmgr("lead.user")
        .create()
        .await
        .expect("user created");
    lead.assign_role("lead").await.expect("role assigned");
    let allowed = lead
        .can(spatie_permission::permission_to("plans.create"), ())
        .await
        .expect("permission checked");
    assert!(allowed, "lead should hold plans.create");
}

#[laravel::test]
async fn every_role_holds_tasks_takeover_after_the_sync(app: Application) {
    app.command_args(["roles:sync"]).await.assert_successful();

    for (username, role, expected) in [("member.user", "anggota", true), ("lead.user", "lead", true)] {
        let user = User::factory().taskmgr(username).create().await.expect("user created");
        user.assign_role(role).await.expect("role assigned");

        let allowed = user
            .can(spatie_permission::permission_to("tasks.takeover"), ())
            .await
            .expect("permission checked");
        assert_eq!(allowed, expected, "{role} holds tasks.takeover");
    }
}

#[laravel::test]
async fn only_leads_hold_tasks_assign_after_the_sync(app: Application) {
    app.command_args(["roles:sync"]).await.assert_successful();

    for (username, role, expected) in [("member.user", "anggota", false), ("lead.user", "lead", true)] {
        let user = User::factory().taskmgr(username).create().await.expect("user created");
        user.assign_role(role).await.expect("role assigned");

        let allowed = user
            .can(spatie_permission::permission_to("tasks.assign"), ())
            .await
            .expect("permission checked");
        assert_eq!(allowed, expected, "{role} holds tasks.assign");
    }
}
