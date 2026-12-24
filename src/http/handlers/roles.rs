//! Handlers for the role/permission matrix (`/roles`).

use laravel::auth::Authenticated;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::Valid;
use spatie_permission::permission_to;

use crate::actions::roles::{permission_catalog, roles_with_permissions, sync_role_permissions};
use crate::models::User;

/// GET /roles — daftar peran dengan izin masing-masing (butuh `roles.manage`).
pub async fn index(user: Authenticated<User>) -> laravel::Result<Page> {
    user.authorize(permission_to("roles.manage"), ()).await?;

    let roles = roles_with_permissions().await?;
    let permissions = permission_catalog().await?;

    head::merge(Head::new().title("Peran & Izin"));
    Ok(inertia::render("Roles/Index", props! { roles, permissions }))
}

#[laravel::input]
#[validate(authenticated)]
pub struct SyncPermissionsInput {
    pub permissions: Vec<String>,
}

/// PUT /roles/{role} — ganti seluruh izin milik satu peran.
pub async fn update(
    user: Authenticated<User>,
    Params(role): Params<String>,
    Valid(input): Valid<SyncPermissionsInput>,
) -> laravel::Result<Redirect> {
    user.authorize(permission_to("roles.manage"), ()).await?;

    sync_role_permissions(user.id as i64, &role, input.permissions).await?;
    Ok(Redirect::back().with("success", format!("Izin peran {role} diperbarui")))
}
