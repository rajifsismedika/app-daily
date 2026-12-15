use crate::actions::plan::{self, PlanFields, week_start};
use crate::models::plan_item::{PRIORITIES, STATUSES};
use crate::models::{PlanItem, Product, User};
use laravel::auth::{Access, Authenticated, policy};
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Valid, invalid};
use serde::Serialize;
use spatie_permission::permission_to;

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

pub async fn index(user: Authenticated<User>, Query(scope): Query<PlanScope>) -> laravel::Result<Page> {
    let week = scope.week();
    let can_manage_team = can_manage(&user).await?;
    let employee_id = planned_employee(&user, scope.employee).await?;

    let plan = plan_rows(week, employee_id).await?;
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
            employees,
            plan,
            unplanned_done => unplanned,
            products,
        },
    ))
}

pub async fn store(user: Authenticated<User>, form: Valid<PlanItemInput>) -> laravel::Result<Redirect> {
    let employee_id = planned_employee(&user, form.employee_id).await?;
    let week = scope_week(form.week);
    let fields = plan_fields(&form);
    check_codes(&fields)?;

    plan::create_item(employee_id, user.id as i64, week, fields).await?;

    Ok(Redirect::back().with("success", "Rencana ditambahkan."))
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

    item.delete().await?;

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

async fn plan_rows(week: Date, employee_id: i64) -> laravel::Result<Vec<serde_json::Value>> {
    let rows = PlanItem::query()
        .filter(PlanItem::week.eq(week))
        .filter(PlanItem::employee_id.eq(employee_id))
        .order_by(PlanItem::exec_date)
        .order_by(PlanItem::id)
        .get()
        .await?;

    Ok(rows.iter().map(row_json).collect())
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
async fn product_options() -> laravel::Result<Vec<ProductOption>> {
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

async fn employee_options() -> laravel::Result<Vec<EmployeeOption>> {
    let users = User::query().order_by(User::name).order_by(User::id).get().await?;

    Ok(users
        .into_iter()
        .map(|user| EmployeeOption {
            id: user.id as i64,
            name: user.name,
        })
        .collect())
}
