use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{home, session, welcome};

pub fn routes(route: &mut Router) {
    route.get("/about", welcome::show);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", session::show);
        route.post("/login", session::login);
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/", home::show);
        route.post("/logout", session::logout);
    });

    route.fallback(async || laravel::abort(404));
}
