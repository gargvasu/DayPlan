//! DayPlan server process entry point.

use std::env::{self, VarError};
use std::error::Error;
use std::io::IsTerminal;
use std::process::ExitCode;
use std::sync::Arc;

use byos_storage::{AnyStorage, LocalOptions, LocalStorage, WebDavConfig, WebDavStorage};
use dayplan_auth::Auth;
use dayplan_server::app::build_router;
use dayplan_server::config::{Config, StorageConfig};
use dayplan_server::service::{TaskService, system_clock};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    if env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck();
    }
    if let Err(err) = init_tracing() {
        #[allow(clippy::print_stderr, reason = "the logger is unavailable")]
        {
            eprintln!("failed to initialise logging: {err}");
        }
        return ExitCode::FAILURE;
    }
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!(error = %err, "fatal error");
            ExitCode::FAILURE
        }
    }
}

/// Container health probe (`dayplan-server healthcheck`): exit 0 only if the local server answers `/healthz`.
fn healthcheck() -> ExitCode {
    let bind = env::var("DAYPLAN_BIND").unwrap_or_else(|_| "0.0.0.0:8080".to_owned());
    let Ok(bind) = bind.parse() else {
        return ExitCode::FAILURE;
    };
    match dayplan_server::healthcheck::probe(dayplan_server::healthcheck::probe_target(bind)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn init_tracing() -> Result<(), Box<dyn Error + Send + Sync>> {
    let filter = match env::var("DAYPLAN_LOG") {
        Ok(directives) => EnvFilter::try_new(directives)?,
        Err(VarError::NotPresent) => EnvFilter::new("info"),
        Err(err) => return Err(err.into()),
    };
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        // Colour only for humans at a terminal, not in `docker logs` or files.
        .with_ansi(std::io::stdout().is_terminal())
        .try_init()
}

async fn run() -> Result<(), Box<dyn Error>> {
    let config = Config::from_env()?;
    let (storage, scope) = match &config.storage {
        StorageConfig::Local { dir } => (
            AnyStorage::from(LocalStorage::create(dir, LocalOptions::default())?),
            "local".to_owned(),
        ),
        StorageConfig::WebDav {
            url,
            user,
            password,
            conditional_create_verified,
            conditional_verified,
            etag_unique,
            mutable_cas,
        } => {
            let mut wd = WebDavConfig::new(url.clone(), user.clone(), password.expose());
            wd.connect_timeout = config.resilience.connect_timeout;
            wd.request_timeout = config.resilience.request_timeout;
            // ResilientStorage owns bounded safe retries so attempts do not multiply.
            wd.max_attempts = 1;
            wd.verified_conditional_create = *conditional_create_verified;
            wd.verified_conditional_writes = *conditional_verified;
            wd.version_token_unique_per_write = *etag_unique;
            wd.atomic_compare_and_swap = *mutable_cas;
            let host = url
                .strip_prefix("https://")
                .or_else(|| url.strip_prefix("http://"))
                .and_then(|rest| rest.split('/').next())
                .unwrap_or("webdav");
            (
                AnyStorage::from(WebDavStorage::new(wd)?),
                format!("webdav:{host}"),
            )
        }
    };
    let service = TaskService::open_with_persistence(
        storage,
        system_clock(),
        &config.timezone,
        scope,
        config.persistence_mode,
        config.consistency_mode,
        config.resilience.clone(),
        config.require_verified_conditional,
    )
    .await
    .map_err(|err| format!("cannot open task storage: {}", err.message))?;
    let apple_config = match &config.apple_config_file {
        Some(path) => dayplan_auth::AppleConfig::load_from_env_file(path)?,
        None => None,
    };
    let auth = Arc::new(Auth::open_with_apple(
        &config.auth_dir,
        &config.origin,
        apple_config,
    )?);
    let apple_st = auth.apple_status();
    tracing::info!(
        apple_configured = apple_st.configured,
        apple_enabled = apple_st.enabled,
        apple_linked = apple_st.linked,
        "auth initialized"
    );
    if let Some(code) = auth.setup_code() {
        // Deliberate, documented trade-off (docs/auth.md): the code appears in the log exactly once,
        // only while no passkey exists, and is useless once the first passkey is registered.
        tracing::warn!(
            "FIRST-RUN SETUP: no passkey is enrolled. Open {} and enter setup code {code} to enroll \
             the first passkey. This code is logged once and expires when a passkey is registered.",
            config.origin.as_str()
        );
    }

    let app = build_router(Arc::new(service), auth, &config.origin);
    let listener = TcpListener::bind(config.bind).await?;
    tracing::info!(
        addr = %config.bind,
        origin = config.origin.as_str(),
        version = env!("CARGO_PKG_VERSION"),
        "listening"
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    tracing::info!("shut down cleanly");
    Ok(())
}

/// Resolves on SIGINT or SIGTERM (Docker stop).
async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %err, "cannot listen for ctrl-c");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(err) => {
                tracing::error!(error = %err, "cannot listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => tracing::info!("received ctrl-c"),
        () = terminate => tracing::info!("received SIGTERM"),
    }
}
