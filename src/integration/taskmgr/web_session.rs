use std::future::Future;

use laravel::http::client::{self, reqwest};
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use super::worklog_card::{WorklogCard, parse_card};

/// Cookies the TaskMgr web app issues on a successful form login.
const SESSION_COOKIE: &str = "taskmgn_session";
const CSRF_COOKIE: &str = "taskmgn_csrf";

/// The TaskMgr web session a worklog form post needs: the cookies and the CSRF value.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSession {
    pub cookie: String,
    pub csrf_token: String,
}

/// Result of a successful web login, including when TaskMgr will drop the session.
#[derive(Debug, Clone)]
pub struct WebLogin {
    pub session: WebSession,
    pub expires_at: Option<Timestamp>,
}

/// Outcome of the web login call.
#[derive(Debug, Clone)]
pub enum WebLoginOutcome {
    Authenticated(WebLogin),
    Failed(String),
}

/// Outcome of a worklog create or edit post to the TaskMgr web form.
///
/// `Sent` carries the card TaskMgr answered with: a 2xx alone proves nothing, so the caller still
/// has to find its row in the card before it treats the worklog as delivered.
#[derive(Debug, Clone)]
pub enum WorklogOutcome {
    Sent(WorklogCard),
    SessionExpired,
    Rejected(String),
    NeedsCheck(String),
    Unreachable(String),
}

/// Outcome of reading a task's worklog card without writing anything.
#[derive(Debug, Clone)]
pub enum CardOutcome {
    Card(WorklogCard),
    SessionExpired,
    Unavailable(String),
}

/// Outcome of a takeover post to the TaskMgr web form.
#[derive(Debug, Clone)]
pub enum TakeoverOutcome {
    Taken,
    SessionExpired,
    Rejected(String),
    Unreachable(String),
}

/// Outcome of an assignment post to the TaskMgr web form.
#[derive(Debug, Clone)]
pub enum AssignOutcome {
    Assigned,
    SessionExpired,
    Rejected(String),
    Unreachable(String),
}

/// Outcome of a dev-done post to the TaskMgr web form.
#[derive(Debug, Clone)]
pub enum DevDoneOutcome {
    Done,
    SessionExpired,
    Rejected(String),
    Unreachable(String),
}

/// One worklog form submission payload.
pub struct WorklogSubmission {
    pub task_external_id: String,
    pub description: String,
    pub work_date: String, // YYYY-MM-DD
    pub hours: String,
}

/// TaskMgr has no worklog API: every call below drives the web form.
pub trait WorklogGateway {
    fn login(&self, base_url: &str, username: &str, password: &str) -> impl Future<Output = WebLoginOutcome> + Send;
    fn post_worklog(
        &self,
        base_url: &str,
        session: &WebSession,
        worklog: &WorklogSubmission,
    ) -> impl Future<Output = WorklogOutcome> + Send;

    /// Edit one existing worklog (`POST /tasks/{id}/worklogs/{trx}`); TaskMgr also updates Odoo.
    fn update_worklog(
        &self,
        base_url: &str,
        session: &WebSession,
        trx_id: &str,
        worklog: &WorklogSubmission,
    ) -> impl Future<Output = WorklogOutcome> + Send;

    /// Read the worklog card from the task page (`GET /tasks/{id}`); never writes.
    fn read_card(
        &self,
        base_url: &str,
        session: &WebSession,
        task_external_id: &str,
    ) -> impl Future<Output = CardOutcome> + Send;
}

/// TaskMgr has no IN_DEV takeover API either: the web form posts to `/tasks/{id}/takeover-dev`.
pub trait TakeoverGateway {
    /// Claim a REPORTED task for the session's own user (`POST /tasks/{id}/take`, the web "Claim" button).
    /// The JWT API's `/take` ignores `actorUserID` and gives the task to the service account instead.
    fn post_take(
        &self,
        base_url: &str,
        session: &WebSession,
        external_id: &str,
    ) -> impl Future<Output = TakeoverOutcome> + Send;

    fn post_takeover(
        &self,
        base_url: &str,
        session: &WebSession,
        external_id: &str,
    ) -> impl Future<Output = TakeoverOutcome> + Send;

