use laravel::inertia::{self, Props, props};
use laravel::prelude::*;

use crate::models::User;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;
        let limited_mode: bool = request
            .session()
            .ok()
            .and_then(|session| session.get("limited_mode"))
            .unwrap_or(false);

        Ok(props! {
            name => laravel::config().app.name.clone(),
            auth => user.map(|user| serde_json::json!({
                "id": user.id,
                "name": user.name,
                "level": user.level,
                "taskmgrUsername": user.taskmgr_username,
            })),
            limitedMode => limited_mode,
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            error => request.session().ok().and_then(|session| session.get::<String>("error")),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
