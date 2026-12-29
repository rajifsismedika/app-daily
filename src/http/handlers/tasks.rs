use crate::actions::task_actions::{TaskAction, flash_message, perform_task_action, queued_actions};
use crate::actions::task_assignment_events::{AssignmentEventRow, recent_for_task};
use crate::config::services::TaskMgr;
use crate::http::handlers::{plans, worklogs};
use crate::integration::taskmgr::{
    TaskMgrAttachment, TaskMgrMessage, TaskMgrTask, fetch_task_detail, fetch_task_discussion, upsert_tasks,
};
use crate::models::{Product, TaskCache, TaskDetailCache, User};
use laravel::auth::{Access, Authenticated, policy};
use laravel::config::Section;
use laravel::db::{self, Builder, Condition, col};
use laravel::head::{self, Head};
use laravel::http::Response;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use laravel::validation::Valid;
use serde::{Deserialize, Serialize};
use serde_json::json;
use spatie_permission::permission_to;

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
    #[validate(one_of(["reported", "status"]))]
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

#[derive(Serialize)]
pub struct EmployeeOption {
    pub id: u64,
    pub name: String,
    pub taskmgr_user_id: String,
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
        .order_by(db::raw!("coalesce(reported_at, created_at)").desc())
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
    let can_add_to_plan = plans::can_create(&user).await?;
    let can_take_over = can_take_over(&user).await?;
    let can_assign = can_assign(&user).await?;
    let can_sync_products = user.can(permission_to("products.sync"), ()).await.unwrap_or(false);
    let employees = assignable_employees().await?;
    let current_taskmgr_user_id = user.taskmgr_user_id.clone();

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
            can_add_to_plan,
            can_take_over,
            can_assign,
            can_sync_products,
            employees,
            current_taskmgr_user_id,
            auth => json!({
                "id": user.id,
                "name": user.name,
                "level": user.level,
                "taskmgrUsername": user.taskmgr_user_id,
            }),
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
            .order_by(db::raw!("coalesce(reported_at, created_at)").desc())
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
    let reported_from = filters.reported_from.map(day_start).transpose()?;
    let reported_to_exclusive = filters
        .reported_to
        .map(|date| date.tomorrow().map_err(laravel::Error::from).and_then(day_start))
        .transpose()?;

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
                let assignee = task
                    .taken_by_user_id
                    .as_deref()
                    .or(task.pre_assigned_user_id.as_deref());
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
                )
                .to_lowercase();
                if !haystack.contains(&term) {
                    return false;
                }
            }

            // Date range filter (inclusive of the whole `reported_to` day)
            let reported_at = task.reported_at.unwrap_or(task.created_at);
            if let Some(from) = reported_from
                && reported_at < from
            {
                return false;
            }
            if let Some(exclusive) = reported_to_exclusive
                && reported_at >= exclusive
            {
                return false;
            }

            true
        })
        .cloned()
        .collect();

    // Sort
    match filters.sort.as_str() {
        "status" => result.sort_by(|a, b| a.status.cmp(&b.status).then_with(|| b.id.cmp(&a.id))),
        _ => result.sort_by(|a, b| {
            b.reported_at
                .unwrap_or(b.created_at)
                .cmp(&a.reported_at.unwrap_or(a.created_at))
                .then_with(|| b.id.cmp(&a.id))
        }),
    }

    Ok(result)
}