    fn post_assignment(
        &self,
        base_url: &str,
        session: &WebSession,
        external_id: &str,
        target_user_id: &str,
        task_status: &str,
    ) -> impl Future<Output = AssignOutcome> + Send;
}

/// Web form gateway for dev-done (IN_DEV lane).
pub trait DevDoneGateway {
    fn post_dev_done(
        &self,
        base_url: &str,
        session: &WebSession,
        external_id: &str,
    ) -> impl Future<Output = DevDoneOutcome> + Send;
}

/// The real gateway: the shared Laravel HTTP client with redirects left for us to inspect.
pub struct TaskMgrWeb;

#[derive(Serialize)]
struct LoginForm<'a> {
    username: &'a str,
    password: &'a str,
}

#[derive(Serialize)]
struct WorklogForm<'a> {
    #[serde(rename = "taskId")]
    task_id: &'a str,
    description: &'a str,
    date: &'a str,
    hours: &'a str,
}

#[derive(Serialize)]
struct WorklogEditForm<'a> {
    description: &'a str,
    date: &'a str,
    hours: &'a str,
}

/// TaskMgr's web assign/reassign form.
/// - preassign: uses preAssignedUserID (for REPORTED tasks)
/// - dev: uses targetUserID + assigneeType=staff (for IN_DEV tasks)
#[derive(Serialize)]
struct AssignmentForm<'a> {
    mode: &'a str,
    #[serde(rename = "assigneeType", skip_serializing_if = "str::is_empty")]
    assignee_type: &'a str,
    #[serde(rename = "targetUserID", skip_serializing_if = "str::is_empty")]
    target_user_id: &'a str,
    #[serde(rename = "preAssignedUserID", skip_serializing_if = "str::is_empty")]
    pre_assigned_user_id: &'a str,
}

/// Disable redirect following so we can inspect Set-Cookie and Location headers.
fn no_redirects(transport: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    transport.redirect(reqwest::redirect::Policy::none())
}

/// Join the base URL and a path, trimming trailing slashes from base.
fn endpoint(base_url: &str, path: &str) -> String {
    format!("{}{}", base_url.trim_end_matches('/'), path)
}

/// Parse Set-Cookie headers from a login response.
fn read_login_cookies(response: &client::Response) -> (String, String, Option<i64>) {
    let mut cookie_header = String::new();
    let mut csrf_token = String::new();
    let mut max_age: Option<i64> = None;

    for value in response.headers().get_all("set-cookie") {
        let Ok(value) = value.to_str() else { continue };
        // Each Set-Cookie header is a single cookie with attributes.
        // Format: name=value; Attribute=Value; ...
        let mut parts = value.split(';');
        let Some(first) = parts.next() else { continue };
        let Some((name, value)) = first.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();

        match name {
            SESSION_COOKIE => {
                if !cookie_header.is_empty() {
                    cookie_header.push_str("; ");
                }
                cookie_header.push_str(name);
                cookie_header.push('=');
                cookie_header.push_str(value);

                // Look for Max-Age in the remaining attributes.
                for attr in parts {
                    let attr = attr.trim();
                    if let Some(rest) = attr.strip_prefix("Max-Age=") {
                        max_age = rest.trim().parse().ok();
                    }
                }
            }
            CSRF_COOKIE => {
                csrf_token = value.to_string();
                if !cookie_header.is_empty() {
                    cookie_header.push_str("; ");
                }
                cookie_header.push_str(name);
                cookie_header.push('=');
                cookie_header.push_str(value);
            }
            _ => {
                // Ignore other cookies but include them in the header in case TaskMgr needs them.
                if !cookie_header.is_empty() {
                    cookie_header.push_str("; ");
                }
                cookie_header.push_str(name);
                cookie_header.push('=');
                cookie_header.push_str(value);
            }
        }
    }

    (cookie_header, csrf_token, max_age)
}

/// Take the first ~200 chars of a response body for logging.
fn excerpt(body: &str) -> String {
    body.chars().take(200).collect()
}

