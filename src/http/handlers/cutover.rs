//! Lead-only Day-1 cutover page: the readiness checklist plus the one-page team guide.

use crate::actions::cutover::{checklist, guide};
use crate::models::{PeriodPolicy, User};
use laravel::auth::Authenticated;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};

/// GET /cutover — what is still missing before the team works only in this app.
pub async fn index(user: Authenticated<User>) -> laravel::Result<Page> {
    PeriodPolicy::manage(&user).await.authorize()?;

    let items = checklist().await?;
    let guide = guide();

    head::merge(Head::new().title("Cutover Day-1"));

    Ok(inertia::render("Cutover/Index", props! { items, guide }))
}
