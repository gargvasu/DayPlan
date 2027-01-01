//! Router composition for FoundryKit-native DayPlan.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::{self, Next, from_fn, from_fn_with_state};
use axum::response::IntoResponse;
use foundry_auth::{ABSOLUTE_TIMEOUT_MS, Auth, EphemeralAuthBroker};
use foundry_server::auth_routes::{self, AuthShared};
use foundry_server::config::ServerConfig;
use foundry_server::error::ApiError;
use foundry_server::observability::request_context;
use foundry_server::openapi::protected_docs_router;
use foundry_server::ratelimit::{RateLimitRule, RateLimiter};
use foundry_server::security::{self, CookiePolicy};
use rust_embed::RustEmbed;
use tower::limit::ConcurrencyLimitLayer;
use utoipa::OpenApi;

use crate::api::{self, DayPlanApiDoc};
use crate::db::PlannerStore;

/// Embedded DayPlan web bundle (`web/dist`).
#[derive(RustEmbed)]
#[folder = "../../web/dist/"]
#[allow_missing = true]
pub struct DayPlanAssets;

/// Builds the full DayPlan router on FoundryKit middleware, auth, docs, and embedded assets.
pub fn build_router(config: &ServerConfig, auth: Arc<Auth>, store: PlannerStore) -> Router {
    let shared = AuthShared {
        auth,
        broker: Arc::new(EphemeralAuthBroker::new()),
        cookies: CookiePolicy::new(
            config.app_name.to_ascii_lowercase(),
            config.origin.as_str(),
            config.origin.is_secure(),
            ABSOLUTE_TIMEOUT_MS / 1000,
        ),
        auth_limiter: RateLimiter::new(RateLimitRule::auth_default()),
        api_limiter: RateLimiter::new(RateLimitRule::api_default()),
        trusted_proxy_hops: config.trusted_proxy_hops,
    };

    let timeout_dur = Duration::from_secs(config.request_timeout_secs);
    let browser_api = Router::new()
        .nest("/api/v1/auth", auth_routes::router(shared.clone()))
        .nest("/api/v1", api::router(store, shared.clone()))
        .layer(from_fn_with_state(
            Arc::<str>::from(config.origin.as_str()),
            security::require_origin,
        ));

    foundry_server::router_with::<DayPlanAssets>()
        .merge(browser_api)
        .merge(auth_routes::cli_auth_router(shared.clone()))
        .merge(auth_routes::apple_callback_router(shared.clone()))
        .merge(protected_docs_router(shared, DayPlanApiDoc::openapi()))
        .layer(ConcurrencyLimitLayer::new(config.max_concurrency))
        .layer(middleware::from_fn(
            move |req: Request, next: Next| async move {
                match tokio::time::timeout(timeout_dur, next.run(req)).await {
                    Ok(resp) => resp,
                    Err(_) => ApiError::new(
                        StatusCode::REQUEST_TIMEOUT,
                        "request_timeout",
                        "request timed out",
                    )
                    .into_response(),
                }
            },
        ))
        .layer(from_fn(request_context))
        .layer(from_fn(security::response_headers))
}
