//! Paramètres, in several pages. "Sorties": where the player's rides go on
//! to (Strava, when the server has an application there), and whether
//! what goes says where the ride went; it takes an account. "Vidéo": the
//! window and what the picture is made with (`config::Video`), kept on
//! this computer and followed at once. "Home-trainer": whether its
//! resistance follows the road, how much of the grade it makes felt, and
//! whether the paddles brake (`config::Trainer`), and how far ahead it
//! is asked the road, which the page measures (`latency.rs`) at the
//! player's word. The last two are reached from the foot of every
//! menu, account or not. "Confidentialité": what the game may tell the
//! server (`privacy.rs`); it takes an account. "HUD": what the HUD
//! shows, where and how (`hud_layout.rs`), each element in one of three
//! looks and a size, dragged on a picture of the screen where it sticks
//! to the edges and the others, or pushed from one to the next by the
//! Ride's pad.
//!
//! Linking an account happens in the browser: the server is asked for the
//! way to Strava, which the shell opens, and the link is waited for.
//! Nothing of Strava's ever comes to the game: no password, no token.

use rustine_net::connections::{ConnectionSettings, Connections};

use super::{Menus, Reply, Screen};
use crate::api::Client;
use rustine_hub::control::Protocol;

use crate::camera::View;
use crate::config::{AntiAliasing, Config, SeasonChoice, WeatherChoice};
use crate::devices::Devices;
use crate::gpu::{DriverChoice, GpuId};
use crate::hud_layout::{Element, Figure, Look, Preset, Push, Size, Width};
use crate::i18n::t;
use crate::tr;
use crate::trainer::Gear;

/// Seconds between two looks at the server while a linking goes on in
/// the browser.
const LOOK_EVERY_S: f64 = 3.0;

/// The pages of this screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    /// What the game does on this computer: its window's cross, its start
    /// with the computer.
    #[default]
    General,
    /// Where rides go on to.
    Rides,
    /// The window and the picture.
    Video,
    /// The trainer's resistance.
    Trainer,
    /// What the game may tell the server (`privacy.rs`).
    Privacy,
    /// The sound.
    Sound,
    /// What the HUD shows, where and how.
    Hud,
}

/// The HUD's page: the element chosen, whether elements stick to what is
/// near, whether the Ride's pad is placing the element, and whether the
/// last change was refused for want of room on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudPage {
    pub element: Element,
    pub magnets: bool,
    pub placing: bool,
    pub no_room: bool,
}

impl Default for HudPage {
    fn default() -> Self {
        Self {
            element: Element::Figures,
            magnets: true,
            placing: false,
            no_room: false,
        }
    }
}

/// What this screen knows.
#[derive(Default)]
pub struct Settings {
    pub tab: Tab,
    /// The screen this one was opened from, to go back to; the menu when
    /// none is said.
    pub back: Option<Screen>,
    /// What the server said of the account; none until it did.
    pub connections: Option<Connections>,
    /// The server could not say.
    pub failed: bool,
    /// The way to Strava the server gave: to be opened, once.
    pub open: Option<String>,
    /// The browser is at Strava: the server is asked now and then
    /// whether the link is made.
    pub linking: bool,
    next_look: f64,
    /// The HUD's page.
    pub hud: HudPage,
    /// The trainer's delay being measured, on its page (`latency.rs`).
    pub latency: Option<crate::latency::Calibration>,
}

impl Settings {
    /// Whether the account's rides can be sent to Strava.
    pub fn linked(&self) -> bool {
        self.connections
            .as_ref()
            .and_then(|connections| connections.strava.as_ref())
            .is_some_and(|link| !link.broken)
    }

    /// Whether what leaves says where the ride went: yes, until the
    /// player said otherwise.
    pub fn with_position(&self) -> bool {
        self.connections
            .as_ref()
            .is_none_or(|connections| connections.export_position)
    }
}

/// Whether an address is one of Strava's own: the only kind the game
/// opens when a server says "this is the way to Strava".
pub fn strava_page(url: &str) -> bool {
    url.starts_with("https://www.strava.com/")
}

