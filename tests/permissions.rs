use laravel::testing::prelude::*;
use spatie_permission::{HasRoles, PermissionRegistrar};

use app::models::User;

#[laravel::test]
async fn roles_and_permissions_work_on_postgres(_app: Application) {
    let registrar = laravel::resolve::<PermissionRegistrar>().await.expect("registrar");
    let manage = registrar
        .create_permission("products.manage", "web")
        .await
        .expect("permission created");
    let lead = registrar.create_role("lead", "web", None).await.expect("role created");
    registrar
        .role(&lead)
        .await
        .expect("role assignments")
        .give_permission_to(&manage)
        .await
        .expect("permission granted");

    let user = User::factory()
        .taskmgr("lead.user")
        .create()
        .await
        .expect("user created");
    let other = User::factory()
        .taskmgr("member.user")
        .create()
        .await
        .expect("user created");

    user.assign_role("lead").await.expect("role assigned");

    assert!(user.has_role("lead").await.expect("has_role"));
    assert!(user.has_permission_to("products.manage").await.expect("check"));
    assert!(!other.has_role("lead").await.expect("has_role"));
    assert!(!other.check_permission_to("products.manage").await.expect("check"));

    user.remove_role("lead").await.expect("role removed");
    assert!(!user.has_permission_to("products.manage").await.expect("check"));
}
