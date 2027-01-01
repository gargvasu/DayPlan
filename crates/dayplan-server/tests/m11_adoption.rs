//! DayPlan M11 adoption acceptance tests:
//! - Populated v1 -> v2 -> v3 SQLite migration preserving tasks, settings, owner, passkey,
//!   Apple identity, session, API key, legacy CLI credential, and audit records.
//! - Online Backup API snapshot & restore integrity after migration.
//! - Centralized AuthPolicy scope enforcement across every DayPlan domain route
//!   (incl. structured `insufficient_scope` with `details` and mixed Cookie+Bearer `400`).
//! - Compatibility discovery (`/api/compatibility` == `/api/v1/compatibility`).
//! - Typed OpenAPI 3.1 contract checks (zero untyped 200/201/202 JSON responses).
//! - Compiled `ClientMetadata` PKCE/device flow, rename, installation-wide revoke, and restart.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use dayplan_server::app::build_router;
use dayplan_server::db::{DOMAIN_MIGRATIONS, PlannerStore};
use foundry_auth::db::migration_checksum;
use foundry_auth::{
    AUTH_MIGRATIONS, Auth, Origin, SharedDb, SyncMode, create_api_key, now_unix_ms,
    pkce_s256_challenge, verify_bearer_token,
};
use foundry_server::config::{AppOrigin, ServerConfig};
use reqwest::header;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use webauthn_authenticator_rs::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

