#![forbid(unsafe_code)]

use std::{net::SocketAddr, time::Duration};

use clap::Parser;
use rustchat_server::{AppState, RateLimit, ServerConfig, database::Database, serve};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[derive(Debug, Parser)]
#[command(version, about = "RustChat server")]
struct Args {
    /// Address and port to bind.
    #[arg(long, env = "RUSTCHAT_BIND_ADDR", default_value = "127.0.0.1:3000")]
    bind: SocketAddr,
    /// Maximum messages accepted from a client during the rate-limit window.
    #[arg(long, env = "RUSTCHAT_RATE_LIMIT", default_value_t = 5)]
    rate_limit: usize,
    /// Rate-limit window in seconds.
    #[arg(long, env = "RUSTCHAT_RATE_WINDOW_SECS", default_value_t = 3)]
    rate_window_secs: u64,
    /// How often to send a WebSocket heartbeat ping.
    #[arg(long, env = "RUSTCHAT_HEARTBEAT_INTERVAL_SECS", default_value_t = 20)]
    heartbeat_interval_secs: u64,
    /// Minimum time between typing notifications from one client.
    #[arg(long, env = "RUSTCHAT_TYPING_INTERVAL_MS", default_value_t = 1000)]
    typing_interval_ms: u64,
    /// Disconnect a client when no frame is received for this many seconds.
    #[arg(long, env = "RUSTCHAT_HEARTBEAT_TIMEOUT_SECS", default_value_t = 60)]
    heartbeat_timeout_secs: u64,
    /// SQLite connection URL.
    #[arg(long, env = "DATABASE_URL", default_value = "sqlite://rustchat.db")]
    database_url: String,
    /// Remove messages older than this many days.
    #[arg(long, env = "RUSTCHAT_RETENTION_DAYS", default_value_t = 30)]
    retention_days: u32,
    /// Bearer token protecting admin endpoints and the dashboard.
    #[arg(long, env = "ADMIN_TOKEN")]
    admin_token: Option<String>,
    /// Apply migrations and exit without starting the listener.
    #[arg(long)]
    migrate_only: bool,
    /// Delete only the fixed rustchat-dev.db development database and exit.
    #[arg(long)]
    reset_development_db: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let args = Args::parse();
    anyhow::ensure!(
        !(args.migrate_only && args.reset_development_db),
        "choose either --migrate-only or --reset-development-db"
    );
    if args.reset_development_db {
        anyhow::ensure!(
            args.database_url == "sqlite://rustchat-dev.db",
            "--reset-development-db is restricted to sqlite://rustchat-dev.db"
        );
        reset_development_database()?;
        return Ok(());
    }

    let database = Database::connect(
        &args.database_url,
        Duration::from_secs(u64::from(args.retention_days) * 24 * 60 * 60),
    )
    .await?;
    if args.migrate_only {
        database.flush().await?;
        return Ok(());
    }

    let admin_token = args
        .admin_token
        .ok_or_else(|| anyhow::anyhow!("ADMIN_TOKEN is required to start the admin API"))?;
    anyhow::ensure!(
        admin_token.chars().count() >= 16,
        "ADMIN_TOKEN must contain at least 16 characters"
    );
    anyhow::ensure!(args.rate_limit > 0, "RUSTCHAT_RATE_LIMIT must be positive");
    anyhow::ensure!(
        args.rate_window_secs > 0,
        "RUSTCHAT_RATE_WINDOW_SECS must be positive"
    );
    anyhow::ensure!(
        args.heartbeat_interval_secs > 0,
        "RUSTCHAT_HEARTBEAT_INTERVAL_SECS must be positive"
    );
    anyhow::ensure!(
        args.typing_interval_ms > 0,
        "RUSTCHAT_TYPING_INTERVAL_MS must be positive"
    );
    anyhow::ensure!(
        args.heartbeat_timeout_secs > args.heartbeat_interval_secs,
        "heartbeat timeout must be greater than heartbeat interval"
    );
    let listener = TcpListener::bind(args.bind).await?;
    let address = listener.local_addr()?;
    let state = AppState::with_database_and_admin(
        ServerConfig {
            rate_limit: RateLimit {
                max_messages: args.rate_limit,
                window: Duration::from_secs(args.rate_window_secs),
            },
            heartbeat_timeout: Duration::from_secs(args.heartbeat_timeout_secs),
            heartbeat_interval: Duration::from_secs(args.heartbeat_interval_secs),
            typing_interval: Duration::from_millis(args.typing_interval_ms),
            ..ServerConfig::default()
        },
        database,
        admin_token,
    )
    .map_err(anyhow::Error::msg)?;

    tracing::info!(%address, "RustChat server is listening");
    serve(listener, state, shutdown_signal()).await?;
    Ok(())
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    result = tokio::signal::ctrl_c() => {
                        if let Err(error) = result {
                            tracing::error!(%error, "failed to listen for Ctrl+C");
                        }
                    }
                    _ = terminate.recv() => tracing::info!("received SIGTERM"),
                }
            }
            Err(error) => {
                tracing::error!(%error, "failed to register SIGTERM handler");
                if let Err(signal_error) = tokio::signal::ctrl_c().await {
                    tracing::error!(%signal_error, "failed to listen for Ctrl+C");
                }
            }
        }
    }
    #[cfg(not(unix))]
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::error!(%error, "failed to listen for Ctrl+C");
    }
}

fn reset_development_database() -> anyhow::Result<()> {
    for path in [
        "rustchat-dev.db",
        "rustchat-dev.db-shm",
        "rustchat-dev.db-wal",
    ] {
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}
