//! What the game remembers between runs: the server and the session.
//! Stored as JSON in the user's configuration directory
//! (`%APPDATA%\Rustine\config` on Windows, `~/.config/rustine` on Linux).

use std::path::PathBuf;

use anyhow::{Context, Result};
use rustine_net::appearance::Appearance;
use serde::{Deserialize, Serialize};

use crate::gpu::{DriverChoice, GpuId};
use crate::season::Season;

/// The weight assumed until the cyclist gives theirs, kg.
pub const DEFAULT_WEIGHT_KG: f32 = 75.0;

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

/// How the edges of what is drawn are smoothed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AntiAliasing {
    /// On the finished picture (FXAA): cheap, a little blurred.
    Fxaa,
    /// Four samples a pixel (MSAA): sharp, and without the corners
    /// darkened, which it does not go with.
    Multisample,
    None,
    /// On the finished picture, by the shapes of its edges (SMAA): sharper
    /// than FXAA, cheaper than MSAA on a processor's graphics.
    Smaa,
    /// Over the frames (TAA): the smoothest, and what the soft shadows
    /// are made for. Also what a file says that names a way this build
    /// does not know (which serde wants last).
    #[default]
    #[serde(other)]
    Temporal,
}

impl AntiAliasing {
    pub const ALL: [Self; 5] = [
        Self::Temporal,
        Self::Smaa,
        Self::Fxaa,
        Self::Multisample,
        Self::None,
    ];
}

/// How the game is shown: the window, and what the picture is made with.
/// What a file does not say is as a first start has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Video {
    /// The whole screen, without a border: what a first start has.
    pub fullscreen: bool,
    /// The whole screen was given once to this file's player, whatever
    /// the file said before (games up to 0.31 opened a window). Unlike
    /// the other settings, a file that does not say it is not a first
    /// start's: it is a file of before, whose player is given the whole
    /// screen once ([`Config::read`]); their choice holds afterwards.
    #[serde(default)]
    pub whole_screen_given: bool,
    /// The window's size when it is not the whole screen; none is the
    /// game's own choice for the screen it is on.
    pub size: Option<(u32, u32)>,
    /// Frames wait for the screen: no tearing, and no more frames than
    /// the screen shows.
    pub vsync: bool,
    /// The picture handed to the screen in its high dynamic range, where
    /// the screen shows it and the game draws with what can (on Windows,
    /// Direct3D 12): asked for only there (`window::Display::hdr_wanted`).
    /// The window's affair, as the vertical sync is: not part of the
    /// picture's settings, and the light mode keeps it.
    pub hdr: bool,
    pub anti_aliasing: AntiAliasing,
    /// How many of the window's pixels the world is drawn with, percent
    /// across ([`RENDER_SCALES`]): under 100, the picture made larger by
    /// AMD's FSR (its second, with the temporal smoothing).
    pub render_scale: u8,
    /// Lamps and bright spots glow.
    pub bloom: bool,
    /// The picture sharpened after it is smoothed: by FSR, so with the
    /// temporal smoothing or a render scale under 100.
    pub sharpening: bool,
    /// What is out of focus blurs as through a lens.
    pub bokeh: bool,
    /// Corners and creases are a little darker.
    pub ambient_occlusion: bool,
    /// The sun draws shafts through the haze, between the trees. Costly.
    pub light_shafts: bool,
    /// The water mirrors what the screen shows around it (its banks, a
    /// bridge, a boat), not only the sky. Costly.
    pub reflections: bool,
    /// The rain and the snow as drops and flakes of their own: they stop
    /// on what is over them and the rain splashes. Costly while it rains.
    pub falling: bool,
    /// The trees, the flowers and the ferns sway in the wind.
    pub wind: bool,
    /// What walls, roofs and roads are made of shows: stones, bricks,
    /// tiles, gravel.
    pub materials: bool,
    /// Shadows drawn finer.
    pub fine_shadows: bool,
    /// The frames drawn a second, in a corner, with the graphics card
    /// that draws them.
    pub fps: bool,
    /// Under them, smaller, the technical details (`details.rs`).
    pub details: bool,
    /// The graphics card the game draws with; none is Godot's choice, a
    /// dedicated card first (`gpu.rs`).
    pub gpu: Option<GpuId>,
    /// The screen the game opens on, where the computer has several;
    /// none is the system's choice, its main one (`window.rs`).
    pub monitor: Option<crate::window::Monitor>,
    /// What the game draws with, where the system has more than one way
    /// (on Windows, Vulkan or Direct3D 12): the game's own unless a
    /// player says, from the next start (`gpu.rs`).
    pub driver: DriverChoice,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            fullscreen: true,
            whole_screen_given: true,
            size: None,
            vsync: true,
            hdr: false,
            anti_aliasing: AntiAliasing::Temporal,
            render_scale: 100,
            bloom: true,
            sharpening: false,
            bokeh: true,
            ambient_occlusion: true,
            light_shafts: true,
            reflections: true,
            falling: true,
            wind: true,
            materials: true,
            fine_shadows: true,
            fps: false,
            details: false,
            gpu: None,
            monitor: None,
            driver: DriverChoice::Auto,
        }
    }
}