/// What a weather is called.
pub fn weather_name(choice: WeatherChoice) -> &'static str {
    match choice {
        WeatherChoice::Changing => t("video.weather_changing"),
        WeatherChoice::Fine => t("video.weather_fine"),
        WeatherChoice::Hazy => t("video.weather_hazy"),
        WeatherChoice::Overcast => t("video.weather_overcast"),
        WeatherChoice::Fog => t("video.weather_fog"),
        WeatherChoice::Rain => t("video.weather_rain"),
        WeatherChoice::Snow => t("video.weather_snow"),
    }
}

/// What a season is called.
pub fn season_name(choice: SeasonChoice) -> &'static str {
    match choice {
        SeasonChoice::Today => t("video.season_today"),
        SeasonChoice::Spring => t("video.season_spring"),
        SeasonChoice::Summer => t("video.season_summer"),
        SeasonChoice::Autumn => t("video.season_autumn"),
        SeasonChoice::Winter => t("video.season_winter"),
    }
}

/// The hours a ride can start at.
pub const START_HOURS: [f32; 6] = [7.0, 12.0, 15.0, 17.0, 20.5, 23.0];

/// What an hour a ride starts at is called.
pub fn hour_name(hour: f32) -> String {
    let named = [
        (7.0, "video.hour_morning"),
        (12.0, "video.hour_noon"),
        (15.0, "video.hour_afternoon"),
        (17.0, "video.hour_late"),
        (20.5, "video.hour_sunset"),
        (23.0, "video.hour_night"),
    ];
    match named.iter().find(|(h, _)| (*h - hour).abs() < 0.01) {
        Some((_, key)) => t(key).to_string(),
        None => tr!("video.hour_other", hour = format!("{hour:.1}")),
    }
}

/// The name of a way of smoothing edges.
pub fn anti_aliasing_name(way: AntiAliasing) -> &'static str {
    match way {
        AntiAliasing::Temporal => t("video.aa_temporal"),
        AntiAliasing::Fxaa => t("video.aa_fxaa"),
        AntiAliasing::Multisample => t("video.aa_multisample"),
        AntiAliasing::None => t("video.aa_none"),
        AntiAliasing::Smaa => t("video.aa_smaa"),
    }
}

/// Where the trainer stands, in the player's words: found or not, and
/// driven how (`demo`: a demo, or simulated power, drives nothing).
pub fn trainer_state(devices: &Devices, resistance: bool, demo: bool) -> String {
    match (&devices.trainer, devices.control) {
        _ if !devices.bluetooth_on() => t("trainer.no_bluetooth").to_string(),
        (None, _) => t("trainer.none").to_string(),
        (Some(name), Some(Protocol::Zwift)) => {
            tr!("trainer.zwift", name = name, gears = Gear::COUNT)
        }
        (Some(name), Some(Protocol::Ftms)) => tr!("trainer.ftms", name = name),
        (Some(name), Some(Protocol::Levels)) => tr!("trainer.levels", name = name),
        (Some(name), Some(Protocol::Fec)) => tr!("trainer.fec", name = name),
        (Some(name), None) if demo => tr!("trainer.demo", name = name),
        (Some(name), None) if resistance => tr!("trainer.taking", name = name),
        (Some(name), None) => tr!("trainer.read", name = name),
    }
}

