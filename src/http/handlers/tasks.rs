use crate::actions::task_actions::{TaskAction, queue_task_action, queued_actions};
use crate::config::services::TaskMgr;
use crate::http::handlers::worklogs;
use crate::integration::taskmgr::tasks::fetch_task_detail;
use crate::models::{Product, TaskCache, User};
use laravel::auth::{Access, Authenticated, policy};
use laravel::config::Section;
use laravel::db::{self, Builder, Condition, col};
use laravel::head::{self, Head};
use laravel::http::Response;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use laravel::validation::Valid;
use serde::Serialize;

const EXPORT_LIMIT: u64 = 10_000;
const UNASSIGNED: &str = "__unassigned__";
const ALL_STATUSES: &str = "__all__";

/// Cross-product task list. Multi-value filters arrive comma separated, so the query string stays
/// readable and shareable (`?product=PRD-1,PRD-2&status=OPEN,HOLD`).
#[laravel::query]
#[derive(Serialize)]
pub struct TaskFilters {
    pub product: Option<String>,
    pub status: Option<String>,
    pub assignee: Option<String>,
    pub q: Option<String>,
    pub reported_from: Option<Date>,
    pub reported_to: Option<Date>,
    #[default = "reported".to_string()]
    #[validate(one_of("reported", "status"))]
    pub sort: String,
}

impl TaskFilters {
    fn products(&self) -> Vec<String> {
        split_list(self.product.as_deref())
    }

    fn statuses(&self) -> Vec<String> {
        split_list(self.status.as_deref())
    }

    fn assignees(&self) -> Vec<String> {
        split_list(self.assignee.as_deref())
    }

    fn search(&self) -> Option<&str> {
        self.q.as_deref().map(str::trim).filter(|term| !term.is_empty())
    }
}

#[derive(Serialize)]
pub struct AppliedFilters {
    pub product: Vec<String>,
    pub status: Vec<String>,
    pub assignee: Vec<String>,
    pub q: String,
    pub reported_from: Option<String>,
    pub reported_to: Option<String>,
    pub sort: String,
}

#[derive(Serialize)]
pub struct ProductOption {
    pub code: String,
    pub name: String,
}

#[derive(Serialize)]
pub struct FilterOptions {
    pub products: Vec<ProductOption>,
    pub statuses: Vec<String>,
    pub assignees: Vec<String>,
}

pub async fn index(user: Authenticated<User>, Query(filters): Query<TaskFilters>) -> laravel::Result<Page> {
    let products = synced_products().await?;
    let codes = product_codes(&products);

    // Get product codes to fetch from (selected products or all synced)
    let product_codes = if filters.products().is_empty() {
        codes.clone()
    } else {
        filters.products()
    };

    // Get all tasks for the selected products first
    let all_tasks = TaskCache::query()
        .filter(TaskCache::product_code.is_in(product_codes.clone()))
        .order_by(TaskCache::created_at.desc())
        .order_by(TaskCache::id.desc())
        .get()
        .await?;

    // Apply filters to get matching tasks
    let filtered_tasks = apply_filters(&filters, &all_tasks)?;

    // Include parent tasks of matching children (recursively) for tree display
    let tasks_with_parents = include_parent_tasks(&filtered_tasks, &all_tasks)?;

    let options = filter_options(products, &codes).await?;

    // Resolve assignee names from users table
    let enriched_tasks = resolve_assignee_names(&tasks_with_parents).await?;

    let task_actions = queued_actions(&tasks_with_parents).await?;
    let worklog_entries = worklogs::recent_entries(&user).await?;
    let worklog_session = worklogs::session_ready(&user).await?;

    head::merge(Head::new().title("Task"));

    Ok(inertia::render(
        "Tasks/Index",
        props! {
            tasks => enriched_tasks,
            filters => applied_filters(&filters),
            options,
            task_actions,
            worklogs => worklog_entries,
            worklog_session,
        },
    ))
}

pub async fn export(_user: Authenticated<User>, Query(filters): Query<TaskFilters>) -> laravel::Result<Response> {
    let products = synced_products().await?;
    let codes = product_codes(&products);
    let rows = filtered_tasks(&filters, &codes)?.limit(EXPORT_LIMIT).get().await?;

    let body = tab_separated(&rows, &products);
    let disposition = format!("attachment; filename=\"tasks-{}.tsv\"", laravel::time::today());

    Ok(body.with_headers([
        ("content-type", "text/tab-separated-values; charset=utf-8".to_string()),
        ("content-disposition", disposition),
    ]))
}

