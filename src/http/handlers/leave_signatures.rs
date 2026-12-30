//! Signature progress of a sent request (`/leave/{leave_request}/signatures`).

use crate::actions::leave_signing::refresh;
use crate::config::services::Documenso;
use crate::models::{LeaveRequest, LeaveRequestPolicy, User};
use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::prelude::*;
use serde_json::{Value, json};

/// PUT /leave/{leave_request}/signatures — copy the latest signatures into the local mirror.
/// The open detail page calls this, so it need not wait for the webhook or the scheduled sweep.
pub async fn update(
    user: Authenticated<User>,
    documenso: Section<Documenso>,
    leave: LeaveRequest,
) -> laravel::Result<Json<Value>> {
    user.authorize(LeaveRequestPolicy::view, &leave).await?;
    let refreshed = match refresh(leave.id, &documenso).await {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(%error, leave_id = leave.id, "Leave signatures could not be refreshed");
            false
        }
    };
    Ok(Json(json!({ "refreshed": refreshed })))
}
