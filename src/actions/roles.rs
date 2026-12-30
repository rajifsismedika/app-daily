use laravel::Result;
use laravel::model::create;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde_json::json;
use spatie_permission::{HasRoles, Permission, PermissionRegistrar, Role};

use crate::models::{AuditEvent, User};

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
            AppRole::Anggota => &["tasks.takeover", "products.sync", "leave.request", "leave.delete"],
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
                "audit.view",
                "backfill.manage",
                "notes.backfill",
                "roles.manage",
                "leave.request",
                "leave.delete",
                "leave.manage",
                "estimates.manage",
            ],
        }
    }
}

pub const GUARD: &str = "web";

/// Create the app's roles and permission rows when they are missing, leaving the permissions each
/// existing role holds untouched. Routing, login and the employees page call this, so edits saved on
/// the Peran & Izin page survive.
pub async fn ensure_roles_and_permissions() -> Result<()> {
    let registrar = laravel::resolve::<PermissionRegistrar>().await?;
    // Create all permissions first.
    let all_perms: Vec<&str> = [AppRole::Anggota, AppRole::Lead]
        .iter()
        .flat_map(|r| r.permissions())
        .copied()
        .collect();
    for perm in all_perms {
        let _ = registrar.find_or_create_permission(perm, GUARD).await?;
    }
    for role in [AppRole::Anggota, AppRole::Lead] {
        let _ = registrar.find_or_create_role(role.name(), GUARD, None).await?;
    }
    Ok(())
}

/// Reset every app role to the permissions its `AppRole` declares. This overwrites edits made on the
/// Peran & Izin page, so it belongs to deploys (`roles:sync`) and seeds only.
pub async fn sync_roles_and_permissions() -> Result<()> {
    ensure_roles_and_permissions().await?;
    let registrar = laravel::resolve::<PermissionRegistrar>().await?;
    for role in [AppRole::Anggota, AppRole::Lead] {
        let r = registrar.find_or_create_role(role.name(), GUARD, None).await?;
        registrar
            .role(&r)
            .await?
            .sync_permissions(role.permissions().iter().copied())
            .await?;
    }
    registrar.forget_cached_permissions().await?;
    Ok(())
}

/// Assign default role to a user if they have none yet.
pub async fn ensure_default_role(user: &User) -> Result<()> {
    let registrar = laravel::resolve::<PermissionRegistrar>().await?;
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

/// The active Lead when there is exactly one. `None` with several, because picking one would be a guess.
pub async fn sole_lead() -> Result<Option<User>> {
    let mut leads = laravel::resolve::<PermissionRegistrar>()
        .await?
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
        .get()
        .await?;
    let today = laravel::time::today();
    leads.retain(|lead| is_active_member(lead, today));
    Ok(if leads.len() == 1 { leads.pop() } else { None })
}

/// Prevent demoting the last Lead.
pub async fn would_leave_zero_leads(_user_id: u64) -> Result<bool> {
    let _registrar = laravel::resolve::<PermissionRegistrar>().await?;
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

/// Every permission name defined for the app guard, alphabetical — the columns of the matrix page.
pub async fn permission_catalog() -> Result<Vec<String>> {
    let rows = Permission::query()
        .filter(Permission::guard_name.eq(GUARD))
        .order_by(Permission::name)
        .get()
        .await?;
    Ok(rows.into_iter().map(|permission| permission.name).collect())
}

/// Roles with the permission names each one holds, ordered by role name.
pub async fn roles_with_permissions() -> Result<Vec<serde_json::Value>> {
    let registrar = laravel::resolve::<PermissionRegistrar>().await?;
    let roles = Role::query()
        .filter(Role::guard_name.eq(GUARD))
        .order_by(Role::name)
        .get()
        .await?;

    let mut rows = Vec::with_capacity(roles.len());
    for role in &roles {
        let mut names = role_permission_names(&registrar, role).await?;
        names.sort();
        rows.push(json!({
            "id": role.id,
            "name": role.name,
            "permissions": names,
        }));
    }
    Ok(rows)
}

async fn role_permission_names(registrar: &PermissionRegistrar, role: &Role) -> Result<Vec<String>> {
    let permissions = registrar.role(role).await?.permissions().await?;
    Ok(permissions.into_iter().map(|permission| permission.name).collect())
}

/// Replace a role's permission set with `names`. Rejects unknown permissions and refuses a change
/// that would take `roles.manage` away from the actor, so the page can never lock itself out.
pub async fn sync_role_permissions(actor_id: i64, role_name: &str, names: Vec<String>) -> Result<Vec<String>> {
    let registrar = laravel::resolve::<PermissionRegistrar>().await?;
    let role = Role::query()
        .filter(Role::guard_name.eq(GUARD))
        .filter(Role::name.eq(role_name))
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("Peran tidak ditemukan"))?;

    let known = permission_catalog().await?;
    let mut wanted: Vec<String> = Vec::new();
    for name in names {
        if !known.contains(&name) {
            invalid!(permissions => format!("Izin tidak dikenal: {name}"));
        }
        if !wanted.contains(&name) {
            wanted.push(name);
        }
    }
    wanted.sort();

    let before = role_permission_names(&registrar, &role).await?;

    let actor = User::find(actor_id as u64)
        .await?
        .ok_or_else(|| laravel::Error::msg("Pengguna tidak ditemukan"))?;
    let actor_roles = actor.get_role_names().await?;
    if actor_roles.contains(&role.name) && !wanted.contains(&"roles.manage".to_string()) {
        let mut keeps_access = false;
        for other in actor_roles.iter().filter(|name| *name != &role.name) {
            let Some(other_role) = Role::query()
                .filter(Role::guard_name.eq(GUARD))
                .filter(Role::name.eq(other.as_str()))
                .first()
                .await?
            else {
                continue;
            };
            if role_permission_names(&registrar, &other_role)
                .await?
                .contains(&"roles.manage".to_string())
            {
                keeps_access = true;
                break;
            }
        }
        if !keeps_access {
            invalid!(permissions => "Tidak bisa mencabut izin roles.manage dari peran Anda sendiri");
        }
    }

    registrar
        .role(&role)
        .await?
        .sync_permissions(wanted.iter().map(String::as_str))
        .await?;
    registrar.forget_cached_permissions().await?;

    create!(AuditEvent {
        actor_employee_id: actor_id,
        action: "sync_permissions".to_string(),
        target_type: "role".to_string(),
        target_id: role.id,
        before: Some(json!({ "role": role.name, "permissions": before })),
        after: Some(json!({ "role": role.name, "permissions": wanted })),
    })
    .await?;

    Ok(wanted)
}