fn filtered_tasks(filters: &TaskFilters, codes: &[String]) -> laravel::Result<Builder<TaskCache>> {
    let query = TaskCache::query().filter(db::all(task_conditions(filters, codes)?));

    Ok(match filters.sort.as_str() {
        "status" => query.order_by(TaskCache::status).order_by(TaskCache::id.desc()),
        _ => query
            .order_by(TaskCache::created_at.desc())
            .order_by(TaskCache::id.desc()),
    })
}

/// Apply filters to an in-memory task list (for parent inclusion logic).
fn apply_filters(filters: &TaskFilters, tasks: &[TaskCache]) -> laravel::Result<Vec<TaskCache>> {
    let product_codes = filters.products();
    let statuses = filters.statuses();
    let every_status = statuses.iter().any(|status| status.eq_ignore_ascii_case(ALL_STATUSES));
    let assignees = filters.assignees();
    let assigned: Vec<String> = assignees
        .iter()
        .filter(|assignee| *assignee != UNASSIGNED)
        .cloned()
        .collect();
    let search_term = filters.search();

    let mut result: Vec<TaskCache> = tasks
        .iter()
        .filter(|task| {
            // Product filter
            if !product_codes.is_empty() && !product_codes.contains(&task.product_code) {
                return false;
            }

            // Status filter
            if !every_status {
                if statuses.is_empty() && task.status.eq_ignore_ascii_case("deleted") {
                    return false;
                }
                if !statuses.is_empty() && !statuses.contains(&task.status) {
                    return false;
                }
            }

            // Assignee filter
            if !assignees.is_empty() {
                let assignee = task.taken_by_user_id.as_deref().or(task.pre_assigned_user_id.as_deref());
                let is_unassigned = assignee.is_none();
                let match_assigned = assignee.map(|a| assigned.iter().any(|s| s == a)).unwrap_or(false);
                let match_unassigned = is_unassigned && assignees.iter().any(|a| a == UNASSIGNED);
                if !match_assigned && !match_unassigned {
                    return false;
                }
            }

            // Search filter
            if let Some(term) = search_term {
                let term = term.to_lowercase();
                let haystack = format!(
                    "{} {} {} {}",
                    task.external_id,
                    task.title,
                    task.taken_by_user_id.as_deref().unwrap_or(""),
                    task.pre_assigned_user_id.as_deref().unwrap_or("")
                ).to_lowercase();
                if !haystack.contains(&term) {
                    return false;
                }
            }

            // Date range filter
            if let Some(from) = filters.reported_from {
                if task.created_at < day_start(from).unwrap_or_default() {
                    return false;
                }
            }
            if let Some(to) = filters.reported_to {
                if task.created_at > day_start(to).unwrap_or_default() {
                    return false;
                }
            }

            true
        })
        .cloned()
        .collect();

    // Sort
    match filters.sort.as_str() {
        "status" => result.sort_by(|a, b| a.status.cmp(&b.status).then_with(|| b.id.cmp(&a.id))),
        _ => result.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id))),
    }

    Ok(result)
}

/// Include parent tasks of matching children (recursively) for tree display.
fn include_parent_tasks(matching: &[TaskCache], all_tasks: &[TaskCache]) -> laravel::Result<Vec<TaskCache>> {
    let mut included: std::collections::HashSet<String> = matching.iter().map(|t| t.external_id.clone()).collect();
    let mut queue: Vec<String> = matching.iter().map(|t| t.external_id.clone()).collect();

    // Build lookup map for all tasks
    let task_map: std::collections::HashMap<String, &TaskCache> = all_tasks
        .iter()
        .map(|t| (t.external_id.clone(), t))
        .collect();

    // Walk up parent chain for each matching task
    while let Some(external_id) = queue.pop() {
        if let Some(task) = task_map.get(&external_id) {
            if let Some(parent_id) = &task.parent_external_id {
                if included.insert(parent_id.clone()) {
                    queue.push(parent_id.clone());
                }
            }
        }
    }

    // Collect all included tasks, preserving original sort order (by created_at desc)
    let mut result: Vec<TaskCache> = all_tasks
        .iter()
        .filter(|t| included.contains(&t.external_id))
        .cloned()
        .collect();

    Ok(result)
}

