//! Hour estimates per task: one for the Lead, one per developer. Local only, never sent to TaskMgr.
//! Every read goes through here so the visibility rule lives in one place: without
//! `estimates.manage` a user gets nothing but their own estimate and their own worklog total.

use std::collections::HashMap;

use laravel::Result;
use laravel::db;
use laravel::model::{create, update};
use laravel::numeric::Decimal;
use serde::Serialize;

use crate::models::worklog_entry::CANCELLED;
use crate::models::{ExternalRef, LEAD_SLOT, TaskEstimate, TaskEstimateRevision, User, WorklogEntry};

const SYSTEM: &str = "taskmgr";

#[derive(Debug, Serialize)]
pub struct EstimateRow {
    pub id: i64,
    pub hours: String,
}

#[derive(Debug, Serialize)]
pub struct DeveloperEstimateRow {
    pub id: i64,
    pub name: String,
    pub hours: String,
    pub initial_hours: String,
}

#[derive(Debug, Serialize)]
pub struct LeadEstimateRow {
    pub id: i64,
    pub hours: String,
    pub initial_hours: String,
    pub ai_suggested_hours: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RevisionRow {
    pub subject: String,
    pub old_hours: Option<String>,
    pub new_hours: String,
    pub reason: Option<String>,
    pub changed_by: String,
    pub changed_at: String,
}

/// What only `estimates.manage` may see.
#[derive(Debug, Serialize)]
pub struct LeadView {
    pub lead: Option<LeadEstimateRow>,
    pub developers: Vec<DeveloperEstimateRow>,
    pub history: Vec<RevisionRow>,
}

#[derive(Debug, Serialize)]
pub struct TaskEstimateView {
    pub can_manage: bool,
    pub can_estimate: bool,
    pub max_hours: u32,
    pub own: Option<EstimateRow>,
    /// The whole task for a Lead, otherwise only the viewer's entries.
    pub worklog_hours: String,
    #[serde(flatten)]
    pub lead_view: Option<LeadView>,
}

/// Estimates shown beside one plan line. `lead_hours` is absent from the JSON for non-leads.
#[derive(Debug, Default, Serialize)]
pub struct PlanEstimate {
    pub developer_hours: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead_hours: Option<Option<String>>,
}

fn text(hours: &Decimal) -> String {
    hours.normalized().to_string()
}

pub async fn find(external_id: &str, developer_id: i64) -> Result<Option<TaskEstimate>> {
    TaskEstimate::query()
        .filter(TaskEstimate::system.eq(SYSTEM))
        .filter(TaskEstimate::external_id.eq(external_id))
        .filter(TaskEstimate::developer_id.eq(developer_id))
        .first()
        .await
}

/// Store the first value of an estimate slot. Returns `false`, writing nothing, when the slot is
/// already filled, which makes redelivered jobs and double submits harmless.
pub async fn record_initial(
    external_id: &str,
    developer_id: i64,
    hours: Decimal,
    actor_id: i64,
    ai_suggested_hours: Option<Decimal>,
) -> Result<bool> {
    db::transaction(async |_| {
        if find(external_id, developer_id).await?.is_some() {
            return Ok(false);
        }

        let estimate = create!(TaskEstimate {
            system: SYSTEM.to_string(),
            external_id: external_id.to_string(),
            developer_id,
            initial_hours: hours.clone(),
            hours: hours.clone(),
            ai_suggested_hours: ai_suggested_hours.clone(),
        })
        .await?;

        create!(TaskEstimateRevision {
            task_estimate_id: estimate.id,
            old_hours: None::<Decimal>,
            new_hours: hours.clone(),
            reason: None::<String>,
            changed_by_employee_id: actor_id,
        })
        .await?;

        Ok(true)
    })
    .await
}

/// Change the value in force. The initial value stays, and the change is appended to the history.
pub async fn revise(estimate_id: i64, hours: Decimal, reason: &str, actor_id: i64) -> Result<()> {
    db::transaction(async |_| {
        let mut estimate = TaskEstimate::query()
            .filter(TaskEstimate::id.eq(estimate_id))
            .lock_for_update()
            .first()
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        let old_hours = estimate.hours.clone();

        update!(estimate { hours: hours.clone() }).await?;

        create!(TaskEstimateRevision {
            task_estimate_id: estimate_id,
            old_hours: Some(old_hours),
            new_hours: hours.clone(),
            reason: Some(reason.to_string()),
            changed_by_employee_id: actor_id,
        })
        .await?;

        Ok(())
    })
    .await
}

pub async fn view(user: &User, external_id: &str, can_manage: bool, can_estimate: bool) -> Result<TaskEstimateView> {
    let user_id = user.id as i64;
    let own = find(external_id, user_id).await?;

    Ok(TaskEstimateView {
        can_manage,
        can_estimate: can_estimate && own.is_none(),
        max_hours: crate::models::MAX_ESTIMATE_HOURS,
        own: own.map(|row| EstimateRow {
            id: row.id,
            hours: text(&row.hours),
        }),
        worklog_hours: text(&worklog_total(external_id, (!can_manage).then_some(user_id)).await?),
        lead_view: match can_manage {
            true => Some(lead_view(external_id).await?),
            false => None,
        },
    })
}

async fn worklog_total(external_id: &str, employee_id: Option<i64>) -> Result<Decimal> {
    let zero = Decimal::from(0).with_scale(2);
    let ids: Vec<i64> = ExternalRef::query()
        .filter(ExternalRef::system.eq(SYSTEM))
        .filter(ExternalRef::entity_type.eq("worklog_entry"))
        .filter(ExternalRef::external_id.eq(external_id))
        .get()
        .await?
        .into_iter()
        .map(|row| row.entity_id)
        .collect();
    if ids.is_empty() {
        return Ok(zero);
    }

    let mut query = WorklogEntry::query()
        .filter(WorklogEntry::id.is_in(&ids))
        .filter(WorklogEntry::status.ne(CANCELLED));
    if let Some(employee_id) = employee_id {
        query = query.filter(WorklogEntry::employee_id.eq(employee_id));
    }

    Ok(query.get().await?.iter().fold(zero, |sum, entry| sum + &entry.hours))
}

async fn lead_view(external_id: &str) -> Result<LeadView> {
    let estimates = TaskEstimate::query()
        .filter(TaskEstimate::system.eq(SYSTEM))
        .filter(TaskEstimate::external_id.eq(external_id))
        .order_by(TaskEstimate::id)
        .get()
        .await?;
    let ids: Vec<i64> = estimates.iter().map(|row| row.id).collect();
    let revisions = if ids.is_empty() {
        Vec::new()
    } else {
        TaskEstimateRevision::query()
            .filter(TaskEstimateRevision::task_estimate_id.is_in(&ids))
            .order_by(TaskEstimateRevision::id)
            .get()
            .await?
    };

    let user_ids: Vec<u64> = estimates
        .iter()
        .map(|row| row.developer_id)
        .chain(revisions.iter().map(|row| row.changed_by_employee_id))
        .filter(|id| *id != LEAD_SLOT)
        .map(|id| id as u64)
        .collect();
    let names: HashMap<i64, String> = if user_ids.is_empty() {
        HashMap::new()
    } else {
        User::query()
            .filter(User::id.is_in(user_ids))
            .get()
            .await?
            .into_iter()
            .map(|user| (user.id as i64, user.name))
            .collect()
    };
    let name = |id: i64| names.get(&id).cloned().unwrap_or_else(|| format!("#{id}"));
    let subject = |estimate_id: i64| {
        estimates
            .iter()
            .find(|row| row.id == estimate_id)
            .map(|row| match row.developer_id {
                LEAD_SLOT => "Lead".to_string(),
                id => name(id),
            })
            .unwrap_or_default()
    };

    Ok(LeadView {
        lead: estimates
            .iter()
            .find(|row| row.developer_id == LEAD_SLOT)
            .map(|row| LeadEstimateRow {
                id: row.id,
                hours: text(&row.hours),
                initial_hours: text(&row.initial_hours),
                ai_suggested_hours: row.ai_suggested_hours.as_ref().map(text),
            }),
        developers: estimates
            .iter()
            .filter(|row| row.developer_id != LEAD_SLOT)
            .map(|row| DeveloperEstimateRow {
                id: row.id,
                name: name(row.developer_id),
                hours: text(&row.hours),
                initial_hours: text(&row.initial_hours),
            })
            .collect(),
        history: revisions
            .iter()
            .map(|row| RevisionRow {
                subject: subject(row.task_estimate_id),
                old_hours: row.old_hours.as_ref().map(text),
                new_hours: text(&row.new_hours),
                reason: row.reason.clone(),
                changed_by: name(row.changed_by_employee_id),
                changed_at: row.created_at.to_string(),
            })
            .collect(),
    })
}

/// Estimates for the tasks on one employee's plan, keyed by task id. The developer number is that
/// employee's; only the employee and `estimates.manage` may see it.
pub async fn for_plan(
    external_ids: &[String],
    employee_id: i64,
    viewer_id: i64,
    can_manage: bool,
) -> Result<HashMap<String, PlanEstimate>> {
    let mut result: HashMap<String, PlanEstimate> = external_ids
        .iter()
        .map(|id| {
            let estimate = PlanEstimate {
                developer_hours: None,
                lead_hours: can_manage.then_some(None),
            };
            (id.clone(), estimate)
        })
        .collect();
    if external_ids.is_empty() {
        return Ok(result);
    }

    let rows = TaskEstimate::query()
        .filter(TaskEstimate::system.eq(SYSTEM))
        .filter(TaskEstimate::external_id.is_in(external_ids))
        .get()
        .await?;

    for row in rows {
        let Some(entry) = result.get_mut(&row.external_id) else {
            continue;
        };
        if row.developer_id == LEAD_SLOT {
            if can_manage {
                entry.lead_hours = Some(Some(text(&row.hours)));
            }
        } else if row.developer_id == employee_id && (can_manage || employee_id == viewer_id) {
            entry.developer_hours = Some(text(&row.hours));
        }
    }

    Ok(result)
}
