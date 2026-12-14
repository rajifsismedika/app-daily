use laravel::cache;
use laravel::http::client;
use laravel::time::ToSpan;
use serde::Deserialize;

use crate::config::services::TaskMgr;

const SERVICE_TOKEN_KEY: &str = "taskmgr:service_token";
const SERVICE_TOKEN_TTL_MINUTES: i64 = 20;

#[derive(Debug, Deserialize)]
pub struct TaskMgrUser {
    pub id: String,
    pub username: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskMgrSession {
    pub access_token: String,
    pub user: TaskMgrUser,
}

pub enum Outcome {
    Authenticated(TaskMgrSession),
    Rejected,
    Unreachable,
}

/// Authenticate an employee with the credentials they typed on the login page.
pub async fn authenticate(base_url: &str, username: &str, password: &str) -> Outcome {
    let url = format!("{}/api/v1/auth/login", base_url.trim_end_matches('/'));
    let body = serde_json::json!({ "username": username, "password": password });

    let response = match client::post(&url).json(body).await {
        Ok(response) => response,
        Err(_) => return Outcome::Unreachable,
    };

    if response.status() == 401 {
        return Outcome::Rejected;
    }

    if !response.successful() {
        return Outcome::Unreachable;
    }

    match response.json::<TaskMgrSession>() {
        Ok(session) => Outcome::Authenticated(session),
        Err(_) => Outcome::Unreachable,
    }
}

/// The bearer token this application uses for its own TaskMgr calls.
///
/// A static token wins when configured; otherwise a service-account login is cached
/// for well under the 24h JWT lifetime so requests reuse it instead of logging in each time.
pub async fn service_token(taskmgr: &TaskMgr) -> laravel::Result<String> {
    if let Some(token) = taskmgr.api_token.as_deref().filter(|token| !token.is_empty()) {
        return Ok(token.to_string());
    }

    if let Some(token) = cache::get::<String>(SERVICE_TOKEN_KEY).await? {
        return Ok(token);
    }

    let token = login_service_account(taskmgr).await?;
    cache::put(SERVICE_TOKEN_KEY, &token, SERVICE_TOKEN_TTL_MINUTES.minutes()).await?;

    Ok(token)
}

async fn login_service_account(taskmgr: &TaskMgr) -> laravel::Result<String> {
    let (Some(username), Some(password)) = (taskmgr.service_user.as_deref(), taskmgr.service_password.as_deref())
    else {
        return Err(laravel::Error::msg(
            "TaskMgr service credentials are not configured: set TASKMGR_SERVICE_USER and TASKMGR_SERVICE_PASSWORD",
        ));
    };

    let url = format!("{}/api/v1/auth/login", taskmgr.base_url.trim_end_matches('/'));
    let body = serde_json::json!({ "username": username, "password": password });

    let response = client::post(&url)
        .json(body)
        .await
        .map_err(|_| laravel::Error::msg("Failed to connect to TaskMgr"))?;

    if response.status() == 401 {
        return Err(laravel::Error::msg("TaskMgr service credentials rejected"));
    }

    if !response.successful() {
        return Err(laravel::Error::msg(format!(
            "TaskMgr service login failed: {}",
            response.status()
        )));
    }

    let session: TaskMgrSession = response.json()?;

    Ok(session.access_token)
}
