//! Who is away on which date (`/leave/calendar`).

use crate::actions::leave::calendar_rows;
use crate::actions::team;
use crate::models::User;
use laravel::auth::Authenticated;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use spatie_permission::permission_to;

#[laravel::query]
pub struct CalendarMonth {
    /// `YYYY-MM`; anything else falls back to the current month.
    pub month: Option<String>,
    /// `all` shows a Lead every staff member instead of the monitored team.
    pub scope: Option<String>,
}

/// GET /leave/calendar — submitted leave for one month. A member sees everyone; a Lead sees team + own,
/// `?scope=all` everyone, as on `/leave`.
pub async fn index(user: Authenticated<User>, Query(q): Query<CalendarMonth>) -> laravel::Result<Page> {
    user.authorize(permission_to("leave.request"), ()).await?;
    let today = laravel::time::today();
    let first = q
        .month
        .and_then(|month| format!("{month}-01").parse::<Date>().ok())
        .unwrap_or(today)
        .first_of_month();

    let view = team::scope_view(&user, q.scope.as_deref()).await?;
    let employees = if view.is_lead {
        view.visible.map(|mut ids| {
            ids.push(user.id as i64);
            ids
        })
    } else {
        None
    };

    head::merge(Head::new().title("Kalender Cuti"));
    Ok(inertia::render(
        "Leave/Calendar",
        props! {
            month => first.to_string(),
            today => today.to_string(),
            leaves => calendar_rows(first, first.last_of_month(), employees).await?,
            is_lead => view.is_lead,
            scope => view.name,
            team_size => view.team_size,
        },
    ))
}
