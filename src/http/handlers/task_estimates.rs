use laravel::auth::Authenticated;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::routing::Params;
use laravel::validation::{Valid, invalid};

use crate::actions::estimates::{self, TaskEstimateView};
use crate::models::{TaskCache, TaskEstimate, TaskEstimatePolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreEstimateInput {
    #[validate(required, min_value(0.01), max_value(200), decimal(0, 2), label = "estimasi")]
    pub hours: Decimal,
}

#[laravel::input]
#[validate(authorize(TaskEstimatePolicy::manage))]
pub struct ReviseEstimateInput {
    #[validate(required, min_value(0.01), max_value(200), decimal(0, 2), label = "estimasi")]
    pub hours: Decimal,
    #[validate(required, max_length(500), label = "alasan")]
    pub reason: String,
}

pub(crate) async fn mirrored_task(external_id: &str) -> laravel::Result<TaskCache> {
    TaskCache::query()
        .filter(TaskCache::system.eq("taskmgr"))
        .filter(TaskCache::external_id.eq(external_id))
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))
}

pub async fn show(
    user: Authenticated<User>,
    Params(external_id): Params<String>,
) -> laravel::Result<Json<TaskEstimateView>> {
    let task = mirrored_task(&external_id).await?;
    let can_manage = user.can(TaskEstimatePolicy::manage, ()).await?;
    let can_estimate = user.can(TaskEstimatePolicy::estimate, &task).await?;

    Ok(Json(
        estimates::view(&user, &external_id, can_manage, can_estimate).await?,
    ))
}

/// The developer's own estimate: entered once, locked for them afterwards.
pub async fn store(
    user: Authenticated<User>,
    Params(external_id): Params<String>,
    form: Valid<StoreEstimateInput>,
) -> laravel::Result<Redirect> {
    let task = mirrored_task(&external_id).await?;
    user.authorize(TaskEstimatePolicy::estimate, &task).await?;

    let user_id = user.id as i64;
    if !estimates::record_initial(&external_id, user_id, form.hours.clone(), user_id, None).await? {
        invalid!(hours => "Estimasi sudah terkunci. Minta Lead untuk merevisinya.");
    }

    Ok(Redirect::back().with("success", "Estimasi disimpan."))
}

/// A Lead revises either estimate of a task, always with a reason.
pub async fn update(
    user: Authenticated<User>,
    estimate: TaskEstimate,
    form: Valid<ReviseEstimateInput>,
) -> laravel::Result<Redirect> {
    estimates::revise(estimate.id, form.hours.clone(), form.reason.trim(), user.id as i64).await?;

    Ok(Redirect::back().with("success", "Estimasi direvisi."))
}
