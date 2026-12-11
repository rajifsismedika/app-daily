use laravel::testing::prelude::*;
use spatie_permission::HasRoles;

use app::actions::roles::sync_roles_and_permissions;
use app::models::{Product, User};

async fn create_lead_user() -> User {
    sync_roles_and_permissions().await.expect("roles synced");
    let user = User::factory()
        .taskmgr("lead.user")
        .create()
        .await
        .expect("user created");
    user.assign_role("lead").await.expect("role assigned");
    user
}

#[laravel::test]
async fn guests_cannot_see_products(app: Application) {
    app.get("/products").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn the_products_page_sets_its_title_on_the_server(app: Application) {
    let user = create_lead_user().await;

    let name = laravel::config().app.name.clone();

    app.get("/products")
        .acting_as(&user)
        .await
        .assert_head()
        .title(&format!("Produk · {name}"));
}

#[laravel::test]
async fn the_products_page_shares_the_flat_auth_user(app: Application) {
    let user = create_lead_user().await;
    Product::factory().create().await.expect("product created");

    app.get("/products")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Products/Index")
        .has_count("products", 1)
        .equals("auth.name", user.name.as_str())
        .missing("auth.user");
}