/// The render scales offered, percent.
pub const RENDER_SCALES: [u8; 5] = [100, 85, 75, 67, 50];

/// The weather a ride has: changing, or held to one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum WeatherChoice {
    Fine,
    Hazy,
    Overcast,
    Fog,
    Rain,
    Snow,
    /// Drawn at the start of a ride, and changing now and then. Also what
    /// a file says that names a weather this build does not know (which
    /// serde wants last).
    #[default]
    #[serde(other)]
    Changing,
}

impl WeatherChoice {
    pub const ALL: [Self; 7] = [
        Self::Changing,
        Self::Fine,
        Self::Hazy,
        Self::Overcast,
        Self::Fog,
        Self::Rain,
        Self::Snow,
    ];
}

/// The season of the world: the computer's date's, or one held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum SeasonChoice {
    Spring,
    Summer,
    Autumn,
    Winter,
    /// The season of the date. Also what a file says that names a season
    /// this build does not know (which serde wants last).
    #[default]
    #[serde(other)]
    Today,
}

impl SeasonChoice {
    pub const ALL: [Self; 5] = [
        Self::Today,
        Self::Spring,
        Self::Summer,
        Self::Autumn,
        Self::Winter,
    ];

    /// The season it means, today.
    pub fn season(self) -> Season {
        match self {
            Self::Spring => Season::Spring,
            Self::Summer => Season::Summer,
            Self::Autumn => Season::Autumn,
            Self::Winter => Season::Winter,
            Self::Today => Season::today(),
        }
    }
}

/// The hour and the weather of the world, kept on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ambiance {
    /// The hour a ride starts at, 0 to 24: late in the afternoon at
    /// first, as the game always was.
    pub start_hour: f32,
    /// The hour goes by during a ride: a day in two hours.
    pub time_passes: bool,
    /// A route that has an hour of its own starts at it (Lumenstadt at
    /// night); else at `start_hour`.
    pub route_hour: bool,
    pub weather: WeatherChoice,
    pub season: SeasonChoice,
}

impl Default for Ambiance {
    fn default() -> Self {
        Self {
            start_hour: 17.0,
            time_passes: true,
            route_hour: true,
            weather: WeatherChoice::Changing,
            season: SeasonChoice::Today,
        }
    }
}

