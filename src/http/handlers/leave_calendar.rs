//! Who is away on which date (`/leave/calendar`).

use crate::actions::leave::calendar_rows;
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
}

/// GET /leave/calendar — everyone's submitted leave for one month.
pub async fn index(user: Authenticated<User>, Query(q): Query<CalendarMonth>) -> laravel::Result<Page> {
    user.authorize(permission_to("leave.request"), ()).await?;
    let today = laravel::time::today();
    let first = q
        .month
        .and_then(|month| format!("{month}-01").parse::<Date>().ok())
        .unwrap_or(today)
        .first_of_month();

    head::merge(Head::new().title("Kalender Cuti"));
    Ok(inertia::render(
        "Leave/Calendar",
        props! {
            month => first.to_string(),
            today => today.to_string(),
            leaves => calendar_rows(first, first.last_of_month()).await?,
        },
    ))
}
