use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;

use crate::http::handlers::{onlyoffice, webhooks};
use crate::models::User;

#[derive(Serialize)]
pub struct EmployeeOption {
    id: u64,
    name: String,
    taskmgr_user_id: String,
    taskmgr_username: String,
}

pub async fn employees_list(_user: Authenticated<User>) -> laravel::Result<Json<Vec<EmployeeOption>>> {
    let employees = User::query()
        .filter(User::left_at.is_null())
        .filter(User::taskmgr_user_id.is_not_null())
        .order_by(User::name)
        .order_by(User::id)
        .get()
        .await?;

    let result: Vec<EmployeeOption> = employees
        .into_iter()
        .filter_map(|u| {
            u.taskmgr_user_id
                .zip(u.taskmgr_username)
                .map(|(tid, tuser)| EmployeeOption {
                    id: u.id,
                    name: u.name,
                    taskmgr_user_id: tid,
                    taskmgr_username: tuser,
                })
        })
        .collect();

    Ok(Json(result))
}

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));
    route.post("/v1/webhooks/documenso", webhooks::documenso);
    route.get("/v1/onlyoffice/leave-sheets/{leave_sheet}/file", onlyoffice::show);
    route.post("/v1/onlyoffice/leave-sheets/{leave_sheet}/callback", onlyoffice::store);
}
