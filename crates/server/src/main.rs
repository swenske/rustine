//! `rustine-server`: accounts today; rides with friends and federation
//! later.

mod api;
mod auth;
mod db;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Parser;
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(name = "rustine-server", version, about)]
struct Args {
    /// Address and port to listen on.
    #[arg(long, env = "RUSTINE_LISTEN", default_value = "0.0.0.0:7425")]
    listen: SocketAddr,
    /// Directory holding the database.
    #[arg(long, env = "RUSTINE_DATA", default_value = "data")]
    data: PathBuf,
    /// Name shown to players when they connect.
    #[arg(long, env = "RUSTINE_NAME", default_value = "Rustine")]
    name: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout()))
        .init();
    let args = Args::parse();

    std::fs::create_dir_all(&args.data)
        .with_context(|| format!("cannot create {}", args.data.display()))?;
    let conn = db::open(&args.data.join("rustine.db"))?;
    let purged = db::purge_expired_sessions(&conn)?;
    if purged > 0 {
        tracing::info!(purged, "expired sessions removed");
    }
    let setup = if db::has_admin(&conn)? {
        None
    } else {
        let code = auth::SetupCode::generate()?;
        announce(&code);
        Some(code)
    };

    let state = api::AppState::new(conn, setup, args.name, Duration::from_millis(500))?;
    let listener = tokio::net::TcpListener::bind(args.listen)
        .await
        .with_context(|| format!("cannot listen on {}", args.listen))?;
    tracing::info!(listen = %args.listen, version = env!("CARGO_PKG_VERSION"), "rustine-server ready");
    axum::serve(listener, api::router(state))
        .with_graceful_shutdown(shutdown())
        .await?;
    tracing::info!("stopped");
    Ok(())
}

fn announce(code: &auth::SetupCode) {
    let rule = "=".repeat(64);
    tracing::warn!("{rule}");
    tracing::warn!("No administrator yet. Setup code: {}", code.display());
    tracing::warn!("Enter it in the Rustine app to create the administrator account.");
    tracing::warn!("A new code is generated at each start until then.");
    tracing::warn!("{rule}");
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_port_is_the_shared_one() {
        let args = Args::parse_from(["rustine-server"]);
        assert_eq!(args.listen.port(), rustine_net::DEFAULT_PORT);
    }
}
