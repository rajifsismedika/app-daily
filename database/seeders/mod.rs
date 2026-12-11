use laravel::db::seeder;
use laravel::model::create;

use crate::actions::roles::sync_roles_and_permissions;
use crate::models::User;

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    sync_roles_and_permissions().await?;

    create!(User::factory() {
        name: "Test User",
        email: "test@example.com",
    })
    .await?;

    Ok(())
}
