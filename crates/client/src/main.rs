//! Rustine, the game.

// No console window behind the game on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Bevy systems take many parameters and filtered queries by design.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

mod api;
mod config;
mod devices;
mod environment;
mod geometry;
mod ride;
mod rider;
mod scene;
mod screenshot;
mod ui;
mod velodrome;

use std::path::PathBuf;

use bevy::prelude::*;
use bevy::window::WindowResolution;
use bevy_egui::EguiPlugin;
use clap::Parser;

#[derive(Parser, Resource, Clone, Debug)]
#[command(name = "rustine", version, about)]
pub struct Args {
    /// Server to connect to (remembered for next time).
    #[arg(long)]
    pub server: Option<String>,
    /// Ride the velodrome straight away, without a server; power is
    /// simulated when no trainer is connected.
    #[arg(long)]
    pub demo: bool,
    /// Simulated power in demo mode, watts.
    #[arg(long, default_value_t = 230.0)]
    pub demo_power: f32,
    /// Simulate power even with a trainer connected, e.g. to try the
    /// controllers without pedalling.
    #[arg(long)]
    pub simulate_power: bool,
    /// Do not use Bluetooth.
    #[arg(long)]
    pub no_bluetooth: bool,
    /// Bluetooth adapter to use, by index.
    #[arg(long, default_value_t = 0)]
    pub adapter: usize,
    /// Save a screenshot to this file, then quit.
    #[arg(long)]
    pub screenshot: Option<PathBuf>,
    /// Seconds to wait before the screenshot.
    #[arg(long, default_value_t = 8.0)]
    pub screenshot_after: f32,
    /// Lighter graphics: no ambient occlusion, depth of field nor TAA.
    #[arg(long)]
    pub low: bool,
    /// Window size, as WIDTHxHEIGHT.
    #[arg(long, default_value = "1600x900")]
    pub size: String,
}

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Screen {
    #[default]
    Connect,
    Setup,
    Login,
    Menu,
    Ride,
}

fn parse_size(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.split_once(['x', 'X'])?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

fn main() {
    let args = Args::parse();
    let (width, height) = parse_size(&args.size).unwrap_or((1600, 900));
    App::new()
        .insert_resource(args)
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Rustine".to_string(),
                resolution: WindowResolution::new(width, height),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .init_state::<Screen>()
        .add_plugins((
            scene::ScenePlugin,
            ui::UiPlugin,
            devices::DevicesPlugin,
            ride::RidePlugin,
            screenshot::ScreenshotPlugin,
        ))
        .run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_sizes() {
        assert_eq!(parse_size("1600x900"), Some((1600, 900)));
        assert_eq!(parse_size("1280X720"), Some((1280, 720)));
        assert_eq!(parse_size("big"), None);
    }
}
