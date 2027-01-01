//! Router composition for FoundryKit-native DayPlan.

use std::sync::Arc;

use axum::Router;
use foundry_auth::{ABSOLUTE_TIMEOUT_MS, Auth, EphemeralAuthBroker};
use foundry_server::app::build_app_router_with;
use foundry_server::auth_routes::AuthShared;
use foundry_server::config::ServerConfig;
use foundry_server::ratelimit::{RateLimitRule, RateLimiter};
use foundry_server::security::CookiePolicy;
use rust_embed::RustEmbed;
use utoipa::OpenApi;

use crate::api::{self, DayPlanApiDoc};
use crate::db::PlannerStore;

/// Embedded DayPlan web bundle (`web/dist`).
#[derive(RustEmbed)]
#[folder = "../../web/dist/"]
#[allow_missing = true]
pub struct DayPlanAssets;

/// Builds the full DayPlan router via FoundryKit's [`build_app_router_with`].
pub fn build_router(config: &ServerConfig, auth: Arc<Auth>, store: PlannerStore) -> Router {
    let shared = AuthShared {
        auth: auth.clone(),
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

    build_app_router_with::<DayPlanAssets>(
        config,
        auth,
        api::router(store, shared),
        DayPlanApiDoc::openapi(),
    )
}