/// What the game does with the trainer, kept on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trainer {
    /// The trainer's resistance follows the road (and, on a trainer that
    /// speaks Zwift's protocol, the virtual gear): on at first, as in
    /// Zwift; unticked, nothing is written to the trainer, and never in a
    /// demo nor with simulated power (`trainer::wish`).
    pub resistance: bool,
    /// How much of the road's grade the trainer makes felt, percent: as
    /// in Zwift, half at first.
    pub difficulty_pct: u8,
    /// Pushing the Zwift Ride's paddles in (or Space) brakes: on at first;
    /// off, they do nothing. Only with the virtual gears
    /// ([`Trainer::brakes_on`]): the box is greyed without them, and
    /// keeps what it says for when they come back.
    pub brakes: bool,
    /// The rider rides with Zwift's controllers, and with a heart rate
    /// monitor: ticked at first; unticked, one that is not there is not
    /// missed (the sign of the devices says nothing of it), and one that
    /// is there is used all the same.
    pub controllers: bool,
    pub heart: bool,
    /// The devices on trial, not yet tried on a bike (exercise bikes
    /// driven by resistance levels, a power estimated where a trainer
    /// measures none): unticked at first, and the game then does exactly
    /// what it did before them. Followed from the next start
    /// (`rustine_hub::feed::Options::trials`). FE-C trainers over
    /// Bluetooth were on it up to 0.84: read and driven since, ticked or
    /// not.
    pub trials: bool,
    /// A trainer that speaks Zwift's protocol is driven with it, its
    /// virtual gears shifted with the controllers or the keyboard; not,
    /// with FTMS, the gears shifted on the bike. None: as the rider says
    /// they ride with Zwift's controllers ([`Trainer::virtual_gears`]):
    /// Zwift too shifts virtually only with one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub virtual_gears: Option<bool>,
    /// How long the trainer takes to change, milliseconds: the grade it
    /// is asked is the road's that far ahead at the rider's speed
    /// (`trainer::ahead_m`), measured on its page (`latency.rs`) or set
    /// by hand. None at first: the road under the rider, as before.
    pub anticipation_ms: u16,
}

impl Trainer {
    /// Whether a trainer that speaks Zwift's protocol is driven with it.
    pub fn virtual_gears(&self) -> bool {
        self.virtual_gears.unwrap_or(self.controllers)
    }

    /// Whether the paddles (or Space) brake: ticked, with the virtual
    /// gears (the owner's wish of 2026-11-29).
    pub fn brakes_on(&self) -> bool {
        self.brakes && self.virtual_gears()
    }
}

impl Default for Trainer {
    fn default() -> Self {
        Self {
            resistance: true,
            difficulty_pct: 50,
            brakes: true,
            controllers: true,
            heart: true,
            trials: false,
            virtual_gears: None,
            anticipation_ms: 0,
        }
    }
}

/// What the window's cross does, and whether the game starts with the
/// computer, kept on this computer (`tray.rs`, `autostart.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tray {
    /// The cross puts the game in the notification area, where it has an
    /// icon there: at first; else it ends the game.
    pub on_close: bool,
    /// The game starts with the computer, in the notification area: not
    /// at first.
    pub at_login: bool,
    /// While it waits there, it tells the player what happens (`away.rs`):
    /// at first.
    pub notify: bool,
    /// The player was told, once, that the game stays there when its
    /// window closes.
    pub told: bool,
}

impl Default for Tray {
    fn default() -> Self {
        Self {
            on_close: true,
            at_login: false,
            notify: true,
            told: false,
        }
    }
}

/// What the game sounds like (`sound.rs`), kept on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    /// Sounds at all: on at first; off, nothing is heard.
    pub on: bool,
    /// How loud, percent: everything, then the bike (the wind, the tyres,
    /// the freewheel, the chain) and the world (the rain, the thunder,
    /// the air) within it.
    pub volume_pct: u8,
    pub bike_pct: u8,
    pub world_pct: u8,
    /// The beeps of a session, within it all.
    pub cues_pct: u8,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            on: true,
            volume_pct: 80,
            bike_pct: 100,
            world_pct: 100,
            cues_pct: 80,
        }
    }
}

impl Sound {
    /// How loud the mix is to be: nothing when off; the whole by the
    /// square of its share, as ears hear a slider.
    pub fn levels(self) -> crate::sound::Levels {
        if !self.on {
            return crate::sound::Levels::OFF;
        }
        let share = |pct: u8| f32::from(pct.min(100)) / 100.0;
        crate::sound::Levels {
            general: share(self.volume_pct).powi(2),
            bike: share(self.bike_pct),
            world: share(self.world_pct),
            cues: share(self.cues_pct),
        }
    }
}

