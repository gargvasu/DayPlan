//! DayPlan HTTP server: routing and embedded web assets.
//!
//! M0 walking skeleton: a liveness endpoint and the embedded single-page app.
//! Planner and authentication routes arrive in later milestones; no data route
//! may ever be mounted without real authentication.

pub mod api;
pub mod app;
pub mod auth_routes;
pub mod config;
pub mod error;
pub mod healthcheck;
pub mod security;
pub mod service;

use axum::Router;
use axum::http::{Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::{EmbeddedFile, RustEmbed};

/// Production frontend. Embedded into the binary in release builds; read from
/// `web/dist` on disk in debug builds so UI rebuilds need no recompilation.
#[derive(RustEmbed)]
#[folder = "../../web/dist/"]
#[allow_missing = true]
struct WebAssets;

/// Builds the application router serving the embedded web UI.
pub fn router() -> Router {
    router_with::<WebAssets>()
}

fn router_with<A: RustEmbed + 'static>() -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .fallback(fallback::<A>)
}

async fn healthz() -> &'static str {
    "ok"
}

/// Anything that is not an explicit route: unknown API paths are 404 (never the
/// SPA shell), everything else is served from the embedded assets.
async fn fallback<A: RustEmbed>(method: Method, uri: Uri) -> Response {
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    if method != Method::GET && method != Method::HEAD {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::ALLOW, "GET, HEAD")],
        )
            .into_response();
    }
    serve_asset::<A>(path)
}

fn serve_asset<A: RustEmbed>(path: &str) -> Response {
    let key = path.trim_start_matches('/');
    let key = if key.is_empty() { "index.html" } else { key };

    if let Some(file) = A::get(key) {
        return asset_response(key, file);
    }
    // A missing path that looks like a file is a missing asset, not a client route.
    if extension(key).is_some() {
        return StatusCode::NOT_FOUND.into_response();
    }
    match A::get("index.html") {
        Some(file) => asset_response("index.html", file),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn asset_response(key: &str, file: EmbeddedFile) -> Response {
    // Vite emits content-hashed files under assets/, so they never change. Icons are stable but
    // rarely change. Everything else (index.html, sw.js, manifest, theme-init.js) must revalidate
    // so a new deployment and its service worker are picked up immediately.
    let cache = if key.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else if key.starts_with("icons/") {
        "public, max-age=86400"
    } else {
        "no-cache"
    };
    (
        [
            (header::CONTENT_TYPE, content_type(key)),
            (header::CACHE_CONTROL, cache),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        file.data,
    )
        .into_response()
}

fn extension(key: &str) -> Option<&str> {
    let name = key.rsplit('/').next()?;
    name.rsplit_once('.').map(|(_, ext)| ext)
}

fn content_type(key: &str) -> &'static str {
    match extension(key).map(str::to_ascii_lowercase).as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("webmanifest") => "application/manifest+json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use tower::ServiceExt;

    /// Independent of the real frontend build, so tests never need `pnpm`.
    #[derive(RustEmbed)]
    #[folder = "tests/fixtures/assets/"]
    struct FixtureAssets;

    async fn get(method: Method, uri: &str) -> (StatusCode, axum::http::HeaderMap, String) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .body(Body::empty())
            .unwrap();
        let response = router_with::<FixtureAssets>()
            .oneshot(request)
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        let bytes = to_bytes(body, 1 << 20).await.unwrap();
        (
            parts.status,
            parts.headers,
            String::from_utf8_lossy(&bytes).into_owned(),
        )
    }

    #[tokio::test]
    async fn healthz_is_ok() {
        let (status, _, body) = get(Method::GET, "/healthz").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "ok");
    }

    #[tokio::test]
    async fn root_serves_index_without_caching() {
        let (status, headers, body) = get(Method::GET, "/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("dayplan-fixture-index"));
        assert_eq!(headers[header::CONTENT_TYPE], "text/html; charset=utf-8");
        assert_eq!(headers[header::CACHE_CONTROL], "no-cache");
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    }

    #[tokio::test]
    async fn pwa_files_are_served_with_correct_types_and_revalidate() {
        for (uri, content_type) in [
            ("/sw.js", "text/javascript; charset=utf-8"),
            ("/theme-init.js", "text/javascript; charset=utf-8"),
            ("/manifest.webmanifest", "application/manifest+json"),
        ] {
            let (status, headers, body) = get(Method::GET, uri).await;
            assert_eq!(status, StatusCode::OK, "{uri}");
            assert_eq!(headers[header::CONTENT_TYPE], content_type, "{uri}");
            assert_eq!(headers[header::CACHE_CONTROL], "no-cache", "{uri}");
            assert!(!body.contains("dayplan-fixture-index"), "{uri}");
        }
    }

    #[tokio::test]
    async fn icons_are_cached_for_a_day() {
        let (status, headers, _) = get(Method::GET, "/icons/icon-192.png").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers[header::CONTENT_TYPE], "image/png");
        assert_eq!(headers[header::CACHE_CONTROL], "public, max-age=86400");
    }

    #[tokio::test]
    async fn client_routes_fall_back_to_index() {
        let (status, _, body) = get(Method::GET, "/history/2027-01-01").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("dayplan-fixture-index"));
    }

    #[tokio::test]
    async fn hashed_assets_are_immutable() {
        let (status, headers, _) = get(Method::GET, "/assets/app-abc123.js").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            headers[header::CONTENT_TYPE],
            "text/javascript; charset=utf-8"
        );
        assert_eq!(
            headers[header::CACHE_CONTROL],
            "public, max-age=31536000, immutable"
        );
    }

    #[tokio::test]
    async fn missing_assets_are_404_not_the_spa_shell() {
        let (status, _, body) = get(Method::GET, "/assets/missing.js").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(!body.contains("dayplan-fixture-index"));
    }

    #[tokio::test]
    async fn unknown_api_paths_are_404_for_any_method() {
        for method in [Method::GET, Method::POST, Method::DELETE] {
            let (status, _, body) = get(method, "/api/does-not-exist").await;
            assert_eq!(status, StatusCode::NOT_FOUND);
            assert!(!body.contains("dayplan-fixture-index"));
        }
    }

    #[tokio::test]
    async fn path_traversal_cannot_escape_the_asset_root() {
        for uri in [
            "/../Cargo.toml",
            "/../../Cargo.toml",
            "/assets/../../Cargo.toml",
        ] {
            let (status, _, body) = get(Method::GET, uri).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
            assert!(!body.contains("[package]"), "{uri}");
        }
    }

    #[tokio::test]
    async fn non_get_methods_are_rejected() {
        let (status, headers, _) = get(Method::POST, "/").await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(headers[header::ALLOW], "GET, HEAD");
    }

    #[test]
    fn content_types_cover_vite_output() {
        assert_eq!(
            content_type("assets/index-1.css"),
            "text/css; charset=utf-8"
        );
        assert_eq!(content_type("favicon.svg"), "image/svg+xml");
        assert_eq!(content_type("icons/icon-192.png"), "image/png");
        assert_eq!(content_type("favicon.ico"), "image/x-icon");
        assert_eq!(content_type("sw.js"), "text/javascript; charset=utf-8");
        assert_eq!(
            content_type("manifest.webmanifest"),
            "application/manifest+json"
        );
        assert_eq!(content_type("assets/font.woff2"), "font/woff2");
        assert_eq!(content_type("INDEX.HTML"), "text/html; charset=utf-8");
        assert_eq!(content_type("unknown.bin"), "application/octet-stream");
        assert_eq!(content_type("noextension"), "application/octet-stream");
    }
}
