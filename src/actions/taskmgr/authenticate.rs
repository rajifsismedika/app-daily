use laravel::http::client;
use serde::Deserialize;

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

    let session: Result<TaskMgrSession, _> = response.json();

    match session {
        Ok(session) => Outcome::Authenticated(session),
        Err(_) => Outcome::Unreachable,
    }
}
