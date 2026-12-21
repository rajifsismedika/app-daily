use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::config::services::TrustedProxies;
use crate::http::middleware::{HandleInertiaRequests, example_middleware};
use crate::models::User;
use crate::routes;
use laravel::session::StartSession;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_providers(|providers| {
            providers.add(spatie_permission::service_provider::<User, spatie_permission::Role>());
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            let proxies = config
                .section::<TrustedProxies>()
                .addresses
                .split(',')
                .map(str::trim)
                .filter(|address| !address.is_empty());
            if let Err(error) = middleware.try_trust_proxies(proxies) {
                tracing::warn!("trusting no proxies: {error}");
            }
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware);
            });
            middleware.api(|api| {
                api.append(StartSession);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
