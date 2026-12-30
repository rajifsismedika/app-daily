//! Calls from the OnlyOffice document server. No session: each URL carries a signed token for one sheet.

use crate::actions::leave_sheet;
use crate::config::services::OnlyOffice;
use crate::models::LeaveSheet;
use laravel::config::Section;
use laravel::http::File;
use laravel::prelude::*;
use serde_json::{Value, json};

#[laravel::query]
pub struct SheetToken {
    pub token: Option<String>,
}

fn guard(config: &OnlyOffice, sheet: &LeaveSheet, token: Option<String>) -> laravel::Result<()> {
    if !leave_sheet::owns_token(config, sheet.id, &token.unwrap_or_default()) {
        return Err(laravel::abort(401));
    }
    Ok(())
}

/// GET /api/v1/onlyoffice/leave-sheets/{leave_sheet}/file
pub async fn show(
    config: Section<OnlyOffice>,
    sheet: LeaveSheet,
    Query(q): Query<SheetToken>,
) -> laravel::Result<File> {
    guard(&config, &sheet, q.token)?;
    Ok(File::new(leave_sheet::file_path(&sheet))
        .content_type("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"))
}

/// POST /api/v1/onlyoffice/leave-sheets/{leave_sheet}/callback
pub async fn store(
    config: Section<OnlyOffice>,
    sheet: LeaveSheet,
    Query(q): Query<SheetToken>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    guard(&config, &sheet, q.token)?;
    let body: Value = request.json()?;
    let bearer = request.header("authorization").and_then(|h| h.strip_prefix("Bearer "));
    if !leave_sheet::receive(&config, sheet, bearer, &body).await? {
        return Err(laravel::abort(401));
    }
    Ok(Json(json!({ "error": 0 })))
}
