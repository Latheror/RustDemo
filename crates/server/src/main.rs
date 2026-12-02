#![forbid(unsafe_code)]

use std::{net::SocketAddr, time::Duration};

use clap::Parser;
use rustchat_server::{AppState, RateLimit, ServerConfig, serve};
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
    /// Disconnect a client when no frame is received for this many seconds.
    #[arg(long, env = "RUSTCHAT_HEARTBEAT_TIMEOUT_SECS", default_value_t = 60)]
    heartbeat_timeout_secs: u64,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let args = Args::parse();
    let listener = TcpListener::bind(args.bind).await?;
    let address = listener.local_addr()?;
    let state = AppState::new(ServerConfig {
        rate_limit: RateLimit {
            max_messages: args.rate_limit,
            window: Duration::from_secs(args.rate_window_secs),
        },
        heartbeat_timeout: Duration::from_secs(args.heartbeat_timeout_secs),
        ..ServerConfig::default()
    });

    tracing::info!(%address, "RustChat server is listening");
    serve(listener, state, async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "failed to listen for Ctrl+C");
        }
    })
    .await?;
    Ok(())
}