/// Classify a worklog create/edit response into our taxonomy.
///
/// A 2xx is only `Sent` when it carries the worklog card; a body without one is `NeedsCheck`
/// because the post may or may not have landed.
fn classify(response: &client::Response) -> WorklogOutcome {
    let status = response.status();

    // 401/419 = definitely expired session.
    if status == 401 || status == 419 {
        return WorklogOutcome::SessionExpired;
    }

    if response.redirect() {
        let location = response.header("location").unwrap_or_default();
        if location.contains("/login") {
            return WorklogOutcome::SessionExpired;
        }
        return WorklogOutcome::NeedsCheck(format!("TaskMgr {status} redirect ke {location} tanpa kartu worklog"));
    }

    if response.successful() {
        let text = response.text();
        return match parse_card(&text) {
            Some(card) => WorklogOutcome::Sent(card),
            None => WorklogOutcome::NeedsCheck(format!("TaskMgr {status} tanpa kartu worklog: {}", excerpt(&text))),
        };
    }

    // Server error: data may have been sent.
    if response.server_error() {
        return WorklogOutcome::NeedsCheck(format!("TaskMgr {} {}", status, excerpt(&response.text())));
    }

    // Client error: refused.
    WorklogOutcome::Rejected(format!("TaskMgr {} {}", status, excerpt(&response.text())))
}

impl WorklogGateway for TaskMgrWeb {
    async fn login(&self, base_url: &str, username: &str, password: &str) -> WebLoginOutcome {
        let url = endpoint(base_url, "/auth/login");
        let response = match client::post(&url)
            .configure_transport(no_redirects)
            .form(LoginForm { username, password })
            .await
        {
            Ok(response) => response,
            Err(error) => return WebLoginOutcome::Failed(format!("TaskMgr web login unreachable: {error}")),
        };

        let (cookie_header, csrf_token, max_age) = read_login_cookies(&response);

        if !cookie_header.contains(SESSION_COOKIE) {
            return WebLoginOutcome::Failed(format!("TaskMgr menolak login web (status {})", response.status()));
        }

        let expires_at = max_age.and_then(|seconds| {
            laravel::now()
                .checked_add(seconds.seconds())
                .ok()
                .map(|ts| ts.timestamp())
        });

        let session = WebSession {
            cookie: cookie_header,
            csrf_token,
        };

        WebLoginOutcome::Authenticated(WebLogin { session, expires_at })
    }

    async fn post_worklog(&self, base_url: &str, session: &WebSession, worklog: &WorklogSubmission) -> WorklogOutcome {
        let url = format!(
            "{}/tasks/{}/worklogs",
            base_url.trim_end_matches('/'),
            worklog.task_external_id
        );

        let form = WorklogForm {
            task_id: &worklog.task_external_id,
            description: &worklog.description,
            date: &worklog.work_date,
            hours: &worklog.hours,
        };

        let response = match client::post(&url)
            .header("Cookie", &session.cookie)
            .header("X-CSRF-Token", &session.csrf_token)
            .header("HX-Request", "true")
            .configure_transport(no_redirects)
            .form(form)
            .await
        {
            Ok(response) => response,
            Err(error) => return post_failure(error),
        };

        classify(&response)
    }

    async fn update_worklog(
        &self,
        base_url: &str,
        session: &WebSession,
        trx_id: &str,
        worklog: &WorklogSubmission,
    ) -> WorklogOutcome {
        let url = endpoint(
            base_url,
            &format!(
                "/tasks/{}/worklogs/{}",
                worklog.task_external_id,
                trx_id.trim_start_matches('#')
            ),
        );
        let form = WorklogEditForm {
            description: &worklog.description,
            date: &worklog.work_date,
            hours: &worklog.hours,
        };

        let response = match client::post(&url)
            .header("Cookie", &session.cookie)
            .header("X-CSRF-Token", &session.csrf_token)
            .header("HX-Request", "true")
            .configure_transport(no_redirects)
            .form(form)
            .await
        {
            Ok(response) => response,
            Err(error) => return post_failure(error),
        };

        classify(&response)
    }

