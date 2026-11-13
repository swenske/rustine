//! Rustine, the game.

// No console window behind the game on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Bevy systems take many parameters and filtered queries by design.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

mod config;
mod daylight;
mod devices;
mod dlss;
mod geometry;
mod i18n;
mod icon;
mod life;
mod logfile;
mod night;
mod presence;
mod raytracing;
mod recorder;
mod ride;
mod rider;
mod route;
mod scene;
mod screenshot;
mod shared_routes;
mod traffic;
mod trainer;
mod ui;
mod update;
mod video;
mod weather;

use rustine_game::{api, clock, environment, velodrome};

use std::path::PathBuf;

use bevy::log::LogPlugin;
use bevy::prelude::*;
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
    /// Save this many frames in a row rather than one, as FILE-000.png,
    /// FILE-001.png and so on: in a scene that stands still, what changes
    /// from a frame to the next is what flickers.
    #[arg(long, default_value_t = 1, hide = true)]
    pub screenshots: u32,
    /// With --screenshots, this many seconds between them rather than
    /// frames in a row: what wavers over a while rather than from a frame
    /// to the next.
    #[arg(long, default_value_t = 0.0, hide = true)]
    pub screenshots_every: f32,
    /// Lighter graphics: the picture with nothing added (no ambient
    /// occlusion, depth of field, light shafts nor TAA).
    #[arg(long)]
    pub low: bool,
    /// Window size, as WIDTHxHEIGHT. Without it: what the video settings
    /// say (at first 1600x900, or less on a screen too small for that).
    #[arg(long)]
    pub size: Option<String>,
    /// Ride this route rather than the velodrome (with `--demo`): a file,
    /// or the name of one of the routes directory.
    #[arg(long)]
    pub route: Option<PathBuf>,
    /// Start the ride this many kilometres into the route.
    #[arg(long, default_value_t = 0.0, hide = true)]
    pub at: f64,
    /// The hour a ride starts at, whatever the settings say and without
    /// changing them: to look at the world then.
    #[arg(long, hide = true)]
    pub hour: Option<f32>,
    /// The hour stays where it starts in this run's rides, whatever the
    /// settings say: the sun holds still, to tell what its moving does to
    /// the picture.
    #[arg(long, hide = true)]
    pub hold_hour: bool,
    /// The weather of this run's rides, the same way.
    #[arg(long, hide = true, value_enum)]
    pub weather: Option<config::WeatherChoice>,
    /// Look at the ride from high above: to see the country a route
    /// crosses.
    #[arg(long, hide = true)]
    pub high: bool,
    /// Trace rays in this run, whatever the settings say and without
    /// changing them: to try it, or to capture it.
    #[arg(long, hide = true)]
    pub ray_tracing: bool,
    /// And no rays in this run, where the settings have them: to look at
    /// each way of making the picture on one machine.
    #[arg(long, hide = true, conflicts_with = "ray_tracing")]
    pub no_ray_tracing: bool,
    /// DLSS Super Resolution in this run (`auto`, `quality`, `balanced`,
    /// `performance`, `ultra_performance`, `dlaa`), the same way.
    #[arg(long, hide = true)]
    pub dlss: Option<String>,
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
    /// `settings-new` (before Strava is linked), `video` (the video
    /// settings, without an account), `trainer` (the trainer's, the same)
    /// or `settings-video`; `ride` starts a ride as
    /// soon as the menu is reached, `latest` opens the latest ride,
    /// `connections` the account's settings. Development builds only.
    #[cfg(debug_assertions)]
    #[arg(long, hide = true)]
    pub preview: Option<String>,
}

impl Args {
    /// The video settings of this run: those that are kept, but for what
    /// the command line says of DLSS.
    pub fn video(&self, kept: &config::Video) -> config::Video {
        let mut video = *kept;
        if let Some(mode) = &self.dlss {
            // A name this build does not know is "off".
            video.dlss =
                serde_json::from_value(serde_json::Value::String(mode.clone())).unwrap_or_default();
        }
        video
    }
}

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
    let crashed = logfile::LastRunCrashed(logfile::start());
    // The window opens as the settings have it. So does the renderer:
    // rays are traced from the start or not at all, and not in the light
    // mode, which is everything they are not.
    let mut settings = config::Config::load();
    let window = video::first_window(&args, &settings.video);
    let light_mode = args.low || settings.low_graphics;
    // Asked for on the command line, rays and DLSS are this run's
    // business only: no mark, and the settings are left as they are.
    let tried = if args.ray_tracing || args.no_ray_tracing || args.dlss.is_some() {
        let video = args.video(&settings.video);
        raytracing::decided(
            (args.ray_tracing || video.ray_tracing) && !args.no_ray_tracing,
            dlss::BUILT_IN && video.dlss != config::DlssMode::Off,
            light_mode,
            false,
        )
    } else {
        raytracing::decide(&mut settings, light_mode)
    };
    let engine = DefaultPlugins
        .set(WindowPlugin {
            primary_window: Some(window),
            ..default()
        })
        .set(LogPlugin {
            custom_layer: logfile::layer,
            ..default()
        });
    App::new()
        .insert_resource(args)
        .insert_resource(crashed)
        .add_plugins(dlss::DlssSupportPlugin { asked: tried.dlss })
        .add_plugins(dlss::engine(engine, tried.dlss))
        .add_plugins(raytracing::RayTracingPlugin(tried))
        .add_plugins(EguiPlugin::default())
        .init_state::<Screen>()
        .add_plugins((
            (
                scene::ScenePlugin,
                daylight::DaylightPlugin,
                weather::WeatherPlugin,
                night::NightPlugin,
            ),
            ui::UiPlugin,
            devices::DevicesPlugin,
            ride::RidePlugin,
            presence::PresencePlugin,
            life::LifePlugin,
            traffic::TrafficPlugin,
            trainer::TrainerPlugin,
            recorder::RecorderPlugin,
            (route::RoutePlugin, shared_routes::SharedRoutesPlugin),
            screenshot::ScreenshotPlugin,
            icon::IconPlugin,
            update::UpdatePlugin,
            video::VideoPlugin,
        ))
        .add_systems(Startup, say_hello)
        .run();
}
