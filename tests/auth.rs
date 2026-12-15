use laravel::http::client;
use laravel::testing::prelude::*;

use app::models::User;

fn taskmgr_login_response() -> serde_json::Value {
    json!({
        "accessToken": "token-abc",
        "tokenType": "Bearer",
        "expiresAt": "2026-12-31T00:00:00Z",
        "user": { "id": "u-1", "username": "rajif" },
        "permissions": {}
    })
}

#[laravel::test]
async fn guests_are_sent_to_the_login_page(app: Application) {
    app.get("/").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn the_login_page_renders(app: Application) {
    app.get("/login").await.assert_ok();
}

#[laravel::test]
async fn a_taskmgr_login_creates_the_local_user_and_redirects_home(app: Application) {
    let http = client::fake()
        .with("*/api/v1/auth/login", taskmgr_login_response())
        .with("*/auth/login", 401);

    app.post("/login")
        .from("/login")
        .form([("username", "rajif"), ("password", "secret")])
        .await
        .assert_redirect_to("/");

    http.assert_sent_count(2);

    let user = User::first_where(User::taskmgr_username.eq("rajif"))
        .await
        .expect("query works")
        .expect("user is created");

    assert_eq!(user.taskmgr_user_id.as_deref(), Some("u-1"));
}

#[laravel::test]
async fn wrong_credentials_keep_the_guest_out(app: Application) {
    let _http = client::fake().with("*/api/v1/auth/login", 401);

    app.post("/login")
        .from("/login")
        .form([("username", "rajif"), ("password", "wrong")])
        .await
        .assert_redirect_to("/login");

    assert!(
        User::first_where(User::taskmgr_username.eq("rajif"))
            .await
            .expect("query works")
            .is_none()
    );
}

#[laravel::test]
async fn taskmgr_outage_falls_back_to_the_stored_password(app: Application) {
    let user = User::factory().taskmgr("rajif").create().await.expect("user created");

    app::actions::taskmgr::store_fallback(user.id, "secret")
        .await
        .expect("fallback stored");

    let _http = client::fake().with("*/api/v1/auth/login", client::failed_connection());

    app.post("/login")
        .from("/login")
        .form([("username", "rajif"), ("password", "secret")])
        .await
        .assert_redirect_to("/");
}

#[laravel::test]
async fn a_member_who_left_the_team_cannot_log_in(app: Application) {
    let mut user = User::factory()
        .taskmgr("former.dev")
        .create()
        .await
        .expect("user created");

    laravel::model::update!(user {
        left_at: Some("2020-01-01".parse::<laravel::time::civil::Date>().expect("date")),
    })
    .await
    .expect("user updated");

    let _http = client::fake().with("*/api/v1/auth/login", taskmgr_login_response());

    app.post("/login")
        .from("/login")
        .form([("username", "former.dev"), ("password", "secret")])
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn the_fallback_rejects_a_wrong_password(app: Application) {
    let user = User::factory().taskmgr("rajif").create().await.expect("user created");

    app::actions::taskmgr::store_fallback(user.id, "secret")
        .await
        .expect("fallback stored");

    let _http = client::fake().with("*/api/v1/auth/login", client::failed_connection());

    app.post("/login")
        .from("/login")
        .form([("username", "rajif"), ("password", "nope")])
        .await
        .assert_redirect_to("/login");
}
