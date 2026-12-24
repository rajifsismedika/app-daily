use laravel::auth::Authenticated;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Valid, invalid};
use spatie_permission::{HasRoles, permission_to};

use crate::actions::roles::{AppRole, ensure_roles_and_permissions, would_leave_zero_leads};
use crate::actions::taskmgr::pull_master_users;
use crate::actions::team;
use crate::models::{User, UserPolicy};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateEmployeeInput {
    #[validate(required, one_of(["junior", "senior", "lead"]))]
    pub level: String,
    #[validate(required, one_of(["anggota", "lead"]))]
    pub role: String,
    #[validate(date)]
    pub joined_at: Option<Date>,
    #[validate(date)]
    pub left_at: Option<Date>,
}

pub async fn index(user: Authenticated<User>) -> laravel::Result<Page> {
    user.authorize(permission_to("employees.manage"), ()).await?;

    ensure_roles_and_permissions().await?;

    let watched = team::team_ids(user.id as i64).await?;
    let team_size = watched.len() as i64;
    let roster = User::query().order_by(User::name).order_by(User::id).get().await?;
    let mut employees = Vec::with_capacity(roster.len());
    for member in &roster {
        employees.push(serde_json::json!({
            "id": member.id,
            "name": member.name,
            "level": member.level,
            "role": member.get_role_names().await?.first().cloned(),
            "joined_at": member.joined_at,
            "left_at": member.left_at,
            "taskmgr_username": member.taskmgr_username,
            "watching": watched.contains(&(member.id as i64)),
        }));
    }

    head::merge(Head::new().title("Karyawan"));

    Ok(inertia::render("Employees/Index", props! { employees, team_size }))
}

pub async fn update(
    user: Authenticated<User>,
    mut target: User,
    form: Valid<UpdateEmployeeInput>,
) -> laravel::Result<Redirect> {
    user.authorize(UserPolicy::update, &target).await?;

    let previous_roles = target.get_role_names().await?;
    let demoting_a_lead = target.has_role(AppRole::Lead.name()).await? && form.role != "lead";
    if demoting_a_lead && would_leave_zero_leads(target.id).await? {
        invalid!(role => "Lead terakhir tidak bisa diturunkan ke Anggota.");
    }

    update!(target {
        level: form.level.clone(),
        joined_at: form.joined_at,
        left_at: form.left_at,
    })
    .await?;

    target.sync_roles([form.role.as_str()]).await?;

    tracing::info!(
        changed_by = user.id,
        employee_id = target.id,
        from = ?previous_roles,
        to = form.role.as_str(),
        "Employee role changed"
    );

    Ok(Redirect::back().with("status", "Karyawan diperbarui."))
}

#[laravel::input]
#[validate(authorize(UserPolicy::manage))]
pub struct PullMasterUsersInput {}

pub async fn pull_master(
    taskmgr: laravel::config::Section<crate::config::services::TaskMgr>,
    Valid(_input): Valid<PullMasterUsersInput>,
) -> laravel::Result<Redirect> {
    let (created, updated) = pull_master_users(&taskmgr).await?;

    Ok(Redirect::back().with(
        "success",
        format!("Berhasil menarik {created} karyawan baru, {updated} diperbarui."),
    ))
}
