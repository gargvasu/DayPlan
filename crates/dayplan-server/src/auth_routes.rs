//! `/api/auth/*`: public passkey ceremony endpoints, reauthentication, and Sign in with Apple.

use axum::Json;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use dayplan_auth::{
    AppleStatus, AssertionCredential, AttestationCredential, AuthError, AuthState, CreationOptions,
    RequestOptions,
};
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::security::Shared;

/// Ceremony payloads are a few KiB; anything bigger is not a passkey or callback.
const MAX_BODY: usize = 16 * 1024;

pub fn router(shared: Shared) -> Router {
    Router::new()
        .route("/status", get(status))
        .route("/register/start", post(register_start))
        .route("/register/finish", post(register_finish))
        .route("/login/start", post(login_start))
        .route("/login/finish", post(login_finish))
        .route("/reauth/start", post(reauth_start))
        .route("/reauth/finish", post(reauth_finish))
        .route("/apple/status", get(apple_status))
        .route("/apple/login", get(apple_login))
        .route("/apple/link", get(apple_link))
        .route("/apple/unlink", post(apple_unlink))
        .route("/logout", post(logout))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(shared)
}

/// Narrowly scoped router for Apple's cross-site `form_post` callback (bypasses `require_origin`
/// only; enforces state, nonce, browser-binding cookie, and signed Apple ID token verification).
pub fn apple_callback_router(shared: Shared) -> Router {
    Router::new()
        .route("/api/auth/apple/callback", post(apple_callback))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(shared)
}

fn parse<T: serde::de::DeserializeOwned>(body: &Bytes) -> Result<T, ApiError> {
    serde_json::from_slice(body).map_err(|_| ApiError::bad_request("invalid JSON body"))
}

impl From<AuthError> for ApiError {
    fn from(err: AuthError) -> Self {
        match err {
            AuthError::SetupRequired => Self::new(
                StatusCode::CONFLICT,
                "setup_required",
                "no passkey is enrolled yet",
            ),
            AuthError::EnrollmentClosed => Self::new(
                StatusCode::FORBIDDEN,
                "enrollment_closed",
                "enrollment is closed; sign in first",
            ),
            AuthError::InvalidSetupCode => Self::new(
                StatusCode::FORBIDDEN,
                "invalid_setup_code",
                "invalid setup code",
            ),
            AuthError::Locked => Self::new(
                StatusCode::TOO_MANY_REQUESTS,
                "too_many_attempts",
                "too many failed attempts; try again later",
            ),
            AuthError::UnknownCeremony => Self::new(
                StatusCode::BAD_REQUEST,
                "unknown_ceremony",
                "unknown or expired ceremony; start again",
            ),
            AuthError::VerificationFailed => Self::new(
                StatusCode::UNAUTHORIZED,
                "login_failed",
                "passkey verification failed",
            ),
            AuthError::CannotAdd => Self::new(
                StatusCode::CONFLICT,
                "cannot_add",
                "this passkey cannot be added",
            ),
            AuthError::ReauthRequired => Self::new(
                StatusCode::FORBIDDEN,
                "reauth_required",
                "verify your passkey first to manage Apple Account linking",
            ),
            AuthError::CannotUnlinkLastMethod => Self::new(
                StatusCode::CONFLICT,
                "last_auth_method",
                "cannot remove the last usable sign-in method",
            ),
            AuthError::AppleUnavailable => Self::new(
                StatusCode::NOT_FOUND,
                "apple_unavailable",
                "Sign in with Apple is not available",
            ),
            AuthError::AppleFailed(code) => {
                tracing::warn!(reason = code, "apple authentication failed");
                Self::new(
                    StatusCode::UNAUTHORIZED,
                    "apple_auth_failed",
                    "Apple sign-in failed",
                )
            }
            AuthError::Config(_) | AuthError::Store(_) | AuthError::Internal => {
                tracing::error!(error = %err, "authentication failure");
                Self::internal()
            }
        }
    }
}

#[derive(Serialize)]
struct StateBody {
    state: AuthState,
    apple_enabled: bool,
    apple_login_available: bool,
}

async fn status(State(s): State<Shared>, headers: HeaderMap) -> Json<StateBody> {
    let apple = s.auth.apple_status();
    Json(StateBody {
        state: s.auth.state(s.session_token(&headers)),
        apple_enabled: apple.enabled,
        apple_login_available: apple.login_available,
    })
}

