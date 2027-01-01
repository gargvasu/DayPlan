//! Composition of the real application: public health and auth endpoints, the planner API behind
//! a session, security headers, and the embedded SPA.

use std::sync::Arc;

use axum::Router;
use axum::middleware::{from_fn, from_fn_with_state};
use dayplan_auth::{Auth, Origin};
use tower::limit::ConcurrencyLimitLayer;

use crate::api::{self, Service};
use crate::auth_routes;
use crate::security::{self, Shared};

/// In-flight `/api` requests.
const API_CONCURRENCY: usize = 64;

/// Builds the full router.
///
/// * `/healthz`, the SPA and `/api/auth/*` ceremony endpoints are public.
/// * Every other `/api` route is mounted only behind [`security::require_session`].
/// * All `/api` mutations require the configured `Origin`; all responses carry security headers.
pub fn build_router(service: Service, auth: Arc<Auth>, origin: &Origin) -> Router {
    let shared = Shared {
        auth,
        origin: Arc::from(origin.as_str()),
        secure: origin.is_secure(),
    };

    let planner = api::router(service).layer(from_fn_with_state(
        shared.clone(),
        security::require_session,
    ));
    let api = Router::new()
        .nest("/api/auth", auth_routes::router(shared.clone()))
        .nest("/api", planner)
        .layer(from_fn_with_state(shared.clone(), security::require_origin))
        // Apple's cross-site form_post callback bypasses ONLY require_origin; it validates its own
        // single-use state, nonce, HttpOnly browser-binding cookie, and signed Apple ID token.
        .merge(auth_routes::apple_callback_router(shared))
        .layer(ConcurrencyLimitLayer::new(API_CONCURRENCY));

    // `crate::router()` supplies `/healthz` and the SPA/asset fallback (unknown `/api/*` is 404).
    crate::router()
        .merge(api)
        .layer(from_fn(security::response_headers))
}