/// DELETED tasks stay out of the list unless the filter asks for them, because a deleted task in
/// TaskMgr is a tombstone rather than work someone still tracks.
fn task_conditions(filters: &TaskFilters, codes: &[String]) -> laravel::Result<Vec<Condition>> {
    let mut conditions = vec![col("product_code").is_in(codes)];

    let products = filters.products();
    if !products.is_empty() {
        conditions.push(col("product_code").is_in(products));
    }

    let statuses = filters.statuses();
    let every_status = statuses.iter().any(|status| status.eq_ignore_ascii_case(ALL_STATUSES));
    if !every_status {
        if statuses.is_empty() {
            conditions.push(db::raw!("lower(status) <> 'deleted'").into());
        } else {
            conditions.push(col("status").is_in(statuses));
        }
    }

    let assignees = filters.assignees();
    let assigned: Vec<String> = assignees
        .iter()
        .filter(|assignee| *assignee != UNASSIGNED)
        .cloned()
        .collect();
    let mut assignee_conditions = Vec::new();
    if !assigned.is_empty() {
        assignee_conditions.push(
            col("taken_by_user_id").is_in(assigned.clone())
                | (col("taken_by_user_id").is_null() & col("pre_assigned_user_id").is_in(assigned)),
        );
    }
    if assignees.iter().any(|assignee| assignee == UNASSIGNED) {
        assignee_conditions.push(col("taken_by_user_id").is_null() & col("pre_assigned_user_id").is_null());
    }
    if !assignee_conditions.is_empty() {
        conditions.push(db::any(assignee_conditions));
    }

    if let Some(term) = filters.search() {
        conditions.push(
            col("external_id").contains(term)
                | col("title").contains(term)
                | col("taken_by_user_id").contains(term)
                | col("pre_assigned_user_id").contains(term),
        );
    }
    if let Some(from) = filters.reported_from {
        conditions.push(col("created_at").ge(day_start(from)?));
    }
    if let Some(to) = filters.reported_to {
        conditions.push(col("created_at").lt(day_start(to.tomorrow()?)?));
    }

    Ok(conditions)
}

async fn filter_options(products: Vec<Product>, codes: &[String]) -> laravel::Result<FilterOptions> {
    let mut statuses: Vec<String> = db::table("tasks_cache")
        .filter(col("product_code").is_in(codes))
        .distinct()
        .order_by("status")
        .pluck("status")
        .await?;

    // Always include DELETED so users can explicitly filter for it
    if !statuses.iter().any(|s| s.eq_ignore_ascii_case("DELETED")) {
        statuses.push("DELETED".to_string());
    }

    let assignee_columns: Vec<(Option<String>, Option<String>)> = db::table("tasks_cache")
        .select(["taken_by_user_id", "pre_assigned_user_id"])
        .filter(col("product_code").is_in(codes))
        .distinct()
        .get()
        .await?;

    let mut assignees: Vec<String> = assignee_columns
        .into_iter()
        .filter_map(|(taken_by, pre_assigned)| taken_by.or(pre_assigned))
        .collect();
    assignees.sort();
    assignees.dedup();

    Ok(FilterOptions {
        products: products
            .into_iter()
            .map(|product| ProductOption {
                code: product.product_code,
                name: product.name,
            })
            .collect(),
        statuses,
        assignees,
    })
}

/// Pages read the local mirror only, so a task counts only while its product is still synced.
async fn synced_products() -> laravel::Result<Vec<Product>> {
    Product::query()
        .filter(Product::is_synced.eq(true))
        .order_by(Product::name)
        .get()
        .await
}

fn product_codes(products: &[Product]) -> Vec<String> {
    products.iter().map(|product| product.product_code.clone()).collect()
}

fn applied_filters(filters: &TaskFilters) -> AppliedFilters {
    AppliedFilters {
        product: filters.products(),
        status: filters.statuses(),
        assignee: filters.assignees(),
        q: filters.search().unwrap_or_default().to_string(),
        reported_from: filters.reported_from.map(|date| date.to_string()),
        reported_to: filters.reported_to.map(|date| date.to_string()),
        sort: filters.sort.clone(),
    }
}

fn tab_separated(tasks: &[TaskCache], products: &[Product]) -> String {
    let mut lines = vec![
        [
            "Status", "Task ID", "Title", "Product", "Module", "Type", "Severity", "Assignee", "Reported", "Dev Done",
            "QC Done", "Synced",
        ]
        .join("\t"),
    ];

    for task in tasks {
        let product_name = products
            .iter()
            .find(|product| product.product_code == task.product_code)
            .map(|product| product.name.as_str())
            .unwrap_or_default();

        lines.push(
            [
                task.status.clone(),
                task.external_id.clone(),
                cell(&task.title),
                format!("{} {product_name}", task.product_code).trim().to_string(),
                optional(&task.module_code),
                optional(&task.type_code),
                optional(&task.severity_code),
                task.taken_by_user_id
                    .clone()
                    .or_else(|| task.pre_assigned_user_id.clone())
                    .unwrap_or_else(|| "Unassigned".to_string()),
                date_cell(task.created_at),
                date_cell_opt(task.dev_done_at),
                date_cell_opt(task.qc_done_at),
                date_cell_opt(task.synced_at),
            ]
            .join("\t"),
        );
    }

    lines.join("\n")
}

