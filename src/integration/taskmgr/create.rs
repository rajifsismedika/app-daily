use std::future::Future;

use laravel::http::client;
use serde::Serialize;

use crate::config::services::TaskMgr;
use crate::integration::taskmgr::authenticate::service_token;
use crate::integration::taskmgr::tasks::TaskMgrTask;

/// TaskMgr forces `typeCode=ANALYSIS` on every `isSupport=true` create (verified against the live API:
/// sending IMPROVEMENT returned a task with `typeCode: ANALYSIS`). Support tasks also carry no severity,
/// so `SEVERITY_CODE` is accepted but ignored. Both stay fixed until the API grows a support-specific value
/// (execution plan §5.6).
const TYPE_CODE: &str = "ANALYSIS";
const PRIORITY_CODE: &str = "NORMAL";
const SEVERITY_CODE: &str = "LOW";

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

/// Input for creating a general (non-support) task from an AI proposal.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct GeneralTaskInput {
    pub product_code: String,
    pub module_code: Option<String>,
    pub title: String,
    pub description: String,
    pub type_code: String,
    pub severity_code: String,
    pub priority_code: String,
    pub assignee_user_id: Option<String>,
    /// `reportedAt`, RFC 3339.
    pub reported_at: String,
    /// `reporterName`: who raised the task; TaskMgr otherwise leaves its Reporter empty.
    /// Defaulted so outbox rows queued before this field still deliver.
    #[serde(default)]
    pub reporter_name: Option<String>,
}

/// What a create attempt tells us. `Unknown` is the dangerous one: the task may already exist.
#[derive(Debug)]
pub enum CreateOutcome {
    Created(Box<TaskMgrTask>),
    Rejected(String),
    Unreachable(String),
    Unknown(String),
}

/// What an assignment attempt tells us.
#[derive(Debug)]
pub enum AssignOutcome {
    /// The task was assigned; the response may carry the refreshed task.
    Assigned(Option<Box<TaskMgrTask>>),
    /// Assignment failed in a way a retry may fix; the outbox row stays queued.
    Retry(String),
    /// The creator has no assignment support.
    Unsupported,
}

/// Task creation against TaskMgr, behind a trait so tests never touch the network.
pub trait TaskCreator {
    /// Create a support task (is_support=true, is_adhoc=true).
    fn create_task(&self, taskmgr: &TaskMgr, task: &NewTask) -> impl Future<Output = CreateOutcome> + Send;

    /// Create a general task from an AI proposal (is_support=false, is_adhoc=false).
    /// Default implementation returns Unreachable so existing impls don't break.
    fn create_general_task(
        &self,
        _taskmgr: &TaskMgr,
        _input: &GeneralTaskInput,
    ) -> impl Future<Output = CreateOutcome> + Send {
        async { CreateOutcome::Unreachable("General task creation not implemented".to_string()) }
    }

    /// Assign a created task to a developer (POST /tasks/{id}/assignments, mode=preassign).
    /// Default implementation returns Unsupported so existing impls don't break.
    fn assign_task(
        &self,
        _taskmgr: &TaskMgr,
        _task_id: &str,
        _assignee_user_id: &str,
    ) -> impl Future<Output = AssignOutcome> + Send {
        async { AssignOutcome::Unsupported }
    }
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
    #[serde(rename = "severityCode")]
    severity_code: &'a str,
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
    #[serde(rename = "reporterName", skip_serializing_if = "Option::is_none")]
    reporter_name: Option<&'a str>,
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
            severity_code: SEVERITY_CODE,
            priority_code: PRIORITY_CODE,
            is_support: true,
            is_adhoc: true,
            raised_by: &task.raised_by,
            reason: &task.reason,
            assignee_user_id: task.assignee_user_id.as_deref(),
            reported_at: &task.reported_at,
            reporter_name: None,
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

/// Creator for general (non-support) tasks from AI proposals.
/// Uses the proposal's type/severity/priority codes with sensible fallbacks.
pub struct TaskMgrGeneralCreate;

impl TaskCreator for TaskMgrGeneralCreate {
    async fn create_task(&self, _taskmgr: &TaskMgr, _task: &NewTask) -> CreateOutcome {
        // Not used for general tasks; delegate to create_general_task
        CreateOutcome::Unreachable("Use create_general_task for general tasks".to_string())
    }

    async fn create_general_task(&self, taskmgr: &TaskMgr, input: &GeneralTaskInput) -> CreateOutcome {
        let token = match service_token(taskmgr).await {
            Ok(token) => token,
            Err(error) => return CreateOutcome::Unreachable(format!("TaskMgr auth failed: {error}")),
        };

        let url = format!("{}/api/v1/tasks", taskmgr.base_url.trim_end_matches('/'));
        let body = CreateTaskRequest {
            title: &input.title,
            description: &input.description,
            product_code: &input.product_code,
            module_code: input.module_code.as_deref().unwrap_or_default(),
            type_code: &input.type_code,
            severity_code: &input.severity_code,
            priority_code: &input.priority_code,
            is_support: false,
            is_adhoc: false,
            raised_by: "AI Task Builder",
            reason: &input.description,
            assignee_user_id: input.assignee_user_id.as_deref(),
            reported_at: &input.reported_at,
            reporter_name: input.reporter_name.as_deref(),
        };

        let response = match client::post(&url).token(&token).json(body).await {
            Ok(response) => response,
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
            Err(error) => {
                CreateOutcome::Unknown(format!("TaskMgr created a task but the reply was unreadable: {error}"))
            }
        }
    }

    async fn assign_task(&self, taskmgr: &TaskMgr, task_id: &str, assignee_user_id: &str) -> AssignOutcome {
        let token = match crate::integration::taskmgr::authenticate::service_token(taskmgr).await {
            Ok(token) => token,
            Err(error) => return AssignOutcome::Retry(format!("TaskMgr auth failed: {error}")),
        };

        match crate::integration::taskmgr::actions::assign_task(taskmgr, &token, task_id, assignee_user_id).await {
            Ok(task) => AssignOutcome::Assigned(task.map(Box::new)),
            Err(error) => AssignOutcome::Retry(error.to_string()),
        }
    }
}
