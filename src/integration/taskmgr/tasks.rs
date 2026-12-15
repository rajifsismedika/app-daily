use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::{Result, http::client};
use serde::{Deserialize, Serialize};

use crate::config::services::TaskMgr;
use crate::integration::taskmgr::authenticate::service_token;
use crate::models::{TaskCache, link};

const TASKS_PAGE_SIZE: i64 = 100;
const SYSTEM: &str = "taskmgr";

#[derive(Debug, Deserialize, Serialize)]
pub struct TaskMgrTask {
    #[serde(rename = "taskID")]
    pub task_id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(rename = "productCode", default)]
    pub product_code: Option<String>,
    #[serde(rename = "moduleCode", default)]
    pub module_code: Option<String>,
    #[serde(rename = "typeCode", default)]
    pub type_code: Option<String>,
    #[serde(rename = "severityCode", default)]
    pub severity_code: Option<String>,
    #[serde(rename = "preAssignedUserID", default)]
    pub pre_assigned_user_id: Option<String>,
    #[serde(rename = "takenByUserID", default)]
    pub taken_by_user_id: Option<String>,
    #[serde(rename = "devDoneAt", default)]
    pub dev_done_at: Option<String>,
    #[serde(rename = "qcDoneAt", default)]
    pub qc_done_at: Option<String>,
    #[serde(rename = "parentTaskID", default)]
    pub parent_task_id: Option<String>,
    #[serde(rename = "isSubTask", default)]
    pub is_subtask: bool,
    #[serde(rename = "isOnHold", default)]
    pub is_on_hold: bool,
    #[serde(rename = "isDeleted", default)]
    pub is_deleted: bool,
}

impl TaskMgrTask {
    pub fn cached_status(&self) -> String {
        if self.is_deleted {
            "DELETED".to_string()
        } else if self.is_on_hold {
            "HOLD".to_string()
        } else {
            self.status.clone().unwrap_or_default()
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct TasksPage {
    #[serde(default)]
    pub items: Vec<TaskMgrTask>,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub page: i64,
    #[serde(rename = "pageSize", default)]
    pub page_size: i64,
}

pub async fn fetch_tasks(taskmgr: &TaskMgr, product_code: &str, page: i64, page_size: i64) -> Result<TasksPage> {
    let token = service_token(taskmgr).await?;
    let url = format!("{}/api/v1/tasks", taskmgr.base_url.trim_end_matches('/'));
    let query = serde_json::json!({
        "product": product_code,
        "page": page,
        "pageSize": page_size,
    });

    let response = client::get(&url)
        .token(&token)
        .query(query)
        .await
        .map_err(|_| laravel::Error::msg("Failed to connect to TaskMgr"))?;

    if !response.successful() {
        let status = response.status();
        return Err(laravel::Error::msg(format!("TaskMgr tasks API failed: {status}")));
    }

    let tasks: TasksPage = response.json()?;

    Ok(tasks)
}

/// Mirror tasks into `tasks_cache`, keyed by `(system, external_id)` so a re-sync updates in place.
pub async fn upsert_tasks(tasks: Vec<TaskMgrTask>) -> Result<i64> {
    let mut upserted = 0i64;

    for task in tasks {
        let status = task.cached_status();
        let dev_done_at = parse_timestamp(task.dev_done_at.as_deref());
        let qc_done_at = parse_timestamp(task.qc_done_at.as_deref());
        // TaskMgr sends an empty string for root tasks; keep only real parent references.
        let parent_external_id = task.parent_task_id.clone().filter(|value| !value.trim().is_empty());
        let is_subtask = task.is_subtask || parent_external_id.is_some();

        let existing = TaskCache::query()
            .filter(TaskCache::system.eq(SYSTEM))
            .filter(TaskCache::external_id.eq(&task.task_id))
            .first()
            .await?;

        let cache_id = match existing {
            Some(mut cache) => {
                update!(cache {
                    product_code: task.product_code.clone().unwrap_or_default(),
                    module_code: task.module_code,
                    title: task.title.clone().unwrap_or_default(),
                    type_code: task.type_code,
                    severity_code: task.severity_code,
                    status: status,
                    pre_assigned_user_id: task.pre_assigned_user_id,
                    taken_by_user_id: task.taken_by_user_id,
                    dev_done_at: dev_done_at,
                    qc_done_at: qc_done_at,
                    parent_external_id: parent_external_id.clone(),
                    is_subtask: is_subtask,
                    synced_at: Some(laravel::now()),
                })
                .await?;
                cache.id
            }
            None => {
                create!(TaskCache {
                    system: SYSTEM.to_string(),
                    external_id: task.task_id.clone(),
                    product_code: task.product_code.clone().unwrap_or_default(),
                    module_code: task.module_code,
                    title: task.title.clone().unwrap_or_default(),
                    type_code: task.type_code,
                    severity_code: task.severity_code,
                    status,
                    pre_assigned_user_id: task.pre_assigned_user_id,
                    taken_by_user_id: task.taken_by_user_id,
                    dev_done_at,
                    qc_done_at,
                    parent_external_id,
                    is_subtask,
                    synced_at: Some(laravel::now()),
                    blocked: false,
                })
                .await?
                .id
            }
        };

        link("task_cache", cache_id, SYSTEM, &task.task_id, None, None).await?;
        upserted += 1;
    }

    Ok(upserted)
}

pub async fn sync_product_tasks(taskmgr: &TaskMgr, product_code: &str) -> Result<(i64, i64)> {
    let mut total_fetched = 0i64;
    let mut total_upserted = 0i64;
    let mut page = 1;

    loop {
        let tasks = fetch_tasks(taskmgr, product_code, page, TASKS_PAGE_SIZE).await?;
        total_fetched += tasks.items.len() as i64;
        total_upserted += upsert_tasks(tasks.items).await?;

        if total_fetched >= tasks.total || total_fetched % TASKS_PAGE_SIZE != 0 {
            break;
        }
        page += 1;
    }

    Ok((total_fetched, total_upserted))
}

/// Fetch a single task detail from TaskMgr by external ID.
/// Returns full task data including description, discussion, etc.
pub async fn fetch_task_detail(taskmgr: &TaskMgr, external_id: &str) -> Result<TaskMgrTask> {
    let token = service_token(taskmgr).await?;
    let url = format!(
        "{}/api/v1/tasks/{}",
        taskmgr.base_url.trim_end_matches('/'),
        external_id
    );

    let response = client::get(&url)
        .token(&token)
        .await
        .map_err(|_| laravel::Error::msg("Failed to connect to TaskMgr"))?;

    if !response.successful() {
        let status = response.status();
        return Err(laravel::Error::msg(format!("TaskMgr task detail API failed: {status}")));
    }

    let task: TaskMgrTask = response.json()?;
    Ok(task)
}

pub fn parse_timestamp(value: Option<&str>) -> Option<Timestamp> {
    value.and_then(|value| value.parse().ok())
}
