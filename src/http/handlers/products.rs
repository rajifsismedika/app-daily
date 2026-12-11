use crate::actions::sync::SyncProductJob;
use crate::actions::taskmgr::start_sync_run;
use crate::models::{Product, TaskCache};
use laravel::auth::{Access, policy};
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::routing::Params;
use laravel::validation::Valid;
use spatie_permission::permission_to;

pub struct ProductPolicy;

#[policy]
impl ProductPolicy {
    pub async fn manage(user: &crate::models::User) -> Access {
        let can = user.can(permission_to("products.manage"), ()).await.unwrap_or(false);
        if can {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[laravel::input]
#[validate(authorize(ProductPolicy::manage))]
pub struct SyncProductInput {
    pub product_code: String,
}

#[laravel::input]
#[validate(authorize(ProductPolicy::manage))]
pub struct ToggleSyncInput {
    pub product_code: String,
    pub is_synced: bool,
}

pub async fn index(user: laravel::auth::Authenticated<crate::models::User>) -> laravel::Result<Page> {
    let can_manage_products = user.can(permission_to("products.manage"), ()).await.unwrap_or(false);

    if !can_manage_products {
        return Err(laravel::Error::msg("403"));
    }

    let products = Product::query().order_by(Product::name).get().await?;
    head::merge(Head::new().title("Produk"));

    Ok(inertia::render("Products/Index", props! { products }))
}

pub async fn sync(Valid(input): Valid<SyncProductInput>) -> laravel::Result<Redirect> {
    let product_code = input.product_code;

    start_sync_run(&product_code).await?;

    SyncProductJob {
        product_code: product_code.clone(),
    }
    .dispatch()
    .await?;

    Ok(Redirect::back())
}

pub async fn toggle_sync(Valid(input): Valid<ToggleSyncInput>) -> laravel::Result<Redirect> {
    let is_synced = input.is_synced;
    let now = laravel::now();
    let product_code = input.product_code.clone();

    laravel::db::query!(
        "UPDATE products SET is_synced = {is_synced}, updated_at = {now} WHERE product_code = {product_code}"
    )
    .update()
    .await?;

    Ok(Redirect::back())
}

pub async fn tasks(
    _user: laravel::auth::Authenticated<crate::models::User>,
    Params(product_code): Params<String>,
) -> laravel::Result<Page> {
    // Members can search tasks from synced products but cannot access Products page.
    let product = Product::query()
        .filter(Product::product_code.eq(&product_code))
        .first()
        .await?;
    let tasks = TaskCache::query()
        .filter(TaskCache::product_code.eq(&product_code))
        .order_by(TaskCache::dev_done_at.desc())
        .order_by(TaskCache::created_at.desc())
        .get()
        .await?;

    Ok(inertia::render("Products/Tasks", props! { product, tasks }))
}