/// A change on the video or the trainer's page, kept on this computer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    /// The window's cross puts the game in the notification area.
    TrayOnClose(bool),
    /// The game starts with the computer, in the notification area.
    AtLogin(bool),
    /// The game tells what happens while it waits there.
    Notify(bool),
    Fullscreen(bool),
    /// None: the game's own choice for the screen.
    Size(Option<(u32, u32)>),
    Vsync(bool),
    /// The picture handed to the screen in its high dynamic range.
    Hdr(bool),
    /// The light mode.
    Low(bool),
    AntiAliasing(AntiAliasing),
    /// How many of the window's pixels the world is drawn with, percent.
    RenderScale(u8),
    Bokeh(bool),
    Occlusion(bool),
    Shafts(bool),
    /// The water mirrors what the screen shows around it.
    Reflections(bool),
    /// The rain and the snow as drops and flakes of their own.
    Falling(bool),
    Materials(bool),
    /// What grows sways in the wind.
    Wind(bool),
    FineShadows(bool),
    Sharpening(bool),
    Bloom(bool),
    /// The frames a second, in a corner.
    Fps(bool),
    /// The technical details under them.
    Details(bool),
    /// The graphics card, from the next start; none is Godot's choice.
    Gpu(Option<GpuId>),
    /// What to draw with, from the next start.
    Driver(DriverChoice),
    /// The screen the game is on, and opens on; none is the system's.
    Monitor(Option<crate::window::Monitor>),
    StartHour(f32),
    TimePasses(bool),
    RouteHour(bool),
    Weather(WeatherChoice),
    Season(SeasonChoice),
    Resistance(bool),
    /// Percent of the road's grade.
    Difficulty(u8),
    /// Whether the paddles brake.
    Brakes(bool),
    /// The rider rides with Zwift's controllers, with a heart rate
    /// monitor.
    Controllers(bool),
    HeartMonitor(bool),
    /// The devices on trial, from the next start.
    Trials(bool),
    /// Zwift's protocol and its virtual gears, where a trainer speaks it.
    VirtualGears(bool),
    /// How long the trainer takes to change, milliseconds: the road asked
    /// that far ahead.
    Anticipation(u16),
    /// The sound on or off, and how loud: everything, the bike, the world
    /// (percent).
    SoundOn(bool),
    Volume(u8),
    BikeVolume(u8),
    WorldVolume(u8),
    /// The beeps of a session (percent).
    CuesVolume(u8),
    /// Something of the HUD.
    Hud(HudChange),
}

/// A change on the HUD's page (or the camera chosen in a ride).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HudChange {
    Show(Element, bool),
    Look(Element, Look),
    Size(Element, Size),
    /// Moved there, its corner in the HUD's units.
    Put(Element, f32, f32),
    /// Pushed by the pad to the next thing it sticks to.
    Push(Element, Push),
    Figure(Figure, bool),
    ZonesWidth(Width),
    Ahead(u8),
    Behind(u8),
    Stops(bool),
    Minutes(u8),
    Wide(bool),
    Preset(Preset),
    Camera(View),
}

impl HudChange {
    /// Changes the HUD; no where the screen has no room left for what is
    /// asked (an element never covers another), and nothing changed then.
    pub fn apply(self, config: &mut Config) -> bool {
        let hud = &mut config.hud;
        match self {
            Self::Show(element, on) => hud.change(element, |l| l.place_mut(element).on = on),
            Self::Look(element, look) => hud.change(element, |l| l.place_mut(element).look = look),
            Self::Size(element, size) => hud.change(element, |l| l.place_mut(element).size = size),
            Self::Put(element, x, y) => match hud.clear_of(element, x, y) {
                Some((x, y)) => {
                    hud.put(element, x, y);
                    true
                }
                None => false,
            },
            Self::Push(element, push) => {
                let (x, y) = hud.pushed(element, push);
                let place = hud.place(element);
                if (place.x, place.y) != (x, y) {
                    hud.put(element, x, y);
                }
                true
            }
            Self::Figure(figure, on) => hud.change(Element::Figures, |l| {
                l.shown.retain(|f| *f != figure);
                if on {
                    l.shown.push(figure);
                }
            }),
            Self::ZonesWidth(width) => hud.change(Element::Zones, |l| l.zones_width = width),
            Self::Ahead(n) => hud.change(Element::Riders, |l| l.ahead = n.clamp(1, 5)),
            Self::Behind(n) => hud.change(Element::Riders, |l| l.behind = n.clamp(1, 5)),
            Self::Stops(on) => hud.change(Element::Map, |l| l.stops = on),
            Self::Minutes(minutes) => {
                hud.minutes = minutes.clamp(1, 5);
                true
            }
            Self::Wide(on) => hud.change(Element::Histogram, |l| l.histogram_wide = on),
            Self::Preset(preset) => {
                *hud = crate::hud_layout::Layout {
                    camera: hud.camera,
                    ..crate::hud_layout::Layout::preset(preset)
                };
                true
            }
            Self::Camera(view) => {
                hud.camera = view;
                true
            }
        }
    }
}

