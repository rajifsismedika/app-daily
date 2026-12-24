use laravel::Result;
use laravel::http::client;
use laravel::time::ToSpan;
use serde_json::json;

use crate::config::services::TaskMgr;
use crate::integration::taskmgr::tasks::TaskMgrTask;

/// How TaskMgr answered a task write. Rejections and unreachable calls are handled differently:
/// only an unreachable TaskMgr is worth retrying.
#[derive(Debug)]
pub enum TaskWriteOutcome {
    Updated(Box<TaskMgrTask>),
    Rejected(String),
    Unreachable(String),
}

const REQUEST_TIMEOUT_SECONDS: i64 = 10;

/// Assign a pre-assigned user to a task via TaskMgr's assignments endpoint.
/// POST /api/v1/tasks/{id}/assignments with mode=preassign.
/// Returns Some(TaskMgrTask) if the response parses as a task, None otherwise.
pub async fn assign_task(
    taskmgr: &TaskMgr,
    token: &str,
    external_id: &str,
    assignee_user_id: &str,
) -> Result<Option<TaskMgrTask>> {
    let url = format!(
        "{}/api/v1/tasks/{}/assignments",
        taskmgr.base_url.trim_end_matches('/'),
        external_id
    );

    let body = json!({
        "mode": "preassign",
        "preAssignedUserID": assignee_user_id,
    });

    let response = client::post(&url)
        .token(token)
        .json(body)
        .timeout(REQUEST_TIMEOUT_SECONDS.seconds())
        .await
        .map_err(|_| laravel::Error::msg("Failed to connect to TaskMgr"))?;

    if !response.successful() {
        let status = response.status();
        let text = response.text();
        return Err(laravel::Error::msg(format!(
            "TaskMgr assignment failed ({}): {}",
            status, text
        )));
    }

    Ok(response.json::<TaskMgrTask>().ok())
}