/// A warm-up on the velodrome before a route, kept on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WarmUp {
    /// A route is ridden after a few laps of the track: off at first.
    pub on: bool,
    /// How many.
    pub laps: u32,
    /// The laps kept as a ride of their own, beside the route's: off at
    /// first.
    pub keep: bool,
}

impl WarmUp {
    /// The laps one may ask for.
    pub const LAPS: (u32, u32) = (1, 20);

    /// The laps asked for, within those one may ask for.
    pub fn laps(self) -> u32 {
        self.laps.clamp(Self::LAPS.0, Self::LAPS.1)
    }
}

impl Default for WarmUp {
    fn default() -> Self {
        Self {
            on: false,
            laps: 4,
            keep: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// Session token of the logged-in user: kept with the other secrets
    /// (`crate::secrets`), never written here; read from a file an older
    /// game wrote, and moved there.
    #[serde(default, skip_serializing)]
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
    /// The rider's FTP and highest heart rate, as their account last said:
    /// what the HUD's zones are made of, offline too (`zones.rs`).
    #[serde(default, skip_serializing_if = "crate::zones::Zones::is_empty")]
    pub zones: crate::zones::Zones,
    /// The training plan the rider follows, as their account last said
    /// (`menus/training.rs`): shown offline too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub training: Option<rustine_net::training::Training>,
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
    /// The trainer's resistance.
    #[serde(default)]
    pub trainer: Trainer,
    /// The hour and the weather.
    #[serde(default)]
    pub ambiance: Ambiance,
    /// The warm-up before a route.
    #[serde(default)]
    pub warm_up: WarmUp,
    /// The sound.
    #[serde(default)]
    pub sound: Sound,
    /// The notification area, and the start with the computer.
    #[serde(default)]
    pub tray: Tray,
    /// The HUD: what it shows, where and how (`hud_layout.rs`), and the
    /// camera chosen from the icons' menu.
    #[serde(default)]
    pub hud: crate::hud_layout::Layout,
    /// Who rides a route with the player, for them alone (`company.rs`).
    #[serde(default, skip_serializing_if = "Company::is_empty")]
    pub company: Company,
    /// When the latest achievement the player saw was reached
    /// (`menus/achievements.rs`): those reached since carry a red dot.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub achievements_seen: i64,
    /// What the player has seen of what is new (`news.rs`). Absent, a
    /// file of an older game: nothing seen, what came since is new; a
    /// first start has seen everything (`Config::first_start`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seen_news: Vec<String>,
    /// The devices whose verdict was told (`compat::Verdict::key`: a kind,
    /// a maker, a model, a firmware): not again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub devices_told: Vec<String>,
    /// A first start's way round what matters is still to be offered
    /// (`menus/welcome.rs`): only a first start says so
    /// (`Config::first_start`), never a file of an older game.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub welcome: bool,
    /// What this computer has now of what not every computer has
    /// (`news::Here`): what is new only where it is. Never in the file.
    #[serde(skip)]
    pub here: crate::news::Here,
    /// This computer, as what the game tells names it (`telemetry.rs`):
    /// 16 hexadecimal digits drawn once, nothing of the machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    /// What a newer game wrote here, and this one does not know: kept as
    /// it was when this one writes the file.
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// Who rides a route with the player (`company.rs`): the pacers chosen,
/// on every route, and the ghosts, each on its own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Company {
    /// The pacers, their power a kilo in tenths of a watt
    /// (`company::PACERS`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pacers: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ghosts: Vec<GhostPick>,
    /// The server's virtual riders left out (`presence.rs`): they ride
    /// with the player unless they said no.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_virtual_riders: bool,
}

impl Company {
    pub fn is_empty(&self) -> bool {
        self.pacers.is_empty() && self.ghosts.is_empty()
    }

    /// Whether the server's virtual riders ride with the player.
    pub fn virtual_riders(&self) -> bool {
        !self.no_virtual_riders
    }

    /// Chooses the pacer of `tenths` of a watt a kilo, or leaves it.
    pub fn toggle_pacer(&mut self, tenths: u8) {
        if let Some(k) = self.pacers.iter().position(|t| *t == tenths) {
            self.pacers.remove(k);
        } else if crate::company::PACERS.contains(&tenths) {
            self.pacers.push(tenths);
            self.pacers.sort_unstable();
        }
    }

    /// Chooses a ghost, or leaves it: one a rider a route.
    pub fn toggle_ghost(&mut self, pick: GhostPick) {
        let before = self.ghosts.len();
        self.ghosts.retain(|g| *g != pick);
        if self.ghosts.len() == before {
            self.ghosts
                .retain(|g| !(g.room == pick.room && g.rider == pick.rider));
            self.ghosts.push(pick);
        }
    }

    /// Whether this ghost is chosen.
    pub fn has_ghost(&self, room: &str, rider: &str, recent: bool) -> bool {
        self.ghosts
            .iter()
            .any(|g| g.room == room && g.rider == rider && g.recent == recent)
    }
}

/// A ghost chosen: a rider's best lap of a route (its room), over the last
/// 90 days or since the beginning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhostPick {
    pub room: String,
    pub rider: String,
    #[serde(default)]
    pub recent: bool,
}

fn path() -> Option<PathBuf> {
    // Tests never touch the computer's own configuration.
    if cfg!(test) {
        return None;
    }
    crate::folders::config().map(|dir| dir.join("config.json"))
}

impl Config {
    /// What this computer remembers; saved again when reading it changed
    /// something ([`Config::read`]).
    pub fn load() -> Self {
        let Some(text) = path().and_then(|p| std::fs::read_to_string(p).ok()) else {
            return Self::first_start();
        };
        let (config, changed) = Self::read(&text);
        if changed {
            let _ = config.save();
        }
        config
    }