/// Include parent tasks of matching children (recursively) for tree display.
fn include_parent_tasks(matching: &[TaskCache], all_tasks: &[TaskCache]) -> laravel::Result<Vec<TaskCache>> {
    let mut included: std::collections::HashSet<String> = matching.iter().map(|t| t.external_id.clone()).collect();
    let mut queue: Vec<String> = matching.iter().map(|t| t.external_id.clone()).collect();

    // Build lookup map for all tasks
    let task_map: std::collections::HashMap<String, &TaskCache> =
        all_tasks.iter().map(|t| (t.external_id.clone(), t)).collect();

    // Walk up parent chain for each matching task
    while let Some(external_id) = queue.pop() {
        if let Some(task) = task_map.get(&external_id)
            && let Some(parent_id) = &task.parent_external_id
            && included.insert(parent_id.clone())
        {
            queue.push(parent_id.clone());
        }
    }

    // Collect all included tasks, preserving original sort order (by created_at desc)
    let result: Vec<TaskCache> = all_tasks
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
        let from = day_start(from)?;
        conditions.push(col("reported_at").ge(from) | (col("reported_at").is_null() & col("created_at").ge(from)));
    }
    if let Some(to) = filters.reported_to {
        let before = day_start(to.tomorrow()?)?;
        conditions.push(col("reported_at").lt(before) | (col("reported_at").is_null() & col("created_at").lt(before)));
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
                date_cell(task.reported_at.unwrap_or(task.created_at)),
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
        if let Some(id) = &task.reported_by_user_id {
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
        let pre_name = task
            .pre_assigned_user_id
            .as_ref()
            .and_then(|id| name_map.get(id).cloned());

        let assignee_name = taken_name.clone().or_else(|| pre_name.clone());
        let reported_by_name = task.reported_by_name.clone().or_else(|| {
            task.reported_by_user_id
                .as_ref()
                .and_then(|id| name_map.get(id).cloned())
        });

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
            "reported_by_name": reported_by_name,
            "taken_by_name": taken_name,
            "pre_assigned_name": pre_name,
            "dev_done_at": task.dev_done_at,
            "qc_done_at": task.qc_done_at,
            "created_at": task.created_at,
            "reported_at": task.reported_at,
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

/// Whether the page may offer the takeover button at all; the action re-checks per task.
async fn can_take_over(user: &User) -> laravel::Result<bool> {
    Ok(user.can(permission_to("tasks.takeover"), ()).await.unwrap_or(false))
}

/// Whether the page may offer the assign control at all; the action re-checks per task.
async fn can_assign(user: &User) -> laravel::Result<bool> {
    Ok(user.can(permission_to("tasks.assign"), ()).await.unwrap_or(false))
}

/// Users with a TaskMgr account, for the assign picker. Local mirror only.
async fn assignable_employees() -> laravel::Result<Vec<EmployeeOption>> {
    let users = User::query()
        .filter(User::taskmgr_user_id.is_not_null())
        .order_by(User::name)
        .order_by(User::id)
        .get()
        .await?;

    Ok(users
        .into_iter()
        .filter_map(|user| {
            let taskmgr_user_id = user.taskmgr_user_id?;
            Some(EmployeeOption {
                id: user.id,
                name: user.name,
                taskmgr_user_id,
            })
        })
        .collect())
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

pub async fn take(
    user: Authenticated<User>,
    taskmgr: Section<TaskMgr>,
    Valid(input): Valid<TaskActionInput>,
) -> laravel::Result<Redirect> {
    let task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(&input.external_id))
        .first()
        .await?;

    let task = task.ok_or_else(|| laravel::Error::msg("Task tidak ditemukan"))?;

    act(&user, &task, TaskAction::Take, &taskmgr).await
}

pub async fn take_over(
    user: Authenticated<User>,
    taskmgr: Section<TaskMgr>,
    Valid(input): Valid<TaskActionInput>,
) -> laravel::Result<Redirect> {
    user.authorize(permission_to("tasks.takeover"), ()).await?;

    let task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(&input.external_id))
        .first()
        .await?;

    let task = task.ok_or_else(|| laravel::Error::msg("Task tidak ditemukan"))?;

    act(&user, &task, TaskAction::TakeOver, &taskmgr).await
}

#[laravel::input]
#[validate(authorize(TaskPolicy::manage))]
pub struct TaskAssignInput {
    pub external_id: String,
    pub target_employee_id: i64,
}

pub async fn assign(
    user: Authenticated<User>,
    taskmgr: Section<TaskMgr>,
    Valid(input): Valid<TaskAssignInput>,
) -> laravel::Result<Redirect> {
    user.authorize(permission_to("tasks.assign"), ()).await?;

    let task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(&input.external_id))
        .first()
        .await?;

    let task = task.ok_or_else(|| laravel::Error::msg("Task tidak ditemukan"))?;

    let action = TaskAction::Assign {
        target_employee_id: input.target_employee_id,
    };
    act(&user, &task, action, &taskmgr).await
}

pub async fn dev_done(
    user: Authenticated<User>,
    taskmgr: Section<TaskMgr>,
    Valid(input): Valid<TaskActionInput>,
) -> laravel::Result<Redirect> {
    let task = TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(&input.external_id))
        .first()
        .await?;

    let task = task.ok_or_else(|| laravel::Error::msg("Task tidak ditemukan"))?;

    act(&user, &task, TaskAction::DevDone, &taskmgr).await
}

/// Run the action inline against TaskMgr and flash what happened.
async fn act(user: &User, task: &TaskCache, action: TaskAction, taskmgr: &TaskMgr) -> laravel::Result<Redirect> {
    let outcome = perform_task_action(user, task, action.clone(), taskmgr).await?;
    let (key, message) = flash_message(&action, &outcome);
    Ok(Redirect::back().with(key, message))
}