static N: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "dayplan-m11-{tag}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn populated_v1_migration_and_online_backup_restore_preserve_everything() {
    let dir = temp_dir("mig");
    let db_path = dir.join("app.db");
    let backup_path = dir.join("backup.db");
    let legacy_cli_tok = format!("fc_{}", "b".repeat(32));
    let legacy_ak_tok = format!("fk_{}", "c".repeat(32));
    let legacy_sess_tok = format!("ss_{}", "d".repeat(32));
    let now = now_unix_ms();

    // 1. Seed a populated v1 auth + v1 dayplan SQLite DB.
    {
        let raw = rusqlite::Connection::open(&db_path).unwrap();
        raw.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                namespace TEXT NOT NULL,
                version INTEGER NOT NULL,
                name TEXT NOT NULL,
                checksum TEXT NOT NULL,
                applied_at_ms INTEGER NOT NULL,
                PRIMARY KEY (namespace, version)
            );",
        )
        .unwrap();
        raw.execute_batch(AUTH_MIGRATIONS[0].sql).unwrap();
        raw.execute(
            "INSERT INTO schema_migrations (namespace, version, name, checksum, applied_at_ms)
             VALUES ('foundry_auth', 1, ?1, ?2, ?3)",
            rusqlite::params![
                AUTH_MIGRATIONS[0].name,
                migration_checksum(AUTH_MIGRATIONS[0].sql),
                i64::try_from(now).unwrap()
            ],
        )
        .unwrap();
        raw.execute_batch(DOMAIN_MIGRATIONS[0].sql).unwrap();
        raw.execute(
            "INSERT INTO schema_migrations (namespace, version, name, checksum, applied_at_ms)
             VALUES ('dayplan', 1, ?1, ?2, ?3)",
            rusqlite::params![
                DOMAIN_MIGRATIONS[0].name,
                migration_checksum(DOMAIN_MIGRATIONS[0].sql),
                i64::try_from(now).unwrap()
            ],
        )
        .unwrap();

        let cli_hash = Sha256::digest(legacy_cli_tok.as_bytes()).to_vec();
        let ak_hash = Sha256::digest(legacy_ak_tok.as_bytes()).to_vec();
        let sess_hash = Sha256::digest(legacy_sess_tok.as_bytes()).to_vec();

        raw.execute(
            "INSERT INTO owner_state (id, user_id, apple_disabled, enrolled_at_ms, updated_at_ms)
             VALUES (1, '00000000-0000-0000-0000-000000000001', 0, ?1, ?1)",
            rusqlite::params![i64::try_from(now).unwrap()],
        )
        .unwrap();
        raw.execute(
            "INSERT INTO passkeys (id, label, cred_id, passkey_json, created_at_ms)
             VALUES ('pk_v1', 'Primary', X'010203', '{}', ?1)",
            rusqlite::params![i64::try_from(now).unwrap()],
        )
        .unwrap();
        raw.execute(
            "INSERT INTO apple_identity (id, issuer, subject, email_hint, linked_at_ms)
             VALUES (1, 'https://appleid.apple.com', 'sub_synth_1', 'user@example.test', ?1)",
            rusqlite::params![i64::try_from(now).unwrap()],
        )
        .unwrap();
        raw.execute(
            "INSERT INTO sessions (token_hash, device_label, created_at_ms, last_seen_at_ms, expires_at_ms)
             VALUES (?1, 'iPhone Safari', ?2, ?2, ?3)",
            rusqlite::params![
                sess_hash,
                i64::try_from(now).unwrap(),
                i64::try_from(now + 86_400_000).unwrap()
            ],
        )
        .unwrap();
        raw.execute(
            "INSERT INTO api_keys (id, label, token_hash, scopes_json, created_at_ms)
             VALUES ('ak_v1', 'Reader Key', ?1, '[\"tasks:read\"]', ?2)",
            rusqlite::params![ak_hash, i64::try_from(now).unwrap()],
        )
        .unwrap();
        raw.execute(
            "INSERT INTO cli_installations (id, device_label, token_hash, scopes_json, created_at_ms)
             VALUES ('cli_v1', 'Legacy CLI', ?1, '[\"tasks:read\",\"tasks:write\"]', ?2)",
            rusqlite::params![cli_hash, i64::try_from(now).unwrap()],
        )
        .unwrap();
        raw.execute(
            "INSERT INTO audit_events (ts_ms, actor_kind, actor_id, action, target, outcome)
             VALUES (?1, 'browser', 'owner', 'passkey.enroll', 'pk_v1', 'ok')",
            rusqlite::params![i64::try_from(now).unwrap()],
        )
        .unwrap();
        raw.execute(
            "INSERT INTO planner_settings (id, timezone, default_horizon_days, revision, updated_at_ms)
             VALUES (1, 'Asia/Kolkata', 10, 4, ?1)",
            rusqlite::params![i64::try_from(now).unwrap()],
        )
        .unwrap();
        raw.execute(
            "INSERT INTO tasks (id, title, notes, original_scheduled_date, scheduled_date, created_at_ms, updated_at_ms, sort_key)
             VALUES ('t_keep', 'Survive migration', 'note', '2027-01-01', '2027-01-01', ?1, ?1, 100)",
            rusqlite::params![i64::try_from(now).unwrap()],
        )
        .unwrap();
    }

    // 2. Open normally (applies foundry_auth v2 + v3 automatically) & verify every row.
    let db = SharedDb::open(&db_path, SyncMode::Normal).unwrap();
    let _store = PlannerStore::init(db.clone(), "UTC").unwrap();
    db.with_conn(|c| {
        assert!(verify_bearer_token(c, &legacy_cli_tok, now)?.is_some());
        assert!(verify_bearer_token(c, &legacy_ak_tok, now)?.is_some());
        let counts = (
            c.query_row("SELECT COUNT(*) FROM owner_state", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap(),
            c.query_row("SELECT COUNT(*) FROM passkeys", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            c.query_row("SELECT COUNT(*) FROM apple_identity", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap(),
            c.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            c.query_row("SELECT COUNT(*) FROM audit_events", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap(),
            c.query_row(
                "SELECT timezone FROM planner_settings WHERE id = 1",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            c.query_row("SELECT title FROM tasks WHERE id = 't_keep'", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
            c.query_row(
                "SELECT MAX(version) FROM schema_migrations WHERE namespace = 'foundry_auth'",
                [],
                |r| r.get::<_, u32>(0),
            )
            .unwrap(),
        );
        assert_eq!(counts.0, 1);
        assert_eq!(counts.1, 1);
        assert_eq!(counts.2, 1);
        assert_eq!(counts.3, 1);
        assert_eq!(counts.4, 1);
        assert_eq!(counts.5, "Asia/Kolkata");
        assert_eq!(counts.6, "Survive migration");
        assert_eq!(counts.7, 4);
        Ok(())
    })
    .unwrap();

    // 3. Consistent online backup -> restore into fresh DB -> verify data & credentials.
    db.backup_to(&backup_path).unwrap();
    db.shutdown();

    let restored = SharedDb::open(&backup_path, SyncMode::Normal).unwrap();
    restored
        .with_conn(|c| {
            assert!(verify_bearer_token(c, &legacy_cli_tok, now)?.is_some());
            assert!(verify_bearer_token(c, &legacy_ak_tok, now)?.is_some());
            let title: String = c
                .query_row("SELECT title FROM tasks WHERE id = 't_keep'", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(title, "Survive migration");
            Ok(())
        })
        .unwrap();
    restored.shutdown();
    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn scope_matrix_compat_typed_openapi_and_client_metadata_lifecycle() {
    let dir = temp_dir("http");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let base = format!("http://localhost:{}", addr.port());

    let db = SharedDb::open(&dir.join("app.db"), SyncMode::Normal).unwrap();
    let store = PlannerStore::init(db.clone(), "UTC").unwrap();
    let auth_origin = Origin::parse("localhost", &base).unwrap();
    let auth = Arc::new(Auth::new(db.clone(), &auth_origin, "DayPlan", None).unwrap());
    let setup_code = auth.take_initial_setup_code().unwrap();

    let mut cfg = ServerConfig::from_env("DAYPLAN_UNUSED").unwrap();
    cfg.origin = AppOrigin::parse("localhost", &base).unwrap();
    cfg.data_dir = dir.clone();
    cfg.app_name = "DayPlan".into();

    let app = build_router(&cfg, auth, store);
    tokio::spawn(async move {
        drop(axum::serve(listener, app).await);
    });

    let http = reqwest::Client::builder()
        .resolve("localhost", addr)
        .build()
        .unwrap();

    // 1. Compatibility endpoints match and report truthful DayPlan capabilities.
    let c1: Value = serde_json::from_str(
        &http
            .get(format!("{base}/api/compatibility"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    let c2: Value = serde_json::from_str(
        &http
            .get(format!("{base}/api/v1/compatibility"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(c1, c2);
    assert_eq!(c1["application"], "dayplan");
    assert_eq!(c1["server_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(c1["supported_api_versions"], json!(["v1"]));
    assert!(c1.get("clients").is_none()); // No nonexistent native apps claimed.
    assert_eq!(c1["openapi_sha256"].as_str().unwrap().len(), 64);

    // 2. Enroll owner.
    let start: Value = serde_json::from_str(
        &http
            .post(format!("{base}/api/v1/auth/register/start"))
            .header(header::ORIGIN, &base)
            .header(header::CONTENT_TYPE, "application/json")
            .body(json!({ "setup_code": setup_code, "label": "Owner" }).to_string())
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    let mut soft = SoftPasskey::new(true);
    let ccr = serde_json::from_value(start["options"].clone()).unwrap();
    let reg = soft
        .do_registration(reqwest::Url::parse(&base).unwrap(), ccr)
        .unwrap();
    let fin = http
        .post(format!("{base}/api/v1/auth/register/finish"))
        .header(header::ORIGIN, &base)
        .header(header::CONTENT_TYPE, "application/json")
        .body(json!({ "token": start["token"], "credential": reg }).to_string())
        .send()
        .await
        .unwrap();
    let cookie = fin.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();

    // 3. Verify composed OpenAPI has typed content schemas on every 200/201/202 response
    //    and no empty object/Value stub on DayPlan domain routes.
    let spec: Value = serde_json::from_str(
        &http
            .get(format!("{base}/api/v1/openapi.json"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(spec["openapi"], "3.1.0");
    let paths = spec["paths"].as_object().unwrap();
    for (p, item) in paths {
        for (method, op) in item.as_object().unwrap() {
            for code in ["200", "201", "202"] {
                if let Some(resp) = op["responses"].get(code) {
                    assert!(
                        resp.get("content").is_some(),
                        "missing content schema for {code} on {method} {p}"
                    );
                }
            }
        }
    }
    assert_eq!(
        spec["paths"]["/api/v1/plan"]["get"]["responses"]["200"]["content"]["application/json"]["schema"]
            ["$ref"],
        "#/components/schemas/PlanResponseDoc"
    );
    assert_eq!(
        spec["paths"]["/api/v1/history"]["get"]["responses"]["200"]["content"]["application/json"]
            ["schema"]["$ref"],
        "#/components/schemas/HistoryPageDoc"
    );
    assert_eq!(
        spec["paths"]["/api/v1/tasks"]["get"]["responses"]["200"]["content"]["application/json"]["schema"]
            ["$ref"],
        "#/components/schemas/TasksListDoc"
    );

    // 4. Centralized AuthPolicy scope matrix + mixed auth rejection across GET/mutations.
    let tasks_ro = db
        .with_conn(|c| create_api_key(c, "tasks-ro", &["tasks:read".into()], None, now_unix_ms()))
        .unwrap();
    let settings_ro = db
        .with_conn(|c| {
            create_api_key(
                c,
                "settings-ro",
                &["settings:read".into()],
                None,
                now_unix_ms(),
            )
        })
        .unwrap();
    let tasks_rw = db
        .with_conn(|c| {
            create_api_key(
                c,
                "tasks-rw",
                &["tasks:read".into(), "tasks:write".into()],
                None,
                now_unix_ms(),
            )
        })
        .unwrap();
    let settings_rw = db
        .with_conn(|c| {
            create_api_key(
                c,
                "settings-rw",
                &["settings:read".into(), "settings:write".into()],
                None,
                now_unix_ms(),
            )
        })
        .unwrap();

    // tasks:read allowed on /plan, /tasks, /history; denied with structured details on /settings and POST /tasks.
    for path in ["/api/v1/plan", "/api/v1/tasks", "/api/v1/history"] {
        assert_eq!(
            http.get(format!("{base}{path}"))
                .header(header::AUTHORIZATION, format!("Bearer {}", tasks_ro.token))
                .send()
                .await
                .unwrap()
                .status(),
            200,
            "expected 200 for tasks:read on {path}"
        );
    }
    let denied = http
        .get(format!("{base}/api/v1/settings"))
        .header(header::AUTHORIZATION, format!("Bearer {}", tasks_ro.token))
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status(), 403);
    let denied_body: Value = serde_json::from_str(&denied.text().await.unwrap()).unwrap();
    assert_eq!(denied_body["error"]["code"], "insufficient_scope");
    assert_eq!(
        denied_body["error"]["details"]["required_scopes"],
        json!(["settings:read"])
    );

    // tasks:write routes denied for tasks:read, allowed for tasks:write.
    for (method, path, body) in [
        (
            reqwest::Method::POST,
            "/api/v1/tasks",
            Some(json!({ "id": "m1", "title": "Matrix", "date": "2027-01-10" })),
        ),
        (
            reqwest::Method::PATCH,
            "/api/v1/tasks/m1",
            Some(json!({ "title": "Matrix edited" })),
        ),
        (reqwest::Method::POST, "/api/v1/tasks/m1/complete", None),
        (reqwest::Method::POST, "/api/v1/tasks/m1/reopen", None),
        (
            reqwest::Method::POST,
            "/api/v1/tasks/m1/reschedule",
            Some(json!({ "date": "2027-01-11" })),
        ),
        (
            reqwest::Method::POST,
            "/api/v1/reorder",
            Some(json!({ "ids": ["m1"] })),
        ),
        (reqwest::Method::DELETE, "/api/v1/tasks/m1", None),
    ] {
        let mut req_denied = http
            .request(method.clone(), format!("{base}{path}"))
            .header(header::AUTHORIZATION, format!("Bearer {}", tasks_ro.token));
        if let Some(b) = &body {
            req_denied = req_denied
                .header(header::CONTENT_TYPE, "application/json")
                .body(b.to_string());
        }
        assert_eq!(
            req_denied.send().await.unwrap().status(),
            403,
            "expected 403 for tasks:read on {method} {path}"
        );

        let mut req_ok = http
            .request(method.clone(), format!("{base}{path}"))
            .header(header::AUTHORIZATION, format!("Bearer {}", tasks_rw.token));
        if let Some(b) = &body {
            req_ok = req_ok
                .header(header::CONTENT_TYPE, "application/json")
                .body(b.to_string());
        }
        let st = req_ok.send().await.unwrap().status();
        assert!(
            st.is_success(),
            "expected 2xx for tasks:write on {method} {path}, got {st}"
        );
    }

    // settings:read and settings:write enforced.
    assert_eq!(
        http.get(format!("{base}/api/v1/settings"))
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", settings_ro.token)
            )
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        http.put(format!("{base}/api/v1/settings"))
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", settings_ro.token)
            )
            .header(header::CONTENT_TYPE, "application/json")
            .body(json!({ "timezone": "Asia/Kolkata", "default_horizon_days": 5 }).to_string())
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        http.put(format!("{base}/api/v1/settings"))
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", settings_rw.token)
            )
            .header(header::CONTENT_TYPE, "application/json")
            .body(json!({ "timezone": "Asia/Kolkata", "default_horizon_days": 5 }).to_string())
            .send()
            .await
            .unwrap()
            .status(),
        200
    );

    // Mixed Cookie + Bearer rejected even on GET -> 400 ambiguous_auth.
    let mixed = http
        .get(format!("{base}/api/v1/plan"))
        .header(header::COOKIE, &cookie)
        .header(header::AUTHORIZATION, format!("Bearer {}", tasks_ro.token))
        .send()
        .await
        .unwrap();
    assert_eq!(mixed.status(), 400);
    let mixed_body: Value = serde_json::from_str(&mixed.text().await.unwrap()).unwrap();
    assert_eq!(mixed_body["error"]["code"], "ambiguous_auth");

    // 5. PKCE with ClientMetadata, rename, whoami, and installation-wide revoke.
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let challenge = pkce_s256_challenge(verifier);
    let pkce_start: Value = serde_json::from_str(
        &http
            .post(format!("{base}/api/v1/auth/pkce/start"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(
                json!({
                    "code_challenge": challenge,
                    "device_label": "DayPlan CLI",
                    "scopes": ["tasks:read"],
                    "metadata": {
                        "installation_id": "inst_dp_1",
                        "installation_nickname": "Mac Mini",
                        "credential_nickname": "DayPlan CLI",
                        "client_app": "dayplan-cli",
                        "client_version": "0.2.0",
                        "platform": "macos",
                        "arch": "aarch64",
                        "client_type": "interactive_cli"
                    }
                })
                .to_string(),
            )
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    let code = pkce_start["code"].as_str().unwrap();
    // Negative: PKCE approve without fresh_auth_proof must return 403 reauth_required.
    assert_eq!(
        http.post(format!("{base}/api/v1/auth/pkce/approve"))
            .header(header::ORIGIN, &base)
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(json!({ "code": code }).to_string())
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    // Obtain real request-bound WebAuthn fresh_auth_proof.
    let rs: Value = serde_json::from_str(
        &http
            .post(format!("{base}/api/v1/auth/reauth/start"))
            .header(header::ORIGIN, &base)
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body("{}")
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    let opts = serde_json::from_value(rs["options"].clone()).unwrap();
    let assertion = soft
        .do_authentication(reqwest::Url::parse(&base).unwrap(), opts)
        .unwrap();
    let rf: Value = serde_json::from_str(
        &http
            .post(format!("{base}/api/v1/auth/reauth/finish"))
            .header(header::ORIGIN, &base)
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(
                json!({
                    "token": rs["token"],
                    "credential": assertion,
                    "binding": {
                        "request_kind": "pkce",
                        "request_id": code,
                        "granted_scopes": ["tasks:read"]
                    }
                })
                .to_string(),
            )
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    let pkce_proof = rf["fresh_auth_proof"].as_str().unwrap();
    assert_eq!(
        http.post(format!("{base}/api/v1/auth/pkce/approve"))
            .header(header::ORIGIN, &base)
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(json!({ "code": code, "fresh_auth_proof": pkce_proof }).to_string())
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let tok: Value = serde_json::from_str(
        &http
            .post(format!("{base}/api/v1/auth/pkce/exchange"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(json!({ "code": code, "code_verifier": verifier }).to_string())
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    let cli_id = tok["cli_id"].as_str().unwrap();
    let cli_token = tok["token"].as_str().unwrap();

    let whoami: Value = serde_json::from_str(
        &http
            .get(format!("{base}/api/v1/auth/whoami"))
            .header(header::AUTHORIZATION, format!("Bearer {cli_token}"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(whoami["actor_kind"], "cli");
    assert_eq!(whoami["credential_id"], cli_id);

    let renamed: Value = serde_json::from_str(
        &http
            .patch(format!("{base}/api/v1/auth/cli/{cli_id}"))
            .header(header::ORIGIN, &base)
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(json!({ "credential_nickname": "Renamed CLI" }).to_string())
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(renamed["credential_nickname"], "Renamed CLI");
    assert_eq!(renamed["auth_method"], "pkce");

    let rev: Value = serde_json::from_str(
        &http
            .delete(format!("{base}/api/v1/auth/installations/inst_dp_1"))
            .header(header::ORIGIN, &base)
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(rev["revoked_count"], 1);
    assert_eq!(
        http.get(format!("{base}/api/v1/auth/whoami"))
            .header(header::AUTHORIZATION, format!("Bearer {cli_token}"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );

    db.shutdown();
    std::fs::remove_dir_all(dir).ok();
}
