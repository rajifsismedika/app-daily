use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{employees, home, products, session, welcome};

pub fn routes(route: &mut Router) {
    route.get("/about", welcome::show);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", session::show);
        route.post("/login", session::login);
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/", home::show);
        route.post("/logout", session::logout);

        route.prefix("/products").group(|route| {
            route.get("", products::index);
            route.post("/sync", products::sync);
            route.post("/toggle-sync", products::toggle_sync);
            route.get("/{product_code}/tasks", products::tasks);
        });

        route.prefix("/employees").group(|route| {
            route.get("", employees::index);
            route.put("/{user}", employees::update);
        });
    });

    route.fallback(async || laravel::abort(404));
}
