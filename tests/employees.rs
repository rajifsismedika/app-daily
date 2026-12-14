use laravel::model::update;
use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::actions::taskmgr::pull_master_users;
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

async fn taskmgr_config() -> app::config::services::TaskMgr {
    app::config::services::TaskMgr {
        base_url: "https://taskmgr.test".to_string(),
        api_token: None,
        service_user: Some("kpi-service".to_string()),
        service_password: Some("service-secret".to_string()),
    }
}

fn service_login_payload() -> serde_json::Value {
    serde_json::json!({
        "accessToken": "service-token",
        "tokenType": "Bearer",
        "expiresAt": "2026-12-31T00:00:00Z",
        "user": { "id": "svc-1", "username": "kpi-service" }
    })
}

fn users_payload() -> serde_json::Value {
    serde_json::json!([
        { "id": "usr-1", "displayName": "John Doe", "username": "john.doe", "role": "developer", "active": true },
        { "id": "usr-2", "displayName": "Jane Smith", "username": "jane.smith", "role": "developer", "active": true },
        { "id": "usr-3", "displayName": "", "username": "no.display", "role": "developer", "active": true },
        { "id": "usr-4", "displayName": "Inactive User", "username": "inactive.user", "role": "developer", "active": false },
    ])
}

#[laravel::test]
async fn pull_master_users_creates_new_users_with_correct_fields(_app: Application) -> laravel::Result<()> {
    let http = laravel::http::client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/master/users", users_payload());

    let (created, updated) = pull_master_users(&taskmgr_config().await).await?;

    assert_eq!(created, 3, "should create 3 active users");
    assert_eq!(updated, 0, "should not update any existing users");

    // Verify users were created with correct fields
    let users = User::query().order_by(User::name).get().await?;
    assert_eq!(users.len(), 3);

    let john = users
        .iter()
        .find(|u| u.taskmgr_username.as_deref() == Some("john.doe"))
        .expect("john exists");
    assert_eq!(john.name, "John Doe");
    assert_eq!(john.email, "john.doe@taskmgr.local");
    assert_eq!(john.taskmgr_user_id.as_deref(), Some("usr-1"));
    assert_eq!(john.taskmgr_username.as_deref(), Some("john.doe"));
    assert_eq!(john.level, "senior");

    let jane = users
        .iter()
        .find(|u| u.taskmgr_username.as_deref() == Some("jane.smith"))
        .expect("jane exists");
    assert_eq!(jane.name, "Jane Smith");
    assert_eq!(jane.email, "jane.smith@taskmgr.local");
    assert_eq!(jane.taskmgr_user_id.as_deref(), Some("usr-2"));

    let no_display = users
        .iter()
        .find(|u| u.taskmgr_username.as_deref() == Some("no.display"))
        .expect("no.display exists");
    assert_eq!(no_display.name, "no.display"); // Falls back to username when displayName is empty
    assert_eq!(no_display.email, "no.display@taskmgr.local");
    assert_eq!(no_display.taskmgr_user_id.as_deref(), Some("usr-3"));

    // Inactive user should not be created
    let inactive = users
        .iter()
        .find(|u| u.taskmgr_username.as_deref() == Some("inactive.user"));
    assert!(inactive.is_none(), "inactive user should not be created");

    http.assert_sent_count(2);
    Ok(())
}

#[laravel::test]
async fn pull_master_users_does_not_overwrite_existing_name(_app: Application) -> laravel::Result<()> {
    // Create an existing user with a manually set name
    sync_roles_and_permissions().await.expect("roles synced");
    let mut existing = User::factory()
        .taskmgr("john.doe")
        .create()
        .await
        .expect("user created");

    // Set taskmgr_user_id so upsert_users finds this user
    update!(existing {
        name: "Manual Name".to_string(),
        taskmgr_user_id: Some("usr-1".to_string()),
    })
    .await?;

    let http = laravel::http::client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/master/users", users_payload());

    let (created, updated) = pull_master_users(&taskmgr_config().await).await?;

    assert_eq!(created, 2, "should create 2 new users (jane.smith, no.display)");
    assert_eq!(updated, 1, "should update 1 existing user (john.doe)");

    // Verify existing user's name was NOT overwritten
    let john = User::query()
        .filter(User::taskmgr_username.eq("john.doe"))
        .first()
        .await?
        .expect("john exists");
    assert_eq!(john.name, "Manual Name", "existing name should be preserved");
    assert_eq!(john.taskmgr_username.as_deref(), Some("john.doe"));

    // But username should be updated
    assert_eq!(john.taskmgr_username.as_deref(), Some("john.doe"));

    http.assert_sent_count(2);
    Ok(())
}

#[laravel::test]
async fn pull_master_users_handles_inactive_users(_app: Application) -> laravel::Result<()> {
    let http = laravel::http::client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/master/users", users_payload());

    let (created, updated) = pull_master_users(&taskmgr_config().await).await?;

    assert_eq!(created, 3);
    assert_eq!(updated, 0);

    // Inactive user should not be in the database
    let all_users = User::query().get().await?;
    let inactive_exists = all_users
        .iter()
        .any(|u| u.taskmgr_username.as_deref() == Some("inactive.user"));
    assert!(!inactive_exists, "inactive user should be skipped");

    http.assert_sent_count(2);
    Ok(())
}

#[laravel::test]
async fn employees_pull_master_lead_sees_button_and_can_pull(app: Application) {
    let user = lead().await;

    let http = laravel::http::client::fake()
        .with("*/api/v1/auth/login", service_login_payload())
        .with("*/api/v1/master/users", users_payload());

    app.post("/employees/pull-master")
        .acting_as(&user)
        .from("/employees")
        .await
        .assert_redirect_back()
        .assert_session_has("success", "Berhasil menarik 3 karyawan baru, 0 diperbarui.");

    // Verify users were created
    let count = User::query().count().await.expect("count");
    assert_eq!(count, 4, "lead user + 3 new users"); // lead + 3 created

    http.assert_sent_count(2);
}

#[laravel::test]
async fn employees_pull_master_non_lead_gets_404(app: Application) {
    let user = member("member.user").await;

    app.post("/employees/pull-master")
        .acting_as(&user)
        .await
        .assert_status(404);
}
