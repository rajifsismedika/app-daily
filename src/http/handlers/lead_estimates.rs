use laravel::auth::Authenticated;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::routing::Params;
use laravel::validation::{Valid, invalid};

use crate::actions::estimates;
use crate::http::handlers::task_estimates::mirrored_task;
use crate::models::{LEAD_SLOT, TaskEstimatePolicy, User};

#[laravel::input]
#[validate(authorize(TaskEstimatePolicy::manage))]
pub struct StoreLeadEstimateInput {
    #[validate(required, min_value(0.01), max_value(200), decimal(0, 2), label = "estimasi Lead")]
    pub hours: Decimal,
}

/// The first Lead estimate of a task; later changes go through `task_estimates::update`.
pub async fn store(
    user: Authenticated<User>,
    Params(external_id): Params<String>,
    form: Valid<StoreLeadEstimateInput>,
) -> laravel::Result<Redirect> {
    mirrored_task(&external_id).await?;

    if !estimates::record_initial(&external_id, LEAD_SLOT, form.hours.clone(), user.id as i64, None).await? {
        invalid!(hours => "Estimasi Lead sudah ada. Revisi dengan alasan.");
    }

    Ok(Redirect::back().with("success", "Estimasi Lead disimpan."))
}
