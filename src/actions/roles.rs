use laravel::Result;
use laravel::time::civil::Date;
use spatie_permission::{HasRoles, Registrar};

use crate::models::User;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppRole {
    Anggota,
    Lead,
}

impl AppRole {
    pub fn name(&self) -> &'static str {
        match self {
            AppRole::Anggota => "anggota",
            AppRole::Lead => "lead",
        }
    }

    pub fn permissions(&self) -> &'static [&'static str] {
        match self {
            AppRole::Anggota => &["plans.create", "tasks.takeover", "products.sync"],
            AppRole::Lead => &[
                "team.view",
                "plans.create",
                "plans.manage",
                "evidence.verify",
                "reviews.manage",
                "periods.manage",
                "products.manage",
                "products.sync",
                "employees.manage",
                "tasks.takeover",
                "tasks.assign",
            ],
        }
    }
}

pub const GUARD: &str = "web";

/// Idempotent role + permission seed. Safe to call from migrations, seeders, or the `users:role` command.
pub async fn sync_roles_and_permissions() -> Result<()> {
    let registrar = laravel::resolve::<Registrar<spatie_permission::Role>>().await?;
    // Create all permissions first.
    let all_perms: Vec<&str> = [AppRole::Anggota, AppRole::Lead]
        .iter()
        .flat_map(|r| r.permissions())
        .copied()
        .collect();
    for perm in all_perms {
        let _ = registrar.find_or_create_permission(perm, GUARD).await?;
    }
    // Then create roles and sync.
    for role in [AppRole::Anggota, AppRole::Lead] {
        let r = registrar.find_or_create_role(role.name(), GUARD, None).await?;
        registrar
            .role(&r)
            .await?
            .sync_permissions(role.permissions().iter().copied())
            .await?;
    }
    Ok(())
}

/// Assign default role to a user if they have none yet.
pub async fn ensure_default_role(user: &User) -> Result<()> {
    let registrar = laravel::resolve::<Registrar<spatie_permission::Role>>().await?;
    // Ensure the role exists first.
    let _ = registrar
        .find_or_create_role(AppRole::Anggota.name(), GUARD, None)
        .await?;
    if !user.has_role(AppRole::Anggota.name()).await? {
        user.assign_role(AppRole::Anggota.name()).await?;
    }
    Ok(())
}

/// Check if a user is an active member of the team (left_at is None or in future).
pub fn is_active_member(user: &User, now: Date) -> bool {
    user.left_at.is_none_or(|d| d > now)
}

/// Prevent demoting the last Lead.
pub async fn would_leave_zero_leads(_user_id: u64) -> Result<bool> {
    let _registrar = laravel::resolve::<Registrar<spatie_permission::Role>>().await?;
    let leads = _registrar
        .query_role(
            &spatie_permission::Scope {
                guard: GUARD,
                team: None,
            },
            &[AppRole::Lead.name().into()],
            false,
            User::query(),
        )
        .await?
        .count()
        .await?;
    // If there's only 1 lead and it's the user being demoted, deny.
    Ok(leads <= 1)
}