impl Change {
    /// Changes a setting; no only where the HUD had no room for what was
    /// asked ([`HudChange::apply`]).
    pub fn apply(self, config: &mut Config) -> bool {
        if let Self::Hud(change) = self {
            return change.apply(config);
        }
        let video = &mut config.video;
        match self {
            Self::TrayOnClose(on) => config.tray.on_close = on,
            Self::AtLogin(on) => config.tray.at_login = on,
            Self::Notify(on) => config.tray.notify = on,
            Self::Fullscreen(on) => video.fullscreen = on,
            Self::Size(size) => video.size = size,
            Self::Vsync(on) => video.vsync = on,
            Self::Hdr(on) => video.hdr = on,
            Self::Low(on) => config.low_graphics = on,
            Self::AntiAliasing(way) => video.anti_aliasing = way,
            Self::RenderScale(pct) => video.render_scale = pct.clamp(50, 100),
            Self::Bokeh(on) => video.bokeh = on,
            Self::Occlusion(on) => video.ambient_occlusion = on,
            Self::Shafts(on) => video.light_shafts = on,
            Self::Reflections(on) => video.reflections = on,
            Self::Falling(on) => video.falling = on,
            Self::Wind(on) => video.wind = on,
            Self::Materials(on) => video.materials = on,
            Self::FineShadows(on) => video.fine_shadows = on,
            Self::Sharpening(on) => video.sharpening = on,
            Self::Bloom(on) => video.bloom = on,
            Self::Fps(on) => video.fps = on,
            Self::Details(on) => video.details = on,
            Self::Gpu(card) => video.gpu = card,
            Self::Driver(driver) => video.driver = driver,
            Self::Monitor(monitor) => video.monitor = monitor,
            Self::StartHour(hour) => config.ambiance.start_hour = hour,
            Self::TimePasses(on) => config.ambiance.time_passes = on,
            Self::RouteHour(on) => config.ambiance.route_hour = on,
            Self::Weather(choice) => config.ambiance.weather = choice,
            Self::Season(choice) => config.ambiance.season = choice,
            Self::Resistance(on) => config.trainer.resistance = on,
            Self::Difficulty(pct) => config.trainer.difficulty_pct = pct.min(100),
            Self::Brakes(on) => config.trainer.brakes = on,
            Self::Controllers(on) => config.trainer.controllers = on,
            Self::HeartMonitor(on) => config.trainer.heart = on,
            Self::Trials(on) => config.trainer.trials = on,
            Self::VirtualGears(on) => config.trainer.virtual_gears = Some(on),
            Self::Anticipation(ms) => {
                config.trainer.anticipation_ms = ms.min(crate::latency::MOST_MS as u16)
            }
            Self::SoundOn(on) => config.sound.on = on,
            Self::Volume(pct) => config.sound.volume_pct = pct.min(100),
            Self::BikeVolume(pct) => config.sound.bike_pct = pct.min(100),
            Self::WorldVolume(pct) => config.sound.world_pct = pct.min(100),
            Self::CuesVolume(pct) => config.sound.cues_pct = pct.min(100),
            Self::Hud(_) => {}
        }
        true
    }

    /// Whether the picture or the window is to be made again.
    pub fn video(self) -> bool {
        !matches!(
            self,
            Self::TrayOnClose(_)
                | Self::AtLogin(_)
                | Self::Notify(_)
                | Self::Fps(_)
                | Self::Details(_)
                | Self::Gpu(_)
                | Self::Driver(_)
                | Self::StartHour(_)
                | Self::TimePasses(_)
                | Self::RouteHour(_)
                | Self::Weather(_)
                | Self::Season(_)
                | Self::Resistance(_)
                | Self::Difficulty(_)
                | Self::Brakes(_)
                | Self::Controllers(_)
                | Self::HeartMonitor(_)
                | Self::Trials(_)
                | Self::VirtualGears(_)
                | Self::Anticipation(_)
                | Self::SoundOn(_)
                | Self::Volume(_)
                | Self::BikeVolume(_)
                | Self::WorldVolume(_)
                | Self::CuesVolume(_)
                | Self::Hud(_)
        )
    }
}

