//! Rustine, the game.

// No console window behind the game on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Bevy systems take many parameters and filtered queries by design.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

mod api;
mod clock;
mod config;
mod devices;
mod environment;
mod geometry;
mod i18n;
mod icon;
mod life;
mod logfile;
mod presence;
mod recorder;
mod ride;
mod rider;
mod route;
mod scene;
mod screenshot;
mod traffic;
mod ui;
mod update;
mod velodrome;

use std::path::PathBuf;

use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::window::{Monitor, PrimaryMonitor, PrimaryWindow, WindowResolution};
use bevy_egui::EguiPlugin;
use clap::Parser;

#[derive(Parser, Resource, Clone, Debug)]
#[command(name = "rustine", version, about)]
pub struct Args {
    /// Server to connect to (remembered for next time).
    #[arg(long)]
    pub server: Option<String>,
    /// Ride straight away, without a server; power is simulated when no
    /// trainer is connected. On a computer that has routes, the game
    /// first asks where to ride, unless `--route` says it.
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
    /// Window size, as WIDTHxHEIGHT. Without it: 1600x900, or less on a
    /// screen too small for that.
    #[arg(long)]
    pub size: Option<String>,
    /// Ride this route rather than the velodrome (with `--demo`): a file,
    /// or the name of one of the routes directory.
    #[arg(long)]
    pub route: Option<PathBuf>,
    /// Start the ride this many kilometres into the route.
    #[arg(long, default_value_t = 0.0, hide = true)]
    pub at: f64,
    /// Look at the ride from high above: to see the country a route
    /// crosses.
    #[arg(long, hide = true)]
    pub high: bool,
    /// Do not look for a newer version at start.
    #[arg(long)]
    pub no_update: bool,
    /// Install a newer version and start again without asking: for a
    /// machine nobody sits at, and for the test of the update.
    #[arg(long, hide = true)]
    pub unattended_update: bool,
    /// Open on a screen that otherwise takes a server and an account in
    /// the right state to reach, to look at it: `update` (and
    /// `update-required`, `-download`, `-install`, `-ready`, `-failed`),
    /// `register`,
    /// `unverified`, `pending`, `directory`, `locker`, `routes`, `rides`
    /// (the menu of somebody who rode), `activity`, `settings` or
    /// `settings-new` (before Strava is linked); `ride` starts a ride as
    /// soon as the menu is reached, `latest` opens the latest ride,
    /// `connections` the account's settings. Development builds only.
    #[cfg(debug_assertions)]
    #[arg(long, hide = true)]
    pub preview: Option<String>,
}

const DEFAULT_SIZE: (u32, u32) = (1600, 900);
/// Share of the screen the default window may take.
const SCREEN_SHARE: f32 = 0.9;

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Screen {
    #[default]
    Connect,
    Setup,
    Login,
    /// Asking for an account.
    Register,
    /// Where an account that cannot log in yet stands.
    Account,
    Menu,
    /// Where to ride: the velodrome, or one of this computer's routes,
    /// country by country.
    Routes,
    /// The Vestiaire: the rider's colours and the cyclist's weight.
    Locker,
    /// One of the rider's rides, looked at closely.
    Activity,
    /// Where rides go on to: Strava, and what they say.
    Settings,
    Ride,
}

fn parse_size(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.split_once(['x', 'X'])?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// The largest size no bigger than `wanted` that fits in `available`, with
/// the same proportions.
fn fitted(wanted: (f32, f32), available: (f32, f32)) -> (f32, f32) {
    let k = (available.0 / wanted.0)
        .min(available.1 / wanted.1)
        .min(1.0);
    ((wanted.0 * k).floor(), (wanted.1 * k).floor())
}

/// Shrinks the default window on a screen too small for it, once the
/// screen is known. A size asked for with `--size` is left alone.
fn fit_window(
    args: Res<Args>,
    monitor: Query<&Monitor, With<PrimaryMonitor>>,
    mut window: Query<&mut Window, With<PrimaryWindow>>,
    mut done: Local<bool>,
) {
    if *done || args.size.is_some() {
        return;
    }
    let (Ok(monitor), Ok(mut window)) = (monitor.single(), window.single_mut()) else {
        return;
    };
    *done = true;
    let scale = monitor.scale_factor as f32;
    let available = (
        monitor.physical_width as f32 / scale * SCREEN_SHARE,
        monitor.physical_height as f32 / scale * SCREEN_SHARE,
    );
    let wanted = (window.width(), window.height());
    let size = fitted(wanted, available);
    if size != wanted {
        info!(
            "window {}x{} for a {}x{} screen",
            size.0, size.1, monitor.physical_width, monitor.physical_height
        );
        window.resolution.set(size.0, size.1);
    }
}

/// The first line of the log: which game this is.
fn say_hello() {
    info!(
        "Rustine {} ({}, {})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
}

fn main() {
    let args = Args::parse();
    let crashed = logfile::start();
    let (width, height) = args
        .size
        .as_deref()
        .and_then(parse_size)
        .unwrap_or(DEFAULT_SIZE);
    App::new()
        .insert_resource(args)
        .insert_resource(crashed)
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Rustine".to_string(),
                        resolution: WindowResolution::new(width, height),
                        ..default()
                    }),
                    ..default()
                })
                .set(LogPlugin {
                    custom_layer: logfile::layer,
                    ..default()
                }),
        )
        .add_plugins(EguiPlugin::default())
        .init_state::<Screen>()
        .add_plugins((
            scene::ScenePlugin,
            ui::UiPlugin,
            devices::DevicesPlugin,
            ride::RidePlugin,
            presence::PresencePlugin,
            life::LifePlugin,
            traffic::TrafficPlugin,
            recorder::RecorderPlugin,
            route::RoutePlugin,
            screenshot::ScreenshotPlugin,
            icon::IconPlugin,
            update::UpdatePlugin,
        ))
        .add_systems(Startup, say_hello)
        .add_systems(Update, fit_window)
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

    #[test]
    fn the_default_window_fits_small_screens() {
        // A full HD screen has room for it.
        assert_eq!(fitted((1600.0, 900.0), (1728.0, 972.0)), (1600.0, 900.0));
        // A smaller screen: smaller, same proportions.
        assert_eq!(fitted((1600.0, 900.0), (1280.0, 760.0)), (1280.0, 720.0));
        // A tall narrow screen is limited by its width.
        assert_eq!(fitted((1600.0, 900.0), (800.0, 2000.0)), (800.0, 450.0));
    }
}
