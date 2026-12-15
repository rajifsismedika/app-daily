use laravel::auth::Auth;
use laravel::config::Section;
use laravel::hash::Password;
use laravel::head::{self, Head};
use laravel::inertia::{self, Inertia, Page};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Valid;

use crate::actions::worklog::{forget_web_session, store_web_session};
use crate::config::services::TaskMgr;
use crate::http::handlers::worklogs;
use crate::integration::taskmgr::{Outcome, TaskMgrWeb, WebLoginOutcome, WorklogGateway, authenticate, fallback};
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[validate(required, max_length(100))]
    pub username: String,
    #[validate(required)]
    pub password: Password,
}

#[laravel::auth::page(login)]
pub async fn show() -> Page {
    head::merge(Head::new().title("Masuk"));

    inertia::render("Auth/Login", ())
}

pub async fn login(
    auth: Auth<User>,
    taskmgr: Section<TaskMgr>,
    session: Session,
    form: Valid<Login>,
) -> laravel::Result<Redirect> {
    let username = form.username.trim().to_string();

    match authenticate(&taskmgr.base_url, &username, form.password.as_str()).await {
        Outcome::Authenticated(remote) => {
            let user = find_or_create_user(&username, &remote.user.id).await?;
            fallback::store(user.id, form.password.as_str()).await?;

            // Check if user has left the team.
            let now = laravel::time::today();
            if !crate::actions::roles::is_active_member(&user, now) {
                return Ok(Redirect::to("/login").with("error", "Akun ini sudah tidak aktif."));
            }

            // Ensure default role.
            crate::actions::roles::ensure_default_role(&user).await?;

            session.put("taskmgr_token", remote.access_token);
            session.put("limited_mode", false);
            auth.login(&user).await?;

            // Attempt TaskMgr web login for worklog submission (best-effort).
            let web = TaskMgrWeb
                .login(&taskmgr.base_url, &username, form.password.as_str())
                .await;
            match web {
                WebLoginOutcome::Authenticated(login) => {
                    let user_id: i64 = user.id.try_into().expect("user id fits in i64");
                    if let Err(error) = store_web_session(user_id, &login.session).await {
                        tracing::warn!(%error, user_id, "TaskMgr web session could not be stored");
                    } else {
                        // Entries queued while TaskMgr was down go out now; a failure here never
                        // blocks the login.
                        worklogs::flush_after_login(user_id).await;
                    }
                }
                WebLoginOutcome::Failed(reason) => {
                    tracing::warn!(%reason, username = %username, "TaskMgr web login failed; worklog stays in limited mode");
                    let user_id: i64 = user.id.try_into().expect("user id fits in i64");
                    if let Err(error) = forget_web_session(user_id).await {
                        tracing::warn!(%error, user_id, "Could not clear stale web session");
                    }
                }
            }

            Ok(Redirect::to("/"))
        }

        Outcome::Rejected => Ok(rejected("Username atau password TaskMgr tidak cocok.")),

        Outcome::Unreachable => {
            let stored = match User::first_where(User::taskmgr_username.eq(&username)).await? {
                Some(user) => {
                    let verified = fallback::verify(&user, form.password.as_str()).await?;
                    if verified { Some(user) } else { None }
                }
                None => None,
            };

            match stored {
                Some(user) => {
                    // Check if user has left the team.
                    let now = laravel::time::today();
                    if !crate::actions::roles::is_active_member(&user, now) {
                        return Ok(Redirect::to("/login").with("error", "Akun ini sudah tidak aktif."));
                    }

                    // Ensure default role.
                    crate::actions::roles::ensure_default_role(&user).await?;

                    session.put("limited_mode", true);
                    auth.login(&user).await?;

                    Ok(Redirect::to("/"))
                }
                None => Ok(rejected(
                    "TaskMgr tidak bisa dihubungi dan tidak ada kredensial tersimpan yang cocok.",
                )),
            }
        }
    }
}

pub async fn logout(auth: Auth<User>, inertia: Inertia, session: Session) -> laravel::Result<Redirect> {
    // Clear TaskMgr web session if present.
    if let Some(user) = auth.user().await? {
        let user_id: i64 = user.id.try_into().expect("user id fits in i64");
        if let Err(error) = forget_web_session(user_id).await {
            tracing::warn!(%error, user_id, "Could not clear TaskMgr web session on logout");
        }
    }

    session.forget("taskmgr_token");
    session.forget("limited_mode");
    auth.logout().await?;
    inertia.clear_history();

    Ok(Redirect::to("/login"))
}

fn rejected(message: &str) -> Redirect {
    Redirect::to("/login").with("error", message)
}

async fn find_or_create_user(username: &str, taskmgr_user_id: &str) -> laravel::Result<User> {
    if let Some(mut user) = User::first_where(User::taskmgr_username.eq(username)).await? {
        update!(user {
            taskmgr_user_id: Some(taskmgr_user_id.to_string()),
        })
        .await?;

        return Ok(user);
    }

    create!(User {
        name: username.to_string(),
        email: format!("{username}@taskmgr.local"),
        password: laravel::str::random(40),
        taskmgr_username: Some(username.to_string()),
        taskmgr_user_id: Some(taskmgr_user_id.to_string()),
    })
    .await
}
