use laravel::hash;
use laravel::model::{create, update};

use crate::models::{LoginFallback, User};

pub async fn store(user_id: u64, password: &str) -> laravel::Result<()> {
    if let Some(mut row) = LoginFallback::first_where(LoginFallback::user_id.eq(user_id)).await? {
        update!(row {
            password_hash: password,
            last_verified_at: laravel::now(),
        })
        .await?;

        return Ok(());
    }

    create!(LoginFallback {
        user_id,
        password_hash: password,
        last_verified_at: laravel::now(),
    })
    .await?;

    Ok(())
}

pub async fn verify(user: &User, password: &str) -> laravel::Result<bool> {
    let Some(row) = LoginFallback::first_where(LoginFallback::user_id.eq(user.id)).await? else {
        return Ok(false);
    };

    Ok(hash::check(password, &row.password_hash).await)
}
