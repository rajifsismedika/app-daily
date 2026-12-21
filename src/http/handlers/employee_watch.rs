use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::validation::Valid;

use crate::actions::team;
use crate::models::{User, UserPolicy};

#[laravel::input]
#[validate(authorize(UserPolicy::manage))]
pub struct WatchInput {}

/// POST /employees/{user}/watch — the signed-in Lead starts monitoring an employee.
pub async fn store(user: Authenticated<User>, target: User, _input: Valid<WatchInput>) -> laravel::Result<Redirect> {
    team::watch(user.id as i64, target.id as i64).await?;

    Ok(Redirect::back().with("success", format!("{} dipantau.", target.name)))
}

/// DELETE /employees/{user}/watch — stop monitoring an employee.
pub async fn destroy(user: Authenticated<User>, target: User, _input: Valid<WatchInput>) -> laravel::Result<Redirect> {
    team::unwatch(user.id as i64, target.id as i64).await?;

    Ok(Redirect::back().with("success", format!("{} tidak lagi dipantau.", target.name)))
}
