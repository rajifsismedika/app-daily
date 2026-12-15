use std::future::Future;

use laravel::http::client;
use serde::Serialize;

use crate::config::services::TaskMgr;
use crate::integration::taskmgr::authenticate::service_token;
use crate::integration::taskmgr::tasks::TaskMgrTask;

/// TaskMgr requires a type and a priority on every create, and has no support-specific value yet,
/// so both stay fixed until the API behaviour is understood (execution plan §5.6).
const TYPE_CODE: &str = "IMPROVEMENT";
const PRIORITY_CODE: &str = "NORMAL";

/// The fields a support task is created with. Everything here maps to a documented
/// `RoutineTaskCreateRequest` property; nothing is invented.
pub struct NewTask {
    pub product_code: String,
    pub module_code: Option<String>,
    pub title: String,
    pub description: String,
    /// `adHocRaisedBy`: where the request came from (chat group, PM, QA, client).
    pub raised_by: String,
    /// `adHocReason`: the problem as the developer wrote it.
    pub reason: String,
    pub assignee_user_id: Option<String>,
    /// `reportedAt`, RFC 3339.
    pub reported_at: String,
}

/// What a create attempt tells us. `Unknown` is the dangerous one: the task may already exist.
#[derive(Debug)]
pub enum CreateOutcome {
    Created(Box<TaskMgrTask>),
    Rejected(String),
    Unreachable(String),
    Unknown(String),
}

/// Task creation against TaskMgr, behind a trait so tests never touch the network.
pub trait TaskCreator {
    fn create_task(&self, taskmgr: &TaskMgr, task: &NewTask) -> impl Future<Output = CreateOutcome> + Send;
}

/// The real creator: service JWT plus `POST /api/v1/tasks`.
pub struct TaskMgrCreate;

#[derive(Serialize)]
struct CreateTaskRequest<'a> {
    title: &'a str,
    description: &'a str,
    #[serde(rename = "productCode")]
    product_code: &'a str,
    #[serde(rename = "moduleCode")]
    module_code: &'a str,
    #[serde(rename = "typeCode")]
    type_code: &'a str,
    #[serde(rename = "priorityCode")]
    priority_code: &'a str,
    #[serde(rename = "isSupport")]
    is_support: bool,
    #[serde(rename = "isAdHoc")]
    is_adhoc: bool,
    #[serde(rename = "adHocRaisedBy")]
    raised_by: &'a str,
    #[serde(rename = "adHocReason")]
    reason: &'a str,
    #[serde(rename = "preAssignedUserID", skip_serializing_if = "Option::is_none")]
    assignee_user_id: Option<&'a str>,
    #[serde(rename = "reportedAt")]
    reported_at: &'a str,
}

/// Take the first ~200 chars of a response body for the error message.
fn excerpt(body: &str) -> String {
    body.chars().take(200).collect()
}

impl TaskCreator for TaskMgrCreate {
    async fn create_task(&self, taskmgr: &TaskMgr, task: &NewTask) -> CreateOutcome {
        let token = match service_token(taskmgr).await {
            Ok(token) => token,
            Err(error) => return CreateOutcome::Unreachable(format!("TaskMgr auth failed: {error}")),
        };

        let url = format!("{}/api/v1/tasks", taskmgr.base_url.trim_end_matches('/'));
        let body = CreateTaskRequest {
            title: &task.title,
            description: &task.description,
            product_code: &task.product_code,
            module_code: task.module_code.as_deref().unwrap_or_default(),
            type_code: TYPE_CODE,
            priority_code: PRIORITY_CODE,
            is_support: true,
            is_adhoc: true,
            raised_by: &task.raised_by,
            reason: &task.reason,
            assignee_user_id: task.assignee_user_id.as_deref(),
            reported_at: &task.reported_at,
        };

        let response = match client::post(&url).token(&token).json(body).await {
            Ok(response) => response,
            // A timeout may still have created the task, a refused connection never did.
            Err(client::Error::Connection(error)) if error.is_timeout() => {
                return CreateOutcome::Unknown(format!("TaskMgr timeout: {error}"));
            }
            Err(error) => return CreateOutcome::Unreachable(format!("TaskMgr unreachable: {error}")),
        };

        if response.server_error() {
            return CreateOutcome::Unknown(format!("TaskMgr {} {}", response.status(), excerpt(&response.text())));
        }

        if !response.successful() {
            return CreateOutcome::Rejected(format!("TaskMgr {} {}", response.status(), excerpt(&response.text())));
        }

        match response.json::<TaskMgrTask>() {
            Ok(task) => CreateOutcome::Created(Box::new(task)),
            // 2xx without a readable id: the task exists but we cannot link it.
            Err(error) => {
                CreateOutcome::Unknown(format!("TaskMgr created a task but the reply was unreadable: {error}"))
            }
        }
    }
}