fn split_list(value: Option<&str>) -> Vec<String> {
    value
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

/// Resolve TaskMgr user IDs to employee names from local users table.
async fn resolve_assignee_names(tasks: &[TaskCache]) -> laravel::Result<Vec<serde_json::Value>> {
    // Collect all unique TaskMgr user IDs from tasks
    let mut user_ids = std::collections::HashSet::new();
    for task in tasks {
        if let Some(id) = &task.taken_by_user_id {
            user_ids.insert(id.clone());
        }
        if let Some(id) = &task.pre_assigned_user_id {
            user_ids.insert(id.clone());
        }
    }

    // Batch fetch names from users table
    let mut name_map = std::collections::HashMap::new();
    if !user_ids.is_empty() {
        let users = User::query()
            .filter(User::taskmgr_user_id.is_in(user_ids.into_iter().collect::<Vec<_>>()))
            .get()
            .await?;
        for user in users {
            if let Some(tm_id) = user.taskmgr_user_id {
                name_map.insert(tm_id, user.name);
            }
        }
    }

    // Build enriched task objects with assignee names
    let mut enriched = Vec::with_capacity(tasks.len());
    for task in tasks {
        let taken_name = task.taken_by_user_id.as_ref().and_then(|id| name_map.get(id).cloned());
        let pre_name = task.pre_assigned_user_id.as_ref().and_then(|id| name_map.get(id).cloned());

        let assignee_name = taken_name
            .clone()
            .or_else(|| pre_name.clone())
            .unwrap_or_else(|| "Unassigned".to_string());

        enriched.push(serde_json::json!({
            "id": task.id,
            "external_id": task.external_id,
            "title": task.title,
            "product_code": task.product_code,
            "module_code": task.module_code,
            "type_code": task.type_code,
            "severity_code": task.severity_code,
            "status": task.status,
            "pre_assigned_user_id": task.pre_assigned_user_id,
            "taken_by_user_id": task.taken_by_user_id,
            "assignee_name": assignee_name,
            "taken_by_name": taken_name,
            "pre_assigned_name": pre_name,
            "dev_done_at": task.dev_done_at,
            "qc_done_at": task.qc_done_at,
            "created_at": task.created_at,
            "updated_at": task.updated_at,
            "synced_at": task.synced_at,
            "parent_external_id": task.parent_external_id,
            "is_subtask": task.is_subtask,
            "blocked": task.blocked,
        }));
    }
    Ok(enriched)
}

fn day_start(date: Date) -> laravel::Result<Timestamp> {
    Ok(format!("{date}T00:00:00Z").parse()?)
}

fn cell(value: &str) -> String {
    value.replace(['\t', '\n', '\r'], " ")
}

fn optional(value: &Option<String>) -> String {
    value.as_deref().map(cell).unwrap_or_default()
}

fn date_cell(date: Timestamp) -> String {
    date.format("%Y-%m-%d")
}

fn date_cell_opt(date: Option<Timestamp>) -> String {
    date.map(date_cell).unwrap_or_default()
}

pub struct TaskPolicy;

#[policy]
impl TaskPolicy {
    pub async fn manage(_user: &User) -> Access {
        // Any authenticated user can act on tasks; per-action rules live in the action layer.
        Access::allow()
    }
}

#[laravel::input]
#[validate(authorize(TaskPolicy::manage))]
pub struct TaskActionInput {
    pub external_id: String,
}

pub async fn take(user: Authenticated<User>, Valid(input): Valid<TaskActionInput>) -> laravel::Result<Redirect> {
    let task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(&input.external_id))
        .first()
        .await?;

    let task = task.ok_or_else(|| laravel::Error::msg("Task tidak ditemukan"))?;

    match queue_task_action(&user, &task, TaskAction::Take).await {
        Ok(_) => Ok(Redirect::back().with("success", "Permintaan ambil task dikirim ke TaskMgr")),
        Err(error) => Ok(Redirect::back().with("error", error.to_string())),
    }
}

pub async fn dev_done(user: Authenticated<User>, Valid(input): Valid<TaskActionInput>) -> laravel::Result<Redirect> {
    let task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(&input.external_id))
        .first()
        .await?;

    let task = task.ok_or_else(|| laravel::Error::msg("Task tidak ditemukan"))?;

    match queue_task_action(&user, &task, TaskAction::DevDone).await {
        Ok(_) => Ok(Redirect::back().with("success", "Permintaan Dev Done dikirim ke TaskMgr")),
        Err(error) => Ok(Redirect::back().with("error", error.to_string())),
    }
}

pub async fn detail(
    _user: Authenticated<User>,
    taskmgr: Section<TaskMgr>,
    Params(external_id): Params<String>,
) -> laravel::Result<Response> {
    let task = fetch_task_detail(&taskmgr, &external_id).await?;

    Ok(Response::new(Json(task)))
}
