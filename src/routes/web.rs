use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::Timeout;
use laravel::prelude::*;

use crate::http::handlers::{
    ai, assessments, backfill, cutover, employee_watch, employees, holidays, home, lead_estimates, leave,
    leave_calendar, leave_sheets, leave_signatures, leave_supervisor, notes, periods, plans, products, roles, session,
    supports, task_estimates, tasks, welcome, worklogs,
};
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
        route.post("/tasks/{external_id}/takeover", tasks::take_over);
        route.post("/tasks/{external_id}/assign", tasks::assign);
        route.post("/tasks/{external_id}/dev-done", tasks::dev_done);
        route.get("/tasks/{external_id}/detail", tasks::detail);
        route.post("/tasks/{external_id}/worklogs", worklogs::store);
        route.get("/tasks/{external_id}/estimate", task_estimates::show);
        route.post("/tasks/{external_id}/estimate", task_estimates::store);
        route.post("/tasks/{external_id}/lead-estimate", lead_estimates::store);
        route.put("/task-estimates/{task_estimate}", task_estimates::update);

        route.prefix("/worklogs").group(|route| {
            route.get("", worklogs::index);
            route.get("/today-total", worklogs::today_total);
            route.get("/{worklog_entry}/edit", worklogs::edit);
            route.put("/{worklog_entry}", worklogs::update);
            route.post("/flush", worklogs::flush);
            route.post("/{worklog_entry}/resolve", worklogs::resolve);
        });

        route.prefix("/products").group(|route| {
            route.get("", products::index);
            route.post("/pull", products::pull_master);
            route.post("/pull-modules", products::pull_modules);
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
            route.post("/{user}/watch", employee_watch::store);
            route.delete("/{user}/watch", employee_watch::destroy);
        });

        route.prefix("/leave").group(|route| {
            route.get("", leave::index);
            route.get("/new", leave::create);
            route.get("/calendar", leave_calendar::index);
            route.post("", leave::store);
            route.put("/profile", leave::update_profile);
            route.put("/profile/supervisor", leave_supervisor::update);
            route.post("/sheets", leave_sheets::store);
            route.get("/sheets/{leave_sheet}", leave_sheets::show);
            route.put("/sheets/{leave_sheet}", leave_sheets::update);
            route.get("/{leave_request}", leave::show);
            route.get("/{leave_request}/edit", leave::edit);
            route.get("/{leave_request}/document", leave::document);
            route.post("/{leave_request}/confirm", leave::confirm);
            route.post("/{leave_request}/send", leave::send);
            route.put("/{leave_request}/signatures", leave_signatures::update);
            route.put("/{leave_request}", leave::update);
            route.delete("/{leave_request}", leave::destroy);
        });

        route.prefix("/holidays").group(|route| {
            route.get("", holidays::index);
            route.post("", holidays::store);
            route.put("/{holiday}", holidays::update);
            route.delete("/{holiday}", holidays::destroy);
        });

        route.prefix("/roles").group(|route| {
            route.get("", roles::index);
            route.put("/{role}", roles::update);
        });

        route.prefix("/supports").group(|route| {
            route.get("", supports::index);
            route.post("", supports::store);
            route.get("/{support_capture}", supports::show);
            route.get("/{support_capture}/edit", supports::edit);
            route.put("/{support_capture}", supports::update);
        });

        route.prefix("/notes").group(|route| {
            route.get("", notes::index);
            route.get("/kinds", notes::kinds);
            route.get("/statuses", notes::statuses);
            route.post("", notes::store);
            route.get("/{id}", notes::show);
            route.post("/{id}/submit", notes::submit);
            route.post("/{id}/verify", notes::verify);
            route.post("/{id}/reject", notes::reject);
            route.post("/{id}/evidences", notes::add_evidence);
            route.delete("/{id}/evidences/{evidence_id}", notes::delete_evidence);
            route.post("/backfill", notes::backfill);
        });

        // Audit log (Lead only)
        route.get("/audit-events", notes::audit_events);

        // Backfill (Lead only): fill in plan, notes, worklogs and assessments for past dates.
        route.prefix("/backfill").group(|route| {
            route.get("", backfill::index);
            route.post("/plans", backfill::store_plan);
            route.post("/worklogs", backfill::store_worklog);
            route.post("/assessments", backfill::store_assessment);
        });

        // Day-1 cutover readiness (Lead only).
        route.get("/cutover", cutover::index);

        // Period summary, export and lock (Lead only).
        route.prefix("/periods").group(|route| {
            route.get("", periods::index);
            route.get("/export", periods::export);
            route.post("/lock", periods::lock);
            route.post("/unlock", periods::unlock);
        });

        route.prefix("/assessments").group(|route| {
            route.get("", assessments::index);
            route.get("/periods", assessments::periods);
            route.post("", assessments::store);
            route.delete("", assessments::destroy);
        });

        route
            .prefix("/ai")
            .middleware(Timeout::after(5.minutes()))
            .group(|route| {
                route.get("/settings", ai::settings);
                route.post("/settings", ai::save_settings);
                route.post("/test", ai::test_connection_handler);
                route.get("/tasks", ai::tasks_page);
            });

        // Authenticated API endpoints (share web session) — with 5 min timeout for AI calls
        route.middleware(Timeout::after(5.minutes())).group(|route| {
            route.get("/api/employees", employees_list);
            route.post("/api/ai-tasks", ai::generate_tasks_handler);
            route.get("/api/ai-generations/{id}", ai::generation_status);
            route.post("/api/ai-generations/approve", ai::approve_generation_handler);
        });
    });

    route.fallback(async || laravel::abort(404));
}
