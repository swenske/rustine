//! The game's log, in a file (`rustine_game::logfile`), fed by Bevy's
//! logger.

use bevy::log::BoxedLayer;
use bevy::log::tracing_subscriber::{self, Layer};
use bevy::prelude::*;

pub use rustine_game::logfile::*;

/// Whether the previous run ended in a panic.
#[derive(Resource, Clone, Copy, Default)]
pub struct LastRunCrashed(pub bool);

/// For Bevy's `LogPlugin`: everything logged also goes to the file.
pub fn layer(_app: &mut App) -> Option<BoxedLayer> {
    if !is_open() {
        return None;
    }
    Some(
        tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_writer(|| LogWriter)
            .boxed(),
    )
}
