//! What the game is told on its command line.

use std::path::PathBuf;

use clap::Parser;

use crate::config::{Video, WeatherChoice};

#[derive(Parser, Clone, Debug)]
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
    pub weather: Option<WeatherChoice>,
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
    pub fn video(&self, kept: &Video) -> Video {
        let mut video = *kept;
        if let Some(mode) = &self.dlss {
            // A name this build does not know is "off".
            video.dlss =
                serde_json::from_value(serde_json::Value::String(mode.clone())).unwrap_or_default();
        }
        video
    }
}