impl Menus {
    /// Opens the settings on a page, from this screen.
    pub fn open_settings(&mut self, tab: Tab, token: Option<String>) {
        self.error = None;
        self.settings.tab = tab;
        if self.screen != Screen::Settings {
            self.settings.back = (self.screen != Screen::Menu).then_some(self.screen);
        }
        if tab == Tab::Rides
            && self.settings.connections.is_none()
            && let Some(token) = token
        {
            self.fetch_connections(token);
        }
        self.screen = Screen::Settings;
    }

    /// The page to show: "Sorties" takes an account on a server that
    /// keeps rides; Android has no "Général" (no window to close to an
    /// icon, no start with the system).
    pub fn settings_tab(&self) -> Tab {
        let rides = self.user.is_some() && self.keeps_rides();
        let privacy = self.user.is_some() && self.takes_telemetry();
        match self.settings.tab {
            Tab::Rides if !rides => Tab::Video,
            Tab::Privacy if !privacy => Tab::Video,
            Tab::General if crate::TOUCH => Tab::Video,
            tab => tab,
        }
    }

    /// Back to where the settings were opened from.
    pub fn leave_settings(&mut self) {
        self.settings.linking = false;
        self.error = None;
        self.screen = self.settings.back.take().unwrap_or(Screen::Menu);
    }

    /// Every frame on the settings (`now`: the game's clock, seconds):
    /// the way to Strava the server gave, if it is Strava's (or anything,
    /// in a build made to be tried), to be opened; and while the browser
    /// is there, the server asked now and then whether the link is made.
    pub fn follow_strava(&mut self, config: &Config, now: f64) -> Option<String> {
        let mut opened = None;
        if let Some(url) = self.settings.open.take() {
            if strava_page(&url) || cfg!(debug_assertions) {
                opened = Some(url);
                self.settings.linking = true;
                self.settings.next_look = now + LOOK_EVERY_S;
            } else {
                self.error = Some(t("settings.strava_odd").to_string());
            }
        }
        if self.settings.linking && now >= self.settings.next_look {
            self.settings.next_look = now + LOOK_EVERY_S;
            if let Some(token) = config.token.clone() {
                self.fetch_connections(token);
            }
        }
        opened
    }

    /// Asks the server for the way to Strava.
    pub fn link_strava(&mut self, config: &Config) {
        if let Some((server, token)) = config.server.clone().zip(config.token.clone()) {
            self.run(move || Reply::LinkStarted(Client::new(&server).strava_link(&token)));
        }
    }

    pub fn unlink_strava(&mut self, config: &Config) {
        if let Some((server, token)) = config.server.clone().zip(config.token.clone()) {
            self.settings.linking = false;
            self.run(move || Reply::Unlinked(Client::new(&server).strava_unlink(&token)));
        }
    }

    /// Whether rides go to Strava by themselves: shown at once, the
    /// server's word follows.
    pub fn strava_auto(&mut self, config: &Config, auto: bool) {
        if let Some(link) = self
            .settings
            .connections
            .as_mut()
            .and_then(|connections| connections.strava.as_mut())
        {
            link.auto = auto;
        }
        let change = ConnectionSettings {
            strava_auto: Some(auto),
            ..ConnectionSettings::default()
        };
        if let Some(token) = config.token.clone() {
            self.set_connections(token, change);
        }
    }

    /// Whether what leaves says where the ride went.
    pub fn export_position(&mut self, config: &Config, position: bool) {
        if let Some(connections) = &mut self.settings.connections {
            connections.export_position = position;
        }
        let change = ConnectionSettings {
            export_position: Some(position),
            ..ConnectionSettings::default()
        };
        if let Some(token) = config.token.clone() {
            self.set_connections(token, change);
        }
    }
}

