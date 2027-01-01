//! DayPlan server entry point (single binary + embedded SPA + SQLite).

use std::process::ExitCode;
use std::sync::Arc;

use dayplan_server::app::build_router;
use dayplan_server::db::PlannerStore;
use foundry_auth::{AppleConfig, Auth, Origin, SharedDb, SyncMode};
use foundry_server::config::ServerConfig;
use foundry_server::observability::init_tracing;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        let bind = std::env::var("FOUNDRY_BIND").unwrap_or_else(|_| "0.0.0.0:8080".to_owned());
        let Ok(addr) = bind.parse() else {
            return ExitCode::FAILURE;
        };
        return match foundry_server::healthcheck::probe(foundry_server::healthcheck::probe_target(
            addr,
        )) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }

    let config = match ServerConfig::from_env("FOUNDRY") {
        Ok(c) => c,
        Err(err) => {
            #[allow(clippy::print_stderr, reason = "logger not initialized")]
            {
                eprintln!("config error: {err}");
            }
            return ExitCode::FAILURE;
        }
    };
    if let Err(err) = init_tracing(&config.log_filter, config.log_format) {
        #[allow(clippy::print_stderr, reason = "logger failed to initialize")]
        {
            eprintln!("logging error: {err}");
        }
        return ExitCode::FAILURE;
    }

    let default_tz = std::env::var("DAYPLAN_DEFAULT_TIMEZONE").unwrap_or_else(|_| "UTC".to_owned());
    let db_path = config.data_dir.join("db").join("app.db");
    let db = match SharedDb::open(&db_path, SyncMode::Normal) {
        Ok(d) => d,
        Err(err) => {
            tracing::error!(error = %err, "cannot open SQLite database");
            return ExitCode::FAILURE;
        }
    };
    let store = match PlannerStore::init(db.clone(), &default_tz) {
        Ok(s) => s,
        Err(err) => {
            tracing::error!(error = %err, "cannot initialize planner store");
            return ExitCode::FAILURE;
        }
    };

    let auth_origin = match Origin::parse(config.origin.rp_id(), config.origin.as_str()) {
        Ok(o) => o,
        Err(err) => {
            tracing::error!(error = %err, "invalid origin");
            return ExitCode::FAILURE;
        }
    };
    let apple = match std::env::var_os("FOUNDRY_APPLE_ENV_FILE") {
        Some(path) => match AppleConfig::load_from_env_file(std::path::Path::new(&path)) {
            Ok(cfg) => cfg,
            Err(err) => {
                tracing::error!(error = %err, "invalid Apple Sign In configuration");
                return ExitCode::FAILURE;
            }
        },
        None => None,
    };
    let auth = match Auth::new(db.clone(), &auth_origin, &config.app_name, apple) {
        Ok(a) => Arc::new(a),
        Err(err) => {
            tracing::error!(error = %err, "auth init failed");
            return ExitCode::FAILURE;
        }
    };
    if let Some(code) = auth.take_initial_setup_code() {
        tracing::warn!(
            "FIRST-RUN SETUP: open {} and enter setup code {code}",
            config.origin.as_str()
        );
    }

    let app = build_router(&config, auth, store);
    let listener = match TcpListener::bind(config.bind).await {
        Ok(l) => l,
        Err(err) => {
            tracing::error!(error = %err, "cannot bind listener");
            return ExitCode::FAILURE;
        }
    };
    tracing::info!(app = %config.app_name, addr = %config.bind, "dayplan listening");
    let res = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await;
    db.shutdown();
    if let Err(err) = res {
        tracing::error!(error = %err, "server error");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn shutdown_signal() {
    let ctrl_c = async {
        drop(tokio::signal::ctrl_c().await);
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
