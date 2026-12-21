use crate::actions::dashboard::dashboard;
use crate::actions::team;
use crate::models::User;
use laravel::auth::Authenticated;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page};
use laravel::prelude::*;

#[laravel::query]
pub struct HomeScope {
    pub scope: Option<String>,
}

/// GET / — the viewer's own numbers; a Lead also gets the attention card for their team.
pub async fn show(user: Authenticated<User>, Query(scope): Query<HomeScope>) -> laravel::Result<Page> {
    let viewer = team::scope_view(&user, scope.scope.as_deref()).await?;
    let data = dashboard(user.id as i64, viewer.is_lead, viewer.visible.as_deref()).await?;

    head::merge(Head::new().title("Beranda"));

    Ok(inertia::render(
        "Home",
        serde_json::json!({
            "dashboard": data,
            "is_lead": viewer.is_lead,
            "scope": viewer.name,
            "team_size": viewer.team_size,
        }),
    ))
}