    async fn read_card(&self, base_url: &str, session: &WebSession, task_external_id: &str) -> CardOutcome {
        let url = endpoint(base_url, &format!("/tasks/{task_external_id}"));

        let response = match client::get(&url)
            .header("Cookie", &session.cookie)
            .configure_transport(no_redirects)
            .await
        {
            Ok(response) => response,
            Err(error) => return CardOutcome::Unavailable(format!("TaskMgr unreachable: {error}")),
        };

        let status = response.status();
        if status == 401 || status == 419 {
            return CardOutcome::SessionExpired;
        }
        if response.redirect() {
            let location = response.header("location").unwrap_or_default();
            return if location.contains("/login") {
                CardOutcome::SessionExpired
            } else {
                CardOutcome::Unavailable(format!("TaskMgr {status} redirect ke {location}"))
            };
        }
        if !response.successful() {
            return CardOutcome::Unavailable(format!("TaskMgr {status} {}", excerpt(&response.text())));
        }

        let text = response.text();
        match parse_card(&text) {
            Some(card) => CardOutcome::Card(card),
            None => CardOutcome::Unavailable("Halaman task TaskMgr tidak memuat kartu worklog".to_string()),
        }
    }
}

/// A timeout may have landed on TaskMgr's side; any other transport failure never left us.
fn post_failure(error: client::Error) -> WorklogOutcome {
    match error {
        client::Error::Connection(error) if error.is_timeout() => {
            WorklogOutcome::NeedsCheck(format!("TaskMgr timeout: {error}"))
        }
        error => WorklogOutcome::Unreachable(format!("TaskMgr unreachable: {error}")),
    }
}

/// Classify a takeover POST response into our taxonomy.
///
/// The web form answers htmx with a 2xx and an `hx-trigger` flash header; anything but a login
/// redirect means TaskMgr accepted the takeover.
fn classify_takeover(response: &client::Response) -> TakeoverOutcome {
    let status = response.status();

    if status == 401 || status == 419 {
        return TakeoverOutcome::SessionExpired;
    }

    if response.redirect() {
        let location = response.header("location").unwrap_or_default();
        if location.contains("/login") {
            return TakeoverOutcome::SessionExpired;
        }
        return TakeoverOutcome::Taken;
    }

    if response.successful() {
        return TakeoverOutcome::Taken;
    }

    TakeoverOutcome::Rejected(format!("TaskMgr {} {}", status, excerpt(&response.text())))
}

