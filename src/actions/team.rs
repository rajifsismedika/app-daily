//! Per-Lead team membership: which employees a Lead monitors, and the read scope every Lead-facing
//! page defaults to ("Tim saya") with `scope=all` as the escape hatch.

use crate::actions::roles::AppRole;
use crate::models::{AuditEvent, TeamMember, User};
use laravel::Result;
use laravel::model::create;
use serde_json::json;
use spatie_permission::HasRoles;

pub const SCOPE_TEAM: &str = "team";
pub const SCOPE_ALL: &str = "all";

/// What a page needs to filter its rows and render the scope toggle.
pub struct ScopeView {
    pub is_lead: bool,
    /// `None` means "no restriction, all staff"; `Some(ids)` is an explicit allow-list.
    pub visible: Option<Vec<i64>>,
    pub name: &'static str,
    /// Employees this Lead monitors; `0` for a member.
    pub team_size: i64,
}

pub async fn is_lead(user: &User) -> Result<bool> {
    Ok(user.has_role(AppRole::Lead.name()).await.unwrap_or(false))
}

/// Employee ids the Lead monitors, ordered by employee id.
pub async fn team_ids(lead_id: i64) -> Result<Vec<i64>> {
    let rows = TeamMember::query()
        .filter(TeamMember::lead_id.eq(lead_id))
        .order_by(TeamMember::employee_id)
        .get()
        .await?;

    let mut ids: Vec<i64> = rows.into_iter().map(|row| row.employee_id).collect();
    ids.dedup();
    Ok(ids)
}

/// Start monitoring an employee. A repeated call keeps the single row, so a double click is harmless.
pub async fn watch(lead_id: i64, employee_id: i64) -> Result<TeamMember> {
    if let Some(row) = find(lead_id, employee_id).await? {
        return Ok(row);
    }

    let row = create!(TeamMember { lead_id, employee_id }).await?;
    log_audit(
        lead_id,
        "watch",
        row.id,
        json!({ "lead_id": lead_id, "employee_id": employee_id }),
    )
    .await?;

    Ok(row)
}

/// Stop monitoring an employee. Removing a pair that is not there is a no-op, not an error.
pub async fn unwatch(lead_id: i64, employee_id: i64) -> Result<()> {
    let Some(row) = find(lead_id, employee_id).await? else {
        return Ok(());
    };
    let row_id = row.id;
    row.delete().await?;
    log_audit(
        lead_id,
        "unwatch",
        row_id,
        json!({ "lead_id": lead_id, "employee_id": employee_id }),
    )
    .await?;

    Ok(())
}

/// Employee ids the viewer may read, or `None` for "all staff". A member always gets their own id
/// and never widens, whatever `scope` asks for. An empty team is an explicit empty result.
pub async fn visible_employee_ids(user: &User, scope: Option<&str>) -> Result<Option<Vec<i64>>> {
    let own = user.id as i64;

    if !is_lead(user).await? {
        return Ok(Some(vec![own]));
    }
    if scope == Some(SCOPE_ALL) {
        return Ok(None);
    }
    // Unknown scope values stay on the safe default: the Lead's own team.
    Ok(Some(team_ids(own).await?))
}

pub async fn scope_view(user: &User, scope: Option<&str>) -> Result<ScopeView> {
    let own = user.id as i64;

    if !is_lead(user).await? {
        return Ok(ScopeView {
            is_lead: false,
            visible: Some(vec![own]),
            name: SCOPE_TEAM,
            team_size: 0,
        });
    }

    let team = team_ids(own).await?;
    let team_size = team.len() as i64;
    let visible = if scope == Some(SCOPE_ALL) { None } else { Some(team) };

    Ok(ScopeView {
        is_lead: true,
        name: if visible.is_none() { SCOPE_ALL } else { SCOPE_TEAM },
        visible,
        team_size,
    })
}

/// Name of the scope a set of visible ids represents, for exports and page props.
pub fn scope_name(visible: Option<&[i64]>) -> &'static str {
    if visible.is_none() { SCOPE_ALL } else { SCOPE_TEAM }
}

async fn find(lead_id: i64, employee_id: i64) -> Result<Option<TeamMember>> {
    TeamMember::query()
        .filter(TeamMember::lead_id.eq(lead_id))
        .filter(TeamMember::employee_id.eq(employee_id))
        .first()
        .await
}

async fn log_audit(actor_employee_id: i64, action: &str, target_id: i64, after: serde_json::Value) -> Result<()> {
    create!(AuditEvent {
        actor_employee_id,
        action: action.to_string(),
        target_type: "team_member".to_string(),
        target_id,
        before: None,
        after: Some(after),
    })
    .await?;
    Ok(())
}