async fn apple_status(
    State(s): State<Shared>,
    headers: HeaderMap,
) -> Result<Json<AppleStatus>, ApiError> {
    let ok = s
        .session_token(&headers)
        .is_some_and(|t| s.auth.is_authenticated(t));
    if !ok {
        return Err(ApiError::unauthorized());
    }
    Ok(Json(s.auth.apple_status()))
}

#[derive(Deserialize, Default)]
struct RegisterStartBody {
    setup_code: Option<String>,
}

#[derive(Serialize)]
struct Challenge<T> {
    token: String,
    options: T,
}

async fn register_start(
    State(s): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Challenge<CreationOptions>>, ApiError> {
    let req: RegisterStartBody = if body.is_empty() {
        RegisterStartBody::default()
    } else {
        parse(&body)?
    };
    let (token, options) = s
        .auth
        .register_start(s.session_token(&headers), req.setup_code.as_deref())?;
    Ok(Json(Challenge { token, options }))
}

#[derive(Deserialize)]
struct RegisterFinishBody {
    token: String,
    credential: AttestationCredential,
}

/// 200 `{"state":"authenticated",...}` plus the session cookie.
fn authenticated(s: &Shared, token: &str) -> Result<Response, ApiError> {
    let cookie = HeaderValue::from_str(&s.set_cookie(token)).map_err(|_| ApiError::internal())?;
    let apple = s.auth.apple_status();
    let mut response = Json(StateBody {
        state: AuthState::Authenticated,
        apple_enabled: apple.enabled,
        apple_login_available: apple.login_available,
    })
    .into_response();
    response.headers_mut().append(header::SET_COOKIE, cookie);
    Ok(response)
}

async fn register_finish(
    State(s): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    let req: RegisterFinishBody = parse(&body)?;
    let old = s.session_token(&headers);
    let token = s.auth.register_finish(old, &req.token, &req.credential)?;
    if let Some(old) = old {
        s.auth.logout(old);
    }
    authenticated(&s, &token)
}

async fn login_start(
    State(s): State<Shared>,
    _body: Bytes,
) -> Result<Json<Challenge<RequestOptions>>, ApiError> {
    let (token, options) = s.auth.login_start()?;
    Ok(Json(Challenge { token, options }))
}

#[derive(Deserialize)]
struct LoginFinishBody {
    token: String,
    credential: AssertionCredential,
}

async fn login_finish(State(s): State<Shared>, body: Bytes) -> Result<Response, ApiError> {
    let req: LoginFinishBody =
        serde_json::from_slice(&body).map_err(|_| ApiError::from(AuthError::VerificationFailed))?;
    let token = s.auth.login_finish(&req.token, &req.credential)?;
    authenticated(&s, &token)
}

async fn reauth_start(
    State(s): State<Shared>,
    headers: HeaderMap,
    _body: Bytes,
) -> Result<Json<Challenge<RequestOptions>>, ApiError> {
    let Some(session) = s.session_token(&headers) else {
        return Err(ApiError::unauthorized());
    };
    let (token, options) = s.auth.reauth_start(session)?;
    Ok(Json(Challenge { token, options }))
}

async fn reauth_finish(
    State(s): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    let Some(session) = s.session_token(&headers) else {
        return Err(ApiError::unauthorized());
    };
    let req: LoginFinishBody =
        serde_json::from_slice(&body).map_err(|_| ApiError::from(AuthError::VerificationFailed))?;
    s.auth.reauth_finish(session, &req.token, &req.credential)?;
    Ok(StatusCode::NO_CONTENT)
}

fn redirect_with_tx_cookie(s: &Shared, url: &str, tx_cookie: &str) -> Result<Response, ApiError> {
    let cookie = HeaderValue::from_str(&s.set_apple_tx_cookie(tx_cookie))
        .map_err(|_| ApiError::internal())?;
    let mut resp = Redirect::to(url).into_response();
    resp.headers_mut().append(header::SET_COOKIE, cookie);
    Ok(resp)
}

fn redirect_clearing_tx(s: &Shared, target: &str) -> Response {
    let mut resp = Redirect::to(target).into_response();
    if let Ok(cookie) = HeaderValue::from_str(&s.clear_apple_tx_cookie()) {
        resp.headers_mut().append(header::SET_COOKIE, cookie);
    }
    resp
}

async fn apple_login(State(s): State<Shared>) -> Result<Response, ApiError> {
    let (url, binding) = match s.auth.apple_begin_login() {
        Ok(pair) => pair,
        Err(_) => return Ok(redirect_clearing_tx(&s, "/?auth_error=apple_unavailable")),
    };
    redirect_with_tx_cookie(&s, &url, &binding)
}

async fn apple_link(State(s): State<Shared>, headers: HeaderMap) -> Result<Response, ApiError> {
    let Some(session) = s.session_token(&headers) else {
        return Err(ApiError::unauthorized());
    };
    let (url, binding) = match s.auth.apple_begin_link(session) {
        Ok(pair) => pair,
        Err(AuthError::ReauthRequired) => {
            return Ok(redirect_clearing_tx(&s, "/?auth_error=reauth_required"));
        }
        Err(_) => return Ok(redirect_clearing_tx(&s, "/?auth_error=apple_unavailable")),
    };
    redirect_with_tx_cookie(&s, &url, &binding)
}

/// Parses `application/x-www-form-urlencoded` callback without logging the raw body, code, or state.
fn extract_form_field(body: &str, key: &str) -> Option<String> {
    for pair in body.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        if k == key {
            let mut out = String::new();
            let decoded = percent_decode_form(v, &mut out);
            return decoded.then_some(out);
        }
    }
    None
}

