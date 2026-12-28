//! Role & permission matrix page: access rules, listing, and permission sync.

use laravel::testing::prelude::*;
use serde_json::json;
use spatie_permission::HasRoles;

use app::actions::roles::{AppRole, sync_role_permissions, sync_roles_and_permissions};
use app::models::{AuditEvent, User};

async fn user_with_role(name: &str, role: &'static str) -> User {
    sync_roles_and_permissions().await.expect("roles synced");

    let shaped = name.to_string();
    let user = User::factory()
        .taskmgr(&name.to_lowercase())
        .state(move |user, _| user.name(shaped.clone()))
        .create()
        .await
        .expect("user");
    user.assign_role(role).await.expect("role assigned");
    user
}

/// Permission codes in the order `permission_names` returns them.
fn sorted_names(codes: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = codes.iter().map(|code| code.to_string()).collect();
    names.sort();
    names
}

/// Every grant the user ends up with, including the ones inherited from their role.
async fn permission_names(user: &User) -> Vec<String> {
    let mut names: Vec<String> = user
        .get_all_permissions()
        .await
        .expect("permissions")
        .into_iter()
        .map(|permission| permission.name)
        .collect();
    names.sort();
    names
}

#[laravel::test]
async fn guests_and_anggota_cannot_open_or_change_the_matrix(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let member = user_with_role("Member", "anggota").await;

    app.get("/roles").await.assert_redirect_to("/login");
    app.get("/roles").acting_as(&member).await.assert_forbidden();
    app.put("/roles/lead")
        .acting_as(&member)
        .json(json!({ "permissions": ["roles.manage"] }))
        .await
        .assert_forbidden();
}

#[laravel::test]
async fn shared_props_carry_the_permissions_inherited_from_the_role(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let lead = user_with_role("Lead", "lead").await;
    let member = user_with_role("Member", "anggota").await;

    app.get("/")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .contains("can.permissions", "products.manage")
        .contains("can.permissions", "reviews.manage")
        .contains("can.permissions", "roles.manage");

    app.get("/")
        .acting_as(&member)
        .await
        .assert_inertia()
        .contains("can.permissions", "tasks.takeover")
        .satisfies("can.permissions", |perms: Vec<String>| {
            !perms.contains(&"products.manage".to_string()) && !perms.contains(&"roles.manage".to_string())
        });
}

#[laravel::test]
async fn a_lead_sees_every_role_with_its_permission_columns(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let lead = user_with_role("Lead", "lead").await;

    app.get("/roles")
        .acting_as(&lead)
        .await
        .assert_inertia()
        .component("Roles/Index")
        .has_count("roles", 2)
        .has("permissions")
        .equals("roles.0.name", "anggota")
        .equals("roles.1.name", "lead");
}

#[laravel::test]
async fn a_lead_replaces_a_roles_permissions_through_the_page(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let lead = user_with_role("Lead", "lead").await;
    let member = user_with_role("Member", "anggota").await;

    app.put("/roles/anggota")
        .acting_as(&lead)
        .from("/roles")
        .form([
            ("permissions[]", "evidence.verify"),
            ("permissions[]", "tasks.takeover"),
        ])
        .await
        .assert_redirect_back();

    assert_eq!(
        permission_names(&member).await,
        sorted_names(&["evidence.verify", "tasks.takeover"])
    );
    // The Lead role is untouched.
    assert!(permission_names(&lead).await.contains(&"roles.manage".to_string()));

    let audits = AuditEvent::query()
        .filter(AuditEvent::target_type.eq("role"))
        .get()
        .await
        .expect("audit rows");
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0].action, "sync_permissions");
    assert_eq!(audits[0].actor_employee_id, lead.id as i64);
}

#[laravel::test]
async fn an_unknown_permission_is_refused_and_the_role_is_untouched(_app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let lead = user_with_role("Lead", "lead").await;

    let error = sync_role_permissions(lead.id as i64, "anggota", vec!["not.a.permission".to_string()])
        .await
        .expect_err("unknown permission");
    assert!(error.to_string().contains("Izin tidak dikenal"), "{error}");

    let member = user_with_role("Member", "anggota").await;
    assert_eq!(
        permission_names(&member).await,
        sorted_names(AppRole::Anggota.permissions())
    );
}

/// The role seeder gives each role exactly what `AppRole::permissions` declares, so a permission
/// added or removed there fails here first.
#[laravel::test]
async fn seeded_roles_carry_the_app_role_permissions(_app: Application) {
    sync_roles_and_permissions().await.expect("roles seeded");

    for role in [AppRole::Anggota, AppRole::Lead] {
        let user = User::factory()
            .taskmgr(&format!("seed.{}", role.name()))
            .create()
            .await
            .expect("user");
        user.assign_role(role.name()).await.expect("role assigned");

        assert_eq!(
            permission_names(&user).await,
            sorted_names(role.permissions()),
            "role {} seeded permissions",
            role.name()
        );
    }
}

#[laravel::test]
async fn a_lead_cannot_strip_roles_manage_from_their_own_role(_app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let lead = user_with_role("Lead", "lead").await;

    let error = sync_role_permissions(lead.id as i64, "lead", vec!["plans.create".to_string()])
        .await
        .expect_err("self lockout");
    assert!(error.to_string().contains("roles.manage"), "{error}");

    assert!(permission_names(&lead).await.contains(&"roles.manage".to_string()));
}
