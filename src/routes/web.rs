use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{ai, employees, home, plans, products, session, supports, tasks, welcome, worklogs};
use crate::routes::api::employees_list;

pub fn routes(route: &mut Router) {
    route.get("/about", welcome::show);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", session::show);
        route.post("/login", session::login);
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/", home::show);
        route.post("/logout", session::logout);

        route.get("/tasks", tasks::index);
        route.get("/tasks/export", tasks::export);
        route.post("/tasks/{external_id}/take", tasks::take);
        route.post("/tasks/{external_id}/dev-done", tasks::dev_done);
        route.get("/tasks/{external_id}/detail", tasks::detail);
        route.post("/tasks/{external_id}/worklogs", worklogs::store);

        route.prefix("/worklogs").group(|route| {
            route.get("", worklogs::index);
            route.post("/flush", worklogs::flush);
            route.post("/{worklog_entry}/resolve", worklogs::resolve);
        });

        route.prefix("/products").group(|route| {
            route.get("", products::index);
            route.post("/pull", products::pull_master);
            route.post("/sync", products::sync);
            route.post("/batch-sync", products::batch_sync);
            route.post("/toggle-sync", products::toggle_sync);
            route.get("/{product_code}/tasks", products::tasks);
            route.post("/tasks/{external_id}/take", products::take);
            route.post("/tasks/{external_id}/dev-done", products::dev_done);
        });

        route.prefix("/plans").group(|route| {
            route.get("", plans::index);
            route.get("/export", plans::export);
            route.post("", plans::store);
            route.post("/from-task/{task_external_id}", plans::store_from_task);
            route.post("/carry-over", plans::carry_over);
            route.put("/{plan_item}", plans::update);
            route.delete("/{plan_item}", plans::destroy);
        });

        route.prefix("/employees").group(|route| {
            route.get("", employees::index);
            route.post("/pull-master", employees::pull_master);
            route.put("/{user}", employees::update);
        });

        route.prefix("/supports").group(|route| {
            route.get("", supports::index);
            route.post("", supports::store);
            route.get("/{support_capture}", supports::show);
        });

        route.prefix("/ai").group(|route| {
            route.get("/settings", ai::settings);
            route.post("/settings", ai::save_settings);
            route.post("/test", ai::test_connection_handler);
            route.get("/tasks", ai::tasks_page);
        });

        // Authenticated API endpoints (share web session)
        route.get("/api/employees", employees_list);
        route.post("/api/ai-tasks", ai::generate_tasks_handler);
        route.get("/api/ai-generations/{id}", ai::generation_status);
        route.post("/api/ai-generations/approve", ai::approve_generation_handler);
    });

    route.fallback(async || laravel::abort(404));
}
