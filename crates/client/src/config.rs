//! What the game remembers between runs (`rustine_game::config`), as Bevy
//! keeps it.

use bevy::prelude::*;

pub use rustine_game::config::*;

/// The game's configuration, as a resource.
#[derive(Resource, Debug, Clone, Default, PartialEq, Deref, DerefMut)]
pub struct Config(pub rustine_game::config::Config);

impl Config {
    /// What was remembered, or what a first start has.
    pub fn load() -> Self {
        Self(rustine_game::config::Config::load())
    }
}
