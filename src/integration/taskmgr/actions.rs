use crate::config::services::TaskMgr;
use crate::integration::taskmgr::tasks::TaskMgrTask;
use laravel::Result;

pub async fn take_task(taskmgr: &TaskMgr, token: &str, external_id: &str, actor_user_id: &str) -> Result<TaskMgrTask> {
    let url = format!(
        "{}/api/v1/tasks/{}/take",
        taskmgr.base_url.trim_end_matches('/'),
        external_id
    );

    let body = serde_json::json!({ "actorUserID": actor_user_id });

    let response = laravel::http::client::post(&url)
        .token(token)
        .json(body)
        .await
        .map_err(|_| laravel::Error::msg("Failed to connect to TaskMgr"))?;

    if !response.successful() {
        let status = response.status();
        let text = response.text();
        return Err(laravel::Error::msg(format!(
            "TaskMgr take failed ({}): {}",
            status, text
        )));
    }

    let task: TaskMgrTask = response.json()?;
    Ok(task)
}

pub async fn dev_done_task(
    taskmgr: &TaskMgr,
    token: &str,
    external_id: &str,
    actor_user_id: &str,
) -> Result<TaskMgrTask> {
    let url = format!(
        "{}/api/v1/tasks/{}/dev-done",
        taskmgr.base_url.trim_end_matches('/'),
        external_id
    );

    let body = serde_json::json!({ "actorUserID": actor_user_id });

    let response = laravel::http::client::post(&url)
        .token(token)
        .json(body)
        .await
        .map_err(|_| laravel::Error::msg("Failed to connect to TaskMgr"))?;

    if !response.successful() {
        let status = response.status();
        let text = response.text();
        return Err(laravel::Error::msg(format!(
            "TaskMgr dev-done failed ({}): {}",
            status, text
        )));
    }

    let task: TaskMgrTask = response.json()?;
    Ok(task)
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

    let body = serde_json::json!({
        "mode": "preassign",
        "preAssignedUserID": assignee_user_id,
    });

    let response = laravel::http::client::post(&url)
        .token(token)
        .json(body)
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
