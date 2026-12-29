use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::{Result, http::client};
use serde::{Deserialize, Serialize};

use crate::actions::plan_follow;
use crate::actions::task_assignment_events::{Assignees, ChangeOrigin, record_changes};
use crate::config::services::TaskMgr;
use crate::integration::taskmgr::authenticate::service_token;
use crate::models::{TaskCache, link};

const TASKS_PAGE_SIZE: i64 = 100;
const SYSTEM: &str = "taskmgr";
const DISCUSSION_LIMIT: i64 = 100;
const DISCUSSION_UNAVAILABLE: u16 = 503;

/// Timeline event from TaskMgr's task detail endpoint.
#[derive(Debug, Deserialize, Serialize)]
pub struct TimelineEvent {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub at: Option<String>,
    #[serde(default)]
    pub iteration: i64,
    #[serde(rename = "byName", default)]
    pub by_name: Option<String>,
}

/// TaskMgr omits empty fields, so every field below needs `serde(default)`.
#[derive(Debug, Deserialize, Serialize)]
pub struct TaskMgrTask {
    #[serde(rename = "taskID")]
    pub task_id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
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
    #[serde(rename = "priorityCode", default)]
    pub priority_code: Option<String>,
    #[serde(rename = "complexityCode", default)]
    pub complexity_code: Option<String>,
    #[serde(rename = "iterationCount", default)]
    pub iteration_count: i64,
    #[serde(rename = "firstLaneRole", default)]
    pub first_lane_role: Option<String>,
    #[serde(rename = "branchSource", default)]
    pub branch_source: Option<String>,
    #[serde(rename = "releaseStatus", default)]
    pub release_status: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub links: Vec<String>,
    #[serde(rename = "linkLabels", default)]
    pub link_labels: Vec<String>,
    #[serde(rename = "jamURLs", default)]
    pub jam_urls: Vec<String>,
    #[serde(rename = "jamLabels", default)]
    pub jam_labels: Vec<String>,
    #[serde(default)]
    pub attachments: Vec<TaskMgrAttachment>,
    #[serde(default)]
    pub timeline: Vec<TimelineEvent>,
    #[serde(rename = "reportedAt", default)]
    pub reported_at: Option<String>,
    #[serde(rename = "reportedByUserID", default)]
    pub reported_by_user_id: Option<String>,
    #[serde(rename = "reporterName", default)]
    pub reporter_name: Option<String>,
    #[serde(rename = "reportedByDisplayName", default)]
    pub reported_by_display_name: Option<String>,
    #[serde(rename = "takenAt", default)]
    pub taken_at: Option<String>,
    #[serde(rename = "preAssignedUserID", default)]
    pub pre_assigned_user_id: Option<String>,
    #[serde(rename = "takenByUserID", default)]
    pub taken_by_user_id: Option<String>,
    #[serde(rename = "qaTakenAt", default)]
    pub qa_taken_at: Option<String>,
    #[serde(rename = "qaTakenByUserID", default)]
    pub qa_taken_by_user_id: Option<String>,
    #[serde(rename = "qaDoneAt", default)]
    pub qa_done_at: Option<String>,
    #[serde(rename = "qcTakenAt", default)]
    pub qc_taken_at: Option<String>,
    #[serde(rename = "qcTakenByUserID", default)]
    pub qc_taken_by_user_id: Option<String>,
    #[serde(rename = "devDoneAt", default)]
    pub dev_done_at: Option<String>,
    #[serde(rename = "qcDoneAt", default)]
    pub qc_done_at: Option<String>,
    #[serde(rename = "parentTaskID", default)]
    pub parent_task_id: Option<String>,
    #[serde(rename = "onHoldReason", default)]
    pub on_hold_reason: Option<String>,
    #[serde(rename = "updatedAt", default)]
    pub updated_at: Option<String>,
    #[serde(rename = "discussionCount", default)]
    pub discussion_count: i64,
    #[serde(rename = "isSubTask", default)]
    pub is_subtask: bool,
    #[serde(rename = "isDraft", default)]
    pub is_draft: bool,
    #[serde(rename = "isSupport", default)]
    pub is_support: bool,
    #[serde(rename = "isAdHoc", default)]
    pub is_adhoc: bool,
    #[serde(rename = "isOnHold", default)]
    pub is_on_hold: bool,
    #[serde(rename = "isDeleted", default)]
    pub is_deleted: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct TaskMgrAttachment {
    #[serde(rename = "Filename", default)]
    pub filename: Option<String>,
    #[serde(rename = "DisplayName", default)]
    pub display_name: Option<String>,
    #[serde(rename = "MIMEType", default)]
    pub mime_type: Option<String>,
    #[serde(rename = "SizeBytes", default)]
    pub size_bytes: Option<i64>,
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
        let reported_at = parse_timestamp(task.reported_at.as_deref());
        let reported_by_user_id = task
            .reported_by_user_id
            .clone()
            .filter(|value| !value.trim().is_empty());
        // A named reporter beats the account that filed the task; the list API only sends the former.
        let reported_by_name = task
            .reporter_name
            .clone()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| task.reported_by_display_name.clone())
            .filter(|value| !value.trim().is_empty());
        // TaskMgr sends an empty string for root tasks; keep only real parent references.
        let parent_external_id = task.parent_task_id.clone().filter(|value| !value.trim().is_empty());
        let is_subtask = task.is_subtask || parent_external_id.is_some();

