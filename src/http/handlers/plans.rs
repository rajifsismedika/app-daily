use crate::actions::estimates;
use crate::actions::plan::{self, PlanFields, week_start};
use crate::models::external_ref;
use crate::models::plan_item::{PRIORITIES, STATUSES};
use crate::models::{ExternalRef, PlanItem, Product, TaskCache, TaskEstimatePolicy, User};
use laravel::auth::{Access, Authenticated, policy};
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::routing::Params;
use laravel::time::civil::Date;
use laravel::validation::{Valid, invalid};
use serde::Serialize;
use spatie_permission::permission_to;
use std::collections::HashMap;

pub struct PlanItemPolicy;

#[policy]
impl PlanItemPolicy {
    pub async fn manage(user: &User, item: &PlanItem) -> Access {
        if item.employee_id == user.id as i64 || can_manage(user).await.unwrap_or(false) {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[derive(Serialize)]
pub struct EmployeeOption {
    pub id: i64,
    pub name: String,
}

#[derive(Serialize)]
pub struct ProductOption {
    pub code: String,
    pub name: String,
}

/// Week and employee selectors. Both are optional: the week falls back to the current one and the
/// employee to the signed-in user.
#[laravel::query]
pub struct PlanScope {
    pub week: Option<Date>,
    pub employee: Option<i64>,
}

impl PlanScope {
    fn week(&self) -> Date {
        scope_week(self.week)
    }
}

fn scope_week(week: Option<Date>) -> Date {
    week_start(week.unwrap_or_else(laravel::time::today))
}

#[laravel::input]
#[validate(anyone)]
pub struct PlanItemInput {
    /// Only the create route reads these two; an edit keeps the row's own week and employee.
    #[validate(date)]
    pub week: Option<Date>,
    pub employee_id: Option<i64>,
    #[validate(required, max_length(100))]
    pub product_code: String,
    #[validate(required, max_length(500))]
    pub title: String,
    #[validate(date)]
    pub exec_date: Option<Date>,
    #[validate(required)]
    pub priority: String,
    pub is_adhoc: Option<bool>,
    pub blocker: Option<String>,
    #[validate(required)]
    pub status: String,
    #[validate(date)]
    pub done_date: Option<Date>,
}

#[laravel::input]
#[validate(anyone)]
pub struct CarryOverInput {
    #[validate(date)]
    pub week: Option<Date>,
    pub employee_id: Option<i64>,
}

/// Input for creating a plan item from a TaskMgr task.
#[laravel::input]
#[validate(authenticated)]
pub struct PlanFromTaskInput {
    /// Week is normalized to its Monday server-side.
    #[validate(date)]
    pub week: Date,
    #[validate(date)]
    pub exec_date: Option<Date>,
    #[validate(required, one_of(["high", "medium", "low"]))]
    pub priority: String,
    /// A lead may set this to plan for another employee; otherwise the current user is the employee.
    pub employee_id: Option<i64>,
}

pub async fn index(user: Authenticated<User>, Query(scope): Query<PlanScope>) -> laravel::Result<Page> {
    let week = scope.week();
    let can_manage_team = can_manage(&user).await?;
    let employee_id = planned_employee(&user, scope.employee).await?;

    let can_manage_estimates = user.can(TaskEstimatePolicy::manage, ()).await?;
    let plan = plan_rows(week, employee_id, user.id as i64, can_manage_estimates).await?;
    let unplanned = plan::unplanned_done(week, employee_id).await?;
    let products = product_options().await?;
    let employees = if can_manage_team {
        employee_options().await?
    } else {
        Vec::new()
    };

    head::merge(Head::new().title("Plan"));

    Ok(inertia::render(
        "Plans/Index",
        props! {
            week => week.to_string(),
            employee_id,
            can_manage => can_manage_team,
            can_manage_estimates,
            employees,
            plan,
            unplanned_done => unplanned,
            products,
        },
    ))
}

pub async fn store(user: Authenticated<User>, form: Valid<PlanItemInput>) -> laravel::Result<Redirect> {
    ensure_can_create(&user).await?;
    let employee_id = planned_employee(&user, form.employee_id).await?;
    let week = scope_week(form.week);
    let fields = plan_fields(&form);
    check_codes(&fields)?;

    plan::create_item(employee_id, user.id as i64, week, fields).await?;

    Ok(Redirect::back().with("success", "Rencana ditambahkan."))
}

/// Create a plan item from a TaskMgr task. A duplicate in the same week answers `409` with the
/// existing row, so the drawer can link to it instead of creating a second plan line.
pub async fn store_from_task(
    user: Authenticated<User>,
    Params(task_external_id): Params<String>,
    form: Valid<PlanFromTaskInput>,
) -> laravel::Result<Response> {
    ensure_can_create(&user).await?;

    // Find the task in the local mirror
    let task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(&task_external_id))
        .first()
        .await?;

    let task = task.ok_or_else(|| laravel::Error::msg("Task tidak ditemukan"))?;

    // Normalize week to Monday
    let week = week_start(form.week);

    // A task already planned this week exists: return 409 with the row instead of a duplicate.
    if let Some(existing) = planned_task_in_week(&task_external_id, week).await? {
        return Ok(Json(serde_json::json!({
            "message": "Task sudah ada di plan minggu itu.",
            "plan_item_id": existing.id,
            "week": week.to_string(),
        }))
        .with_status(StatusCode::CONFLICT)
        .into_response());
    }

    // Determine the target employee (lead may pick another employee, member gets themselves).
    let employee_id = planned_employee(&user, form.employee_id).await?;

    // Build PlanFields from the task mirror; the plan row stores only codes.
    let fields = PlanFields {
        product_code: task.product_code,
        title: task.title,
        exec_date: form.exec_date,
        priority: form.priority.clone(),
        is_adhoc: false,
        blocker: None,
        status: "not_started".to_string(),
        done_date: None,
    };

    let plan_item = plan::create_item(employee_id, user.id as i64, week, fields).await?;

    let task_url = format!("https://taskmanager.apps.sismedika.com/tasks/{task_external_id}");
    external_ref::link(
        "plan_item",
        plan_item.id,
        "taskmgr",
        &task_external_id,
        Some(task_url),
        Some(serde_json::json!({ "source": "from_task" })),
    )
    .await?;

    Ok(Redirect::back()
        .with("success", format!("Ditambahkan ke plan minggu {week}"))
        .into_response())
}

/// The plan row already linked to `external_id` for the week starting on `week`, if any.
async fn planned_task_in_week(external_id: &str, week: Date) -> laravel::Result<Option<PlanItem>> {
    let refs = ExternalRef::query()
        .filter(ExternalRef::system.eq("taskmgr"))
        .filter(ExternalRef::entity_type.eq("plan_item"))
        .filter(ExternalRef::external_id.eq(external_id))
        .get()
        .await?;

    let ids: Vec<i64> = refs.into_iter().map(|row| row.entity_id).collect();
    if ids.is_empty() {
        return Ok(None);
    }

    PlanItem::query()
        .filter(PlanItem::id.is_in(&ids))
        .filter(PlanItem::week.eq(week))
        .first()
        .await
}

pub async fn update(
    user: Authenticated<User>,
    mut item: PlanItem,
    form: Valid<PlanItemInput>,
) -> laravel::Result<Redirect> {
    user.authorize(PlanItemPolicy::manage, &item).await?;

    let week = item.week;
    let fields = plan_fields(&form);
    check_codes(&fields)?;

    plan::update_item(&mut item, week, fields).await?;

    Ok(Redirect::back().with("success", "Rencana diperbarui."))
}

pub async fn destroy(user: Authenticated<User>, item: PlanItem) -> laravel::Result<Redirect> {
    user.authorize(PlanItemPolicy::manage, &item).await?;

    plan::delete_item(item).await?;

    Ok(Redirect::back().with("success", "Rencana dihapus."))
}

pub async fn carry_over(user: Authenticated<User>, form: Valid<CarryOverInput>) -> laravel::Result<Redirect> {
    let employee_id = planned_employee(&user, form.employee_id).await?;
    let week = scope_week(form.week);

    let carried = plan::carry_over(week, employee_id).await?;

    let message = match carried.len() {
        0 => "Tidak ada rencana minggu lalu yang perlu dibawa.".to_string(),
        count => format!("{count} rencana dibawa dari minggu lalu."),
    };

    Ok(Redirect::back().with("success", message))
}

pub async fn export(user: Authenticated<User>, Query(scope): Query<PlanScope>) -> laravel::Result<Response> {
    let employee_id = planned_employee(&user, scope.employee).await?;
    let (filename, body) = plan::weekly_plan_tsv(scope.week(), employee_id).await?;

    Ok(body.with_headers([
        ("content-type", "text/tab-separated-values; charset=utf-8".to_string()),
        ("content-disposition", format!("attachment; filename=\"{filename}\"")),
    ]))
}

/// Whether the user may add plan lines at all; acting for another employee also needs `plans.manage`.
pub(crate) async fn can_create(user: &User) -> laravel::Result<bool> {
    Ok(user.can(permission_to("plans.create"), ()).await.unwrap_or(false))
}

async fn ensure_can_create(user: &User) -> laravel::Result<()> {
    if can_create(user).await? {
        Ok(())
    } else {
        Err(laravel::abort(403))
    }
}

async fn can_manage(user: &User) -> laravel::Result<bool> {
    Ok(user.can(permission_to("plans.manage"), ()).await.unwrap_or(false))
}

/// A Lead works on anyone's plan; a member only on their own, and another employee's plan is
/// invisible to them rather than merely forbidden.
async fn planned_employee(user: &User, requested: Option<i64>) -> laravel::Result<i64> {
    let own = user.id as i64;

    match requested {
        Some(id) if id != own => {
            if can_manage(user).await? {
                Ok(id)
            } else {
                Err(laravel::abort(404))
            }
        }
        _ => Ok(own),
    }
}

/// Codes come from the model constants, so a bad one is a field error with the database untouched.
fn check_codes(fields: &PlanFields) -> laravel::Result<()> {
    if !PRIORITIES.contains(&fields.priority.as_str()) {
        invalid!(priority => "Prioritas tidak dikenal.");
    }
    if !STATUSES.contains(&fields.status.as_str()) {
        invalid!(status => "Status tidak dikenal.");
    }

    Ok(())
}

fn plan_fields(form: &PlanItemInput) -> PlanFields {
    PlanFields {
        product_code: form.product_code.trim().to_string(),
        title: form.title.trim().to_string(),
        exec_date: form.exec_date,
        priority: form.priority.clone(),
        is_adhoc: form.is_adhoc.unwrap_or(false),
        blocker: form
            .blocker
            .as_deref()
            .map(str::trim)
            .filter(|blocker| !blocker.is_empty())
            .map(str::to_string),
        status: form.status.clone(),
        done_date: form.done_date,
    }
}

async fn plan_rows(
    week: Date,
    employee_id: i64,
    viewer_id: i64,
    can_manage_estimates: bool,
) -> laravel::Result<Vec<serde_json::Value>> {
    let rows = PlanItem::query()
        .filter(PlanItem::week.eq(week))
        .filter(PlanItem::employee_id.eq(employee_id))
        .order_by(PlanItem::exec_date)
        .order_by(PlanItem::id)
        .get()
        .await?;

    let ids: Vec<i64> = rows.iter().map(|row| row.id).collect();
    let tasks: HashMap<i64, String> = if ids.is_empty() {
        HashMap::new()
    } else {
        ExternalRef::query()
            .filter(ExternalRef::system.eq("taskmgr"))
            .filter(ExternalRef::entity_type.eq("plan_item"))
            .filter(ExternalRef::entity_id.is_in(&ids))
            .get()
            .await?
            .into_iter()
            .map(|reference| (reference.entity_id, reference.external_id))
            .collect()
    };
    let external_ids: Vec<String> = tasks.values().cloned().collect();
    let estimates = estimates::for_plan(&external_ids, employee_id, viewer_id, can_manage_estimates).await?;

    Ok(rows
        .iter()
        .map(|item| {
            let mut row = row_json(item);
            let task = tasks.get(&item.id);
            row["task_external_id"] = serde_json::json!(task);
            row["estimate"] = serde_json::json!(task.and_then(|id| estimates.get(id)));
            row
        })
        .collect())
}

fn row_json(item: &PlanItem) -> serde_json::Value {
    serde_json::json!({
        "id": item.id,
        "product_code": item.product_code,
        "title": item.title,
        "exec_date": item.exec_date.map(|date| date.to_string()),
        "priority": item.priority,
        "is_adhoc": item.is_adhoc,
        "carry_over": item.carry_over,
        "blocker": item.blocker,
        "status": item.status,
        "done_date": item.done_date.map(|date| date.to_string()),
    })
}

/// Master names are resolved from the local mirror at render time, never stored on the plan.
pub(crate) async fn product_options() -> laravel::Result<Vec<ProductOption>> {
    let products = Product::query()
        .filter(Product::is_synced.eq(true))
        .order_by(Product::name)
        .order_by(Product::id)
        .get()
        .await?;

    Ok(products
        .into_iter()
        .map(|product| ProductOption {
            code: product.product_code,
            name: product.name,
        })
        .collect())
}

pub(crate) async fn employee_options() -> laravel::Result<Vec<EmployeeOption>> {
    employee_options_in(None).await
}

/// Employee picker rows, narrowed to `visible` when the viewer's scope is restricted (`None` = everyone).
pub(crate) async fn employee_options_in(visible: Option<&[i64]>) -> laravel::Result<Vec<EmployeeOption>> {
    let mut query = User::query().order_by(User::name).order_by(User::id);
    if let Some(ids) = visible {
        query = query.filter(User::id.is_in(ids.iter().map(|id| *id as u64).collect::<Vec<u64>>()));
    }
    let users = query.get().await?;

    Ok(users
        .into_iter()
        .map(|user| EmployeeOption {
            id: user.id as i64,
            name: user.name,
        })
        .collect())
}
