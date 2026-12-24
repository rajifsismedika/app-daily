use crate::actions::support::{CaptureChanges, CaptureInput, capture, update as update_capture, worklog_of};
use crate::config::services::TaskMgr;
use crate::integration::taskmgr::TaskMgrWeb;
use crate::models::{Module, PlanItem, SUPPORT_PUBLISHED, SupportCapture, User, ref_of};
use laravel::auth::{Access, Authenticated, policy};
use laravel::config::Section;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Valid, invalid};
use serde::Serialize;
use spatie_permission::permission_to;

pub struct SupportCapturePolicy;

#[policy]
impl SupportCapturePolicy {
    /// Members only see their own captures. Leads see all.
    pub async fn view(user: &User, capture: &SupportCapture) -> Access {
        if capture.employee_id == user.id as i64 || can_view_team(user).await.unwrap_or(false) {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    /// Only the employee who wrote a capture edits it; leads included. Anyone else gets `404`.
    pub async fn update(user: &User, capture: &SupportCapture) -> Access {
        if capture.employee_id == user.id as i64 {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[derive(Serialize)]
pub struct SupportRow {
    pub id: i64,
    pub employee_id: i64,
    pub employee_name: String,
    pub product_code: String,
    pub product_name: Option<String>,
    pub module_code: Option<String>,
    pub problem: String,
    pub source: String,
    pub hours: String,
    pub work_date: String,
    pub status: String,
    pub last_error: Option<String>,
    pub plan_item_id: Option<i64>,
    pub task_external_id: Option<String>,
    pub task_title: Option<String>,
    pub published_at: Option<String>,
    pub reported_by: Option<String>,
    pub existing_task_id: Option<String>,
}

#[derive(Serialize)]
pub struct SupportDetail {
    pub can_edit: bool,
    pub capture: SupportRow,
    pub plan_item: Option<PlanItemRow>,
    pub worklog: Option<WorklogRow>,
    pub status_history: Vec<OutboxRow>,
}

#[derive(Serialize)]
pub struct PlanItemRow {
    pub id: i64,
    pub title: String,
    pub exec_date: Option<String>,
    pub priority: String,
    pub status: String,
    pub is_adhoc: bool,
}

#[derive(Serialize)]
pub struct WorklogRow {
    pub id: i64,
    pub work_date: String,
    pub hours: String,
    pub description: String,
    pub status: String,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub sent_at: Option<String>,
}

#[derive(Serialize)]
pub struct OutboxRow {
    pub id: i64,
    pub event_type: String,
    pub status: String,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub next_attempt_at: Option<String>,
    pub sent_at: Option<String>,
    pub created_at: String,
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

#[laravel::query]
pub struct SupportScope {
    pub status: Option<String>,
    pub employee: Option<i64>,
    pub page: Option<u32>,
}

#[laravel::input]
#[validate(anyone)]
pub struct SupportCaptureInput {
    #[validate(required, max_length(50))]
    pub product_code: String,
    #[validate(required, max_length(50))]
    pub module_code: String,
    #[validate(required, min_length(3), max_length(5000))]
    pub problem: String,
    #[validate(required, one_of(["chat_group", "pm", "qa", "client"]))]
    pub source: String,
    #[validate(required, decimal(0, 2), min_value(0.01), max_value(24))]
    pub hours: Decimal,
    #[validate(required, today_or_before)]
    pub work_date: Date,
    #[validate(max_length(200))]
    pub reported_by: Option<String>,
    #[validate(max_length(100))]
    pub existing_task_id: Option<String>,
}

/// The editable part of a capture; product, module and source are locked once captured.
#[laravel::input]
#[validate(anyone)]
pub struct SupportUpdateInput {
    #[validate(required, min_length(3), max_length(5000))]
    pub problem: String,
    #[validate(required, decimal(0, 2), min_value(0.01), max_value(24))]
    pub hours: Decimal,
    #[validate(required, today_or_before)]
    pub work_date: Date,
}

const PAGE_SIZE: u64 = 50;

/// Create a support capture and redirect back with a flash message.
pub async fn store(
    user: Authenticated<User>,
    taskmgr: Section<TaskMgr>,
    form: Valid<SupportCaptureInput>,
) -> laravel::Result<Redirect> {
    // Validate product_code exists and is synced
    let product_code = form.product_code.trim().to_string();
    let product_exists = crate::models::Product::query()
        .filter(crate::models::Product::product_code.eq(&product_code))
        .filter(crate::models::Product::is_synced.eq(true))
        .first()
        .await?
        .is_some();
    if !product_exists {
        invalid!(product_code => "Produk tidak ditemukan atau tidak disinkronkan.");
    }

    let module_code = form.module_code.trim().to_string();
    if module_code.is_empty() {
        invalid!(module_code => "Modul wajib dipilih.");
    }
    let module_exists = Module::query()
        .filter(Module::code.eq(&module_code))
        .filter(Module::product_code.eq(&product_code))
        .filter(Module::is_active.eq(true))
        .first()
        .await?
        .is_some();
    if !module_exists {
        invalid!(module_code => "Modul tidak ditemukan untuk produk ini atau tidak aktif.");
    }

    let input = CaptureInput {
        employee_id: user.id as i64,
        product_code,
        module_code: Some(module_code),
        problem: form.problem.trim().to_string(),
        source: form.source.clone(),
        hours: form.hours.clone(),
        work_date: form.work_date,
        reported_by: form
            .reported_by
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        existing_task_id: form
            .existing_task_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    };

    let capture = capture(&taskmgr, input).await?;

    let message = if capture.status == SUPPORT_PUBLISHED {
        "Dicatat dan dipublikasikan (task sudah ada)."
    } else {
        "Dicatat, diproses di background."
    };

    Ok(Redirect::back().with("success", message))
}

/// Index page: signed-in employee's captures (Lead: team + employee filter), newest first.
pub async fn index(user: Authenticated<User>, Query(scope): Query<SupportScope>) -> laravel::Result<Page> {
    let team = can_view_team(&user).await?;
    let employee_filter = if team {
        scope.employee
    } else if let Some(requested) = scope.employee {
        if requested != user.id as i64 {
            return Err(laravel::abort(404));
        }
        Some(user.id as i64)
    } else {
        Some(user.id as i64)
    };

    let status_filter = status_filter(scope.status.as_deref());
    let page = scope.page.unwrap_or(1).max(1);
    let offset = ((page - 1) * PAGE_SIZE as u32) as u64;

    let captures = capture_rows(employee_filter, status_filter.as_deref(), PAGE_SIZE, offset).await?;
    let total = capture_count(employee_filter, status_filter.as_deref()).await?;

    let employees = if team { employee_options().await? } else { Vec::new() };
    let products = product_options().await?;
    let modules_by_product = modules_by_product().await?;

    head::merge(Head::new().title("Support"));

    Ok(inertia::render(
        "Supports/Index",
        props! {
            captures,
            total,
            page,
            page_size => PAGE_SIZE,
            employee_id => employee_filter.unwrap_or(user.id as i64),
            can_view_team => team,
            employees,
            products,
            modulesByProduct => modules_by_product,
            status_filter => status_filter.unwrap_or_default(),
            statuses => crate::models::support_capture::STATUSES.to_vec(),
            sources => crate::models::support_capture::SOURCES.to_vec(),
        },
    ))
}

/// Detail page for a single capture.
pub async fn show(user: Authenticated<User>, capture: SupportCapture) -> laravel::Result<Page> {
    user.authorize(SupportCapturePolicy::view, &capture).await?;

    let detail = build_detail(&capture, user.id as i64).await?;

    head::merge(Head::new().title(format!("Support #{}", capture.id)));

    Ok(inertia::render("Supports/Show", props! { detail }))
}

/// Edit form for a capture the signed-in employee wrote.
pub async fn edit(user: Authenticated<User>, capture: SupportCapture) -> laravel::Result<Page> {
    user.authorize(SupportCapturePolicy::update, &capture).await?;

    let detail = build_detail(&capture, user.id as i64).await?;

    head::merge(Head::new().title(format!("Edit Support #{}", capture.id)));

    Ok(inertia::render("Supports/Edit", props! { detail }))
}

/// Update note, hours and date; the plan row and the worklog follow.
pub async fn update(
    user: Authenticated<User>,
    taskmgr: Section<TaskMgr>,
    capture: SupportCapture,
    Valid(form): Valid<SupportUpdateInput>,
) -> laravel::Result<Redirect> {
    user.authorize(SupportCapturePolicy::update, &capture).await?;

    let id = capture.id;
    let changes = CaptureChanges {
        problem: form.problem,
        hours: form.hours,
        work_date: form.work_date,
    };
    update_capture(capture, &taskmgr, &TaskMgrWeb, changes).await?;

    Ok(Redirect::to(format!("/supports/{id}")).with("success", "Catatan support diperbarui."))
}

async fn build_detail(capture: &SupportCapture, viewer_id: i64) -> laravel::Result<SupportDetail> {
    let employee = User::find(capture.employee_id as u64)
        .await?
        .ok_or_else(|| laravel::Error::msg("Employee not found"))?;

    let product = crate::models::Product::query()
        .filter(crate::models::Product::product_code.eq(&capture.product_code))
        .first()
        .await?;

    let task_ref = ref_of("support_capture", capture.id, "taskmgr").await?;
    let task_title = if let Some(ref ref_row) = task_ref {
        crate::models::TaskCache::query()
            .filter(crate::models::TaskCache::system.eq("taskmgr"))
            .filter(crate::models::TaskCache::external_id.eq(&ref_row.external_id))
            .first()
            .await?
            .map(|t| t.title)
    } else {
        None
    };

    let capture_row = SupportRow {
        id: capture.id,
        employee_id: capture.employee_id,
        employee_name: employee.name,
        product_code: capture.product_code.clone(),
        product_name: product.map(|p| p.name),
        module_code: capture.module_code.clone(),
        problem: capture.problem.clone(),
        source: capture.source.clone(),
        hours: capture.hours.normalized().to_string(),
        work_date: capture.work_date.to_string(),
        status: capture.status.clone(),
        last_error: capture.last_error.clone(),
        plan_item_id: capture.plan_item_id,
        task_external_id: task_ref.as_ref().map(|r| r.external_id.clone()),
        task_title,
        published_at: capture.published_at.map(|ts| ts.format("%Y-%m-%d %H:%M")),
        reported_by: capture.reported_by.clone(),
        existing_task_id: None,
    };

    let plan_item = if let Some(plan_item_id) = capture.plan_item_id {
        let item = PlanItem::find(plan_item_id as u64)
            .await?
            .ok_or_else(|| laravel::Error::msg("Plan item not found"))?;
        Some(PlanItemRow {
            id: item.id,
            title: item.title,
            exec_date: item.exec_date.map(|d| d.to_string()),
            priority: item.priority,
            status: item.status,
            is_adhoc: item.is_adhoc,
        })
    } else {
        None
    };

    let worklog = worklog_of(capture).await?.map(|entry| WorklogRow {
        id: entry.id,
        work_date: entry.work_date.to_string(),
        hours: entry.hours.normalized().to_string(),
        description: entry.description,
        status: entry.status,
        attempts: entry.attempts,
        last_error: entry.last_error,
        sent_at: entry.sent_at.map(|ts| ts.format("%Y-%m-%d %H:%M")),
    });

    let outbox_rows = crate::models::IntegrationOutbox::query()
        .filter(crate::models::IntegrationOutbox::entity_type.eq("support_capture"))
        .filter(crate::models::IntegrationOutbox::entity_id.eq(capture.id))
        .order_by(crate::models::IntegrationOutbox::created_at)
        .get()
        .await?;

    let status_history = outbox_rows
        .into_iter()
        .map(|row| OutboxRow {
            id: row.id,
            event_type: row.event_type,
            status: row.status,
            attempts: row.attempts,
            last_error: row.last_error,
            next_attempt_at: row.next_attempt_at.map(|ts| ts.format("%Y-%m-%d %H:%M")),
            sent_at: row.sent_at.map(|ts| ts.format("%Y-%m-%d %H:%M")),
            created_at: row.created_at.format("%Y-%m-%d %H:%M"),
        })
        .collect();

    Ok(SupportDetail {
        can_edit: capture.employee_id == viewer_id,
        capture: capture_row,
        plan_item,
        worklog,
        status_history,
    })
}

async fn capture_rows(
    employee_id: Option<i64>,
    status: Option<&str>,
    limit: u64,
    offset: u64,
) -> laravel::Result<Vec<SupportRow>> {
    let mut query = SupportCapture::query()
        .order_by(SupportCapture::created_at.desc())
        .order_by(SupportCapture::id.desc());

    if let Some(employee_id) = employee_id {
        query = query.filter(SupportCapture::employee_id.eq(employee_id));
    }
    if let Some(status) = status {
        query = query.filter(SupportCapture::status.eq(status));
    }

    let captures = query.limit(limit).offset(offset).get().await?;

    let employee_ids: Vec<i64> = captures.iter().map(|c| c.employee_id).collect();
    let employees = User::query()
        .filter(User::id.is_in(employee_ids.iter().map(|&id| id as u64).collect::<Vec<_>>()))
        .get()
        .await?;
    let employee_map: std::collections::HashMap<i64, String> =
        employees.into_iter().map(|e| (e.id as i64, e.name)).collect();

    let product_codes: Vec<String> = captures.iter().map(|c| c.product_code.clone()).collect();
    let products = crate::models::Product::query()
        .filter(crate::models::Product::product_code.is_in(product_codes))
        .get()
        .await?;
    let product_map: std::collections::HashMap<String, String> =
        products.into_iter().map(|p| (p.product_code, p.name)).collect();

    let capture_ids: Vec<i64> = captures.iter().map(|c| c.id).collect();
    let task_refs = crate::models::ExternalRef::query()
        .filter(crate::models::ExternalRef::system.eq("taskmgr"))
        .filter(crate::models::ExternalRef::entity_type.eq("support_capture"))
        .filter(crate::models::ExternalRef::entity_id.is_in(capture_ids.clone()))
        .get()
        .await?;
    let task_ref_map: std::collections::HashMap<i64, String> =
        task_refs.into_iter().map(|r| (r.entity_id, r.external_id)).collect();

    let task_external_ids: Vec<String> = task_ref_map.values().cloned().collect();
    let tasks = crate::models::TaskCache::query()
        .filter(crate::models::TaskCache::system.eq("taskmgr"))
        .filter(crate::models::TaskCache::external_id.is_in(task_external_ids))
        .get()
        .await?;
    let task_title_map: std::collections::HashMap<String, String> =
        tasks.into_iter().map(|t| (t.external_id, t.title)).collect();

    Ok(captures
        .into_iter()
        .map(|c| {
            let product_code = c.product_code.clone();
            let task_external_id = task_ref_map.get(&c.id).cloned();
            SupportRow {
                id: c.id,
                employee_id: c.employee_id,
                employee_name: employee_map
                    .get(&c.employee_id)
                    .cloned()
                    .unwrap_or_else(|| format!("#{}", c.employee_id)),
                product_code: product_code.clone(),
                product_name: product_map.get(&product_code).cloned(),
                module_code: c.module_code,
                problem: c.problem,
                source: c.source,
                hours: c.hours.normalized().to_string(),
                work_date: c.work_date.to_string(),
                status: c.status,
                last_error: c.last_error,
                plan_item_id: c.plan_item_id,
                task_external_id: task_external_id.clone(),
                task_title: task_external_id.and_then(|id| task_title_map.get(&id).cloned()),
                published_at: c.published_at.map(|ts| ts.format("%Y-%m-%d %H:%M")),
                reported_by: c.reported_by,
                existing_task_id: None,
            }
        })
        .collect())
}

async fn capture_count(employee_id: Option<i64>, status: Option<&str>) -> laravel::Result<u64> {
    let mut query = SupportCapture::query();
    if let Some(employee_id) = employee_id {
        query = query.filter(SupportCapture::employee_id.eq(employee_id));
    }
    if let Some(status) = status {
        query = query.filter(SupportCapture::status.eq(status));
    }
    query.count().await
}

async fn can_view_team(user: &User) -> laravel::Result<bool> {
    Ok(user.can(permission_to("team.view"), ()).await.unwrap_or(false))
}

fn status_filter(status: Option<&str>) -> Option<String> {
    match status.map(str::trim).filter(|status| !status.is_empty()) {
        Some(status) if crate::models::support_capture::STATUSES.contains(&status) => Some(status.to_string()),
        _ => None,
    }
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

async fn modules_by_product() -> laravel::Result<std::collections::HashMap<String, Vec<serde_json::Value>>> {
    let modules = Module::query()
        .filter(Module::is_active.eq(true))
        .order_by(Module::product_code)
        .order_by(Module::code)
        .get()
        .await?;

    Ok(modules.into_iter().fold(
        std::collections::HashMap::new(),
        |mut acc: std::collections::HashMap<String, Vec<serde_json::Value>>, module| {
            acc.entry(module.product_code).or_default().push(serde_json::json!({
                "code": module.code,
                "name": module.name,
            }));
            acc
        },
    ))
}

async fn product_options() -> laravel::Result<Vec<ProductOption>> {
    let products = crate::models::Product::query()
        .filter(crate::models::Product::is_synced.eq(true))
        .order_by(crate::models::Product::name)
        .order_by(crate::models::Product::id)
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
