use laravel::auth::Auth;
use laravel::config::Section;
use laravel::hash::Password;
use laravel::head::{self, Head};
use laravel::inertia::{self, Inertia, Page};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Valid;

use crate::config::services::TaskMgr;
use crate::integration::taskmgr::{Outcome, authenticate, fallback};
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
