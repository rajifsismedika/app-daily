use crate::actions::roles::{AppRole, ensure_roles_and_permissions, sync_roles_and_permissions};
use crate::models::User;
use laravel::console::{Console, command};
use spatie_permission::HasRoles;

/// Create missing roles and permissions and re-sync each role's permission set. Idempotent; run it
/// after deploys that add permissions, since existing databases only get them through this sync.
#[command("roles:sync")]
pub async fn roles_sync(console: &mut Console) -> laravel::Result<u8> {
    sync_roles_and_permissions().await?;
    console.info("Peran dan izin disinkronkan.");
    Ok(0)
}

#[command("users:role")]
pub async fn users_role(
    /// The TaskMgr username.
    username: String,
    /// The role to assign: "anggota" or "lead".
    role: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    ensure_roles_and_permissions().await?;

    let user = match User::first_where(User::taskmgr_username.eq(&username)).await? {
        Some(u) => u,
        None => {
            console.error(format!("User {username} tidak ditemukan."));
            return Ok(1);
        }
    };

    if role != "anggota" && role != "lead" {
        console.error("Peran harus 'anggota' atau 'lead'.");
        return Ok(1);
    }

    // Prevent demoting the last Lead.
    if role == "anggota" && user.has_role(AppRole::Lead.name()).await? {
        let registrar = laravel::resolve::<spatie_permission::Registrar<spatie_permission::Role>>().await?;
        let leads = registrar
            .query_role(
                &spatie_permission::Scope {
                    guard: crate::actions::roles::GUARD,
                    team: None,
                },
                &[AppRole::Lead.name().into()],
                false,
                User::query(),
            )
            .await?
            .count()
            .await?;
        if leads <= 1 {
            console.error("Lead terakhir tidak bisa diturunkan.");
            return Ok(1);
        }
    }

    let previous_roles = user.get_role_names().await?;
    user.sync_roles([role.as_str()]).await?;
    tracing::info!(employee_id = user.id, from = ?previous_roles, to = role.as_str(), "Employee role changed");
    console.info(format!("User {username} sekarang memiliki peran {role}."));
    Ok(0)
}
