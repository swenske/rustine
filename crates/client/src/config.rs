//! What the game remembers between runs: the server and the session.
//! Stored as JSON in the user's configuration directory
//! (`%APPDATA%\Rustine\config` on Windows, `~/.config/rustine` on Linux).

use std::path::PathBuf;

use anyhow::{Context, Result};
use bevy::prelude::Resource;
use directories::ProjectDirs;
use rustine_net::appearance::Appearance;
use serde::{Deserialize, Serialize};

/// What the routes of a country are sorted by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortBy {
    #[default]
    Name,
    Distance,
    Climb,
}

/// The order of the list of routes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteSort {
    pub by: SortBy,
    /// From the longest, the steepest or the last name down.
    #[serde(default)]
    pub descending: bool,
}

/// How the game is shown: the window, and what the picture is made with.
/// What a file does not say is as a first start has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Video {
    /// The whole screen, without a border.
    pub fullscreen: bool,
    /// The window's size when it is not the whole screen; none is the
    /// game's own choice for the screen it is on.
    pub size: Option<(u32, u32)>,
    /// Frames wait for the screen: no tearing, and no more frames than
    /// the screen shows.
    pub vsync: bool,
    /// What is out of focus blurs as through a lens.
    pub bokeh: bool,
    /// Corners and creases are a little darker.
    pub ambient_occlusion: bool,
    /// The sun draws shafts through the haze, between the trees. Costly.
    pub light_shafts: bool,
    /// Shadows drawn finer.
    pub fine_shadows: bool,
    /// Light worked out by tracing rays, on a graphics card that can:
    /// experimental, and from the next start.
    pub ray_tracing: bool,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            fullscreen: false,
            size: None,
            vsync: true,
            bokeh: true,
            ambient_occlusion: true,
            light_shafts: true,
            fine_shadows: true,
            ray_tracing: false,
        }
    }
}

#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// Session token of the logged-in user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// The server's short name, as in `lea@rustine`, when it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    /// Lighter graphics, for modest computers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub low_graphics: bool,
    /// The rider's colours: the account's when logged in, kept here so
    /// that the rider looks the same before the server answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<Appearance>,
    /// The cyclist's weight, kg: what the physics moves, with the bike.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_kg: Option<f32>,
    /// The language chosen in the menus (`fr`, `en`, `de`); without one,
    /// the computer's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The order the list of routes was left in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routes_sort: Option<RouteSort>,
    /// The window and the picture.
    #[serde(default)]
    pub video: Video,
}

fn path() -> Option<PathBuf> {
    ProjectDirs::from("", "", "Rustine").map(|dirs| dirs.config_dir().join("config.json"))
}

impl Config {
    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let path = path().context("no configuration directory")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("cannot write {}", path.display()))
    }
}
