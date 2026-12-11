use crate::config::services::TaskMgr;
use crate::models::TaskCache;
use laravel::config::Section;
use laravel::{Result, http::client};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct TaskMgrTask {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "productCode")]
    pub product_code: String,
    #[serde(rename = "moduleCode")]
    pub module_code: Option<String>,
    pub title: String,
    #[serde(rename = "typeCode")]
    pub type_code: Option<String>,
    #[serde(rename = "severityCode")]
    pub severity_code: Option<String>,
    pub status: String,
    #[serde(rename = "preAssignedUserID")]
    pub pre_assigned_user_id: Option<String>,
    #[serde(rename = "takenByUserID")]
    pub taken_by_user_id: Option<String>,
    #[serde(rename = "devDoneAt")]
    pub dev_done_at: Option<String>,
    #[serde(rename = "qcDoneAt")]
    pub qc_done_at: Option<String>,
}

pub async fn fetch_tasks(
    taskmgr: Section<TaskMgr>,
    product_code: &str,
    page: i64,
    limit: i64,
) -> Result<Vec<TaskMgrTask>> {
    let url = format!(
        "{}/api/v1/tasks?productCode={}&page={}&limit={}",
        taskmgr.base_url.trim_end_matches('/'),
        product_code,
        page,
        limit
    );

    let auth_header = format!("Bearer {}", taskmgr.api_token);
    let response = match client::get(&url).header("Authorization", &auth_header).await {
        Ok(response) => response,
        Err(_) => return Err(laravel::Error::msg("Failed to connect to TaskMgr")),
    };

    if !response.successful() {
        let status = response.status();
        let text = response.text().to_string();
        return Err(laravel::Error::msg(format!(
            "TaskMgr tasks API failed: {} {}",
            status, text
        )));
    }

    #[derive(Deserialize)]
    struct PaginatedTasks {
        data: Vec<TaskMgrTask>,
    }

    let paginated: Result<PaginatedTasks, _> = response.json();
    let paginated = paginated?;
    Ok(paginated.data)
}

pub async fn upsert_tasks(tasks: Vec<TaskMgrTask>) -> Result<i64> {
    let mut upserted = 0i64;

    for t in tasks {
        let existing = TaskCache::query()
            .filter(TaskCache::taskmgr_task_id.eq(&t.task_id))
            .first()
            .await?;

        if existing.is_some() {
            let task_id = t.task_id.clone();
            let product_code = t.product_code.clone();
            let module_code = t.module_code.clone();
            let title = t.title.clone();
            let type_code = t.type_code.clone();
            let severity_code = t.severity_code.clone();
            let status = t.status.clone();
            let pre_assigned_user_id = t.pre_assigned_user_id.clone();
            let taken_by_user_id = t.taken_by_user_id.clone();
            let dev_done_at = t.dev_done_at.clone();
            let qc_done_at = t.qc_done_at.clone();
            let now = laravel::now();

            laravel::db::query!(
                "UPDATE tasks_cache SET 
                    product_code = {product_code}, module_code = {module_code}, title = {title},
                    type_code = {type_code}, severity_code = {severity_code}, status = {status},
                    pre_assigned_user_id = {pre_assigned_user_id}, taken_by_user_id = {taken_by_user_id},
                    dev_done_at = {dev_done_at}, qc_done_at = {qc_done_at},
                    synced_at = {now}, updated_at = {now}
                 WHERE taskmgr_task_id = {task_id}"
            )
            .update()
            .await?;
        } else {
            let task_id = t.task_id.clone();
            let product_code = t.product_code.clone();
            let module_code = t.module_code.clone();
            let title = t.title.clone();
            let type_code = t.type_code.clone();
            let severity_code = t.severity_code.clone();
            let status = t.status.clone();
            let pre_assigned_user_id = t.pre_assigned_user_id.clone();
            let taken_by_user_id = t.taken_by_user_id.clone();
            let dev_done_at = t.dev_done_at.clone();
            let qc_done_at = t.qc_done_at.clone();
            let now = laravel::now();

            laravel::db::query!(
                "INSERT INTO tasks_cache (taskmgr_task_id, product_code, module_code, title, type_code, severity_code, status, pre_assigned_user_id, taken_by_user_id, dev_done_at, qc_done_at, synced_at, created_at, updated_at)
                 VALUES ({task_id}, {product_code}, {module_code}, {title}, {type_code}, {severity_code}, {status}, {pre_assigned_user_id}, {taken_by_user_id}, {dev_done_at}, {qc_done_at}, {now}, {now}, {now})"
            )
            .update()
            .await?;
        }
        upserted += 1;
    }

    Ok(upserted)
}

pub async fn sync_product_tasks(taskmgr: Section<TaskMgr>, product_code: &str) -> Result<(i64, i64)> {
    let mut total_fetched = 0i64;
    let mut total_upserted = 0i64;
    let mut page = 1;
    let limit = 100;

    loop {
        let fetched_tasks = fetch_tasks(taskmgr.clone(), product_code, page, limit).await?;
        let count = fetched_tasks.len();
        if count == 0 {
            break;
        }
        total_fetched += count as i64;
        total_upserted += upsert_tasks(fetched_tasks).await?;
        if count < limit as usize {
            break;
        }
        page += 1;
    }

    Ok((total_fetched, total_upserted))
}
