//! Router composition for FoundryKit-native DayPlan.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Router;
use foundry_auth::{ABSOLUTE_TIMEOUT_MS, Auth, EphemeralAuthBroker};
use foundry_server::app::build_app_router_with_compat;
use foundry_server::auth_routes::AuthShared;
use foundry_server::compatibility::{CliCompatibility, CompatibilityConfig};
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

/// Truthful DayPlan compatibility policy advertised at `/api/compatibility` and `/api/v1/compatibility`.
#[must_use]
pub fn compatibility_config() -> CompatibilityConfig {
    CompatibilityConfig {
        application: "dayplan".to_owned(),
        server_version: env!("CARGO_PKG_VERSION").to_owned(),
        supported_api_versions: vec!["v1".to_owned()],
        preferred_api_version: "v1".to_owned(),
        cli: CliCompatibility {
            minimum_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            recommended_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        },
        clients: BTreeMap::new(),
        capabilities: vec![
            "tasks.read".to_owned(),
            "tasks.write".to_owned(),
            "settings.read".to_owned(),
            "settings.write".to_owned(),
            "auth.pkce".to_owned(),
            "auth.pkce_browser".to_owned(),
            "auth.device_flow".to_owned(),
            "credentials.whoami".to_owned(),
            "credentials.rename".to_owned(),
        ],
        release_url: Some("https://github.com/gargvasu/DayPlan/releases".to_owned()),
        upgrade_instructions: None,
    }
}

/// Builds the full DayPlan router via FoundryKit's [`build_app_router_with_compat`].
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

    build_app_router_with_compat::<DayPlanAssets>(
        config,
        auth,
        api::router(store, shared),
        DayPlanApiDoc::openapi(),
        &compatibility_config(),
    )
}
