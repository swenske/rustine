//! The game's log: on the console, and in its file
//! (`rustine_game::logfile`), as the Bevy game had it. On Android, whose
//! programs have no console, in the system's log (logcat) instead.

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
    #[cfg(not(target_os = "android"))]
    let console = tracing_subscriber::fmt::layer().boxed();
    #[cfg(target_os = "android")]
    let console = {
        use tracing_logcat::{LogcatMakeWriter, LogcatTag};
        // Logcat says the time and the level of each line itself.
        let format = tracing_subscriber::fmt::format()
            .with_level(false)
            .without_time();
        LogcatMakeWriter::new(LogcatTag::Fixed("rustine".to_string()))
            .ok()
            .map(|writer| {
                tracing_subscriber::fmt::layer()
                    .event_format(format)
                    .with_ansi(false)
                    .with_writer(writer)
                    .boxed()
            })
    };
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(quiet)
        .with(console)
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
