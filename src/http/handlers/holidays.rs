//! Master Holiday (`/holidays`): the public holidays that leave requests skip.

use crate::actions::holidays::{add_holiday, change_holiday, holidays_in, remove_holiday};
use crate::models::{Holiday, User};
use laravel::auth::Authenticated;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::Valid;
use serde_json::{Value, json};
use spatie_permission::permission_to;

#[laravel::query]
pub struct HolidayYear {
    pub year: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct HolidayInput {
    pub date: Date,
    #[validate(max_length(255))]
    pub name: String,
}

async fn require_manage(user: &User) -> laravel::Result<()> {
    user.authorize(permission_to("leave.manage"), ()).await?;
    Ok(())
}

fn year_page(date: Date) -> String {
    format!("/holidays?year={}", date.year())
}

/// GET /holidays — one year of holidays; anything but a plausible `?year=` shows the current one.
pub async fn index(user: Authenticated<User>, Query(q): Query<HolidayYear>) -> laravel::Result<Page> {
    require_manage(&user).await?;
    let year = q
        .year
        .and_then(|year| year.parse::<i16>().ok())
        .filter(|year| (1900..=2999).contains(year))
        .unwrap_or_else(|| laravel::time::today().year());
    let holidays: Vec<Value> = holidays_in(year)
        .await?
        .into_iter()
        .map(|holiday| json!({ "id": holiday.id, "date": holiday.date, "name": holiday.name }))
        .collect();

    head::merge(Head::new().title("Master Holiday"));
    Ok(inertia::render("Holidays/Index", props! { year, holidays }))
}

/// POST /holidays
pub async fn store(user: Authenticated<User>, Valid(input): Valid<HolidayInput>) -> laravel::Result<Redirect> {
    require_manage(&user).await?;
    let holiday = add_holiday(user.id as i64, input.date, &input.name).await?;
    Ok(Redirect::to(year_page(holiday.date)).with("success", "Tanggal merah ditambahkan."))
}

/// PUT /holidays/{holiday}
pub async fn update(
    user: Authenticated<User>,
    holiday: Holiday,
    Valid(input): Valid<HolidayInput>,
) -> laravel::Result<Redirect> {
    require_manage(&user).await?;
    let holiday = change_holiday(user.id as i64, holiday, input.date, &input.name).await?;
    Ok(Redirect::to(year_page(holiday.date)).with("success", "Tanggal merah diperbarui."))
}

/// DELETE /holidays/{holiday}
pub async fn destroy(user: Authenticated<User>, holiday: Holiday) -> laravel::Result<Redirect> {
    require_manage(&user).await?;
    let page = year_page(holiday.date);
    remove_holiday(user.id as i64, holiday).await?;
    Ok(Redirect::to(page).with("success", "Tanggal merah dihapus."))
}
