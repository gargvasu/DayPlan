//! End-to-end authentication tests against the composed router, using a software passkey.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use byos_storage::{AnyStorage, LocalOptions, LocalStorage};
use dayplan_auth::{Auth, Origin};
use dayplan_server::app::build_router;
use dayplan_server::service::{TaskService, system_clock};
use serde_json::{Value, json};
use tower::ServiceExt;
use webauthn_authenticator_rs::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;
use webauthn_rs::prelude::{
    CreationChallengeResponse, PublicKeyCredential, RequestChallengeResponse, Url,
};

static N: AtomicU64 = AtomicU64::new(0);
const ORIGIN: &str = "http://localhost:8080";

struct Harness {
    app: Router,
    auth: Arc<Auth>,
    dir: PathBuf,
    origin: String,
    cookie_name: &'static str,
}

impl Drop for Harness {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Reply {
    fn code(&self) -> Option<&str> {
        self.body["error"]["code"].as_str()
    }
    /// `name=value` pair of the session cookie set by this reply.
    fn cookie(&self) -> Option<String> {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find_map(|v| v.split(';').next().map(str::to_owned))
    }
}

async fn harness_for(rp_id: &str, origin: &str) -> Harness {
    let dir = std::env::temp_dir().join(format!(
        "dayplan-auth-it-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::remove_dir_all(&dir).ok();
    let storage = LocalStorage::create(dir.join("storage"), LocalOptions::default()).unwrap();
    let service = TaskService::open(AnyStorage::from(storage), system_clock(), "Asia/Kolkata")
        .await
        .unwrap();
    let parsed = Origin::parse(rp_id, origin).unwrap();
    let auth = Arc::new(Auth::open(&dir.join("auth"), &parsed).unwrap());
    let app = build_router(Arc::new(service), auth.clone(), &parsed);
    Harness {
        app,
        auth,
        dir,
        origin: parsed.as_str().to_owned(),
        cookie_name: if parsed.is_secure() {
            "__Host-dayplan_session"
        } else {
            "dayplan_session"
        },
    }
}

async fn harness() -> Harness {
    harness_for("localhost", ORIGIN).await
}

impl Harness {
    async fn send(
        &self,
        method: Method,
        uri: &str,
        origin: Option<&str>,
        cookie: Option<&str>,
        body: Option<Value>,
    ) -> Reply {
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(o) = origin {
            req = req.header(header::ORIGIN, o);
        }
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        let body = match body {
            Some(v) => {
                req = req.header(header::CONTENT_TYPE, "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let resp = self
            .app
            .clone()
            .oneshot(req.body(body).unwrap())
            .await
            .unwrap();
        let (parts, body) = resp.into_parts();
        let bytes = to_bytes(body, 1 << 20).await.unwrap();
        Reply {
            status: parts.status,
            headers: parts.headers,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn get(&self, uri: &str, cookie: Option<&str>) -> Reply {
        self.send(Method::GET, uri, None, cookie, None).await
    }

    async fn post(&self, uri: &str, cookie: Option<&str>, body: Value) -> Reply {
        let origin = self.origin.clone();
        self.send(Method::POST, uri, Some(&origin), cookie, Some(body))
            .await
    }

    async fn state(&self, cookie: Option<&str>) -> String {
        let r = self.get("/api/auth/status", cookie).await;
        assert_eq!(r.status, StatusCode::OK);
        r.body["state"].as_str().unwrap().to_owned()
    }

    async fn register(
        &self,
        passkey: &mut SoftPasskey,
        cookie: Option<&str>,
        code: Option<&str>,
    ) -> Reply {
        let body = match code {
            Some(c) => json!({ "setup_code": c }),
            None => json!({}),
        };
        let start = self.post("/api/auth/register/start", cookie, body).await;
        assert_eq!(start.status, StatusCode::OK, "{:?}", start.body);
        let options: CreationChallengeResponse =
            serde_json::from_value(start.body["options"].clone()).unwrap();
        let credential = passkey
            .do_registration(Url::parse(&self.origin).unwrap(), options)
            .unwrap();
        self.post(
            "/api/auth/register/finish",
            cookie,
            json!({ "token": start.body["token"], "credential": credential }),
        )
        .await
    }

    async fn login(&self, passkey: &mut SoftPasskey) -> Reply {
        let start = self.post("/api/auth/login/start", None, json!({})).await;
        assert_eq!(start.status, StatusCode::OK, "{:?}", start.body);
        let options: RequestChallengeResponse =
            serde_json::from_value(start.body["options"].clone()).unwrap();
        let credential = passkey
            .do_authentication(Url::parse(&self.origin).unwrap(), options)
            .unwrap();
        self.post(
            "/api/auth/login/finish",
            None,
            json!({ "token": start.body["token"], "credential": credential }),
        )
        .await
    }
}

/// Every planner route in `dayplan_server::api::router`.
const PLANNER_ROUTES: &[(&str, &str)] = &[
    ("GET", "/api/plan"),
    ("GET", "/api/history"),
    ("GET", "/api/settings"),
    ("PUT", "/api/settings"),
    ("POST", "/api/tasks"),
    ("PATCH", "/api/tasks/abc"),
    ("DELETE", "/api/tasks/abc"),
    ("POST", "/api/tasks/abc/complete"),
    ("POST", "/api/tasks/abc/reopen"),
    ("POST", "/api/tasks/abc/reschedule"),
    ("POST", "/api/reorder"),
];

#[tokio::test]
async fn register_logout_login_and_use_the_planner() {
    let h = harness().await;
    let mut passkey = SoftPasskey::new(true);

    assert_eq!(h.state(None).await, "setup_required");
    let login = h.post("/api/auth/login/start", None, json!({})).await;
    assert_eq!(login.status, StatusCode::CONFLICT);
    assert_eq!(login.code(), Some("setup_required"));

    let code = h.auth.setup_code().unwrap();
    let reg = h.register(&mut passkey, None, Some(&code)).await;
    assert_eq!(reg.status, StatusCode::OK, "{:?}", reg.body);
    assert_eq!(reg.body["state"], "authenticated");
    let set_cookie = reg
        .headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(set_cookie.starts_with("dayplan_session="));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(set_cookie.contains("Path=/"));
    assert!(!set_cookie.contains("Secure"), "loopback dev cookie");
    let cookie = reg.cookie().unwrap();

    // Setup code is consumed.
    assert!(h.auth.setup_code().is_none());
    assert_eq!(h.state(Some(&cookie)).await, "authenticated");
    assert_eq!(h.state(None).await, "login_required");

    let plan = h.get("/api/plan", Some(&cookie)).await;
    assert_eq!(plan.status, StatusCode::OK, "{:?}", plan.body);
    assert_eq!(plan.headers[header::CACHE_CONTROL], "no-store");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(h.dir.join("auth/credentials.json"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    // Logout invalidates the session server-side and clears the cookie.
    let out = h.post("/api/auth/logout", Some(&cookie), json!({})).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT);
    let cleared = out
        .headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(cleared.contains("Max-Age=0"));
    assert_eq!(
        h.get("/api/plan", Some(&cookie)).await.status,
        StatusCode::UNAUTHORIZED
    );
    // Logout without a session is idempotent.
    let again = h.post("/api/auth/logout", None, json!({})).await;
    assert_eq!(again.status, StatusCode::NO_CONTENT);

    // Login with the passkey.
    let login = h.login(&mut passkey).await;
    assert_eq!(login.status, StatusCode::OK, "{:?}", login.body);
    let cookie2 = login.cookie().unwrap();
    assert_ne!(cookie, cookie2);
    assert_eq!(
        h.get("/api/plan", Some(&cookie2)).await.status,
        StatusCode::OK
    );

    // Enrollment stays closed to the unauthenticated, with or without a code.
    let closed = h
        .post(
            "/api/auth/register/start",
            None,
            json!({ "setup_code": code }),
        )
        .await;
    assert_eq!(closed.status, StatusCode::FORBIDDEN);
    assert_eq!(closed.code(), Some("enrollment_closed"));

    // An authenticated owner can add another passkey without a code.
    let mut second = SoftPasskey::new(true);
    let added = h.register(&mut second, Some(&cookie2), None).await;
    assert_eq!(added.status, StatusCode::OK, "{:?}", added.body);
    let cookie3 = added.cookie().unwrap();
    assert_eq!(
        h.get("/api/plan", Some(&cookie3)).await.status,
        StatusCode::OK
    );
    // The superseded session no longer works.
    assert_eq!(
        h.get("/api/plan", Some(&cookie2)).await.status,
        StatusCode::UNAUTHORIZED
    );
    // The new passkey can log in too.
    let login2 = h.login(&mut second).await;
    assert_eq!(login2.status, StatusCode::OK, "{:?}", login2.body);
}

#[tokio::test]
async fn wrong_setup_code_is_rejected_and_eventually_locked() {
    let h = harness().await;
    for _ in 0..10 {
        let r = h
            .post(
                "/api/auth/register/start",
                None,
                json!({ "setup_code": "AAAAA-AAAAA" }),
            )
            .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN);
        assert_eq!(r.code(), Some("invalid_setup_code"));
    }
    let code = h.auth.setup_code().unwrap();
    let locked = h
        .post(
            "/api/auth/register/start",
            None,
            json!({ "setup_code": code }),
        )
        .await;
    assert_eq!(locked.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(h.state(None).await, "setup_required");
}

#[tokio::test]
async fn missing_setup_code_is_rejected() {
    let h = harness().await;
    let r = h.post("/api/auth/register/start", None, json!({})).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.code(), Some("invalid_setup_code"));
}

#[tokio::test]
async fn every_planner_route_requires_a_session() {
    let h = harness().await;
    let mut passkey = SoftPasskey::new(true);
    let valid = h.auth.setup_code().unwrap();

    // Check both before any passkey exists and after enrollment, with and without bad cookies.
    for phase in 0..2 {
        for (method, uri) in PLANNER_ROUTES {
            let method: Method = method.parse().unwrap();
            for cookie in [
                None,
                Some("dayplan_session=".to_owned()),
                Some(format!("dayplan_session={}", "0".repeat(64))),
                Some("dayplan_session=garbage".to_owned()),
                Some("other=1".to_owned()),
            ] {
                let origin = h.origin.clone();
                let r = h
                    .send(
                        method.clone(),
                        uri,
                        Some(&origin),
                        cookie.as_deref(),
                        Some(json!({})),
                    )
                    .await;
                assert_eq!(
                    r.status,
                    StatusCode::UNAUTHORIZED,
                    "{method} {uri} {cookie:?}"
                );
                assert_eq!(r.code(), Some("unauthorized"));
            }
        }
        if phase == 0 {
            let reg = h.register(&mut passkey, None, Some(&valid)).await;
            assert_eq!(reg.status, StatusCode::OK);
            let cookie = reg.cookie().unwrap();
            h.post("/api/auth/logout", Some(&cookie), json!({})).await;
        }
    }

    // Auth management without a session once enrolled: cannot add passkeys, cannot finish stale
    // ceremonies, cannot learn anything beyond "login required".
    let start = h
        .post(
            "/api/auth/register/start",
            None,
            json!({ "setup_code": valid }),
        )
        .await;
    assert_eq!(start.status, StatusCode::FORBIDDEN);
    let finish = h
        .post(
            "/api/auth/register/finish",
            None,
            json!({ "token": "x", "credential": {} }),
        )
        .await;
    assert!(finish.status.is_client_error());
    assert_eq!(h.state(None).await, "login_required");
}

#[tokio::test]
async fn unknown_api_paths_are_not_served_to_anyone() {
    let h = harness().await;
    let r = h.get("/api/nope", None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn mutating_requests_need_the_exact_origin() {
    let h = harness().await;
    for origin in [
        None,
        Some("http://evil.example"),
        Some("http://localhost:8081"),
        Some("null"),
    ] {
        let r = h
            .send(
                Method::POST,
                "/api/auth/login/start",
                origin,
                None,
                Some(json!({})),
            )
            .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{origin:?}");
        assert_eq!(r.code(), Some("origin_not_allowed"));
        // The planner is protected by the origin check as well (it runs before the session gate).
        let r = h
            .send(Method::POST, "/api/tasks", origin, None, Some(json!({})))
            .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{origin:?}");
    }
    // Reads need no Origin.
    assert_eq!(h.get("/api/auth/status", None).await.status, StatusCode::OK);
}

#[tokio::test]
async fn failed_logins_are_generic() {
    let h = harness().await;
    let mut passkey = SoftPasskey::new(true);
    let code = h.auth.setup_code().unwrap();
    assert_eq!(
        h.register(&mut passkey, None, Some(&code)).await.status,
        StatusCode::OK
    );

    for body in [
        json!({ "token": "nope", "credential": {} }),
        json!({ "nonsense": true }),
    ] {
        let r = h.post("/api/auth/login/finish", None, body).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
        assert_eq!(r.code(), Some("login_failed"));
    }

    // A ceremony cannot be replayed.
    let start = h.post("/api/auth/login/start", None, json!({})).await;
    let options: RequestChallengeResponse =
        serde_json::from_value(start.body["options"].clone()).unwrap();
    let credential: PublicKeyCredential = passkey
        .do_authentication(Url::parse(&h.origin).unwrap(), options)
        .unwrap();
    let body = json!({ "token": start.body["token"], "credential": credential });
    assert_eq!(
        h.post("/api/auth/login/finish", None, body.clone())
            .await
            .status,
        StatusCode::OK
    );
    let replay = h.post("/api/auth/login/finish", None, body).await;
    assert_eq!(replay.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_registration_ceremony_cannot_be_finished_with_a_login_token() {
    let h = harness().await;
    let mut passkey = SoftPasskey::new(true);
    let code = h.auth.setup_code().unwrap();
    assert_eq!(
        h.register(&mut passkey, None, Some(&code)).await.status,
        StatusCode::OK
    );
    let start = h.post("/api/auth/login/start", None, json!({})).await;
    let r = h
        .post(
            "/api/auth/register/finish",
            None,
            json!({ "token": start.body["token"], "credential": {
                "id": "AA", "rawId": "AA", "type": "public-key",
                "response": { "attestationObject": "AA", "clientDataJSON": "AA" },
                "extensions": {}
            } }),
        )
        .await;
    assert!(r.status.is_client_error(), "{:?}", r.status);
}

#[tokio::test]
async fn security_headers_are_on_every_response() {
    let h = harness().await;
    for uri in [
        "/healthz",
        "/api/auth/status",
        "/api/plan",
        "/",
        "/api/nope",
    ] {
        let r = h.get(uri, None).await;
        let hs = &r.headers;
        let csp = hs[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
        assert!(csp.contains("default-src 'self'"), "{uri}");
        assert!(csp.contains("frame-ancestors 'none'"));
        assert!(csp.contains("form-action 'self'"));
        assert_eq!(hs[header::X_CONTENT_TYPE_OPTIONS], "nosniff", "{uri}");
        assert_eq!(hs[header::REFERRER_POLICY], "same-origin");
        assert_eq!(hs[header::X_FRAME_OPTIONS], "DENY");
        if uri.starts_with("/api") {
            assert_eq!(hs[header::CACHE_CONTROL], "no-store", "{uri}");
        }
    }
    assert_eq!(h.get("/healthz", None).await.status, StatusCode::OK);
}

#[tokio::test]
async fn https_deployments_use_the_host_prefixed_secure_cookie() {
    let h = harness_for("plan.example.com", "https://plan.example.com").await;
    assert_eq!(h.cookie_name, "__Host-dayplan_session");
    // Registration verification needs a real https origin in the client data; the soft
    // authenticator signs whatever origin it is told, so the full ceremony works here too.
    let mut passkey = SoftPasskey::new(true);
    let code = h.auth.setup_code().unwrap();
    let reg = h.register(&mut passkey, None, Some(&code)).await;
    assert_eq!(reg.status, StatusCode::OK, "{:?}", reg.body);
    let set_cookie = reg
        .headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(set_cookie.starts_with("__Host-dayplan_session="));
    assert!(set_cookie.contains("Secure"));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(set_cookie.contains("Path=/"));
    assert!(!set_cookie.contains("Domain"));
    // A cookie with the dev name is not accepted on an https deployment.
    let cookie = reg.cookie().unwrap();
    let wrong = cookie.replace("__Host-dayplan_session", "dayplan_session");
    assert_eq!(
        h.get("/api/plan", Some(&wrong)).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.get("/api/plan", Some(&cookie)).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn restart_with_stored_credentials_does_not_reopen_enrollment() {
    let h = harness().await;
    let mut passkey = SoftPasskey::new(true);
    let code = h.auth.setup_code().unwrap();
    assert_eq!(
        h.register(&mut passkey, None, Some(&code)).await.status,
        StatusCode::OK
    );

    let origin = Origin::parse("localhost", ORIGIN).unwrap();
    let reopened = Auth::open(&h.dir.join("auth"), &origin).unwrap();
    assert!(reopened.setup_code().is_none());
    assert_eq!(reopened.state(None), dayplan_auth::AuthState::LoginRequired);
}

#[tokio::test]
async fn apple_callback_allows_cross_site_form_post_without_weakening_global_origin_check() {
    let h = harness().await;
    // Cross-site POST to any ordinary auth/planner endpoint is still blocked by require_origin.
    let blocked = h
        .send(
            Method::POST,
            "/api/auth/logout",
            Some("https://appleid.apple.com"),
            None,
            Some(json!({})),
        )
        .await;
    assert_eq!(blocked.status, StatusCode::FORBIDDEN);
    assert_eq!(blocked.code(), Some("origin_not_allowed"));

    // Cross-site form_post to /api/auth/apple/callback reaches the handler and safely redirects on invalid tx.
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/apple/callback")
        .header(header::ORIGIN, "https://appleid.apple.com")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from("state=bogus&code=bogus"))
        .unwrap();
    let resp = h.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let loc = resp.headers()[header::LOCATION].to_str().unwrap();
    assert!(loc.starts_with("/?auth_error="), "{loc}");
    assert!(
        resp.headers()
            .get(header::SET_COOKIE)
            .is_none_or(|v| { !v.to_str().unwrap_or("").contains("dayplan_session=") })
    );
}
