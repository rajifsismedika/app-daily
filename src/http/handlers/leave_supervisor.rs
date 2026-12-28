//! The caller's preferred supervisor on the leave form (`/leave/profile/supervisor`).

use crate::actions::leave::save_supervisor;
use crate::models::User;
use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::validation::Valid;
use spatie_permission::permission_to;

#[laravel::input]
#[validate(authenticated)]
pub struct SupervisorInput {
    #[validate(max_length(255))]
    pub supervisor_name: String,
    #[validate(max_length(255))]
    pub supervisor_email: String,
}

/// PUT /leave/profile/supervisor
pub async fn update(user: Authenticated<User>, Valid(i): Valid<SupervisorInput>) -> laravel::Result<Redirect> {
    user.authorize(permission_to("leave.request"), ()).await?;
    save_supervisor(user.id as i64, i.supervisor_name, i.supervisor_email).await?;
    Ok(Redirect::back().with("success", "Atasan disimpan."))
}
