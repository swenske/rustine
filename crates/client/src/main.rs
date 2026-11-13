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

use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy_egui::EguiPlugin;
use clap::Parser;
/// What the game was told on its command line
/// (`rustine_game::args::Args`).
#[derive(Resource, Clone, Debug, Deref)]
pub struct Args(pub rustine_game::args::Args);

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
    let args = Args(rustine_game::args::Args::parse());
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