/// Live TaskMgr view of one task plus its discussion thread. The page merges this over the fields it
/// already holds from the local mirror, so an unavailable TaskMgr still leaves a usable panel.
#[derive(Serialize)]
pub struct TaskDetailResponse {
    pub available: bool,
    pub message: Option<String>,
    pub task: Option<TaskDetail>,
    pub discussion: Vec<DiscussionMessage>,
    /// Local change-detection history; present even when TaskMgr is unreachable.
    pub assignment_events: Vec<AssignmentEventRow>,
    /// True when the response comes from the local cache because TaskMgr was unreachable.
    pub stale: bool,
    /// Timestamp of the cached data when stale is true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cached_at: Option<String>,
}

impl TaskDetailResponse {
    fn unavailable(message: &str) -> Self {
        Self {
            available: false,
            message: Some(message.to_string()),
            task: None,
            discussion: Vec::new(),
            assignment_events: Vec::new(),
            stale: false,
            cached_at: None,
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct TaskDetail {
    pub external_id: String,
    pub title: String,
    pub description: Option<String>,
    pub notes: Option<String>,
    pub status: Option<String>,
    pub product_code: Option<String>,
    pub module_code: Option<String>,
    pub type_code: Option<String>,
    pub severity_code: Option<String>,
    pub priority_code: Option<String>,
    pub complexity_code: Option<String>,
    pub first_lane_role: Option<String>,
    pub branch_source: Option<String>,
    pub release_status: Option<String>,
    pub timeline: Vec<TimelineEntry>,
    pub iteration_count: i64,
    pub discussion_count: i64,
    pub is_draft: bool,
    pub is_support: bool,
    pub is_adhoc: bool,
    pub is_on_hold: bool,
    pub on_hold_reason: Option<String>,
    pub parent_external_id: Option<String>,
    pub tags: Vec<String>,
    pub links: Vec<TaskLink>,
    pub jam_links: Vec<TaskLink>,
    pub attachments: Vec<TaskAttachment>,
    pub reported_at: Option<String>,
    pub reported_by_name: Option<String>,
    pub taken_at: Option<String>,
    pub taken_by_user_id: Option<String>,
    pub taken_by_name: Option<String>,
    pub pre_assigned_user_id: Option<String>,
    pub pre_assigned_name: Option<String>,
    pub dev_done_at: Option<String>,
    pub qa_taken_at: Option<String>,
    pub qa_taken_by_name: Option<String>,
    pub qa_done_at: Option<String>,
    pub qc_taken_at: Option<String>,
    pub qc_taken_by_name: Option<String>,
    pub qc_done_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct TimelineEntry {
    pub kind: String,
    pub at: Option<String>,
    pub iteration: i64,
    pub by_name: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct TaskLink {
    pub label: String,
    pub url: String,
}

#[derive(Serialize, Deserialize)]
pub struct TaskAttachment {
    pub name: String,
    pub meta: String,
}

#[derive(Serialize, Deserialize)]
pub struct DiscussionMessage {
    pub id: String,
    pub author: String,
    pub text: String,
    pub created_at: Option<String>,
}

pub async fn detail(
    _user: Authenticated<User>,
    taskmgr: Section<TaskMgr>,
    Params(external_id): Params<String>,
) -> laravel::Result<Response> {
    let assignment_events = recent_for_task("taskmgr", &external_id).await?;

    // Try live fetch from TaskMgr
    let fetch_result = fetch_task_detail(&taskmgr, &external_id).await;

    match fetch_result {
        Ok(Some(task)) => {
            // Live fetch succeeded - fetch discussion and upsert cache
            let messages = match fetch_task_discussion(&taskmgr, &external_id).await {
                Ok(messages) => messages,
                Err(error) => {
                    tracing::warn!(%error, %external_id, "TaskMgr discussion could not be loaded");
                    Vec::new()
                }
            };

            let names = employee_names(&task_people(&task, &messages)).await?;
            let task_detail = task_detail(&task, &names);
            let discussion: Vec<DiscussionMessage> = messages
                .iter()
                .map(|message| discussion_message(message, &names))
                .collect();

            // Live TaskMgr data also refreshes the list mirror so `/tasks` does not stay stale.
            if let Err(e) = upsert_tasks(vec![task]).await {
                tracing::warn!(%e, %external_id, "Failed to refresh task mirror from live detail");
            }

            // Upsert cache (best effort - don't fail the response on cache errors)
            let now: laravel::time::Timestamp = laravel::now().into();
            if let Err(e) = upsert_task_detail_cache("taskmgr", &external_id, &task_detail, &discussion, now).await {
                tracing::warn!(%e, %external_id, "Failed to upsert task detail cache");
            }

            Ok(Response::new(Json(TaskDetailResponse {
                available: true,
                message: None,
                task: Some(task_detail),
                discussion,
                assignment_events,
                stale: false,
                cached_at: None,
            })))
        }
        // TaskMgr says task doesn't exist - don't fall back to cache
        Ok(None) => Ok(unavailable_response(
            "Task tidak ditemukan di TaskManager",
            assignment_events,
        )),
        Err(error) => {
            // TaskMgr unreachable - try cache fallback
            tracing::warn!(%error, %external_id, "TaskMgr task detail could not be loaded; attempting cache fallback");

            if let Some(cache) = TaskDetailCache::query()
                .filter(TaskDetailCache::system.eq("taskmgr"))
                .filter(TaskDetailCache::external_id.eq(&external_id))
                .first()
                .await?
            {
                // Cache hit - return cached data with stale flag
                let cached_task: TaskDetail =
                    serde_json::from_value(cache.task).unwrap_or_else(|_| TaskDetail::default());
                let cached_discussion: Vec<DiscussionMessage> =
                    serde_json::from_value(cache.discussion).unwrap_or_else(|_| Vec::new());
                let cached_at_str = cache.fetched_at.to_string();

                Ok(Response::new(Json(TaskDetailResponse {
                    available: true,
                    message: Some("TaskManager tidak dapat dihubungi. Menampilkan data tersimpan.".to_string()),
                    task: Some(cached_task),
                    discussion: cached_discussion,
                    assignment_events,
                    stale: true,
                    cached_at: Some(cached_at_str),
                })))
            } else {
                // No cache - return unavailable
                Ok(unavailable_response(
                    "Detail TaskManager tidak dapat dimuat",
                    assignment_events,
                ))
            }
        }
    }
}

fn unavailable_response(message: &str, assignment_events: Vec<AssignmentEventRow>) -> Response {
    let mut body = TaskDetailResponse::unavailable(message);
    body.assignment_events = assignment_events;
    Response::new(Json(body))
}

/// Upsert task detail cache. Best-effort: logs warning on failure but doesn't propagate the error.
async fn upsert_task_detail_cache(
    system: &str,
    external_id: &str,
    task: &TaskDetail,
    discussion: &[DiscussionMessage],
    fetched_at: laravel::time::Timestamp,
) -> laravel::Result<()> {
    let task_json = serde_json::to_value(task)?;
    let discussion_json = serde_json::to_value(discussion)?;

    let existing = TaskDetailCache::query()
        .filter(TaskDetailCache::system.eq(system))
        .filter(TaskDetailCache::external_id.eq(external_id))
        .first()
        .await?;

    match existing {
        Some(mut cache) => {
            use laravel::model::update;
            update!(cache {
                task: task_json,
                discussion: discussion_json,
                fetched_at,
            })
            .await?;
        }
        None => {
            use laravel::model::create;
            create!(TaskDetailCache {
                system: system.to_string(),
                external_id: external_id.to_string(),
                task: task_json,
                discussion: discussion_json,
                fetched_at,
            })
            .await?;
        }
    }

    Ok(())
}

fn task_people(task: &TaskMgrTask, messages: &[TaskMgrMessage]) -> Vec<String> {
    let mut ids: Vec<String> = [
        task.reported_by_user_id.as_deref(),
        task.taken_by_user_id.as_deref(),
        task.pre_assigned_user_id.as_deref(),
        task.qa_taken_by_user_id.as_deref(),
        task.qc_taken_by_user_id.as_deref(),
    ]
    .into_iter()
    .flatten()
    .map(str::to_string)
    .collect();

    ids.extend(messages.iter().filter_map(|message| message.author_user_id.clone()));
    ids.sort();
    ids.dedup();

    ids
}

/// A TaskMgr user ID resolves through the local mirror first, then the name TaskMgr itself sent.
fn resolve_name(
    names: &std::collections::HashMap<String, String>,
    id: Option<&str>,
    display_name: Option<&str>,
) -> Option<String> {
    match (id, display_name) {
        (Some(id), display) => Some(
            names
                .get(id)
                .cloned()
                .or_else(|| display.map(str::to_string))
                .unwrap_or_else(|| id.to_string()),
        ),
        (None, display) => display.map(str::to_string),
    }
}

fn task_detail(task: &TaskMgrTask, names: &std::collections::HashMap<String, String>) -> TaskDetail {
    TaskDetail {
        external_id: task.task_id.clone(),
        title: task.title.clone().unwrap_or_default(),
        description: task.description.clone(),
        notes: task.notes.clone(),
        status: task.status.clone(),
        product_code: task.product_code.clone(),
        module_code: task.module_code.clone(),
        type_code: task.type_code.clone(),
        severity_code: task.severity_code.clone(),
        priority_code: task.priority_code.clone(),
        complexity_code: task.complexity_code.clone(),
        first_lane_role: task.first_lane_role.clone(),
        branch_source: task.branch_source.clone(),
        release_status: task.release_status.clone(),
        timeline: task
            .timeline
            .iter()
            .map(|event| TimelineEntry {
                kind: event.kind.clone(),
                at: event.at.clone(),
                iteration: event.iteration,
                by_name: event.by_name.clone(),
            })
            .collect(),
        iteration_count: task.iteration_count,
        discussion_count: task.discussion_count,
        is_draft: task.is_draft,
        is_support: task.is_support,
        is_adhoc: task.is_adhoc,
        is_on_hold: task.is_on_hold,
        on_hold_reason: task.on_hold_reason.clone(),
        parent_external_id: task.parent_task_id.clone().filter(|parent| !parent.trim().is_empty()),
        tags: task.tags.clone(),
        links: labelled_links(&task.links, &task.link_labels),
        jam_links: labelled_links(&task.jam_urls, &task.jam_labels),
        attachments: task.attachments.iter().map(attachment_row).collect(),
        reported_at: task.reported_at.clone(),
        reported_by_name: task
            .reporter_name
            .clone()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| {
                resolve_name(
                    names,
                    task.reported_by_user_id.as_deref(),
                    task.reported_by_display_name.as_deref(),
                )
            }),
        taken_at: task.taken_at.clone(),
        taken_by_user_id: task.taken_by_user_id.clone().filter(|id| !id.trim().is_empty()),
        taken_by_name: resolve_name(names, task.taken_by_user_id.as_deref(), None),
        pre_assigned_user_id: task.pre_assigned_user_id.clone().filter(|id| !id.trim().is_empty()),
        pre_assigned_name: resolve_name(names, task.pre_assigned_user_id.as_deref(), None),
        dev_done_at: task.dev_done_at.clone(),
        qa_taken_at: task.qa_taken_at.clone(),
        qa_taken_by_name: resolve_name(names, task.qa_taken_by_user_id.as_deref(), None),
        qa_done_at: task.qa_done_at.clone(),
        qc_taken_at: task.qc_taken_at.clone(),
        qc_taken_by_name: resolve_name(names, task.qc_taken_by_user_id.as_deref(), None),
        qc_done_at: task.qc_done_at.clone(),
        updated_at: task.updated_at.clone(),
    }
}

/// TaskMgr sends URLs and their labels as two parallel arrays; a missing label falls back to the URL.
fn labelled_links(urls: &[String], labels: &[String]) -> Vec<TaskLink> {
    urls.iter()
        .enumerate()
        .map(|(index, url)| TaskLink {
            label: labels
                .get(index)
                .map(|label| label.trim())
                .filter(|label| !label.is_empty())
                .unwrap_or(url)
                .to_string(),
            url: url.clone(),
        })
        .collect()
}

fn attachment_row(attachment: &TaskMgrAttachment) -> TaskAttachment {
    let name = attachment
        .display_name
        .clone()
        .or_else(|| attachment.filename.clone())
        .unwrap_or_else(|| "Lampiran".to_string());
    let meta = [
        attachment.mime_type.clone(),
        attachment
            .size_bytes
            .map(|bytes| format!("{:.1} KB", bytes as f64 / 1024.0)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<String>>()
    .join(" · ");

    TaskAttachment { name, meta }
}

/// Batch fetch employee names from the local users table by TaskMgr user IDs.
async fn employee_names(ids: &[String]) -> laravel::Result<std::collections::HashMap<String, String>> {
    if ids.is_empty() {
        return Ok(std::collections::HashMap::new());
    }

    let users = User::query()
        .filter(User::taskmgr_user_id.is_in(ids.to_vec()))
        .get()
        .await?;

    Ok(users
        .into_iter()
        .filter_map(|user| Some((user.taskmgr_user_id?, user.name)))
        .collect())
}

fn discussion_message(
    message: &TaskMgrMessage,
    names: &std::collections::HashMap<String, String>,
) -> DiscussionMessage {
    DiscussionMessage {
        id: message.id.clone(),
        author: resolve_name(
            names,
            message.author_user_id.as_deref(),
            message
                .author_display_name
                .as_deref()
                .or(message.author_username.as_deref()),
        )
        .unwrap_or_else(|| "Anonim".to_string()),
        text: message.text.clone().unwrap_or_default(),
        created_at: message.created_at.clone(),
    }
}