fn percent_decode_form(input: &str, out: &mut String) -> bool {
    let bytes = input.as_bytes();
    let mut buf = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => buf.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) else {
                    return false;
                };
                buf.push((h << 4) | l);
                i += 2;
            }
            b'%' => return false,
            b => buf.push(b),
        }
        i += 1;
    }
    match String::from_utf8(buf) {
        Ok(s) => {
            out.push_str(&s);
            true
        }
        Err(_) => false,
    }
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

async fn apple_callback(State(s): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    let Ok(form) = std::str::from_utf8(&body) else {
        return redirect_clearing_tx(&s, "/?auth_error=apple_failed");
    };
    if extract_form_field(form, "error").is_some() {
        return redirect_clearing_tx(&s, "/?auth_error=apple_cancelled");
    }
    let state = extract_form_field(form, "state").unwrap_or_default();
    let code = extract_form_field(form, "code").unwrap_or_default();
    let binding = s
        .cookie_value(&headers, s.apple_tx_cookie_name())
        .unwrap_or("");
    let session = s.session_token(&headers);

    match s
        .auth
        .apple_complete_callback(&state, &code, binding, session)
        .await
    {
        Ok((new_token, target)) => {
            let mut resp = redirect_clearing_tx(&s, target);
            if let Ok(cookie) = HeaderValue::from_str(&s.set_cookie(&new_token)) {
                resp.headers_mut().append(header::SET_COOKIE, cookie);
            }
            resp
        }
        Err(AuthError::AppleFailed(reason)) => {
            tracing::warn!(reason, "apple callback rejected");
            let target = match reason {
                "unlinked_identity" => "/?auth_error=apple_unlinked",
                "apple_unreachable" | "jwks_unreachable" | "jwks_fetch_failed" => {
                    "/?auth_error=apple_unreachable"
                }
                "transaction_expired" | "unknown_or_replayed_state" => "/?auth_error=apple_expired",
                _ => "/?auth_error=apple_failed",
            };
            redirect_clearing_tx(&s, target)
        }
        Err(_) => redirect_clearing_tx(&s, "/?auth_error=apple_failed"),
    }
}

async fn apple_unlink(State(s): State<Shared>, headers: HeaderMap) -> Result<StatusCode, ApiError> {
    let Some(session) = s.session_token(&headers) else {
        return Err(ApiError::unauthorized());
    };
    s.auth.apple_unlink(session)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn logout(State(s): State<Shared>, headers: HeaderMap) -> Result<Response, ApiError> {
    if let Some(token) = s.session_token(&headers) {
        s.auth.logout(token);
    }
    let cookie = HeaderValue::from_str(&s.clear_cookie()).map_err(|_| ApiError::internal())?;
    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().append(header::SET_COOKIE, cookie);
    Ok(response)
}
