use laravel::testing::prelude::*;
use serde_json::json;

use app::models::User;

#[laravel::test]
async fn the_api_reports_laravels_version(app: Application) {
    app.get("/api/version")
        .await
        .assert_ok()
        .assert_json(json!({ "laravel": laravel::VERSION }));
}

#[laravel::test]
async fn the_api_returns_employee_list(app: Application) {
    // Create a user with taskmgr credentials (active, not left)
    let user = User::factory()
        .taskmgr("test-user")
        .state(|u, _| {
            u.taskmgr_user_id("u-123")
                .left_at(None::<laravel::time::civil::Date>)
                .level("senior")
        })
        .create()
        .await
        .unwrap();

    // Create another user without taskmgr credentials (should not appear)
    User::factory()
        .state(|u, _| u.taskmgr_username(None::<String>).taskmgr_user_id(None::<String>))
        .create()
        .await
        .unwrap();

    // Create a user who has left (should not appear)
    User::factory()
        .taskmgr("left-user")
        .state(|u, _| u.taskmgr_user_id("u-456").left_at(laravel::time::today()))
        .create()
        .await
        .unwrap();

    app.get("/api/employees")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json(json!([{
            "id": user.id,
            "name": user.name,
            "taskmgr_user_id": "u-123",
            "taskmgr_username": "test-user"
        }]));
}
