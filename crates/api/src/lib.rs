//! HTTP API (axum) with JWT sessions.
//!
//! Public: `GET /health`, `POST /auth/login`. Everything under `/api` needs a
//! token, and each route states the grant it needs ([`authorize::need`]).
//! Every request that changes something, and every login, is written to the
//! audit trail (`GET /api/audit`).

mod audit;
pub mod auth;
mod authorize;
pub mod client_ip;
mod connect;
pub mod error;
mod newest;
mod providers;
mod registries;
pub mod state;
mod users;

pub use client_ip::TrustedProxies;
pub use error::{ApiError, ApiResult};
pub use state::AppState;

use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::HeaderValue;
use axum::middleware::{from_fn_with_state, map_response};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

const REG: &str = "/api/providers/{pid}/registries/{rid}";

/// Build the router.
pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/auth/login", post(auth::login))
        .route("/api/me", get(auth::me))
        .route("/api/me/password", put(auth::change_password))
        .route("/api/logout", post(audit::logout))
        .route("/api/audit", get(audit::list))
        .route("/api/users", get(users::list).post(users::create))
        .route("/api/users/{uid}", put(users::update).delete(users::delete))
        .route(
            "/api/users/{uid}/grants",
            get(users::grants).put(users::set_grants),
        )
        .route(
            "/api/providers",
            get(providers::list).post(providers::create),
        )
        .route(
            "/api/providers/{pid}",
            get(providers::get)
                .put(providers::update)
                .delete(providers::delete),
        )
        .route("/api/providers/{pid}/test", post(providers::test))
        .route(
            "/api/providers/{pid}/oauth/start",
            post(providers::oauth_start),
        )
        .route("/api/provider-kinds", get(providers::kinds))
        .route("/api/oauth/config", get(providers::oauth_config))
        .route("/api/oauth/callback", post(providers::oauth_callback))
        .route("/api/providers/{pid}/regions", get(registries::regions))
        .route("/api/providers/{pid}/plans", get(registries::plans))
        .route(
            "/api/providers/{pid}/registries",
            get(registries::list_registries).post(registries::create_registry),
        )
        .route(
            REG,
            get(registries::get_registry).delete(registries::delete_registry),
        )
        .route(
            &format!("{REG}/repositories"),
            get(registries::list_repositories),
        )
        .route(
            &format!("{REG}/repositories/{{image}}"),
            get(registries::get_repository)
                .put(registries::update_repository)
                .delete(registries::delete_repository),
        )
        .route(
            &format!("{REG}/repositories/{{image}}/artifacts"),
            get(registries::list_artifacts),
        )
        .route(
            &format!("{REG}/repositories/{{image}}/artifacts/{{digest}}"),
            axum::routing::delete(registries::delete_artifact),
        )
        .route(
            &format!("{REG}/docker-credentials"),
            post(registries::docker_credentials),
        )
        .route(&format!("{REG}/robots"), get(registries::list_robots))
        .route(
            &format!("{REG}/robots/{{name}}"),
            put(registries::update_robot).delete(registries::delete_robot),
        )
        .route(
            &format!("{REG}/retention/rules"),
            get(registries::list_retention_rules).post(registries::create_retention_rule),
        )
        .route(
            &format!("{REG}/retention/rules/{{rule_id}}"),
            put(registries::update_retention_rule).delete(registries::delete_retention_rule),
        )
        .route(
            &format!("{REG}/retention/schedule"),
            put(registries::set_retention_schedule),
        )
        .route(
            &format!("{REG}/retention/executions"),
            post(registries::run_retention),
        )
        // route_layer: runs only for matched routes, where MatchedPath is set.
        .route_layer(from_fn_with_state(state.clone(), authorize::authorize));

    let mut app = api;
    if let Some(dir) = &state.web_dir {
        let index = format!("{dir}/index.html");
        app = app.fallback_service(ServeDir::new(dir).fallback(ServeFile::new(index)));
    }

    app.layer(map_response(no_cache_html))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

/// Vite hashes asset names, so only `index.html` must be revalidated.
async fn no_cache_html(mut response: Response) -> Response {
    let is_html = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    if is_html {
        response.headers_mut().insert(
            CACHE_CONTROL,
            HeaderValue::from_static("no-cache, no-store, must-revalidate"),
        );
    }
    response
}

/// Serve `app` until `shutdown` resolves.
///
/// # Errors
///
/// Returns the server's I/O error.
pub async fn serve<F>(
    listener: tokio::net::TcpListener,
    app: Router,
    shutdown: F,
) -> std::io::Result<()>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await
}
