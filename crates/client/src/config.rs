//! What the game remembers between runs: the server and the session.
//! Stored as JSON in the user's configuration directory
//! (`%APPDATA%\Rustine\config` on Windows, `~/.config/rustine` on Linux).

use std::path::PathBuf;

use anyhow::{Context, Result};
use bevy::prelude::Resource;
use directories::ProjectDirs;
use rustine_net::appearance::Appearance;
use serde::{Deserialize, Serialize};

use crate::update::Attempt;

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
    /// The update tried last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_attempt: Option<Attempt>,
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
