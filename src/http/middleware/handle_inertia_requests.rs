use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use spatie_permission::HasRoles;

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

        let can = if let Some(ref user) = user {
            // Direct and role-inherited grants: `get_permission_names` would only return direct ones,
            // which left every role-driven menu hidden.
            let perms: Vec<String> = user
                .get_all_permissions()
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|permission| permission.name)
                .collect();
            let roles = user.get_role_names().await.unwrap_or_default();
            serde_json::json!({
                "permissions": perms,
                "roles": roles,
            })
        } else {
            serde_json::json!({ "permissions": [], "roles": [] })
        };

        Ok(props! {
            name => laravel::config().app.name.clone(),
            auth => user.map(|user| serde_json::json!({
                "id": user.id,
                "name": user.name,
                "level": user.level,
                "taskmgrUsername": user.taskmgr_username,
            })),
            limitedMode => limited_mode,
            can,
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            success => request.session().ok().and_then(|session| session.get::<String>("success")),
            error => request.session().ok().and_then(|session| session.get::<String>("error")),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
