//! Comprehensive M9 integration tests for FoundryKit-native DayPlan:
//! SQLite persistence, carry-forward, concurrency, restart durability, scoped API keys,
//! headless CLI device auth, OpenAPI protection, and emergency recovery preserving tasks.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use dayplan_core::{Command, Date, Timestamp};
use dayplan_server::app::build_router;
use dayplan_server::db::PlannerStore;
use foundry_auth::{
    ActorKind, Auth, Origin, SharedDb, SyncMode, create_api_key, emergency_reset, now_unix_ms,
};
use foundry_server::config::ServerConfig;
use reqwest::header;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use webauthn_authenticator_rs::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(prefix: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "{prefix}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn sqlite_crud_carry_forward_history_concurrency_and_restart() {
    let dir = temp_dir("dayplan-sqlite");
    let db_path = dir.join("app.db");

    {
        let db = SharedDb::open(&db_path, SyncMode::Normal).unwrap();
        let store = PlannerStore::init(db.clone(), "Asia/Kolkata").unwrap();

        let now = Timestamp::from_str("2027-01-10T09:00:00Z").unwrap();
        let yesterday = Date::from_str("2027-01-09").unwrap();
        let today = Date::from_str("2027-01-10").unwrap();
        let tomorrow = Date::from_str("2027-01-11").unwrap();

        // Create overdue, today, and tomorrow tasks.
        store
            .apply(
                Command::Create {
                    id: "t1".into(),
                    title: "Carried task".into(),
                    notes: Some("from yesterday".into()),
                    date: yesterday,
                },
                now,
                ActorKind::Browser,
                "owner".into(),
            )
            .await
            .unwrap();
        store
            .apply(
                Command::Create {
                    id: "t2".into(),
                    title: "Today task".into(),
                    notes: None,
                    date: today,
                },
                now,
                ActorKind::Browser,
                "owner".into(),
            )
            .await
            .unwrap();
        store
            .apply(
                Command::Create {
                    id: "t3".into(),
                    title: "Future task".into(),
                    notes: None,
                    date: tomorrow,
                },
                now,
                ActorKind::Browser,
                "owner".into(),
            )
            .await
            .unwrap();

        // Verify carry-forward on read.
        let (rev, tz, plan) = store.plan(Some(today), Some(2), now).await.unwrap();
        assert_eq!(rev, 3);
        assert_eq!(tz, "Asia/Kolkata");
        assert_eq!(plan.days.len(), 2);
        assert_eq!(plan.days[0].tasks.len(), 2);
        assert!(plan.days[0].tasks[0].carried_over);
        assert_eq!(plan.days[0].tasks[0].overdue_days, 1);
        assert_eq!(plan.days[0].tasks[0].effective_date, today);
        assert_eq!(plan.days[1].tasks[0].id, "t3");

        // Reorder today's tasks.
        let (rev, out, _) = store
            .apply(
                Command::Reorder {
                    ids: vec!["t2".into(), "t1".into()],
                },
                now,
                ActorKind::Browser,
                "owner".into(),
            )
            .await
            .unwrap();
        assert!(out.changed);
        assert_eq!(rev, 4);
        let (_, _, plan2) = store.plan(Some(today), Some(1), now).await.unwrap();
        assert_eq!(plan2.days[0].tasks[0].id, "t2");
        assert_eq!(plan2.days[0].tasks[1].id, "t1");

        // Complete t2 and verify history pagination.
        store
            .apply(
                Command::Complete { id: "t2".into() },
                now,
                ActorKind::Browser,
                "owner".into(),
            )
            .await
            .unwrap();
        let hist = store.history(10, 0).await.unwrap();
        assert_eq!(hist.total, 1);
        assert_eq!(hist.items[0].id, "t2");

        // Concurrent mutations: 15 parallel creates with zero lost updates.
        let mut handles = Vec::new();
        for i in 0..15 {
            let s = store.clone();
            handles.push(tokio::spawn(async move {
                s.apply(
                    Command::Create {
                        id: format!("conc-{i}"),
                        title: format!("Concurrent {i}"),
                        notes: None,
                        date: today,
                    },
                    now,
                    ActorKind::ApiKey,
                    "ak_test".into(),
                )
                .await
                .unwrap();
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
        let (final_rev, tasks) = store.list_tasks().await.unwrap();
        assert_eq!(tasks.len(), 18); // 3 initial + 15 concurrent
        assert_eq!(final_rev, 20); // 3 + 1 reorder + 1 complete + 15 concurrent

        db.shutdown();
    }

    // Restart persistence check against fresh connection.
    {
        let db = SharedDb::open(&db_path, SyncMode::Normal).unwrap();
        let store = PlannerStore::init(db.clone(), "UTC").unwrap();
        let (settings, rev) = store.settings().await.unwrap();
        assert_eq!(settings.timezone, "Asia/Kolkata"); // persisted, not overwritten by default
        assert_eq!(rev, 20);
        let (_, tasks) = store.list_tasks().await.unwrap();
        assert_eq!(tasks.len(), 18);
        db.shutdown();
    }

    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn api_scopes_auth_openapi_and_emergency_reset_preserve_tasks() {
    let dir = temp_dir("dayplan-api");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let origin_str = format!("http://localhost:{}", addr.port());

    let db = SharedDb::open(&dir.join("app.db"), SyncMode::Normal).unwrap();
    let store = PlannerStore::init(db.clone(), "UTC").unwrap();
    let auth_origin = Origin::parse("localhost", &origin_str).unwrap();
    let auth = Arc::new(Auth::new(db.clone(), &auth_origin, "DayPlan", None).unwrap());
    let setup_code = auth.take_initial_setup_code().unwrap();

    let mut cfg = ServerConfig::from_env("DAYPLAN_UNUSED_PREFIX").unwrap();
    cfg.origin = foundry_server::config::AppOrigin::parse("localhost", &origin_str).unwrap();
    cfg.data_dir = dir.clone();
    cfg.app_name = "DayPlan".into();

    let app = build_router(&cfg, auth.clone(), store.clone());
    tokio::spawn(async move {
        drop(axum::serve(listener, app).await);
    });

    let http = reqwest::Client::builder()
        .resolve("localhost", addr)
        .build()
        .unwrap();

    // 1. Unauthenticated requests rejected.
    assert_eq!(
        http.get(format!("{origin_str}/healthz"))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    for path in [
        "/api/v1/plan",
        "/api/v1/history",
        "/api/v1/tasks",
        "/api/v1/settings",
        "/api/v1/openapi.json",
    ] {
        assert_eq!(
            http.get(format!("{origin_str}{path}"))
                .send()
                .await
                .unwrap()
                .status(),
            401,
            "{path}"
        );
    }

    // 2. Owner passkey enrollment closes enrollment and yields session cookie.
    let mut soft = SoftPasskey::new(true);
    let start_resp = http
        .post(format!("{origin_str}/api/v1/auth/register/start"))
        .header(header::ORIGIN, &origin_str)
        .header(header::CONTENT_TYPE, "application/json")
        .body(json!({ "setup_code": setup_code, "label": "Primary" }).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(start_resp.status(), 200);
    let start_text = start_resp.text().await.unwrap();
    let start_json: Value = serde_json::from_str(&start_text).unwrap();
    let token = start_json["token"].as_str().unwrap();
    let ccr = serde_json::from_value(start_json["options"].clone()).unwrap();
    let origin_url = reqwest::Url::parse(&origin_str).unwrap();
    let reg = soft.do_registration(origin_url, ccr).unwrap();

    let finish_resp = http
        .post(format!("{origin_str}/api/v1/auth/register/finish"))
        .header(header::ORIGIN, &origin_str)
        .header(header::CONTENT_TYPE, "application/json")
        .body(json!({ "token": token, "credential": reg, "device_label": "Mac" }).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(finish_resp.status(), 200);
    let cookie = finish_resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();

    // 3. Authenticated OpenAPI works.
    let openapi_resp = http
        .get(format!("{origin_str}/api/v1/openapi.json"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(openapi_resp.status(), 200);
    let openapi_text = openapi_resp.text().await.unwrap();
    let spec: Value = serde_json::from_str(&openapi_text).unwrap();
    assert_eq!(spec["openapi"], "3.1.0");
    assert_eq!(spec["info"]["title"], "DayPlan API");
    let paths = spec["paths"].as_object().unwrap();
    for required in [
        "/healthz",
        "/api/v1/plan",
        "/api/v1/history",
        "/api/v1/settings",
        "/api/v1/tasks",
        "/api/v1/tasks/{id}",
        "/api/v1/tasks/{id}/complete",
        "/api/v1/tasks/{id}/reopen",
        "/api/v1/tasks/{id}/reschedule",
        "/api/v1/reorder",
        "/api/v1/auth/status",
        "/api/v1/auth/passkeys",
        "/api/v1/auth/api-keys",
        "/api/v1/auth/device/start",
    ] {
        assert!(paths.contains_key(required), "missing path {required}");
        assert!(!required.contains("/v1/v1/"), "duplicate /v1 in {required}");
    }
    let schemes = spec["components"]["securitySchemes"].as_object().unwrap();
    assert!(schemes.contains_key("session_cookie"));
    assert!(schemes.contains_key("bearer_auth"));
    let mut op_ids = std::collections::HashSet::new();
    for (p, item) in paths {
        for (m, op) in item.as_object().unwrap() {
            let id = op["operationId"]
                .as_str()
                .unwrap_or_else(|| panic!("missing operationId on {m} {p}"));
            assert!(op_ids.insert(id.to_owned()), "duplicate operationId {id}");
        }
    }

    // 4. Scoped API keys enforce least privilege.
    let read_key = db
        .with_conn(|c| create_api_key(c, "reader", &["tasks:read".to_owned()], None, now_unix_ms()))
        .unwrap();
    assert_eq!(
        http.get(format!("{origin_str}/api/v1/plan"))
            .header(header::AUTHORIZATION, format!("Bearer {}", read_key.token))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        http.post(format!("{origin_str}/api/v1/tasks"))
            .header(header::AUTHORIZATION, format!("Bearer {}", read_key.token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(json!({ "id": "denied-1", "title": "Nope", "date": "2027-01-10" }).to_string())
            .send()
            .await
            .unwrap()
            .status(),
        403
    );

    let write_key = db
        .with_conn(|c| {
            create_api_key(
                c,
                "writer",
                &["tasks:read".to_owned(), "tasks:write".to_owned()],
                None,
                now_unix_ms(),
            )
        })
        .unwrap();
    assert_eq!(
        http.post(format!("{origin_str}/api/v1/tasks"))
            .header(header::AUTHORIZATION, format!("Bearer {}", write_key.token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(
                json!({ "id": "ok-1", "title": "Kept after reset", "date": "2027-01-10" })
                    .to_string(),
            )
            .send()
            .await
            .unwrap()
            .status(),
        201
    );

    // 5. Emergency reset revokes session & API keys while preserving planner tasks!
    let reset = db.with_conn(|c| emergency_reset(c, now_unix_ms())).unwrap();
    assert!(!reset.recovery_code.is_empty());

    assert_eq!(
        http.get(format!("{origin_str}/api/v1/plan"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        http.get(format!("{origin_str}/api/v1/plan"))
            .header(header::AUTHORIZATION, format!("Bearer {}", write_key.token))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );

    // Verify task survives emergency reset untouched.
    let (_, tasks) = store.list_tasks().await.unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].id, "ok-1");
    assert_eq!(tasks[0].title, "Kept after reset");

    db.shutdown();
    std::fs::remove_dir_all(dir).ok();
}
