use laravel::Result;
use laravel::http::client;
use laravel::time::ToSpan;
use serde_json::{Value, json};

use crate::config::services::TaskMgr;
use crate::integration::taskmgr::authenticate::service_token;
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

pub async fn take_task(taskmgr: &TaskMgr, external_id: &str, actor_user_id: &str) -> TaskWriteOutcome {
    let token = match service_token(taskmgr).await {
        Ok(token) => token,
        Err(error) => return TaskWriteOutcome::Unreachable(format!("TaskMgr auth failed: {error}")),
    };

    let url = format!(
        "{}/api/v1/tasks/{}/take",
        taskmgr.base_url.trim_end_matches('/'),
        external_id
    );

    post_write(&url, &token, &json!({ "actorUserID": actor_user_id }), "take").await
}

pub async fn dev_done_task(taskmgr: &TaskMgr, external_id: &str, actor_user_id: &str) -> TaskWriteOutcome {
    let token = match service_token(taskmgr).await {
        Ok(token) => token,
        Err(error) => return TaskWriteOutcome::Unreachable(format!("TaskMgr auth failed: {error}")),
    };

    let url = format!(
        "{}/api/v1/tasks/{}/dev-done",
        taskmgr.base_url.trim_end_matches('/'),
        external_id
    );

    post_write(&url, &token, &json!({ "actorUserID": actor_user_id }), "dev-done").await
}

/// 4xx is a TaskMgr refusal that a retry will not change; 5xx, timeouts and connection
/// failures are transient.
async fn post_write(url: &str, token: &str, body: &Value, label: &str) -> TaskWriteOutcome {
    let response = match client::post(url)
        .token(token)
        .json(body)
        .timeout(REQUEST_TIMEOUT_SECONDS.seconds())
        .await
    {
        Ok(response) => response,
        Err(error) => return TaskWriteOutcome::Unreachable(format!("Failed to connect to TaskMgr: {error}")),
    };

    if response.server_error() {
        return TaskWriteOutcome::Unreachable(format!(
            "TaskMgr {label} failed ({}): {}",
            response.status(),
            response.text()
        ));
    }

    if !response.successful() {
        return TaskWriteOutcome::Rejected(format!(
            "TaskMgr {label} failed ({}): {}",
            response.status(),
            response.text()
        ));
    }

    match response.json::<TaskMgrTask>() {
        Ok(task) => TaskWriteOutcome::Updated(Box::new(task)),
        Err(error) => TaskWriteOutcome::Rejected(format!("TaskMgr {label} reply unreadable: {error}")),
    }
}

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
