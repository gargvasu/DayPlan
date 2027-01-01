//! Cross-cutting HTTP security: response headers, the `Origin` check on mutating API requests,
//! the session cookie and the `require_session` gate in front of the planner API.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::{
    self, CACHE_CONTROL, CONTENT_SECURITY_POLICY, COOKIE, HeaderValue, REFERRER_POLICY,
    X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};
use axum::http::{HeaderMap, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use dayplan_auth::{ABSOLUTE_TIMEOUT, Auth};

use crate::error::ApiError;

pub const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
img-src 'self' data:; connect-src 'self'; manifest-src 'self'; worker-src 'self'; \
frame-ancestors 'none'; base-uri 'self'; form-action 'self'";

/// Shared by the auth routes and middleware.
#[derive(Clone)]
pub struct Shared {
    pub auth: Arc<Auth>,
    /// Exact `Origin` header value required on mutating requests.
    pub origin: Arc<str>,
    /// `https` deployment: `__Host-` prefix and `Secure`.
    pub secure: bool,
}

impl Shared {
    #[must_use]
    pub fn cookie_name(&self) -> &'static str {
        if self.secure {
            "__Host-dayplan_session"
        } else {
            "dayplan_session"
        }
    }

    /// Cookie name for the short-lived Apple cross-site transaction binding.
    #[must_use]
    pub fn apple_tx_cookie_name(&self) -> &'static str {
        if self.secure {
            "__Host-dayplan_apple_tx"
        } else {
            "dayplan_apple_tx"
        }
    }

    /// Reads any named cookie value from the request headers.
    #[must_use]
    pub fn cookie_value<'a>(&self, headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
        headers
            .get_all(COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .find_map(|(k, v)| (k == name).then_some(v))
    }

    /// The session token presented by the request, if any.
    #[must_use]
    pub fn session_token<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        self.cookie_value(headers, self.cookie_name())
    }

    /// `Set-Cookie` value for the short-lived Apple transaction binding cookie.
    /// Uses `SameSite=None; Secure` on HTTPS so Apple's cross-site `form_post` delivers ONLY this
    /// single-use binding cookie (the session cookie stays `SameSite=Lax`).
    #[must_use]
    pub fn set_apple_tx_cookie(&self, token: &str) -> String {
        if self.secure {
            format!(
                "{}={token}; Path=/; HttpOnly; SameSite=None; Secure; Max-Age=300",
                self.apple_tx_cookie_name()
            )
        } else {
            format!(
                "{}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age=300",
                self.apple_tx_cookie_name()
            )
        }
    }

    /// Clears the Apple transaction binding cookie.
    #[must_use]
    pub fn clear_apple_tx_cookie(&self) -> String {
        if self.secure {
            format!(
                "{}=; Path=/; HttpOnly; SameSite=None; Secure; Max-Age=0",
                self.apple_tx_cookie_name()
            )
        } else {
            format!(
                "{}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0",
                self.apple_tx_cookie_name()
            )
        }
    }

    /// `Set-Cookie` value establishing a session.
    #[must_use]
    pub fn set_cookie(&self, token: &str) -> String {
        format!(
            "{}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{}",
            self.cookie_name(),
            ABSOLUTE_TIMEOUT.as_secs(),
            if self.secure { "; Secure" } else { "" }
        )
    }

    /// `Set-Cookie` value that clears the session cookie.
    #[must_use]
    pub fn clear_cookie(&self) -> String {
        format!(
            "{}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{}",
            self.cookie_name(),
            if self.secure { "; Secure" } else { "" }
        )
    }
}

fn is_api(path: &str) -> bool {
    path == "/api" || path.starts_with("/api/")
}

/// Headers on every response; `no-store` for the API.
pub async fn response_headers(request: Request, next: Next) -> Response {
    let api = is_api(request.uri().path());
    let mut response = next.run(request).await;
    let h = response.headers_mut();
    h.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    h.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    h.insert(X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    if api {
        h.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

/// Every non-GET/HEAD API request must carry exactly the configured `Origin`.
pub async fn require_origin(
    State(shared): State<Shared>,
    request: Request,
    next: Next,
) -> Response {
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        let ok = request
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v == &*shared.origin);
        if !ok {
            return ApiError::new(
                axum::http::StatusCode::FORBIDDEN,
                "origin_not_allowed",
                "request origin is not allowed",
            )
            .into_response();
        }
    }
    next.run(request).await
}

/// Gate for the planner API: a valid session cookie or 401.
pub async fn require_session(
    State(shared): State<Shared>,
    request: Request,
    next: Next,
) -> Response {
    let ok = shared
        .session_token(request.headers())
        .is_some_and(|t| shared.auth.is_authenticated(t));
    if !ok {
        return ApiError::unauthorized().into_response();
    }
    next.run(request).await
}
