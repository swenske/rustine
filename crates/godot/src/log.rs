//! The game's log: on the console, and in its file
//! (`rustine_game::logfile`), as the Bevy game had it.

use rustine_game::logfile::{self, LogWriter};
use tracing::info;
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer};

/// Starts the log, once; says whether the previous run ended in a panic.
pub fn start() -> bool {
    let crashed = logfile::start();
    let file = logfile::is_open().then(|| {
        tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_writer(|| LogWriter)
            .boxed()
    });
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    // What no `RUST_LOG` lets a dependency say: the secrets it carries.
    let quiet = Targets::new()
        .with_default(LevelFilter::TRACE)
        .with_targets(logfile::QUIET.iter().copied());
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(quiet)
        .with(tracing_subscriber::fmt::layer())
        .with(file)
        .try_init();
    info!(
        "Rustine {} ({}, {})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    crashed
}