        let incoming = Assignees {
            taken_by: task.taken_by_user_id.clone(),
            pre_assigned: task.pre_assigned_user_id.clone(),
        };

        let existing = TaskCache::query()
            .filter(TaskCache::system.eq(SYSTEM))
            .filter(TaskCache::external_id.eq(&task.task_id))
            .first()
            .await?;

        let cache_id = match existing {
            Some(mut cache) => {
                let previous = Assignees {
                    taken_by: cache.taken_by_user_id.clone(),
                    pre_assigned: cache.pre_assigned_user_id.clone(),
                };
                record_changes(
                    SYSTEM,
                    &task.task_id,
                    Some(&previous),
                    &incoming,
                    &ChangeOrigin::DETECTED,
                )
                .await?;
                let previous_status = cache.status.clone();
                let holder = task.taken_by_user_id.clone();
                let changed_status = status.clone();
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
                    reported_at: reported_at,
                    reported_by_user_id: reported_by_user_id,
                    reported_by_name: reported_by_name,
                    parent_external_id: parent_external_id.clone(),
                    is_subtask: is_subtask,
                    synced_at: Some(laravel::now()),
                })
                .await?;
                plan_follow::task_status_changed(
                    &task.task_id,
                    Some(&previous_status),
                    &changed_status,
                    dev_done_at,
                    holder.as_deref(),
                )
                .await?;
                cache.id
            }
            None => {
                record_changes(SYSTEM, &task.task_id, None, &incoming, &ChangeOrigin::DETECTED).await?;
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
                    reported_at,
                    reported_by_user_id,
                    reported_by_name,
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

pub async fn sync_product_tasks(taskmgr: &TaskMgr, product_code: &str) -> Result<(i64, i64, i64)> {
    let mut total_fetched = 0i64;
    let mut total_upserted = 0i64;
    let mut total_reconciled = 0i64;
    let mut page = 1;
    let mut seen_external_ids: Vec<String> = Vec::new();

    loop {
        let tasks = fetch_tasks(taskmgr, product_code, page, TASKS_PAGE_SIZE).await?;
        for task in &tasks.items {
            seen_external_ids.push(task.task_id.clone());
        }
        total_fetched += tasks.items.len() as i64;
        total_upserted += upsert_tasks(tasks.items).await?;

        if total_fetched >= tasks.total || total_fetched % TASKS_PAGE_SIZE != 0 {
            break;
        }
        page += 1;
    }

    // Reconcile: find local tasks for this product that TaskMgr no longer returns in the list.
    let local_tasks = TaskCache::query()
        .filter(TaskCache::system.eq(SYSTEM))
        .filter(TaskCache::product_code.eq(product_code))
        .get()
        .await?;

    for local in local_tasks {
        if local.status == "DELETED" {
            continue;
        }
        if seen_external_ids.contains(&local.external_id) {
            continue;
        }

        // Task no longer in list; fetch detail to confirm deletion.
        match fetch_task_detail(taskmgr, &local.external_id).await {
            Ok(Some(detail)) => {
                // Upsert will set status to DELETED if is_deleted is true.
                if let Err(e) = upsert_tasks(vec![detail]).await {
                    tracing::warn!(
                        product_code = %product_code,
                        external_id = %local.external_id,
                        error = %e,
                        "Failed to reconcile deleted task"
                    );
                } else {
                    total_reconciled += 1;
                }
            }
            Ok(None) => {
                // 404: TaskMgr doesn't know this task; leave local row unchanged.
            }
            Err(e) => {
                tracing::warn!(
                    product_code = %product_code,
                    external_id = %local.external_id,
                    error = %e,
                    "Failed to fetch task detail for reconciliation"
                );
            }
        }
    }

    Ok((total_fetched, total_upserted, total_reconciled))
}

/// A migrated task answers `301` with the new location; follow it once. `None` means TaskMgr does
/// not know the task (`404`). The redirect target must stay on the TaskMgr host so the service
/// token is never sent elsewhere.
pub async fn fetch_task_detail(taskmgr: &TaskMgr, external_id: &str) -> Result<Option<TaskMgrTask>> {
    let token = service_token(taskmgr).await?;
    let base = taskmgr.base_url.trim_end_matches('/');
    let url = format!("{base}/api/v1/tasks/{external_id}");

    let mut response = get_with_token(&url, &token).await?;

    if response.redirect() {
        let location = response
            .header("location")
            .ok_or_else(|| laravel::Error::msg("TaskMgr task redirect has no Location"))?;
        let target = if location.starts_with('/') {
            format!("{base}{location}")
        } else if location.starts_with(base) {
            location.to_string()
        } else {
            return Err(laravel::Error::msg("TaskMgr task redirect points to another host"));
        };
        response = get_with_token(&target, &token).await?;
    }

    if response.status() == 404 {
        return Ok(None);
    }
    if !response.successful() {
        let status = response.status();
        return Err(laravel::Error::msg(format!("TaskMgr task API failed: {status}")));
    }

    Ok(Some(response.json()?))
}

async fn get_with_token(url: &str, token: &str) -> Result<client::Response> {
    client::get(url)
        .token(token)
        .await
        .map_err(|_| laravel::Error::msg("Failed to connect to TaskMgr"))
}

#[derive(Debug, Deserialize)]
pub struct TaskMgrDiscussion {
    #[serde(default)]
    pub items: Vec<TaskMgrMessage>,
}

#[derive(Debug, Deserialize)]
pub struct TaskMgrMessage {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "authorUserID", default)]
    pub author_user_id: Option<String>,
    #[serde(rename = "authorUsername", default)]
    pub author_username: Option<String>,
    #[serde(rename = "authorDisplayName", default)]
    pub author_display_name: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(rename = "createdAt", default)]
    pub created_at: Option<String>,
}

/// A `503` means TaskMgr has no discussion backend wired up; an empty thread is the honest
/// rendering of that, not a failed request.
pub async fn fetch_task_discussion(taskmgr: &TaskMgr, external_id: &str) -> Result<Vec<TaskMgrMessage>> {
    let token = service_token(taskmgr).await?;
    let url = format!(
        "{}/api/v1/tasks/{}/discussion",
        taskmgr.base_url.trim_end_matches('/'),
        external_id
    );

    let response = client::get(&url)
        .token(&token)
        .query(serde_json::json!({ "limit": DISCUSSION_LIMIT }))
        .await
        .map_err(|_| laravel::Error::msg("Failed to connect to TaskMgr"))?;

    let status = response.status();
    if status == DISCUSSION_UNAVAILABLE {
        return Ok(Vec::new());
    }
    if !response.successful() {
        return Err(laravel::Error::msg(format!("TaskMgr discussion API failed: {status}")));
    }

    let discussion: TaskMgrDiscussion = response.json()?;

    Ok(discussion.items)
}

pub fn parse_timestamp(value: Option<&str>) -> Option<Timestamp> {
    value.and_then(|value| value.parse().ok())
}
