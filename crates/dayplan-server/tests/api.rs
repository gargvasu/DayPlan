#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Planner API end to end over the local filesystem provider (no authentication layer here).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use byos_storage::{AnyStorage, LocalOptions, LocalStorage};
use dayplan_core::Timestamp;
use dayplan_server::api;
use dayplan_server::service::{Clock, TaskService};
use serde_json::{Value, json};
use tower::ServiceExt;

struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        static N: AtomicI64 = AtomicI64::new(0);
        let p = std::env::temp_dir().join(format!(
            "dayplan-api-{}-{n}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A clock the test can move: seconds since the epoch.
fn clock(start: &str) -> (Clock, Arc<AtomicI64>) {
    let secs = Arc::new(AtomicI64::new(
        start.parse::<Timestamp>().unwrap().as_second(),
    ));
    let c = Arc::clone(&secs);
    (
        Arc::new(move || Timestamp::from_second(c.load(Ordering::SeqCst)).unwrap()),
        secs,
    )
}

async fn app(dir: &Dir, clock: Clock) -> Router {
    tracing_subscriber::fmt().with_test_writer().try_init().ok();
    let storage = AnyStorage::from(LocalStorage::create(&dir.0, LocalOptions::default()).unwrap());
    let service = TaskService::open(storage, clock, "Asia/Kolkata")
        .await
        .unwrap();
    api::router(Arc::new(service))
}

async fn call(app: &Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(v) => {
            req = req.header("content-type", "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = to_bytes(res.into_body(), 1 << 22).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn create(app: &Router, id: &str, date: &str) {
    let (s, b) = call(
        app,
        Method::POST,
        "/tasks",
        Some(json!({"id": id, "title": format!("task {id}"), "date": date})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
}

#[tokio::test]
async fn task_lifecycle_and_progress() {
    let dir = Dir::new();
    let (clk, _) = clock("2027-03-03T06:00:00Z"); // 11:30 IST, 3 March
    let app = app(&dir, clk).await;
    create(&app, "a", "2027-03-03").await;
    create(&app, "b", "2027-03-03").await;
    create(&app, "c", "2027-03-04").await;

    let (s, plan) = call(&app, Method::GET, "/plan?days=2", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(plan["today"], "2027-03-03");
    assert_eq!(plan["timezone"], "Asia/Kolkata");
    assert_eq!(plan["days"][0]["tasks"].as_array().unwrap().len(), 2);
    assert_eq!(plan["days"][1]["tasks"][0]["id"], "c");

    assert_eq!(
        call(&app, Method::POST, "/tasks/a/complete", None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            Method::PATCH,
            "/tasks/b",
            Some(json!({"title": "Renamed", "notes": "n"}))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            Method::POST,
            "/tasks/c/reschedule",
            Some(json!({"date": "2027-03-06"}))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            Method::POST,
            "/reorder",
            Some(json!({"ids": ["b", "a"]}))
        )
        .await
        .0,
        StatusCode::OK
    );
    let (_, plan) = call(&app, Method::GET, "/plan?days=7", None).await;
    assert_eq!(
        plan["days"][0]["progress"],
        json!({"completed": 1, "total": 2})
    );
    assert_eq!(plan["progress"], json!({"completed": 1, "total": 3}));
    assert_eq!(plan["days"][0]["tasks"][0]["title"], "Renamed");
    assert_eq!(plan["days"][3]["tasks"][0]["id"], "c");
    assert_eq!(
        plan["days"][3]["tasks"][0]["original_scheduled_date"],
        "2027-03-04"
    );

    let (_, hist) = call(&app, Method::GET, "/history", None).await;
    assert_eq!(hist["total"], 1);
    assert_eq!(
        call(&app, Method::POST, "/tasks/a/reopen", None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, Method::DELETE, "/tasks/b", None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, Method::DELETE, "/tasks/b", None).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, hist) = call(&app, Method::GET, "/history", None).await;
    assert_eq!(hist["total"], 0);
}

#[tokio::test]
async fn unfinished_tasks_roll_over_without_any_rewrite() {
    let dir = Dir::new();
    let (clk, secs) = clock("2027-03-01T06:00:00Z");
    let app = app(&dir, clk).await;
    create(&app, "a", "2027-03-01").await;
    create(&app, "done", "2027-03-01").await;
    call(&app, Method::POST, "/tasks/done/complete", None).await;
    let before = std::fs::read(dir.0.join("tasks.json")).unwrap();

    secs.fetch_add(3 * 86_400, Ordering::SeqCst); // three days later
    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    let (_, plan) = call(&app, Method::GET, "/plan?days=1", None).await;
    assert_eq!(plan["today"], "2027-03-04");
    let tasks = plan["days"][0]["tasks"].as_array().unwrap();
    assert_eq!(
        tasks.len(),
        1,
        "the completed task stays on the day it was completed"
    );
    assert_eq!(tasks[0]["id"], "a");
    assert_eq!(tasks[0]["carried_over"], true);
    assert_eq!(tasks[0]["overdue_days"], 3);
    assert_eq!(tasks[0]["scheduled_date"], "2027-03-01");
    assert_eq!(
        std::fs::read(dir.0.join("tasks.json")).unwrap(),
        before,
        "reads never write"
    );
}

#[tokio::test]
async fn data_survives_a_restart() {
    let dir = Dir::new();
    let (clk, _) = clock("2027-03-03T06:00:00Z");
    {
        let app = app(&dir, Arc::clone(&clk)).await;
        create(&app, "a", "2027-03-03").await;
        call(
            &app,
            Method::PUT,
            "/settings",
            Some(json!({"timezone": "UTC", "default_horizon_days": 14})),
        )
        .await;
    }
    let app = app(&dir, clk).await; // fresh process, same storage
    let (_, plan) = call(&app, Method::GET, "/plan", None).await;
    assert_eq!(plan["timezone"], "UTC");
    assert_eq!(
        plan["days"].as_array().unwrap().len(),
        14,
        "default horizon from settings"
    );
    assert_eq!(plan["days"][0]["tasks"][0]["id"], "a");
    assert_eq!(
        call(&app, Method::GET, "/settings", None).await.1["default_horizon_days"],
        14
    );
}

#[tokio::test]
async fn a_second_writer_with_a_stale_snapshot_never_overwrites_the_first() {
    let dir = Dir::new();
    let (clk, _) = clock("2027-03-03T06:00:00Z");
    let a = app(&dir, Arc::clone(&clk)).await;
    let b = app(&dir, clk).await; // both hold the empty snapshot
    create(&a, "from-a", "2027-03-03").await;
    create(&b, "from-b", "2027-03-03").await; // stale ETag -> 412 -> reload -> re-apply -> success
    let (_, plan) = call(&a, Method::GET, "/plan?days=1", None).await;
    // `a` may still serve its (younger-than-TTL) snapshot for reads, but the file has both.
    let doc: Value =
        serde_json::from_slice(&std::fs::read(dir.0.join("tasks.json")).unwrap()).unwrap();
    let ids: Vec<&str> = doc["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["from-a", "from-b"]);
    assert_eq!(doc["revision"], 2);
    drop(plan);
}

#[tokio::test]
async fn validation_and_limits_are_enforced() {
    let dir = Dir::new();
    let (clk, _) = clock("2027-03-03T06:00:00Z");
    let app = app(&dir, clk).await;
    let bad = |v: Value| async { call(&app, Method::POST, "/tasks", Some(v)).await.0 };
    assert_eq!(
        bad(json!({"id": "a", "title": "", "date": "2027-03-03"})).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        bad(json!({"id": "a", "title": "t", "date": "03/03/2027"})).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        bad(json!({"id": "a b", "title": "t", "date": "2027-03-03"})).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        bad(json!({"id": "a", "title": "t", "date": "2027-03-03", "extra": 1})).await,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(&app, Method::GET, "/plan?days=0", None).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(&app, Method::GET, "/plan?days=400", None).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(&app, Method::GET, "/plan?start=nope", None).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            &app,
            Method::PUT,
            "/settings",
            Some(json!({"timezone": "Mars/X", "default_horizon_days": 7}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let huge = json!({"id": "a", "title": "x".repeat(100_000), "date": "2027-03-03"});
    assert_eq!(bad(huge).await, StatusCode::PAYLOAD_TOO_LARGE);
    create(&app, "dup", "2027-03-03").await;
    create(&app, "dup", "2027-03-03").await; // identical re-create is idempotent
    let (s, _) = call(
        &app,
        Method::POST,
        "/tasks",
        Some(json!({"id": "dup", "title": "other", "date": "2027-03-03"})),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(
        call(&app, Method::POST, "/tasks/zzz/complete", None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    let (s, health) = call(&app, Method::GET, "/storage/health", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(health["provider"], "local-fs");
    assert_eq!(health["consistency_mode"], "strict_remote");
    assert_eq!(health["conditional_guarantee"], "verified");
    assert_eq!(health["circuit_state"], "closed");
    assert_eq!(health["status"], "synced");
    assert_eq!(health["healthy"], true);
    assert_eq!(health["read_only"], false);
    assert_eq!(health["pending_ops"], 0);
}

#[tokio::test]
async fn immutable_revisions_lifecycle_exports_and_restart_recovery() {
    let dir = Dir::new();
    let (clk, _) = clock("2027-03-03T06:00:00Z");
    let open_app = || {
        let p = dir.0.clone();
        let c = Arc::clone(&clk);
        async move {
            let storage =
                AnyStorage::from(LocalStorage::create(&p, LocalOptions::default()).unwrap());
            let service = TaskService::open_with_persistence(
                storage,
                c,
                "Asia/Kolkata",
                "local-imm",
                byos_storage::PersistenceMode::ImmutableRevisions,
                byos_storage::ConsistencyMode::StrictRemote,
                byos_storage::ResilienceConfig::default(),
                true,
            )
            .await
            .unwrap();
            api::router(Arc::new(service))
        }
    };

    let a = open_app().await;
    create(&a, "t1", "2027-03-03").await;
    assert_eq!(
        call(&a, Method::POST, "/tasks/t1/complete", None).await.0,
        StatusCode::OK
    );
    let (s, health) = call(&a, Method::GET, "/storage/health", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(health["persistence_mode"], "immutable_revisions");
    assert_eq!(health["conditional_guarantee"], "verified");
    assert!(dir.0.join("revisions/000000000001.json").exists());
    assert!(dir.0.join("revisions/000000000002.json").exists());
    assert!(dir.0.join("revisions/000000000003.json").exists());
    assert!(dir.0.join("exports/tasks.json").exists());
    assert!(dir.0.join("exports/settings.json").exists());

    // Delete non-authoritative manifest hint and restart: state must recover identically from revisions/.
    std::fs::remove_file(dir.0.join("manifest.json")).unwrap();
    drop(a);
    let b = open_app().await;
    let (_, hist) = call(&b, Method::GET, "/history", None).await;
    assert_eq!(hist["total"], 1);
    assert_eq!(hist["items"][0]["id"], "t1");
}