/// An account linked with Strava, to look at the screen.
#[cfg(debug_assertions)]
pub fn preview(linked: bool) -> Settings {
    use rustine_net::connections::StravaLink;
    Settings {
        connections: Some(Connections {
            strava: linked.then(|| StravaLink {
                athlete: "Léa Dupont".to_string(),
                linked_at: 1_794_332_520,
                auto: true,
                broken: false,
            }),
            export_position: true,
        }),
        ..Settings::default()
    }
}

#[cfg(test)]
mod tests {
    use rustine_net::connections::StravaLink;

    use super::*;

    #[test]
    fn only_stravas_own_pages_are_opened() {
        assert!(strava_page(
            "https://www.strava.com/oauth/authorize?client_id=1"
        ));
        for other in [
            "http://www.strava.com/oauth/authorize",
            "https://www.strava.com.example.org/oauth/authorize",
            "https://example.org/?https://www.strava.com/",
            "file:///etc/passwd",
            "",
        ] {
            assert!(!strava_page(other), "{other}");
        }
    }

    #[test]
    fn a_link_strava_took_back_sends_nothing() {
        let mut settings = Settings::default();
        assert!(!settings.linked() && settings.with_position());
        let link = |broken| StravaLink {
            athlete: "Léa".into(),
            linked_at: 0,
            auto: true,
            broken,
        };
        settings.connections = Some(Connections {
            strava: Some(link(false)),
            export_position: false,
        });
        assert!(settings.linked() && !settings.with_position());
        settings.connections = Some(Connections {
            strava: Some(link(true)),
            export_position: true,
        });
        assert!(!settings.linked());
    }

    #[test]
    fn a_change_goes_where_it_belongs() {
        let mut config = Config::default();
        Change::Resistance(false).apply(&mut config);
        Change::Difficulty(250).apply(&mut config);
        Change::Low(true).apply(&mut config);
        Change::Size(Some((1280, 720))).apply(&mut config);
        Change::Weather(WeatherChoice::Rain).apply(&mut config);
        Change::Season(SeasonChoice::Autumn).apply(&mut config);
        Change::Fps(true).apply(&mut config);
        Change::Anticipation(9000).apply(&mut config);
        assert!(!config.trainer.resistance && config.low_graphics);
        // How far ahead the road is asked: within what a measure says,
        // and nothing of the picture.
        assert_eq!(config.trainer.anticipation_ms, 3000);
        assert!(!Change::Anticipation(0).video());
        // The frames counted and the card change nothing of the picture
        // now.
        assert!(config.video.fps && !Change::Fps(false).video());
        Change::Gpu(None).apply(&mut config);
        assert!(config.video.gpu.is_none() && !Change::Gpu(None).video());
        // Nor what to draw with, which is for the next start.
        let direct = Change::Driver(DriverChoice::Direct3d12);
        direct.apply(&mut config);
        assert!(config.video.driver == DriverChoice::Direct3d12 && !direct.video());
        // The screen is the window's affair: made again on it at once.
        let laptop = crate::window::Monitor {
            index: 0,
            size: (1920, 1200),
        };
        let moved = Change::Monitor(Some(laptop));
        moved.apply(&mut config);
        assert!(config.video.monitor == Some(laptop) && moved.video());
        // So is the screen's high dynamic range: followed at once.
        let bright = Change::Hdr(true);
        bright.apply(&mut config);
        assert!(config.video.hdr && bright.video());
        assert_eq!(config.trainer.difficulty_pct, 100);
        assert_eq!(config.video.size, Some((1280, 720)));
        assert_eq!(config.ambiance.weather, WeatherChoice::Rain);
        assert_eq!(config.ambiance.season, SeasonChoice::Autumn);
        assert!(!Change::Season(SeasonChoice::Winter).video());
        assert!(Change::Bloom(false).video() && !Change::Resistance(true).video());
    }

    #[test]
    fn every_hour_and_weather_has_its_name() {
        for hour in START_HOURS {
            assert!(!hour_name(hour).starts_with("video."));
        }
        assert!(hour_name(9.5).contains("9.5"));
        for choice in WeatherChoice::ALL {
            assert!(!weather_name(choice).starts_with("video."));
        }
        for choice in SeasonChoice::ALL {
            assert!(!season_name(choice).starts_with("video."));
        }
    }
}
