//! Filling the leave form in the spreadsheet editor (`/leave/sheets`).

use crate::actions::leave_sheet;
use crate::config::services::OnlyOffice;
use crate::models::{LeaveRequest, LeaveRequestPolicy, LeaveSheet, User};
use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::Valid;
use spatie_permission::permission_to;

#[laravel::input]
#[validate(authenticated)]
pub struct OpenInput {
    pub leave_request_id: Option<i64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SaveInput {
    #[validate(max_length(255))]
    pub replacement_email: Option<String>,
    #[validate(max_length(255))]
    pub supervisor_email: Option<String>,
}

async fn authorize(user: &User, sheet: &LeaveSheet) -> laravel::Result<()> {
    user.authorize(permission_to("leave.request"), ()).await?;
    if sheet.employee_id != user.id as i64 {
        return Err(laravel::abort(404));
    }
    Ok(())
}

/// POST /leave/sheets — start a form, blank or from one of the caller's drafts.
pub async fn store(
    user: Authenticated<User>,
    config: Section<OnlyOffice>,
    Valid(input): Valid<OpenInput>,
) -> laravel::Result<Redirect> {
    user.authorize(permission_to("leave.request"), ()).await?;
    if !leave_sheet::configured(&config) {
        return Err(laravel::abort(404));
    }
    let leave = match input.leave_request_id {
        Some(id) => {
            let Some(leave) = LeaveRequest::find(id).await? else {
                return Err(laravel::abort(404));
            };
            user.authorize(LeaveRequestPolicy::update, &leave).await?;
            Some(leave)
        }
        None => None,
    };
    let sheet = leave_sheet::open(&user, leave).await?;
    Ok(Redirect::to(format!("/leave/sheets/{}", sheet.id)))
}

/// GET /leave/sheets/{leave_sheet}
pub async fn show(user: Authenticated<User>, config: Section<OnlyOffice>, sheet: LeaveSheet) -> laravel::Result<Page> {
    authorize(&user, &sheet).await?;
    let editor = leave_sheet::editor_config(&config, &sheet, &user)?;
    head::merge(Head::new().title("Isi Form Cuti"));
    Ok(inertia::render(
        "Leave/Sheet",
        props! {
            editor,
            server_url => config.url.clone().unwrap_or_default(),
            sheet,
        },
    ))
}

/// PUT /leave/sheets/{leave_sheet} — turn what is in the editor into a draft.
pub async fn update(
    user: Authenticated<User>,
    config: Section<OnlyOffice>,
    sheet: LeaveSheet,
    Valid(input): Valid<SaveInput>,
) -> laravel::Result<Redirect> {
    authorize(&user, &sheet).await?;
    leave_sheet::request_save(
        &config,
        sheet,
        input.replacement_email.unwrap_or_default(),
        input.supervisor_email.unwrap_or_default(),
    )
    .await?;
    Ok(Redirect::back())
}