    /// What a first start has: the defaults, nothing new, everything
    /// being so, and a way round what matters to be offered.
    pub fn first_start() -> Self {
        Self {
            seen_news: crate::news::all_seen(),
            welcome: true,
            ..Self::default()
        }
    }

    /// Reads a file, and says whether what it holds now differs from what
    /// it said: a file of before the whole screen was the game's (games
    /// up to 0.31) is given it, once. A file that cannot be read is a
    /// first start's.
    pub fn read(text: &str) -> (Self, bool) {
        let Ok(mut config) = serde_json::from_str::<Self>(text) else {
            return (Self::first_start(), false);
        };
        // Each element of the HUD has its place, those an older game
        // did not know too.
        config.hud = config.hud.settled();
        let given = !config.video.whole_screen_given;
        if given {
            config.video.fullscreen = true;
            config.video.whole_screen_given = true;
        }
        (config, given)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_newer_game_wrote_is_kept() {
        let text = r#"{"language":"fr","riding_buddy":{"name":"Rex"},"video":{"fps":true}}"#;
        let (config, _) = Config::read(text);
        assert_eq!(config.language.as_deref(), Some("fr"));
        assert!(config.video.fps);
        let written = serde_json::to_string(&config).unwrap();
        assert!(
            written.contains(r#""riding_buddy":{"name":"Rex"}"#),
            "{written}"
        );
        // And what this one knows is not said twice.
        assert_eq!(written.matches(r#""language""#).count(), 1);
    }

    #[test]
    fn a_file_from_before_the_video_settings_gets_a_first_starts() {
        let config: Config =
            serde_json::from_str(r#"{"language":"fr","low_graphics":true}"#).unwrap();
        assert_eq!(config.video, Video::default());
        assert!(config.low_graphics);
        // A first start: the whole screen, frames that wait for it.
        let video = Video::default();
        assert!(video.fullscreen && video.size.is_none() && video.vsync);
        assert_eq!(video.anti_aliasing, AntiAliasing::Temporal);
        // No frames counted in a corner, the card Godot takes, drawn
        // with what the game draws with by itself.
        assert!(!video.fps && video.gpu.is_none());
        assert_eq!(video.driver, DriverChoice::Auto);
        // On the screen the system opens the game on.
        assert!(video.monitor.is_none());
        // And the picture as every screen shows it.
        assert!(!video.hdr);
    }

    #[test]
    fn what_a_file_says_of_the_video_is_kept_and_the_rest_is_a_first_starts() {
        let config: Config = serde_json::from_str(
            r#"{"video":{"fullscreen":true,"size":[1920,1080],"anti_aliasing":"multisample","bokeh":false,"fps":true,"gpu":{"vendor":4098,"device":5390}}}"#,
        )
        .unwrap();
        let video = config.video;
        assert!(video.fullscreen && !video.bokeh && video.ambient_occlusion);
        assert!(video.fps);
        // What it knew nothing of (a game of before the reflections).
        assert!(video.reflections && video.falling && video.wind && video.materials);
        let amd = GpuId {
            vendor: 0x1002,
            device: 0x150e,
        };
        assert_eq!(video.gpu, Some(amd));
        assert_eq!(video.size, Some((1920, 1080)));
        assert_eq!(video.anti_aliasing, AntiAliasing::Multisample);
        // Nor of what to draw with: the game's own.
        assert_eq!(video.driver, DriverChoice::Auto);
        // It comes back as it was written.
        let again: Config = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert_eq!(again.video, video);
        // A choice of what to draw with is kept; one a newer game made,
        // of something this one does not know, is none, and the rest of
        // the file is read all the same.
        let chosen: Config = serde_json::from_str(
            r#"{"video":{"driver":"d3d12","fps":true,"monitor":{"index":0,"size":[1920,1200]}}}"#,
        )
        .unwrap();
        assert_eq!(chosen.video.driver, DriverChoice::Direct3d12);
        // And the screen chosen, where the file before said none.
        assert!(video.monitor.is_none());
        assert_eq!(
            chosen.video.monitor,
            Some(crate::window::Monitor {
                index: 0,
                size: (1920, 1200)
            })
        );
        let newer: Config =
            serde_json::from_str(r#"{"video":{"driver":"metal","fps":true}}"#).unwrap();
        assert_eq!(newer.video.driver, DriverChoice::Auto);
        assert!(newer.video.fps);
    }

    #[test]
    fn the_whole_screen_is_given_once_to_who_had_a_window() {
        // A file of 0.31, whose player kept the window of a first start
        // then: the whole screen, once, and the file is to be saved.
        let old = r#"{"token":"t","video":{"fullscreen":false,"size":[1920,1080],"bokeh":false}}"#;
        let (config, changed) = Config::read(old);
        assert!(changed);
        assert!(config.video.fullscreen && config.video.whole_screen_given);
        assert_eq!(config.video.size, Some((1920, 1080)));
        assert!(!config.video.bokeh);
        assert_eq!(config.token.as_deref(), Some("t"));
        // The player goes back to a window: that holds.
        let mut windowed = config.clone();
        windowed.video.fullscreen = false;
        let saved = serde_json::to_string(&windowed).unwrap();
        let (again, changed) = Config::read(&saved);
        assert!(!changed);
        assert!(!again.video.fullscreen);
        // All but the session, which goes with the other secrets.
        assert!(!saved.contains("token"));
        assert_eq!(again.token, None);
        assert_eq!(
            again,
            Config {
                token: None,
                ..windowed
            }
        );
        // A file without video settings: a first start's, the whole
        // screen, nothing to save for it.
        let (bare, changed) = Config::read(r#"{"language":"fr"}"#);
        assert!(!changed && bare.video.fullscreen);
        // A file that cannot be read: a first start.
        assert_eq!(Config::read("{"), (Config::first_start(), false));
    }

    #[test]
    fn the_warm_up_is_four_laps_and_asked_for() {
        let (config, _) = Config::read(r#"{"language":"fr"}"#);
        assert_eq!(config.warm_up, WarmUp::default());
        assert!(!config.warm_up.on);
        assert_eq!(config.warm_up.laps(), 4);
        let (config, _) = Config::read(r#"{"warm_up":{"on":true,"laps":99,"pace":"easy"}}"#);
        assert!(config.warm_up.on);
        assert_eq!(config.warm_up.laps(), 20);
        // Its laps are not kept as a ride of their own unless asked.
        assert!(!config.warm_up.keep && !WarmUp::default().keep);
        let (mut config, _) = Config::read(r#"{"warm_up":{"on":true,"laps":6,"keep":true}}"#);
        assert!(config.warm_up.keep && config.warm_up.laps() == 6);
        config.warm_up.keep = false;
        let again = Config::read(&serde_json::to_string(&config).unwrap()).0;
        assert_eq!(again.warm_up, config.warm_up);
    }

    #[test]
    fn rides_start_late_in_the_afternoon_and_the_time_passes() {
        let config: Config = serde_json::from_str(r#"{"language":"fr"}"#).unwrap();
        assert_eq!(config.ambiance, Ambiance::default());
        assert_eq!(config.ambiance.start_hour, 17.0);
        assert!(config.ambiance.route_hour);
        assert!(config.ambiance.time_passes);
        let config: Config =
            serde_json::from_str(r#"{"ambiance":{"start_hour":7.5,"rain":"often"}}"#).unwrap();
        assert_eq!(config.ambiance.start_hour, 7.5);
        assert!(config.ambiance.time_passes);
        assert_eq!(config.ambiance.weather, WeatherChoice::Changing);
        // A weather a newer game knows and this one does not: changing.
        let config: Config =
            serde_json::from_str(r#"{"token":"t","ambiance":{"weather":"hail"}}"#).unwrap();
        assert_eq!(config.ambiance.weather, WeatherChoice::Changing);
        assert_eq!(config.token.as_deref(), Some("t"));
    }

    #[test]
    fn the_trainer_follows_the_grade_at_half_from_the_first_start() {
        // A first start, or a file that says nothing of the trainer: the
        // grade, half of it.
        assert!(Config::default().trainer.resistance);
        let config: Config = serde_json::from_str(r#"{"language":"fr"}"#).unwrap();
        assert_eq!(config.trainer, Trainer::default());
        assert!(config.trainer.resistance);
        assert_eq!(config.trainer.difficulty_pct, 50);
        // What a file says is kept, the box unticked too, and what it
        // does not say is a first start's.
        let config: Config =
            serde_json::from_str(r#"{"trainer":{"resistance":false,"gears":"zwift"}}"#).unwrap();
        assert!(!config.trainer.resistance);
        assert_eq!(config.trainer.difficulty_pct, 50);
        let again: Config = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert_eq!(again.trainer, config.trainer);
        // The brakes are on, but where a file says they are not.
        assert!(config.trainer.brakes);
        let off: Config = serde_json::from_str(r#"{"trainer":{"brakes":false}}"#).unwrap();
        assert!(!off.trainer.brakes && off.trainer.resistance);
        // No anticipation, but where a file says it; a file of an older
        // game keeps the rest.
        assert_eq!(off.trainer.anticipation_ms, 0);
        let ahead: Config =
            serde_json::from_str(r#"{"trainer":{"anticipation_ms":1200,"difficulty_pct":70}}"#)
                .unwrap();
        assert_eq!(ahead.trainer.anticipation_ms, 1200);
        assert_eq!(ahead.trainer.difficulty_pct, 70);
    }

    #[test]
    fn the_brakes_go_with_the_virtual_gears() {
        let mut trainer = Trainer::default();
        assert!(trainer.brakes_on());
        // Without the virtual gears, said or as the controllers go, no
        // brakes; the box keeps what it says.
        trainer.virtual_gears = Some(false);
        assert!(!trainer.brakes_on() && trainer.brakes);
        trainer.virtual_gears = None;
        trainer.controllers = false;
        assert!(!trainer.brakes_on());
        trainer.virtual_gears = Some(true);
        assert!(trainer.brakes_on());
        trainer.brakes = false;
        assert!(!trainer.brakes_on());
    }

    #[test]
    fn a_file_from_before_the_seasons_has_the_date_s() {
        let config: Config =
            serde_json::from_str(r#"{"ambiance":{"start_hour":9.0,"weather":"rain"}}"#).unwrap();
        assert_eq!(config.ambiance.season, SeasonChoice::Today);
        assert_eq!(config.ambiance.start_hour, 9.0);
        assert_eq!(config.ambiance.weather, WeatherChoice::Rain);
        let held: Config =
            serde_json::from_str(r#"{"ambiance":{"season":"winter","weather":"snow"}}"#).unwrap();
        assert_eq!(held.ambiance.season.season(), Season::Winter);
        assert_eq!(held.ambiance.weather, WeatherChoice::Snow);
        // One a newer game knows and this one does not: the date's.
        let newer: Config = serde_json::from_str(r#"{"ambiance":{"season":"monsoon"}}"#).unwrap();
        assert_eq!(newer.ambiance.season, SeasonChoice::Today);
    }

    #[test]
    fn a_file_from_before_the_sound_has_a_first_starts() {
        let config: Config = serde_json::from_str(r#"{"trainer":{"brakes":false}}"#).unwrap();
        assert_eq!(config.sound, Sound::default());
        // The cross puts the game away; it does not start with the
        // computer.
        assert!(config.tray.on_close && !config.tray.at_login);
        assert!(config.tray.notify && !config.tray.told);
        assert!(config.sound.on && config.sound.levels().general > 0.5);
        let off: Config = serde_json::from_str(r#"{"sound":{"on":false}}"#).unwrap();
        assert_eq!(off.sound.levels(), crate::sound::Levels::OFF);
        assert_eq!(off.sound.world_pct, 100);
        let half: Config = serde_json::from_str(r#"{"sound":{"volume_pct":50}}"#).unwrap();
        assert_eq!(half.sound.levels().general, 0.25);
    }

    #[test]
    fn a_setting_from_a_newer_game_does_not_lose_the_file() {
        // A way of smoothing this build does not know, and a setting it
        // has never heard of: the session written beside them is kept.
        let config: Config = serde_json::from_str(
            r#"{"token":"t","video":{"anti_aliasing":"fsr4","upscaling":"quality","vsync":false}}"#,
        )
        .unwrap();
        assert_eq!(config.token.as_deref(), Some("t"));
        assert_eq!(config.video.anti_aliasing, AntiAliasing::Temporal);
        assert!(!config.video.vsync);
    }

    #[test]
    fn pacers_and_ghosts_are_chosen_and_left() {
        let mut company = Company::default();
        assert!(company.is_empty());
        company.toggle_pacer(30);
        company.toggle_pacer(15);
        company.toggle_pacer(17);
        assert_eq!(company.pacers, [15, 30], "one that does not exist is not");
        company.toggle_pacer(30);
        assert_eq!(company.pacers, [15]);
        // A ghost a rider a route: the other board's time replaces it.
        let pick = |rider: &str, recent| GhostPick {
            room: "r".into(),
            rider: rider.into(),
            recent,
        };
        company.toggle_ghost(pick("lea", true));
        company.toggle_ghost(pick("tom", false));
        company.toggle_ghost(pick("lea", false));
        assert!(company.has_ghost("r", "lea", false));
        assert!(!company.has_ghost("r", "lea", true));
        company.toggle_ghost(pick("lea", false));
        assert_eq!(company.ghosts, [pick("tom", false)]);
        // Kept, and read again; a file without any has none.
        let config = Config {
            company: company.clone(),
            ..Config::default()
        };
        let text = serde_json::to_string(&config).unwrap();
        assert_eq!(
            serde_json::from_str::<Config>(&text).unwrap().company,
            company
        );
        assert!(
            !serde_json::to_string(&Config::default())
                .unwrap()
                .contains("company")
        );
    }

    #[test]
    fn the_settings_of_a_game_that_traced_rays_are_read() {
        // What 0.26 kept of rays and DLSS, which this game has not: the
        // rest of the video settings, and of the file, holds.
        let (config, _) = Config::read(
            r#"{"token":"t","video":{"bokeh":false,"ray_tracing":true,"dlss":"quality","dlss_ray_reconstruction":true}}"#,
        );
        assert_eq!(config.token.as_deref(), Some("t"));
        assert!(!config.video.bokeh);
        assert_eq!(
            Video {
                bokeh: true,
                ..config.video
            },
            Video::default()
        );
    }
}