/// Classify an assignment POST response into our taxonomy, like takeover.
fn classify_assignment(response: &client::Response) -> AssignOutcome {
    let status = response.status();

    if status == 401 || status == 419 {
        return AssignOutcome::SessionExpired;
    }

    if response.redirect() {
        let location = response.header("location").unwrap_or_default();
        if location.contains("/login") {
            return AssignOutcome::SessionExpired;
        }
        // Redirect to non-login: assume TaskMgr accepted (htmx pattern)
        return AssignOutcome::Assigned;
    }

    if response.successful() {
        // Check response body for error flash messages (TaskMgr returns 200 with hx-trigger flash on error too)
        let text = response.text();
        if text.contains(r#""type":"error""#)
            || text.contains("error")
            || text.contains("forbidden")
            || text.contains("unauthorized")
            || text.contains("tidak boleh")
            || text.contains("gagal")
        {
            return AssignOutcome::Rejected(format!("TaskMgr 200 but error in body: {}", excerpt(&text)));
        }
        return AssignOutcome::Assigned;
    }

    AssignOutcome::Rejected(format!("TaskMgr {} {}", status, excerpt(&response.text())))
}

/// POST an empty htmx form to a TaskMgr task action with the user's own session.
async fn post_task_form(base_url: &str, session: &WebSession, path: &str) -> TakeoverOutcome {
    let url = endpoint(base_url, path);

    let response = match client::post(&url)
        .header("Cookie", &session.cookie)
        .header("X-CSRF-Token", &session.csrf_token)
        .header("HX-Request", "true")
        .header("Accept", "*/*")
        .header("X-Idempotency-Key", laravel::str::uuid().to_string())
        .configure_transport(no_redirects)
        .body("", "application/x-www-form-urlencoded")
        .await
    {
        Ok(response) => response,
        Err(error) => return TakeoverOutcome::Unreachable(format!("TaskMgr unreachable: {error}")),
    };

    classify_takeover(&response)
}

impl TakeoverGateway for TaskMgrWeb {
    async fn post_take(&self, base_url: &str, session: &WebSession, external_id: &str) -> TakeoverOutcome {
        post_task_form(base_url, session, &format!("/tasks/{external_id}/take")).await
    }

    async fn post_takeover(&self, base_url: &str, session: &WebSession, external_id: &str) -> TakeoverOutcome {
        post_task_form(base_url, session, &format!("/tasks/{external_id}/takeover-dev")).await
    }

    async fn post_assignment(
        &self,
        base_url: &str,
        session: &WebSession,
        external_id: &str,
        target_user_id: &str,
        task_status: &str,
    ) -> AssignOutcome {
        let url = endpoint(base_url, &format!("/tasks/{external_id}/assignment"));
        // REPORTED -> preassign (preAssignedUserID), IN_DEV -> dev (targetUserID + assigneeType)
        let form = if task_status == "REPORTED" {
            AssignmentForm {
                mode: "preassign",
                assignee_type: "", // not used for preassign
                target_user_id: "",
                pre_assigned_user_id: target_user_id,
            }
        } else {
            AssignmentForm {
                mode: "dev",
                assignee_type: "staff",
                target_user_id,
                pre_assigned_user_id: "",
            }
        };

        let response = match client::post(&url)
            .header("Cookie", &session.cookie)
            .header("X-CSRF-Token", &session.csrf_token)
            .header("HX-Request", "true")
            .header("Accept", "*/*")
            .header("X-Idempotency-Key", laravel::str::uuid().to_string())
            .configure_transport(no_redirects)
            .form(form)
            .await
        {
            Ok(response) => response,
            Err(error) => return AssignOutcome::Unreachable(format!("TaskMgr unreachable: {error}")),
        };

        classify_assignment(&response)
    }
}

impl DevDoneGateway for TaskMgrWeb {
    async fn post_dev_done(&self, base_url: &str, session: &WebSession, external_id: &str) -> DevDoneOutcome {
        let url = endpoint(base_url, &format!("/tasks/{external_id}/dev-done"));

        let response = match client::post(&url)
            .header("Cookie", &session.cookie)
            .header("X-CSRF-Token", &session.csrf_token)
            .header("HX-Request", "true")
            .header("Accept", "*/*")
            .header("X-Idempotency-Key", laravel::str::uuid().to_string())
            .configure_transport(no_redirects)
            .body("", "application/x-www-form-urlencoded")
            .await
        {
            Ok(response) => response,
            Err(error) => return DevDoneOutcome::Unreachable(format!("TaskMgr unreachable: {error}")),
        };

        classify_dev_done(&response)
    }
}

/// Classify a dev-done POST response into our taxonomy.
/// The web form answers htmx with a 2xx and an hx-trigger flash header; anything but a login
/// redirect means TaskMgr accepted the dev-done.
fn classify_dev_done(response: &client::Response) -> DevDoneOutcome {
    let status = response.status();

    if status == 401 || status == 419 {
        return DevDoneOutcome::SessionExpired;
    }

    if response.redirect() {
        let location = response.header("location").unwrap_or_default();
        if location.contains("/login") {
            return DevDoneOutcome::SessionExpired;
        }
        return DevDoneOutcome::Done;
    }

    if response.successful() {
        // Check response body for error flash messages (TaskMgr returns 200 with hx-trigger flash on error too)
        let text = response.text();
        if text.contains("\"type\":\"error\"")
            || text.contains("error")
            || text.contains("forbidden")
            || text.contains("unauthorized")
            || text.contains("tidak boleh")
            || text.contains("gagal")
        {
            return DevDoneOutcome::Rejected(format!("TaskMgr 200 but error in body: {}", excerpt(&text)));
        }
        return DevDoneOutcome::Done;
    }

    DevDoneOutcome::Rejected(format!("TaskMgr {} {}", status, excerpt(&response.text())))
}
