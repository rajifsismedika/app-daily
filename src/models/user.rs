use laravel::auth::{Access, Authenticatable, Authorizable, RememberToken, policy};
use laravel::hash::PasswordHash;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::{Timestamp, civil::Date};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub taskmgr_username: Option<String>,
    pub taskmgr_user_id: Option<String>,
    #[default]
    pub level: String,
    pub joined_at: Option<Date>,
    pub left_at: Option<Date>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }

    pub fn taskmgr(self, username: &str) -> Self {
        let username = username.to_string();

        self.state(move |user, _| {
            user.taskmgr_username(Some(username.clone()))
                .email(format!("{username}@taskmgr.local"))
        })
    }
}

pub struct UserPolicy;

#[policy]
impl UserPolicy {
    pub async fn update(user: &User, target: &User) -> Access {
        if user.id == target.id {
            // Users cannot change their own role/level/left_at.
            return Access::deny("Tidak bisa mengubah peran atau level sendiri.");
        }
        // Only Lead can manage employees.
        let can = user
            .can(spatie_permission::permission_to("employees.manage"), ())
            .await
            .unwrap_or(false);
        if can {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    pub async fn manage(user: &User) -> Access {
        let can = user
            .can(spatie_permission::permission_to("employees.manage"), ())
            .await
            .unwrap_or(false);
        if can {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}
