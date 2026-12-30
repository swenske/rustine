//! The game's node, at the root of the main scene: a run of the game,
//! frame after frame.
//!
//! The menus (`rustine_game::menus`, drawn by `menus/`) over the
//! velodrome, the camera turning around it; a ride, on the velodrome or on
//! a route (`course.rs`), with the light of the hour and the weather, the
//! night's lights, what lives around, the others on the track, the HUD,
//! and the camera that follows. A demo goes straight to the ride, or to
//! the choice of a road. `--screenshot` captures it as the Bevy game did.
//! The rider's power is the trainer's, the keyboard's, or simulated
//! (`--demo`, `--simulate-power`); what is asked of the trainer is
//! `rustine_game::trainer::wish`'s to say.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use clap::{CommandFactory, FromArgMatches, Parser};
use glam::Vec3;
use godot::classes::display_server::{WindowFlags, WindowMode};
use godot::classes::file_dialog::{Access, FileMode};
use godot::classes::input::MouseMode;
use godot::classes::os::SystemDir;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::viewport::{Msaa, Scaling3DMode, ScreenSpaceAa};
use godot::classes::{
    Camera3D, CanvasLayer, Engine, FileDialog, INode3D, Input as Keyboard, InputEvent,
    InputEventAction, InputEventKey, InputEventMouseButton, InputEventMouseMotion, InputMap,
    Node3D, Os, RenderingServer, SubViewport,
};
use godot::global::{Error, Key, MouseButton, MouseButtonMask};
use godot::prelude::*;
use rustine_game::api::normalize_server;
use rustine_game::args::Args;
use rustine_game::camera::{self, Keeper};
use rustine_game::company::Company;
use rustine_game::config::{Config, SeasonChoice};
use rustine_game::daylight::{Clock, Daylight, EVENING};
use rustine_game::devices::Devices;
use rustine_game::ftp_test::FtpTest;
use rustine_game::gpu::{self, Cards};
use rustine_game::home_shots::HomeShots;
use rustine_game::hud::{Hud, Signs};
use rustine_game::inspect::{Ask, Inspection, LONG_STEP_M, STEP_M};
use rustine_game::instance;
use rustine_game::lap_board::laps_done;
use rustine_game::menus::feedback::RouteReport;
use rustine_game::menus::rides::GARMIN_IMPORT;
use rustine_game::menus::routes::{Pick, sorted_by};
use rustine_game::menus::settings::{Change, HudChange, Tab};
use rustine_game::menus::tabs::Back;
use rustine_game::menus::{Menus, Screen, Who};
use rustine_game::meteors::Meteors;
use rustine_game::nav::Move;
use rustine_game::night::Lighting;
use rustine_game::overview::Overviews;
use rustine_game::photo::{self, Ask as PhotoAsk, Photo};
use rustine_game::picture::Picture;
use rustine_game::prepare::{self, Event, Step};
use rustine_game::presence::Presence;
use rustine_game::recorder::Recorder;
use rustine_game::remote::{Asked as RemoteAsked, Remote};
use rustine_game::ride::{Input, PowerSource, RideSession, looking_to};
use rustine_game::rider::{Colors, Stance};
use rustine_game::route::{self as roads, Found, ROAD_HAZE_M};
use rustine_game::screenshot::Shots;
use rustine_game::season::{Look, Season};
use rustine_game::session::Session;
use rustine_game::shared_routes::{self, Shared};
use rustine_game::souvenirs::{Seen, Watch};
use rustine_game::telemetry::{self, Telemetry};
use rustine_game::traffic::Rider;
use rustine_game::trainer::{self, road_grade};
use rustine_game::update::{Stage, Updater};
use rustine_game::warm_up::{self as warming, WarmUp};
use rustine_game::weather::{self, Kind, Weather};
use rustine_game::window::{DEFAULT_SIZE, Display, parse_size, ui_scale};
use rustine_game::{environment, i18n, logfile, reports, tr, velodrome};
use rustine_net::feedback::MAX_PICTURE_BYTES;
use rustine_net::remote::Done as RemoteDone;
use rustine_net::social::MailChange;
use rustine_net::telemetry::System;
use rustine_world::{ROAD_HALF_WIDTH, Route};
use tracing::{debug, info, warn};

use crate::company::Companions;
use crate::convert::{quaternion, vector};
use crate::course::{Course, Placing};
use crate::falling::Falling;
use crate::fps::FpsView;
use crate::hud::HudView;
use crate::life::{Eye, Life, Models};
use crate::light::{Light, painted_dim};
use crate::menus::screens::Context;
use crate::menus::{Action, Field, MenusView};
use crate::mesh::{Materials, glow_at};
use crate::night::{NightLights, placed};
use crate::photo::{PhotoView, Scene};
use crate::rider::{Body, Rig};
use crate::rush::RushView;
use crate::scenery::Scenery;
use crate::together::Together;

/// Further than this from where it should be, the camera jumps there
/// instead of gliding (metres).
const CUT: f32 = 400.0;
/// The same on a road, where the camera is never far behind its rider.
const ROAD_CUT: f32 = 40.0;
/// The haze around the velodrome: where it starts, where it hides all.
const HAZE_M: (f32, f32) = (140.0, 900.0);
/// The camera's field of view, up and down, degrees: the Bevy game's.
const FOV_DEG: f32 = 45.0;
/// How often the light and the sky are made the hour's, seconds.
const PAINT_EVERY_S: f32 = 0.5;
/// Away in the notification area, the game's frames: four a second.
const AWAY_SLEEP_US: i32 = 250_000;
/// How often the game, away, asks again for a newer version, seconds.
const UPDATE_AGAIN_S: f64 = 6.0 * 3600.0;
/// How often the computer's screens are looked at again, seconds.
const DISPLAY_EVERY_S: f64 = 0.5;
/// How long a frame gives at least to putting a route into Godot: the
/// loading screen goes on.
const LOADING_FRAME: Duration = Duration::from_millis(12);
/// What a frame of a warm-up spares at least for the route behind.
const WARM_UP_FRAME: Duration = Duration::from_millis(4);
/// How often the log says what the devices read, seconds.
const READINGS_EVERY_S: f32 = 10.0;
/// A tap on "+" or "−", by touch where no trainer gives the power, W.
const TAP_W: f32 = 25.0;

/// How long the mouse's pointer stays shown once the mouse stops, seconds:
/// a player on the bike rides with the Ride's buttons, not the mouse.
const POINTER_HIDES_AFTER_S: f32 = 3.0;
/// How long a session or the FTP test over is still ridden before its ride
/// ends, seconds: its last beep, and the strip saying it is over.
const SESSION_ENDS_AFTER_S: f64 = 5.0;

/// How many frames a window back from the taskbar is given before it is
/// asked its mode (`window_settles`).
const WINDOW_SETTLES: u64 = 5;

#[derive(GodotClass)]
#[class(base = Node3D)]
pub struct RustineGame {
    base: Base<Node3D>,
    args: Args,
    config: Config,
    menus: Menus,
    view: Option<MenusView>,
    /// The routes of this computer, and the server's kept here.
    found: Vec<Found>,
    shared: Shared,
    fetching: Option<(usize, usize)>,
    /// What is read of the routes found: their profiles.
    overviews: Overviews,
    /// A warm-up on the velodrome before the route chosen, while it gets
    /// ready: its laps, and where the route stands.
    warm_up: Option<WarmUp>,
    /// The ride was begun beside someone followed (`join.rs`): who, and
    /// how long the rider is carried still.
    join: Option<rustine_game::join::Join>,
    /// The ride is one with friends (`rustine_game::meetup`): when it
    /// sets off, who rides it, whether they stay together.
    meetup: Option<rustine_game::meetup::Riding>,
    /// The FTP test ridden, and the col it is ridden on, as this computer
    /// has it (`rustine_game::listenbourg`).
    test: Option<FtpTest>,
    col: Option<PathBuf>,
    /// The session ridden (`rustine_game::session`), and the steps the
    /// rider asked to leave early since the last frame.
    workout: Option<Session>,
    skips_asked: u32,
    /// When the session ridden was over, on the game's clock: its ride
    /// ends a few seconds later.
    session_over_at: Option<f64>,
    route_ready: bool,
    route_failed: bool,
    /// The route chosen to ride next: none is the velodrome.
    chosen: Option<PathBuf>,
    /// The route being made ready, on its thread.
    preparing: Option<Receiver<Event>>,
    /// And then put into Godot, a piece at a time.
    placing: Option<Placing>,
    /// Seconds spent loading routes: they do not count for `--screenshot`.
    loading_s: f64,
    recorder: Recorder,
    /// The time played, for what the game may tell.
    telemetry: Telemetry,
    updater: Updater,
    /// The previous run ended in a panic.
    crashed: bool,
    /// The screen of the last frame: what changed is done once.
    screen_before: Option<Screen>,
    session: RideSession,
    /// What the game draws of its world, once there is one, and when it
    /// was last let go or made again by `--rebuild-world`.
    scenery: Option<Scenery>,
    #[cfg(debug_assertions)]
    rebuilt_at: f64,
    /// The ride on a route, while there is one.
    course: Option<Course>,
    /// Shooting stars on a clear night (`rustine_game::meteors`).
    meteors: Meteors,
    weather: Weather,
    clock: Clock,
    /// What the ride adds up as it goes, what is known of its route, the
    /// icons' menu, the sign this rider sent and when (the HUD's).
    tally: rustine_game::tally::Tally,
    notes: Option<((String, u32), rustine_game::hud_road::Notes)>,
    icon_menu: rustine_game::icon_menu::IconMenu,
    my_emote: Option<(rustine_game::icon_menu::Emote, f64)>,
    presence: Presence,
    /// The pacers and ghosts of a ride of a route, and what draws them.
    company: Option<Company>,
    /// What the ride kept has seen (`souvenirs.rs`).
    souvenirs: Watch,
    /// The names painted on the road before the climbs' tops.
    painted: Option<Gd<Node3D>>,
    signs: Signs,
    /// What the next ride is in: its weather as it starts and how its
    /// world looks, decided before it loads (snow lies or not).
    ride_weather: Option<Weather>,
    ride_look: Look,
    /// The month the ride is in, 1 to 12, as its weather has it: the
    /// date's, or the middle of the season chosen.
    ride_month: Option<u32>,
    /// How far into a tunnel the camera is, as eyes take it: 0 outside, 1
    /// well inside (`tunnel::under`, eased).
    tunnel_dark: f32,
    /// The seconds since lightning last flashed (a strike flashes up to
    /// three times: it thunders once).
    since_flash_s: f32,
    /// Seconds since the light and the sky were last made the hour's.
    since_painted: f32,
    devices: Devices,
    /// Where the camera is, once it is somewhere.
    eye: Option<Vec3>,
    /// What keeps the ride's camera out of what is built and the ground.
    keeper: Keeper,
    /// Where the rider was at the last frame: what the speed camera rides
    /// along with.
    followed: Option<Vec3>,
    shots: Option<Shots>,
    /// Seconds since the game started: what riding together says its
    /// words with (`presence.rs`), so in f64 (an f32 summed a frame at a
    /// time lost 0.4 % of the time after forty minutes at 120 frames a
    /// second, and the others saw the rider stopped).
    seconds: f64,
    /// Up, Down, + and -, as they were held at the last frame.
    held: [bool; 4],
    /// The moves of `--moves` made so far.
    moved: u32,
    /// Enter was pressed since the last frame. Told by its event, not by
    /// how the key is held: a press shorter than a frame counts too.
    entered: bool,
    /// The route looked over rather than ridden, and what was asked of it
    /// since the last frame (keys, a click on the profile).
    inspection: Option<Inspection>,
    inspect_asks: Vec<Ask>,
    /// When the log last said what the devices read.
    readings_at: f64,
    /// When the mouse last moved or clicked (`seconds`), and whether its
    /// pointer is hidden since.
    mouse_at: f64,
    pointer_hidden: bool,
    /// The graphics card, as its driver names it.
    gpu: String,
    /// The frames a second, in a corner, when the settings say so.
    fps: Option<FpsView>,
    /// How much speed the speed camera makes felt, eased.
    felt: f32,
    /// When the frame before began: how long a frame is, from one to the
    /// next, by the clock (what Godot says of it is smoothed, and held
    /// under an eighth of a second).
    frame_began: Option<std::time::Instant>,
    /// The computer's screens and the one the window is on, looked at
    /// now and then (one may be plugged in or taken away), and when.
    display: Display,
    displayed_at: f64,
    /// Whether the screen was asked for its high dynamic range (a system
    /// that has none forgets it was asked), and whether the log has said
    /// what the screen answers.
    hdr_asked: bool,
    hdr_said: bool,
    /// The computer's graphics cards, to choose the one to draw with.
    cards: Cards,
    /// What Godot draws with, where it is one a game may choose.
    draws_with: Option<gpu::Driver>,
    /// Direct3D 12 was asked for and Vulkan draws: Godot could not start
    /// it, and says nothing of that; and the settings that asked for it
    /// were put back on Vulkan for it.
    fell_back: bool,
    driver_undone: bool,
    /// Frames were drawn, of the world too: a trial of a card is over.
    drawn: bool,
    /// The frame the world was first made at.
    world_since: Option<i32>,
    /// The photo mode of a route looked over, while it is on, its panel,
    /// what was asked of it since the last frame, what it last said, and
    /// a picture on its way (`photo.rs`).
    photo: Option<Photo>,
    photo_view: Option<PhotoView>,
    photo_asks: Vec<PhotoAsk>,
    photo_note: Option<String>,
    shooting: Option<Shooting>,
    /// The picture being written to its file, on a thread.
    keeping: Option<Keeping>,
    /// The picture on its way is of the ride, which a phone asked for
    /// (`take_ride_photo`).
    ride_shot: bool,
    /// The game's end of a phone's remote, during a ride
    /// (`rustine_game::remote`), and the gears it asked for since the
    /// last frame.
    remote: Remote,
    remote_shifts: i32,
    /// The form that reports something wrong on the route, while it is
    /// open: what is written in it; and whether its report went to the
    /// menus to send (the form closes once it is sent).
    photo_report: Option<String>,
    photo_report_handed: bool,
    /// The route's world made again in another season, on its way.
    reseason: Option<Reseason>,
    /// The home page's pictures of the server the game goes to, which the
    /// Accueil shows (`menus/splash.rs`).
    home_shots: HomeShots,
    /// The frame from which the Accueil says hello, while the world is
    /// made: a page that wants the world waits for it.
    hello: Option<u64>,
    /// Whether the window is the Accueil's, a window whatever the
    /// settings say for the game: while there is no world, but in a demo.
    accueil_window: bool,
    /// Back from the notification area: the frame from which the window
    /// takes the mode it is to have, once it is out of the taskbar (the
    /// window manager's, a few frames), and how many times it was looked
    /// at still minimized.
    window_due: Option<(u64, u32)>,
    /// The game's icon in the notification area (`tray.rs`).
    tray: Option<crate::tray::Tray>,
    /// On its way to the notification area (`rustine_game::tray`), and
    /// the word that it goes.
    going: rustine_game::tray::Going,
    going_word: Option<Gd<CanvasLayer>>,
    /// The cross was pressed in a ride: away once it is over (it asks
    /// first, as Escape does).
    away_after_ride: bool,
    /// The game is away in the notification area (`hide`): with the
    /// processor's sleep between its frames before.
    away: Option<i32>,
    /// The system's notifications, where the game has its icon
    /// (`notify.rs`), and what they told already
    /// (`rustine_game::away`): of the answers the menus had when it
    /// went, and since.
    notifier: Option<crate::notify::Notifier>,
    watch: rustine_game::away::Watch,
    came: rustine_game::menus::away::Came,
    /// When the game, away, asks again for a newer version (seconds of
    /// `since_start`).
    update_again_at: f64,
    /// The computer's clock, from the game's start.
    since_start: std::time::Instant,
    /// The cross, or « Quitter », sent it there: told the first time
    /// that it stays there.
    tell_staying: bool,
    /// When the game last looked at what other games, or the installer,
    /// asked of it (`start::instance`).
    heard_at: Option<std::time::Instant>,
    /// When `--away` brings the game back, once it has put it away.
    #[cfg(debug_assertions)]
    away_back: Option<f64>,
    /// The weather the photo mode holds.
    photo_weather: Option<Kind>,
    /// The right button held: the mouse turns the camera.
    turning: bool,
    /// The file of the route ridden, and when its ride began.
    ride_path: Option<PathBuf>,
    ride_began: f64,
    /// The world's own seconds: they stand still with the photo mode's
    /// world.
    world_seconds: f32,
    /// `--photo`: what is asked of the photo mode once the route is there.
    photo_script: Vec<PhotoAsk>,
    /// How far the rider's foot was down, how far it leaned into the
    /// bend and which way it faced on the road, when the photo mode began:
    /// its rider stays so, as it was, unless turned.
    rider_was: (f32, f32, f32),
    /// `--press`: events as if from the keys and the mouse (none, a
    /// wait), each with the frames to wait after it, and whether the first
    /// went: the others go whatever the screen.
    pressing: Presses,
    press_wait: u32,
    pressed_any: bool,
}

/// A picture on its way: rendered off the screen for a few frames, then
/// saved.
struct Shooting {
    viewport: Gd<SubViewport>,
    frames: u32,
    shot: Shot,
}

/// A picture being written, on a thread of its own: a large one takes
/// seconds, which the ride does not wait for.
struct Keeping {
    done: Receiver<Result<(), String>>,
    path: PathBuf,
    /// Of the ride, which a phone asked for: it is told.
    of_ride: bool,
}

/// What a picture is for: a file in the pictures' folder, or a report of
/// something wrong on the route, which it goes with.
enum Shot {
    /// The file, and whether it is cut and brought down to the website's
    /// size (`photo::WEBSITE`).
    File(PathBuf, bool),
    Report(Box<rustine_net::feedback::NewReport>),
}

/// The route's world made again in another season: made ready on a
/// thread, then put in behind the one shown.
struct Reseason {
    events: Receiver<Event>,
    placing: Option<Placing>,
    look: Look,
    share: f32,
}

impl Reseason {
    /// Let go before it is in: what of it is already made goes too.
    fn free(self) {
        if let Some(placing) = self.placing {
            placing.free();
        }
    }
}

#[godot_api]
impl INode3D for RustineGame {
    fn init(base: Base<Node3D>) -> Self {
        Self {
            base,
            args: Args::parse_from(["rustine"]),
            config: Config::default(),
            menus: Menus::default(),
            view: None,
            found: Vec::new(),
            shared: Shared::default(),
            fetching: None,
            overviews: Overviews::default(),
            warm_up: None,
            join: None,
            meetup: None,
            test: None,
            col: None,
            workout: None,
            skips_asked: 0,
            session_over_at: None,
            route_ready: false,
            route_failed: false,
            chosen: None,
            preparing: None,
            placing: None,
            loading_s: 0.0,
            recorder: Recorder::default(),
            telemetry: Telemetry::default(),
            updater: Updater::new(),
            crashed: false,
            screen_before: None,
            scenery: None,
            #[cfg(debug_assertions)]
            rebuilt_at: 0.0,
            session: RideSession::default(),
            course: None,
            meteors: Meteors::new(0),
            weather: Weather::default(),
            clock: Clock::default(),
            tally: Default::default(),
            notes: None,
            icon_menu: Default::default(),
            my_emote: None,
            presence: Presence::default(),
            company: None,
            souvenirs: Watch::default(),
            painted: None,
            signs: Signs::default(),
            ride_weather: None,
            ride_look: Look::default(),
            ride_month: None,
            tunnel_dark: 0.0,
            since_flash_s: f32::MAX,
            since_painted: 0.0,
            devices: Devices::default(),
            eye: None,
            keeper: Keeper::default(),
            followed: None,
            shots: None,
            seconds: 0.0,
            held: [false; 4],
            moved: 0,
            entered: false,
            inspection: None,
            inspect_asks: Vec::new(),
            readings_at: 0.0,
            mouse_at: 0.0,
            pointer_hidden: false,
            gpu: String::new(),
            fps: None,
            felt: 0.0,
            frame_began: None,
            display: Display::default(),
            displayed_at: f64::NEG_INFINITY,
            hdr_asked: false,
            hdr_said: false,
            cards: Cards::default(),
            draws_with: None,
            fell_back: false,
            driver_undone: false,
            drawn: false,
            world_since: None,
            photo: None,
            photo_view: None,
            photo_asks: Vec::new(),
            photo_note: None,
            shooting: None,
            keeping: None,
            ride_shot: false,
            remote: Remote::default(),
            remote_shifts: 0,
            photo_report: None,
            photo_report_handed: false,
            reseason: None,
            home_shots: HomeShots::none(),
            hello: None,
            accueil_window: false,
            window_due: None,
            tray: None,
            going: rustine_game::tray::Going::Here,
            going_word: None,
            away_after_ride: false,
            away: None,
            notifier: None,
            watch: rustine_game::away::Watch::default(),
            came: rustine_game::menus::away::Came::default(),
            update_again_at: UPDATE_AGAIN_S,
            since_start: std::time::Instant::now(),
            tell_staying: false,
            heard_at: None,
            #[cfg(debug_assertions)]
            away_back: None,
            photo_weather: None,
            turning: false,
            ride_path: None,
            ride_began: 0.0,
            world_seconds: 0.0,
            photo_script: Vec::new(),
            rider_was: (0.0, 0.0, 0.0),
            pressing: Vec::new(),
            press_wait: 0,
            pressed_any: false,
        }
    }

    fn ready(&mut self) {
        self.crashed = crate::log::start();
        self.gpu = RenderingServer::singleton()
            .get_video_adapter_name()
            .to_string();
        info!(
            "graphics: {} ({})",
            self.gpu,
            RenderingServer::singleton().get_current_rendering_driver_name()
        );
        self.list_cards();
        #[cfg(target_os = "android")]
        crate::android::ready(&self.base().clone().upcast());
        self.args = command_line();
        // Space is the brake: braking never presses what has the focus
        // (the end of a ride, when it is asked).
        let mut map = InputMap::singleton();
        for event in map.action_get_events("ui_accept").iter_shared() {
            if let Ok(key) = event.clone().try_cast::<InputEventKey>()
                && key.get_keycode() == Key::SPACE
            {
                map.action_erase_event("ui_accept", &event);
            }
        }
        self.config = Config::load();
        // Direct3D 12 could not start, for settings that ask for it: they
        // ask for Vulkan from now on, said in full, and their page says
        // why.
        let by_itself = crate::start::driver();
        if self.fell_back && self.config.video.driver.driver(by_itself) == gpu::Driver::Direct3d12 {
            self.config.video.driver = gpu::DriverChoice::Vulkan;
            let _ = self.config.save();
            self.driver_undone = true;
        }
        i18n::start(self.config.language.as_deref());
        if let Some(text) = self.args.press.clone() {
            match pressed(&text) {
                Ok(events) => self.pressing = events,
                Err(why) => warn!("--press: {why}"),
            }
        }
        if let Some(text) = self.args.photo.clone() {
            match photo::script(&text) {
                Ok(asks) => self.photo_script = asks,
                Err(why) => warn!("--photo: {why}"),
            }
        }
        // On the screen the settings say, before the window is made the
        // size it is to have there.
        self.look_at_display();
        self.put_on_screen();
        self.accueil_window = !self.args.demo;
        self.smooth_accueil();
        let picture = self.make_picture();
        #[cfg(debug_assertions)]
        if self.args.motion_vectors
            && let Some(mut viewport) = self.base().get_viewport()
        {
            // `--motion-vectors`: how far each pixel moved, drawn.
            viewport.set_debug_draw(godot::classes::viewport::DebugDraw::MOTION_VECTORS);
        }
        self.shots = Shots::of(&self.args);
        // Its icon from the Accueil on, but for a capture.
        if self.args.screenshot.is_none() {
            let mut node = self.to_gd().upcast::<Node3D>();
            self.tray = crate::tray::Tray::new(&mut node, self.args.tray);
        }
        self.config.here.tray = self.tray.is_some();
        // Its notifications, where it waits there: not in a demo nor a
        // preview, which run beside the player's game.
        #[cfg(debug_assertions)]
        let previewed = self.args.preview.is_some();
        #[cfg(not(debug_assertions))]
        let previewed = false;
        if self.tray.is_some() && !self.args.demo && !previewed {
            self.notifier = crate::notify::Notifier::new();
        }
        // The player's game (not a demo, a capture, a preview): its start
        // with the computer as the settings say.
        if crate::start::instance().is_some() && exported() {
            rustine_game::autostart::keep(self.config.tray.at_login);
        }
        // Started with the computer: straight to the notification area.
        if self.args.tray && self.tray.is_some() {
            self.going.start();
        }
        // What `--measure` says its frames were measured on.
        let size = self
            .base()
            .get_window()
            .map(|window| window.get_size())
            .unwrap_or_default();
        let options: Vec<String> = std::env::args().skip(1).collect();
        let about = format!(
            "{} ({}), {}x{}, {}{:?} at {:.0} %, {}",
            self.gpu,
            RenderingServer::singleton().get_current_rendering_driver_name(),
            size.x,
            size.y,
            if self.args.low || self.config.low_graphics {
                "light mode, "
            } else {
                ""
            },
            picture.anti_aliasing,
            picture.render_scale * 100.0,
            options.join(" "),
        );
        if let Some(shots) = &mut self.shots {
            shots.about(about);
        }

        self.devices.start(
            !self.args.no_bluetooth,
            self.args.adapter,
            self.config.trainer.trials,
        );
        let view = MenusView::new();
        self.base_mut().add_child(&view.layer);
        self.view = Some(view);
        // In the corner, the card, and what draws with it where a game
        // may choose.
        let mut fps = FpsView::new(&match self.draws_with {
            Some(driver) if gpu::Driver::offered().len() > 1 => {
                format!("{} · {}", self.gpu, driver.label())
            }
            _ => self.gpu.clone(),
        });
        if self.shots.is_some() {
            // A capture's log says what its frames took.
            fps.time_always();
        }
        self.base_mut().add_child(&fps.layer);
        self.fps = Some(fps);
        // The world comes once a page wants it (`arrive`): none on the
        // Accueil.

        // The routes of this computer, then the server's kept here, and the
        // col the game makes.
        if let Some(dir) = roads::routes_dir() {
            self.found.extend(roads::find(&dir));
        }
        if let Some(col) = rustine_game::listenbourg::col() {
            self.col = Some(col.path.clone());
            self.found.push(col);
        }
        if let Some(firn) = rustine_game::listenbourg::firn() {
            self.found.push(firn);
        }
        if let Some(erg) = rustine_game::listenbourg::erg() {
            self.found.push(erg);
        }
        if let Some(glutberg) = rustine_game::listenbourg::glutberg() {
            self.found.push(glutberg);
        }
        if let Some(lumen) = rustine_game::listenbourg::lumen() {
            self.found.push(lumen);
        }
        self.shared
            .list_kept(self.config.server.as_deref(), &mut self.found);
        // A demo rides at once (after the choice of a road where there are
        // routes and none was named); else the menus open on what the
        // remembered server allows.
        // A demo, a capture or a look at a screen keeps no secret
        // anywhere but in memory.
        #[cfg(debug_assertions)]
        let previewing = self.args.preview.is_some();
        #[cfg(not(debug_assertions))]
        let previewing = false;
        if self.args.demo || self.args.screenshot.is_some() || previewing {
            rustine_game::secrets::in_memory();
            rustine_game::trust::in_memory();
        }
        if self.args.demo {
            self.chosen = self
                .args
                .route
                .as_deref()
                .map(|asked| roads::named(asked, &self.found));
            // A session without a route: on the track, straight away.
            if self.chosen.is_none() && !self.found.is_empty() && self.args.session.is_none() {
                self.menus.screen = Screen::Routes;
            } else {
                // Nowhere to go back to: Escape quits.
                self.menus.ride_from = Screen::Ride;
                // `--warm-up N`: laps of the track while the route loads.
                self.warm_up = self
                    .args
                    .warm_up
                    .filter(|_| self.chosen.is_some())
                    .map(WarmUp::new);
                // `--inspect`: the route looked over, or the track.
                if self.args.inspect {
                    self.warm_up = None;
                    self.inspection = Some(Inspection::default());
                }
                // `--fitness-test`: the FTP test, from where it is said.
                if self.args.fitness_test {
                    self.test = Some(FtpTest::new(true).starting_at(self.args.fitness_test_at));
                }
                // `--session KEY`: a session, from where it is said; it
                // has its own warm-up.
                if let Some(key) = &self.args.session {
                    let zones = self.args.zones.unwrap_or(self.config.zones);
                    let ftp = self.menus.training.ftp(zones);
                    self.workout =
                        Session::of(key, ftp).map(|s| s.starting_at(self.args.session_at));
                    match self.workout {
                        Some(_) => self.warm_up = None,
                        None => warn!("no session {key} in the catalogue"),
                    }
                    // `--session-road`: on the road made for it.
                    if let Some(workout) = self.workout.as_ref().filter(|_| self.args.session_road)
                    {
                        let weight = self
                            .config
                            .weight_kg
                            .unwrap_or(rustine_game::config::DEFAULT_WEIGHT_KG);
                        match rustine_game::session_road::road_for(
                            workout.name(),
                            &workout.run().workout,
                            ftp,
                            weight,
                            self.args.session_land,
                        ) {
                            Ok(found) => self.chosen = Some(found.path),
                            Err(e) => warn!("the session's road could not be made: {e}"),
                        }
                    }
                }
                self.menus.screen = if self.chosen.is_some() && self.warm_up.is_none() {
                    Screen::Loading
                } else {
                    Screen::Ride
                };
            }
        } else if !self.preview() {
            let server = self.args.server.clone();
            // A preview goes where it says, not by who rides; a game that
            // takes another's place (the update, the game again on another
            // card) goes on as who rode there.
            #[cfg(debug_assertions)]
            let previewed = self.args.preview.is_some();
            #[cfg(not(debug_assertions))]
            let previewed = false;
            // Started with the computer, into the notification area: who
            // rode last, to be told what happens (`rustine_game::away`).
            let who = if previewed || instance::same_rider() {
                Who::Same
            } else if self.args.tray {
                Who::SameUnlessCoded
            } else {
                Who::Asked
            };
            self.menus.start(&mut self.config, server.as_deref(), who);
        }
        self.home_shots_of(&self.menus.server.clone());
        let check = !(self.args.no_update || self.args.demo || self.args.screenshot.is_some());
        if !self.updater.busy() {
            self.updater.start(check, self.args.unattended_update);
        }
    }

    /// The game ends: the trainer is handed back and every device let go
    /// now, rather than whenever what is left of the game goes; the ride
    /// on its way is kept. The textures kept apart (the flags, the riders'
    /// pictures) go while Godot is still there: let go when the library is
    /// unloaded, after it, they made the game panic as it closed.
    fn exit_tree(&mut self) {
        // Closed from the Accueil, its world never made: it drew, and the
        // card it was tried on stays.
        if !self.drawn && Engine::singleton().get_frames_drawn() >= 3 {
            gpu::end_trial();
        }
        self.stop_loading();
        if self.course.is_some() || self.menus.screen == Screen::Ride {
            self.leave_ride();
        }
        self.devices.stop();
        self.presence.leave();
        // What threads keep of Godot, let go while Godot is still there
        // (`kept_by_threads_is_let_go_at_exit`).
        crate::flags::forget();
        crate::menus::screens::avatar::forget();
        crate::menus::screens::achievements::forget();
        crate::menus::screens::loading::forget();
        crate::menus::splash::forget();
        if let Some(tray) = &self.tray {
            tray.forget();
        }
    }

    /// F11, or Alt and Enter: the whole screen or a window, before the
    /// menus see the key (Enter would press what has the focus). An arrow
    /// on a page where nothing has the focus gives it to the page's first
    /// choice, rather than moving it.
    fn input(&mut self, event: Gd<InputEvent>) {
        // The mouse moves or clicks: its pointer is back. A motion of
        // nothing (which hiding the pointer may make) is no move.
        let moved = match event.clone().try_cast::<InputEventMouseMotion>() {
            Ok(motion) => motion.get_relative() != Vector2::ZERO,
            Err(event) => event.try_cast::<InputEventMouseButton>().is_ok(),
        };
        if moved {
            self.mouse_at = self.seconds;
            if self.pointer_hidden {
                self.pointer_hidden = false;
                Keyboard::singleton().set_mouse_mode(MouseMode::VISIBLE);
            }
        }
        let arrow = ["ui_up", "ui_down", "ui_left", "ui_right"]
            .iter()
            .any(|action| event.is_action_pressed_ex(*action).allow_echo(true).done());
        if arrow
            && let Some(view) = &mut self.view
            && view.layer.is_visible()
            && view.focus_first()
        {
            if let Some(mut viewport) = self.base().get_viewport() {
                viewport.set_input_as_handled();
            }
            return;
        }
        let Ok(key) = event.try_cast::<InputEventKey>() else {
            return;
        };
        // Placing an element of the HUD: the arrows push it, Enter or
        // Escape put it down.
        if self.hud_placing() && key.is_pressed() {
            let step = match key.get_keycode() {
                Key::LEFT => Some(Move::Left),
                Key::RIGHT => Some(Move::Right),
                Key::UP => Some(Move::Up),
                Key::DOWN => Some(Move::Down),
                Key::ENTER | Key::KP_ENTER | Key::ESCAPE => Some(Move::Accept),
                _ => None,
            };
            if let Some(step) = step {
                self.place_by(step);
                if let Some(mut viewport) = self.base().get_viewport() {
                    viewport.set_input_as_handled();
                }
                return;
            }
        }
        // In a ride, Tab opens the icons' menu (▲ on the Ride's pad), and
        // while it is open the arrows, Enter and Escape are its.
        if self.menus.screen == Screen::Ride
            && !self.menus.ending
            && self.photo.is_none()
            && key.is_pressed()
            && !key.is_echo()
        {
            let open = self.icon_menu.is_open();
            let step = match key.get_keycode() {
                Key::TAB if open => Some(Move::Back),
                Key::TAB => Some(Move::Up),
                Key::LEFT if open => Some(Move::Left),
                Key::RIGHT if open => Some(Move::Right),
                Key::UP if open => Some(Move::Up),
                Key::DOWN if open => Some(Move::Down),
                Key::ENTER | Key::KP_ENTER if open => Some(Move::Accept),
                Key::ESCAPE if open => Some(Move::Back),
                _ => None,
            };
            if let Some(step) = step
                && self.menu_press(step)
            {
                if let Some(mut viewport) = self.base().get_viewport() {
                    viewport.set_input_as_handled();
                }
                return;
            }
        }
        let enter = matches!(key.get_keycode(), Key::ENTER | Key::KP_ENTER);
        // The Accueil is a window: the key is the game's.
        if key.is_pressed()
            && !key.is_echo()
            && !self.accueil_window
            && (key.get_keycode() == Key::F11 || (enter && key.is_alt_pressed()))
        {
            let whole = !self.config.video.fullscreen;
            self.apply(Action::Change(Change::Fullscreen(whole)));
            if let Some(mut viewport) = self.base().get_viewport() {
                viewport.set_input_as_handled();
            }
        }
    }

    /// Escape, or the Ride's B: back. In the photo mode, the mouse: the
    /// right button held turns the camera, the wheel brings it nearer
    /// (with Ctrl, a longer lens).
    fn unhandled_input(&mut self, event: Gd<InputEvent>) {
        if self.photo.is_some() {
            let mut handled = false;
            if let Ok(button) = event.clone().try_cast::<InputEventMouseButton>() {
                let pressed = button.is_pressed();
                let ctrl = button.is_ctrl_pressed();
                match button.get_button_index() {
                    MouseButton::RIGHT => {
                        self.turning = pressed;
                        handled = true;
                    }
                    MouseButton::WHEEL_UP if pressed => {
                        self.photo_asks.push(if ctrl {
                            PhotoAsk::Lens(1)
                        } else {
                            PhotoAsk::Zoom(1.0)
                        });
                        handled = true;
                    }
                    MouseButton::WHEEL_DOWN if pressed => {
                        self.photo_asks.push(if ctrl {
                            PhotoAsk::Lens(-1)
                        } else {
                            PhotoAsk::Zoom(-1.0)
                        });
                        handled = true;
                    }
                    _ => {}
                }
            } else if let Ok(motion) = event.clone().try_cast::<InputEventMouseMotion>()
                && self.turning
            {
                let moved = motion.get_relative();
                self.photo_asks.push(PhotoAsk::Turn(moved.x, moved.y));
                handled = true;
            }
            if handled {
                if let Some(mut viewport) = self.base().get_viewport() {
                    viewport.set_input_as_handled();
                }
                return;
            }
        }
        if event.is_action_pressed("ui_cancel") && !event.is_echo() {
            self.go_back();
            if let Some(mut viewport) = self.base().get_viewport() {
                viewport.set_input_as_handled();
            }
        }
    }

    fn unhandled_key_input(&mut self, event: Gd<InputEvent>) {
        // The photo mode: its own keys; the arrows move the camera, held
        // (`photo_frame`).
        if self.photo.is_some()
            && let Ok(key) = event.clone().try_cast::<InputEventKey>()
            && key.is_pressed()
        {
            let once = !key.is_echo();
            let ask = match key.get_keycode() {
                // Escape closes the report's form first.
                Key::ESCAPE if once && self.photo_report.is_some() => Some(PhotoAsk::Report),
                Key::P | Key::ESCAPE if once => Some(PhotoAsk::Toggle),
                Key::H if once => Some(PhotoAsk::Hud),
                Key::G if once => Some(PhotoAsk::Grid),
                Key::C if once => Some(PhotoAsk::Rider),
                Key::F if once => Some(PhotoAsk::Still),
                Key::R if once => Some(PhotoAsk::Reset),
                Key::ENTER | Key::KP_ENTER if once => Some(PhotoAsk::Take),
                Key::BRACKETLEFT => Some(PhotoAsk::Stop(-1)),
                Key::BRACKETRIGHT => Some(PhotoAsk::Stop(1)),
                _ => None,
            };
            let held = matches!(
                key.get_keycode(),
                Key::LEFT
                    | Key::RIGHT
                    | Key::UP
                    | Key::DOWN
                    | Key::PAGEUP
                    | Key::PAGEDOWN
                    | Key::SPACE
            );
            if ask.is_some() || held {
                self.photo_asks.extend(ask);
                if let Some(mut viewport) = self.base().get_viewport() {
                    viewport.set_input_as_handled();
                }
                return;
            }
        }
        // Looking a route over: its own keys, held ones moving again.
        if self.inspection.is_some()
            && self.menus.screen == Screen::Ride
            && !self.menus.ending
            && let Ok(key) = event.clone().try_cast::<InputEventKey>()
            && key.is_pressed()
        {
            let step = if key.is_shift_pressed() {
                LONG_STEP_M
            } else {
                STEP_M
            };
            if key.get_keycode() == Key::P && !key.is_echo() {
                self.photo_asks.push(PhotoAsk::Toggle);
                if let Some(mut viewport) = self.base().get_viewport() {
                    viewport.set_input_as_handled();
                }
                return;
            }
            let ask = match key.get_keycode() {
                Key::SPACE if !key.is_echo() => Some(Ask::Toggle),
                Key::RIGHT => Some(Ask::By(step)),
                Key::LEFT => Some(Ask::By(-step)),
                Key::UP if !key.is_echo() => Some(Ask::Faster),
                Key::DOWN if !key.is_echo() => Some(Ask::Slower),
                _ => None,
            };
            if let Some(ask) = ask {
                self.inspect_asks.push(ask);
                if let Some(mut viewport) = self.base().get_viewport() {
                    viewport.set_input_as_handled();
                }
                return;
            }
        }
        // A session: N, on to its next step.
        if self.workout.is_some()
            && self.menus.screen == Screen::Ride
            && !self.menus.ending
            && let Ok(key) = event.clone().try_cast::<InputEventKey>()
            && key.is_pressed()
            && !key.is_echo()
            && key.get_keycode() == Key::N
        {
            self.skips_asked += 1;
            if let Some(mut viewport) = self.base().get_viewport() {
                viewport.set_input_as_handled();
            }
            return;
        }
        if let Ok(key) = event.try_cast::<InputEventKey>()
            && key.is_pressed()
            && !key.is_echo()
            && matches!(key.get_keycode(), Key::ENTER | Key::KP_ENTER)
        {
            self.entered = true;
        }
    }

    fn process(&mut self, delta: f64) {
        let began = std::time::Instant::now();
        let frame_ms = self
            .frame_began
            .replace(began)
            .map_or(delta, |before| (began - before).as_secs_f64())
            * 1000.0;
        let dt = (delta as f32).min(0.1);
        self.seconds += delta;
        self.window_settles();
        #[cfg(debug_assertions)]
        self.rebuild_world_on();
        #[cfg(debug_assertions)]
        if let Some(after) = self.args.away
            && self.seconds >= after
        {
            // Once: brought back by its own option, or before by a game
            // started meanwhile.
            if !self.going.going() && self.away_back.is_none() {
                self.going.start();
                self.away_back = Some(2.0 * after);
            } else if self.away_back.is_some_and(|back| self.seconds >= back) {
                self.args.away = None;
                self.bring_to_front();
            }
        }
        match self.heard() {
            Some(instance::Ask::Show) => {
                info!("a game started meanwhile asks this one to the front");
                self.bring_to_front();
            }
            Some(instance::Ask::Quit) => {
                info!("asked to quit by another program (the installer)");
                // Started on a card and asked to end before it drew: the
                // card is not to blame (the game that waits for this one
                // would let it go), and is tried again at the next start.
                if !self.drawn {
                    gpu::end_trial();
                }
                self.quit();
                return;
            }
            None => {}
        }
        match self.tray.as_mut().and_then(crate::tray::Tray::take) {
            Some(crate::tray::Ask::Show) => self.bring_to_front(),
            Some(crate::tray::Ask::Switch) => {
                // Not in a ride: who rides is asked once it is over. Asked
                // before the window comes back, which then comes as the
                // Accueil's.
                if self.menus.user.is_some()
                    && !matches!(self.menus.screen, Screen::Ride | Screen::Loading)
                {
                    self.apply(Action::StepAside);
                }
                self.bring_to_front();
            }
            Some(crate::tray::Ask::Quit) => {
                info!("the game ends: « Quitter Rustine », from its icon");
                self.quit();
            }
            Some(crate::tray::Ask::Cross) => self.cross(),
            None => {}
        }
        // A click on one of its notifications: to the front, on the page
        // it is about.
        if let Some(opens) = self.notifier.as_ref().and_then(|n| n.clicked()) {
            info!(?opens, "a notification clicked");
            self.bring_to_front();
            self.open_on(opens);
        }
        self.go_away_on();
        // The Accueil's pictures: those that came, those of a server the
        // game reached.
        let arrived = self.home_shots.arrived();
        if !arrived.is_empty() {
            crate::menus::splash::arrived(arrived);
        }
        crate::menus::splash::step();
        if let Some(server) = self.config.server.clone()
            && normalize_server(&server) != self.home_shots.server()
        {
            self.home_shots_of(&server);
        }
        // The card the settings name has drawn: its trial is over.
        // Its world drawn too: the Accueil draws none, and a card that
        // draws it but not the world is no card to keep.
        let world_drawn = self
            .world_since
            .is_some_and(|from| Engine::singleton().get_frames_drawn() >= from + 3);
        if !self.drawn && world_drawn {
            self.drawn = true;
            if let Some(tried) = gpu::end_trial() {
                info!(
                    "graphics: {} draws with {}, as the settings say",
                    tried.card.as_deref().unwrap_or("the card Godot takes"),
                    self.draws_with
                        .map_or("what Godot takes", gpu::Driver::label),
                );
            }
        }
        let now = self.seconds;
        // The screens, now and then: one may have been plugged in or
        // taken away, the window moved to another.
        if now - self.displayed_at >= DISPLAY_EVERY_S {
            self.displayed_at = now;
            self.look_at_display();
        }
        // A mouse left alone: its pointer goes, until it moves again.
        if !self.pointer_hidden && self.seconds - self.mouse_at > f64::from(POINTER_HIDES_AFTER_S) {
            self.pointer_hidden = true;
            Keyboard::singleton().set_mouse_mode(MouseMode::HIDDEN);
        }
        self.devices.drain(now);
        // What a device was found to do, the first time: told in the
        // menus, once.
        let resistance =
            self.config.trainer.resistance && !self.args.demo && !self.args.simulate_power;
        let estimating = self.devices.estimating(now);
        self.devices.compat.settle(now, resistance, estimating);
        for verdict in self.devices.compat.take_ready() {
            info!("devices: {}", verdict.gist().replace('\n', " — "));
            if !self.config.devices_told.contains(&verdict.key) {
                self.menus.feedback.devices.push(verdict);
            }
        }
        self.telemetry.frame(
            delta,
            self.menus.screen == Screen::Ride && !self.menus.ending,
        );

        // What the player did on the menus, and what the server answered.
        let actions = self.view.as_mut().map(MenusView::take).unwrap_or_default();
        for action in actions {
            self.apply(action);
        }
        self.menus
            .receive(&mut self.config, &self.recorder, &mut self.updater);
        // A session started, and the game may tell: it does.
        if std::mem::take(&mut self.menus.privacy.due) {
            self.tell();
        }
        if self.updater.follow() {
            // An unattended update started the new game.
            self.quit();
            return;
        }
        #[cfg(target_os = "android")]
        self.hand_over_update();
        self.shared.start(
            self.menus.shares_routes(),
            self.config.server.as_deref(),
            self.config.token.as_deref(),
            &mut self.found,
        );
        self.shared.follow(&mut self.found, &mut self.fetching);
        // The routes' profiles, where the menus show them, and the best
        // times of the one whose details show.
        if matches!(self.menus.screen, Screen::Menu | Screen::Routes) {
            self.overviews.want(&self.found);
        }
        self.overviews.receive();
        self.menus.want_board(
            &self.found,
            self.config.routes_sort.unwrap_or_default(),
            self.config.token.as_deref(),
        );
        self.menus.want_proposals(self.config.token.as_deref());
        self.menus.want_rooms(self.config.token.as_deref());
        self.menus.want_stats(self.config.token.as_deref());
        self.menus.want_achievements(self.config.token.as_deref());
        // What the achievements' page shows is seen.
        if self.menus.achievements_seen(&mut self.config) {
            let _ = self.config.save();
        }
        self.menus.want_avatars(self.config.token.as_deref());

        // `--preview join`: from the menu (or the vault's question over
        // it) to beside the first of those followed who rides, as soon as
        // the home page hears of one.
        #[cfg(debug_assertions)]
        if self.args.preview.as_deref() == Some("join")
            && matches!(self.menus.screen, Screen::Menu | Screen::Shield)
            && let Some(riding) = self.menus.people.riding.first()
        {
            let username = riding.rider.username.clone();
            self.args.preview = None;
            self.apply(Action::Join(username));
        }
        // `--preview meetup`: from the menu to the first ride with
        // friends it is time to go to, as soon as the home page hears of
        // one.
        #[cfg(debug_assertions)]
        if self.args.preview.as_deref() == Some("meetup")
            && matches!(self.menus.screen, Screen::Menu | Screen::Shield)
            && let Some(id) = {
                let now = rustine_game::clock::now();
                let meetups = &self.menus.people.meetups;
                meetups
                    .iter()
                    .find(|meetup| meetup.going() && meetup.open(now))
                    .map(|meetup| meetup.id)
            }
        {
            self.args.preview = None;
            self.apply(Action::MeetupGo(id));
        }
        // `--preview ride`: from the menu straight to the track, or to
        // the route `--route` names, as if picked there (with `--inspect`,
        // to look it over).
        #[cfg(debug_assertions)]
        if self.args.preview.as_deref() == Some("ride") && self.menus.screen == Screen::Menu {
            self.args.preview = None;
            match self.args.route.as_deref() {
                Some(asked) if self.args.inspect => {
                    let path = roads::named(asked, &self.found);
                    self.apply(Action::Inspect(Some(path)));
                }
                Some(asked) => {
                    let path = roads::named(asked, &self.found);
                    self.apply(Action::Ride(Some(path)));
                }
                None => {
                    self.menus.ride_from = Screen::Menu;
                    self.menus.screen = Screen::Ride;
                }
            }
        }
        // What a change of screen does, once.
        let screen = self.menus.screen;
        if self.screen_before != Some(screen) && self.greeted() {
            // The passwords shown by the eye are hidden again.
            self.menus.hide_passwords();
            self.arrive(screen);
            self.screen_before = Some(screen);
        }
        let riding = screen == Screen::Ride;
        if screen == Screen::Loading {
            if self.preparing.is_some() || self.placing.is_some() {
                self.loading_s += delta;
            }
            self.load_on(delta as f32);
        }
        // A warm-up: the route gets ready behind, and the ride goes onto
        // it once the laps are done.
        if riding && self.warm_up.is_some() {
            if !self.route_ready && !self.route_failed {
                self.load_on(delta as f32);
            }
            let route = if self.route_failed {
                warming::Route::Failed
            } else if self.route_ready {
                warming::Route::Ready
            } else {
                warming::Route::Coming(self.menus.loading.share)
            };
            let distance = self.session.motion.distance_m;
            match self.warm_up.as_mut().map(|w| w.step(distance, route, dt)) {
                Some(warming::Step::Switch) => self.onto_route(),
                Some(warming::Step::Done) => self.warm_up = None,
                _ => {}
            }
        }
        match screen {
            // The instances to choose from, asked once.
            Screen::Connect => self.menus.ask_directory(),
            Screen::Settings | Screen::Welcome => {
                if let Some(url) = self.menus.follow_strava(&self.config, now) {
                    open_page(&url);
                }
            }
            Screen::Activity => self.menus.look_after_strava(&self.config, now),
            Screen::SecondFactor => {
                if let Some(url) = self.menus.follow_sign_in(now) {
                    open_page(&url);
                }
            }
            _ => {}
        }
        self.menus.look_after_people(&self.config, now);
        self.tell_while_away();
        if self.menus.look_after_news(&mut self.config) {
            let _ = self.config.save();
        }

        // `--press`: the next key or move of the mouse, four seconds into
        // a ride on its route (or the velodrome's), then on whatever
        // screen follows.
        let on_its_road =
            self.course.is_some() || (self.chosen.is_none() && self.warm_up.is_none());
        if !self.pressing.is_empty()
            && (self.pressed_any
                || (self.menus.screen == Screen::Ride
                    && on_its_road
                    && self.seconds - self.ride_began > 4.0))
        {
            self.pressed_any = true;
            if self.press_wait > 0 {
                self.press_wait -= 1;
            } else {
                let (event, wait) = self.pressing.remove(0);
                self.press_wait = wait;
                if let Some(event) = event {
                    Keyboard::singleton().parse_input_event(&event);
                }
            }
        }
        // The photo mode: what was asked of it, the arrows held, a picture
        // on its way, a season on its way.
        self.photo_frame(dt, delta as f32);
        let still = self.photo.as_ref().is_some_and(|photo| photo.still);
        let world_dt = if still { 0.0 } else { dt };
        self.world_seconds += world_dt;

        let keys = Keyboard::singleton();
        // The arrows are the icons' menu's while it is open.
        let menu_open = self.icon_menu.is_open();
        let held = [
            keys.is_key_pressed(Key::UP) && !menu_open,
            keys.is_key_pressed(Key::DOWN) && !menu_open,
            keys.is_key_label_pressed(Key::PLUS) || keys.is_key_pressed(Key::KP_ADD),
            keys.is_key_label_pressed(Key::MINUS) || keys.is_key_pressed(Key::KP_SUBTRACT),
        ];
        let before = self.held;
        self.held = held;
        let pressed = |k: usize| f32::from(u8::from(held[k] && !before[k]));
        // The Ride's buttons through the menus, and B in a ride.
        let in_menus = !riding || self.menus.ending;
        let mut steps = self.devices.moves(now, in_menus);
        // `--moves`: as if from the bike, one every 0.8 s from the fifth
        // second on.
        if !self.args.moves.is_empty() && self.seconds >= 5.0 + 0.8 * self.moved as f64 {
            steps.push(self.args.moves.remove(0));
            self.moved += 1;
        }
        for step in steps {
            self.step(step, riding);
        }
        // Enter does what the update's screen offers first: install it,
        // then start the new game.
        if std::mem::take(&mut self.entered) && !riding {
            if let Stage::Offered(offer) = &self.updater.stage {
                info!("the update is asked for, by Enter");
                let offer = offer.clone();
                self.updater.install(offer);
            } else if matches!(self.updater.stage, Stage::Ready(_)) && {
                info!("the new game is asked for, by Enter");
                self.updater.restart(self.menus.user.is_some())
            } {
                self.quit();
                return;
            }
        }

        // Up and Down set the simulated power, ten watts a press; by
        // touch, "+" and "−", a step of `TAP_W` a tap. Paddles:
        // pushed in, they brake (so does Space); pulled out, they move the
        // rider's line: left paddle (or the Left key) down towards the
        // inside, right paddle (or Right) up the banking.
        let taps = self.scenery.as_mut().map_or(0, |s| s.hud.take_power_taps());
        let up_down = 10.0 * (pressed(0) - pressed(1)) + TAP_W * taps as f32;
        let paddles = self.devices.paddles();
        // Unless the player turned the brakes off, or the virtual gears.
        let brake = if !self.config.trainer.brakes_on() {
            0.0
        } else if keys.is_key_pressed(Key::SPACE) {
            1.0
        } else {
            paddles.push
        };
        let steer = paddles.right_pull - paddles.left_pull
            + f32::from(u8::from(keys.is_key_pressed(Key::RIGHT)))
            - f32::from(u8::from(keys.is_key_pressed(Key::LEFT)));
        let devices = &self.devices;
        let trainer = devices
            .power_w(now)
            .filter(|_| !self.args.simulate_power)
            .map(|p| (p, devices.cadence_rpm(now).unwrap_or(0.0)));
        let estimated = trainer.is_some() && devices.estimating(now);
        // A demo's heart, where no strap beats: a little up and down.
        let demo_heart =
            self.args.demo_heart.filter(|_| self.args.demo).map(|bpm| {
                (f32::from(bpm) + 3.0 * (self.seconds / 7.0).sin() as f32).round() as u16
            });
        let input = Input {
            trainer,
            estimated,
            heart_rate: devices.heart_rate(now).or(demo_heart),
            simulate: self.args.demo || self.args.simulate_power,
            demo_power: self.args.demo_power,
            up_down,
            brake,
            steer,
            ftp_w: self
                .args
                .zones
                .unwrap_or(self.config.zones)
                .ftp_w
                .map(f32::from),
            // What a ride with friends asks is said where it is stepped.
            held: false,
            drawn_mps: 0.0,
        };
        if devices.bluetooth_on() && self.seconds - self.readings_at >= f64::from(READINGS_EVERY_S)
        {
            self.readings_at = self.seconds;
            info!(
                "devices: {}; trainer {:?}, controllers {:?}, heart strap {:?}; {:?} W, {:?} rpm, {:?} bpm",
                devices.status,
                devices.trainer,
                devices.controllers,
                devices.heart_strap,
                devices.power_w(now),
                devices.cadence_rpm(now),
                devices.heart_rate(now),
            );
        }
        let route = self.course.as_ref().map(|course| course.route.clone());
        // The gears: + and -, and the Ride's shifters, during a ride and
        // on a trainer that has them; while it holds a session's power,
        // how hard it is.
        let keys = (pressed(2) - pressed(3)) as i32 + std::mem::take(&mut self.remote_shifts);
        match self.workout.as_mut().filter(|w| riding && w.holding()) {
            Some(workout) => workout.bias(keys + self.devices.take_shifts()),
            None => self.devices.shift(keys, riding),
        }
        // What is asked of the trainer, every frame: the feed writes only
        // what changed, and only what the player asked for
        // (`trainer::wish`: never in a demo nor with simulated power).
        let grade = match &route {
            // The road as far ahead as the trainer is late in changing
            // (`trainer::ahead_m`; none at first).
            Some(route) if riding => road_grade(
                route,
                self.session.road_m()
                    + trainer::ahead_m(&self.config, self.session.motion.speed_mps),
            ),
            // The track: what the wheels climb up its banking.
            None if riding && self.inspection.is_none() => self.session.grade,
            _ => 0.0,
        };
        // A session in ERG: the power its step asks, while the legs turn.
        let driven = self.devices.control.is_some();
        let cadence = self.devices.cadence_rpm(now);
        let erg = self
            .workout
            .as_mut()
            .filter(|_| riding)
            .and_then(|w| w.hold(cadence, driven, self.seconds));
        // Looking a route over is not riding it: the trainer is left alone
        // as in a demo.
        let mut wish = trainer::wish(
            &self.config,
            self.args.demo || self.inspection.is_some(),
            self.args.simulate_power,
            grade,
            self.devices.gear,
            erg,
        );
        // The trainer's delay measured on its page, at the player's word:
        // while the page is up, the trainer driven by the road (the box
        // ticked) and not in a demo; let go otherwise.
        let measuring = self.menus.screen == Screen::Settings
            && self.menus.settings.tab == Tab::Trainer
            && !riding
            && wish.control
            && driven;
        // `--preview trainer-measure`: as it shows, without a trainer.
        #[cfg(debug_assertions)]
        let measuring = measuring
            || self
                .args
                .preview
                .as_deref()
                .is_some_and(|p| p.starts_with("trainer-measure"));
        if !measuring {
            self.menus.settings.latency = None;
        }
        if let Some(measure) = self.menus.settings.latency.as_mut() {
            let pedalling = self.devices.power_w(now).is_some_and(|w| w >= 40.0)
                || self.devices.cadence_rpm(now).is_some_and(|rpm| rpm >= 30.0);
            measure.step(self.seconds, pedalling);
            if let Some(felt) = measure.felt_pct() {
                wish = trainer::measuring(wish, felt);
            }
        }
        self.devices.wish(wish);
        let inspected = self.inspection.as_mut().filter(|_| riding);
        if let Some(look) = inspected {
            // The photo mode holds the rider as it was: riding on, its
            // pedals and its wheels still, or a foot on the ground.
            if self.photo.is_none() {
                if let Some(hud) = self.scenery.as_mut().map(|s| &mut s.hud) {
                    self.inspect_asks
                        .extend(hud.take_seek().map(|share| Ask::To(f64::from(share))));
                    self.inspect_asks.extend(hud.take_inspect_click());
                }
                // The track is a loop of its lap.
                let (length, closed) = route
                    .as_ref()
                    .map_or((f64::from(velodrome::LAP_M), true), |route| {
                        (f64::from(route.length), route.closed)
                    });
                let mut at = self.session.road_m();
                for ask in std::mem::take(&mut self.inspect_asks) {
                    // A map of the world where the rider is: the browser's,
                    // at an address the game makes from the route's file;
                    // or where that is, copied.
                    if matches!(ask, Ask::Map(_) | Ask::Copy) {
                        let place = route
                            .as_deref()
                            .and_then(|route| rustine_game::inspect::Place::on(route, at));
                        match (ask, place) {
                            (Ask::Map(map), Some(place)) => {
                                info!("inspection: a map of the world opened ({map:?})");
                                open_page(&place.url(map));
                            }
                            (Ask::Copy, Some(place)) => {
                                info!("inspection: where the rider is copied");
                                godot::classes::DisplayServer::singleton()
                                    .clipboard_set(place.coordinates().as_str());
                            }
                            _ => {}
                        }
                        continue;
                    }
                    at = look.ask(ask, at, length, closed);
                }
                at = look.advance(at, length, closed, dt);
                self.session
                    .place(route.as_deref(), at, look.speed_mps(), dt);
            }
        } else {
            // Whoever the rider comes up behind is gone round: by the
            // player, or by the game where they do not steer round
            // (`passing`). Not while carried beside a friend.
            let mut input = input;
            // A ride with friends: held at the line until its hour, then,
            // where they stay together, drawn towards the others of it.
            if riding
                && self.join.is_none()
                && let Some(meetup) = &self.meetup
            {
                use rustine_game::meetup::{PEDALLING_W, pull_mps};
                input.held = meetup.held_for(rustine_game::clock::now()).is_some();
                if meetup.together && !input.held {
                    let gaps = self.presence.gaps_to(&meetup.riders, &self.session);
                    input.drawn_mps = pull_mps(&gaps, self.session.power_w >= PEDALLING_W, dt);
                }
            }
            if riding && self.join.is_none() {
                let mut near = self.presence.near(&self.session, route.is_none());
                if let (Some(company), Some(_)) = (&self.company, route.as_deref()) {
                    near.extend(company.near(&self.session));
                }
                input.steer = self.session.make_way(input.steer, &near, route.as_deref());
            }
            self.session.step(&input, route.as_deref(), riding, dt);
            // Begun beside someone: carried level with them for a while,
            // once riding together has them on the road.
            if riding && let Some(join) = &mut self.join {
                let friend = self.presence.where_is(&join.username);
                if join.step(&mut self.session, friend, route.as_deref(), dt) {
                    // The ride's clock waits for the count to be over.
                    self.session.motion.elapsed_s = 0.0;
                } else {
                    // On their own from here: the ride's clock, what it
                    // adds up and what is kept of it start now.
                    self.join = None;
                    self.session.begin_again(route.as_deref());
                    self.tally.forget();
                }
            }
            if let (Some(company), Some(route)) = (&mut self.company, route.as_deref())
                && riding
            {
                company.step(&self.session, route, dt);
            }
            if let Some(test) = self.test.as_mut().filter(|_| riding) {
                test.step(
                    self.session.motion.elapsed_s,
                    self.session.power_w,
                    self.session.source == PowerSource::Trainer,
                    dt,
                );
            }
            // What the ride adds up, for the HUD: nothing while held at
            // the line of a ride with friends, which has not begun.
            if riding && self.photo.is_none() && !input.held {
                let zones = self.args.zones.unwrap_or(self.config.zones);
                self.tally.step(&self.session, route.as_deref(), zones, dt);
            }
        }
        if riding {
            self.icon_menu.step(dt);
        } else {
            self.icon_menu.close();
        }
        // "Terminer" clicked: whether the ride is to end, asked as Escape
        // or the Ride's B ask it.
        if self
            .scenery
            .as_mut()
            .map(|s| &mut s.hud)
            .is_some_and(|hud| hud.take_end_click())
            && riding
            && !self.menus.ending
            && self.photo.is_none()
        {
            self.go_back();
        }
        // The mouse on the icons' menu: its reminder opens it, an item is
        // taken as the pad's A would.
        if let Some(click) = self
            .scenery
            .as_mut()
            .map(|s| &mut s.hud)
            .and_then(|hud| hud.take_menu_click())
            && riding
            && !self.menus.ending
            && self.photo.is_none()
        {
            use crate::hud_menu::Click;
            match click {
                Click::Hint if self.icon_menu.is_open() => self.icon_menu.close(),
                Click::Hint => {
                    self.menu_press(Move::Up);
                }
                Click::Item(at) => {
                    self.icon_menu.point(at);
                    self.menu_press(Move::Accept);
                }
            }
        }
        // A phone as the ride's remote: what it asked, done as the pad's.
        self.remote_frame(dt, riding);
        // The photo mode's rider: as it was, or as the player chose.
        let mut stance = Stance::Seated;
        if let Some(photo) = &self.photo {
            let (stand, lean, heading) = self.rider_was;
            (stance, self.session.stand, self.session.lean) = photo.posture.rider(stand, lean);
            // Turned on the spot, as the road slopes under it.
            self.session.heading = heading + photo.facing_deg.to_radians();
        }
        let (position, rotation, pose) =
            self.session
                .pose(route.as_deref(), riding, self.world_seconds);
        if riding {
            // How much of the grade the trainer followed: a lap counts on
            // the route's board only where it was enough.
            let followed = trainer::followed_pct(
                &self.config,
                self.args.demo || self.inspection.is_some(),
                self.args.simulate_power,
                self.devices.control.is_some(),
                erg,
            );
            // Nothing is kept of a ride begun beside someone before the
            // rider is on their own: its clock starts then.
            if self.join.is_none() {
                self.recorder
                    .record(&self.session, route.as_deref(), followed);
            }
            // A lap of the track goes on its board, as the server counts
            // it, only where the trainer followed the grade enough all
            // along it, a ride on a trainer kept.
            self.session.laps.mark(
                followed >= rustine_net::activity::MIN_GRADE_PCT
                    && self.session.source == PowerSource::Trainer
                    && self.recorder.keeping(),
            );
            // The session counts its seconds as the journal does, and the
            // steps left early go to both between the same seconds.
            if let Some(workout) = &mut self.workout {
                workout.step(&self.session);
                // The player's presses (N, right on the Ride's pad) go on
                // at the second; the ramp test's leaves its steps at once.
                workout.forget_skip(self.seconds);
                for _ in 0..std::mem::take(&mut self.skips_asked) {
                    if workout.ask_skip(self.seconds) {
                        self.recorder.skip();
                    }
                }
                for _ in 0..workout.take_skips() {
                    workout.skip();
                    self.recorder.skip();
                }
                // So does the trainer's holding the power or letting it go.
                if let Some(on) = workout.erg_changed() {
                    self.recorder.erg(on);
                }
            }
            // A session over ends its ride, a few seconds later, on its
            // summary (the owner's wish of 2026-12-02), and so does the
            // FTP test once cooled down; a demo that went straight to
            // it, with nowhere to go back to, rides on.
            let elapsed_s = self.session.motion.elapsed_s;
            let over = self
                .workout
                .as_ref()
                .is_some_and(|workout| workout.is_over())
                || self
                    .test
                    .as_ref()
                    .is_some_and(|test| test.is_over(elapsed_s));
            if over && self.menus.ride_from != Screen::Ride {
                let over_at = *self.session_over_at.get_or_insert(self.seconds);
                if self.seconds - over_at >= SESSION_ENDS_AFTER_S {
                    self.session_over_at = None;
                    info!(
                        test = self.test.is_some(),
                        "the session is over: its ride ends"
                    );
                    self.menus.end_ride();
                }
            } else {
                self.session_over_at = None;
            }
            let held = self
                .photo_weather
                .or_else(|| weather::held(self.args.weather, self.config.ambiance.weather));
            self.weather.ride_on(held, world_dt);
            let passes = self.config.ambiance.time_passes && !self.args.hold_hour;
            self.clock.ride_on(passes, world_dt);
        }
        let conditions = self.weather.conditions;
        // A road shines once the rain has wet it; and the wind in the
        // trees, the way the ride's smoke goes (`smoke::wind`), as hard as
        // the weather has it, harder in a storm.
        let blows = {
            let seed = self
                .course
                .as_ref()
                .map_or(0, |course| course.route.line.len() as u32);
            let towards = rustine_game::smoke::wind(seed).normalize_or_zero();
            let strength = conditions.wind + 0.4 * self.weather.storm(self.args.storm);
            glam::Vec2::new(towards.x, towards.z) * strength
        };
        if let Some(materials) = self.scenery.as_mut().map(|s| &mut s.materials) {
            materials.soak(self.weather.soaked);
            // What sways holds its lean while the world stands still.
            materials.blow(blows, (delta as f32 - world_dt).max(0.0));
        }
        // Lamps come on earlier under a grey sky.
        let night = (self.clock.daylight().night + 0.3 * conditions.grey).min(1.0);
        let dim = painted_dim(&self.daylight());
        if let Some(course) = &mut self.course {
            course.rotors.turn(self.world_seconds);
            course.clocks.show(self.clock.hour);
            course.drawn.show(night, conditions.cover, dim);
            course
                .drawn
                .ripple(self.world_seconds, self.clock.daylight().night);
            course.sky.carry(pose.position);
            course.smoke.step(
                (&course.drawn.chimneys, &course.drawn.vents),
                pose.position,
                self.clock.hour,
                self.clock.season,
                dim,
                world_dt,
            );
        }
        // In a tunnel, dark as at night, as the eyes get used to it.
        let in_tunnel = route
            .as_ref()
            .zip(self.eye)
            .is_some_and(|(route, eye)| rustine_game::tunnel::under(route, eye));
        let target = if in_tunnel { 1.0 } else { 0.0 };
        self.tunnel_dark += (target - self.tunnel_dark) * (1.0 - (-2.5 * dt).exp());
        if let Some(light) = self.scenery.as_mut().map(|s| &mut s.light) {
            light.shade(self.tunnel_dark);
        }
        // The light and the sky, the hour's, twice a second.
        self.since_painted += dt;
        if self.since_painted >= PAINT_EVERY_S {
            self.since_painted = 0.0;
            let (daylight, haze) = (self.daylight(), self.haze());
            // The sky as seen from where the camera is, a col or the sea.
            let above_m = self.eye.map_or(pose.position.y, |eye| eye.y);
            if let Some(light) = self.scenery.as_mut().map(|s| &mut s.light) {
                light.set(&daylight, haze, above_m);
            }
            let beyond = self.weather.conditions.hiding_beyond(ROAD_HAZE_M);
            if let Some(course) = &mut self.course {
                course.drawn.seen_within(beyond);
                course
                    .sky
                    .rainbow(self.weather.rainbow(), daylight.sun, painted_dim(&daylight));
            }
        }
        let rig = Rig {
            crank_angle: self.session.crank_angle,
            wheel_angle: self.session.wheel_angle,
            stand: self.session.stand,
            stance,
            drink: self.session.drink,
            // Out of the saddle as the ride has it; a photo's posture
            // its own.
            dance: if stance == Stance::Seated {
                self.session.dance
            } else {
                0.0
            },
        };
        let braking = self.session.brake > 0.05;
        if let Some(body) = self.scenery.as_mut().map(|s| &mut s.body) {
            body.place(position, rotation, rig);
            body.lamps(night >= EVENING, braking, dim);
        }
        if let Some(course) = &mut self.course {
            // This game's rider and those who ride the route with them.
            let riders: Vec<Rider> = if riding {
                std::iter::once((
                    self.session.road_m(),
                    self.session.lateral_m,
                    self.session.motion.speed_mps,
                ))
                .chain(self.presence.on_the_road())
                .chain(
                    self.company
                        .as_ref()
                        .map(|company| company.on_the_road(&self.session, &course.route))
                        .unwrap_or_default(),
                )
                .map(|(d, lateral, speed)| Rider {
                    d: d as f32,
                    across: lateral - ROAD_HALF_WIDTH,
                    speed,
                })
                .collect()
            } else {
                Vec::new()
            };
            if self.args.still_life {
                // `--still-life`: nothing drives, and nothing is asked of it.
                if course.traffic.root.is_visible() {
                    course.traffic.root.set_visible(false);
                }
            } else {
                course.traffic.drive(&riders, world_dt);
            }
        }
        if let Some([(head, head_strongest), (rear, rear_strongest)]) =
            self.scenery.as_mut().map(|s| &mut s.car_lamps)
        {
            glow_at(head, *head_strongest, dim);
            // The rear lamps glow softly by day, their red seen in the
            // sun, and fully at night.
            glow_at(rear, *rear_strongest, dim * (0.3 + 0.7 * night));
        }
        if let Some(lights) = self.scenery.as_mut().map(|s| &mut s.night_lights) {
            let cars = self
                .course
                .as_ref()
                .map(|course| course.traffic.placed())
                .unwrap_or_default();
            let torches = self
                .course
                .as_ref()
                .map(|course| course.life.torches())
                .unwrap_or_default();
            let lighting = Lighting::now(
                &self.clock.daylight(),
                conditions.grey,
                self.tunnel_dark,
                self.course
                    .as_ref()
                    .and_then(|course| course.drawn.nightscape.as_ref()),
                placed(position, rotation),
                braking,
                &cars,
                &torches,
            );
            lights.place(&lighting);
        }

        let on_road = route.is_some() && riding;
        let photo_view = match (&self.photo, route.as_ref()) {
            (Some(photo), Some(route)) if on_road => {
                Some((photo.pivot, photo.eye_over(|x, z| route.grid.height(x, z))))
            }
            (Some(photo), None) if riding => Some((
                photo.pivot,
                photo.eye_over(rustine_game::velodrome::camera_floor),
            )),
            _ => None,
        };
        // Where the rider is on the road, and the ground's height: what
        // the ride's cameras go by.
        let road = route.as_deref().filter(|_| on_road).map(|route| {
            (
                route,
                self.session.road_m(),
                self.session.lateral_m - rustine_world::ROAD_HALF_WIDTH,
            )
        });
        let ground = |x: f32, z: f32| match road {
            Some((route, ..)) => route.grid.height(x, z),
            None => rustine_game::velodrome::camera_floor(x, z),
        };
        // The views the options hold, to look at something.
        let look = match self.args.look[..] {
            [a, b, c, x, y, z] if on_road => Some((Vec3::new(x, y, z), Vec3::new(a, b, c))),
            _ => None,
        };
        let fixed_view = (on_road && (self.args.aside || self.args.above || self.args.high))
            || look.is_some()
            || (!on_road && self.args.stand);
        let (target, wanted) = if let Some(view) = photo_view {
            // The photo mode: where it puts the camera.
            view
        } else if let Some(view) = look {
            view
        } else if screen == Screen::Locker {
            // Close, level with the rider and turning around it. The card
            // covers the left of the screen: the camera looks a little to
            // the rider's left, so that the rider stands on the right.
            let a = (self.seconds * 0.35 % std::f64::consts::TAU) as f32;
            let target = pose.position + Vec3::Y * 0.9;
            let around = pose.forward * a.cos() + pose.outward * a.sin();
            let eye = target + around * 3.6 + Vec3::Y * 0.5;
            let right = (target - eye).cross(Vec3::Y).normalize_or(Vec3::X);
            // No gliding: the rider is moving, and must stay in frame.
            self.eye = None;
            (target - right * 0.9, eye)
        } else if !riding {
            // The menus: around the velodrome, slowly.
            let a = (self.seconds * 0.04 % std::f64::consts::TAU) as f32;
            (
                Vec3::new(0.0, 2.0, 0.0),
                Vec3::new(a.cos() * 95.0, 42.0, a.sin() * 70.0),
            )
        } else if let Some(route) = route.as_ref().filter(|_| on_road && self.args.aside) {
            // From beside the road, a little behind, at a walker's height
            // on the ground: a bridge, as seen from the bank.
            let target = pose.position + pose.forward * 10.0;
            let at = pose.position - pose.forward * 30.0 + pose.outward * 45.0;
            let wanted = at.with_y(route.grid.height(at.x, at.z) + 1.7);
            (target, wanted)
        } else if on_road && self.args.above {
            // From just above, looking down a little ahead: a crossroads
            // as a map would show it.
            let target = pose.position + pose.forward * 14.0;
            let wanted = pose.position - pose.forward * 4.0 + Vec3::Y * 42.0;
            (target, wanted)
        } else if riding && !on_road && self.args.stand {
            // From the stand's top rows, at the big screen across the
            // track.
            let [back, ..] = rustine_game::big_screen::screens();
            let screen = back.foot + Vec3::Y * 6.4;
            (screen, Vec3::new(screen.x * 0.5 + 4.0, 7.5, -36.0))
        } else if on_road && self.args.high {
            // From high above and behind: the country the road crosses.
            let target = pose.position + pose.forward * 260.0;
            let wanted =
                pose.position - pose.forward * 260.0 + Vec3::Y * 210.0 + pose.outward * 60.0;
            (target, wanted)
        } else {
            // The camera the player took from the icons' menu.
            camera::aim(
                self.config.hud.camera,
                &pose,
                road,
                self.seconds as f32,
                ground,
            )
        };
        // Gliding there; but a jump is a cut, not a flight through the
        // houses.
        let cut = if on_road && !fixed_view {
            ROAD_CUT
        } else {
            CUT
        };
        // The speed camera rides along with its rider: only where it stands
        // from them glides, so that it stays as near at any speed (the
        // others lag behind a little as the ride goes faster).
        let along = match self.followed {
            Some(was)
                if riding
                    && !fixed_view
                    && photo_view.is_none()
                    && self.config.hud.camera == camera::View::Speed =>
            {
                pose.position - was
            }
            _ => Vec3::ZERO,
        };
        self.followed = Some(pose.position);
        let eye = match self.eye {
            Some(eye) if eye.distance(wanted) <= cut && photo_view.is_none() => {
                (eye + along).lerp(wanted, 1.0 - (-3.0 * dt).exp())
            }
            _ => {
                self.keeper = Keeper::default();
                wanted
            }
        };
        self.eye = Some(eye);
        // The ride's camera never goes into what is built nor under the
        // ground; the photo mode's goes where the player puts it.
        let solids = match road {
            _ if !riding || fixed_view || photo_view.is_some() || screen == Screen::Locker => None,
            Some(_) => self.course.as_ref().map(|course| &course.solids),
            None => Some(rustine_game::velodrome::solids()),
        };
        let eye = match solids {
            Some(solids) => {
                let bored = road.is_some_and(|(route, at, _)| camera::near_a_tunnel(route, at));
                let line = |a: Vec3, b: Vec3| camera::blocked(solids, ground, bored, a, b);
                // Where it will have to be a moment later, the ride going on.
                let metres = f64::from(self.session.motion.speed_mps * camera::AHEAD_S);
                let soon = (world_dt > 0.0 && metres > 0.1).then(|| {
                    let (.., ahead) = self.session.pose_ahead(
                        route.as_deref(),
                        riding,
                        self.world_seconds,
                        metres,
                    );
                    let road = road.map(|(route, at, across)| (route, at + metres, across));
                    let seconds = self.seconds as f32 + camera::AHEAD_S;
                    let (_, eye) =
                        camera::aim(self.config.hud.camera, &ahead, road, seconds, ground);
                    (ahead.position + Vec3::Y * camera::PIVOT_UP_M, eye)
                });
                let pivot = pose.position + Vec3::Y * camera::PIVOT_UP_M;
                self.keeper.keep(pivot, eye, soon, dt, line)
            }
            None => eye,
        };
        // Nothing falls in a tunnel.
        let sheltered = route
            .as_ref()
            .is_some_and(|route| on_road && rustine_game::tunnel::under(route, eye));
        // What falls, harder and less by turns.
        let (rains, snows) = self.weather.falls();
        if let Some(falling) = self.scenery.as_mut().map(|s| &mut s.falling) {
            falling.frame(&crate::falling::Now {
                eye,
                ahead: target - eye,
                rain: rains,
                snow: snows,
                sheltered,
                wind: blows,
                dim,
                seconds: self.world_seconds,
                dt: world_dt,
                frame_s: delta as f32,
            });
        }
        // In a storm, now and then a flash over everything and its bolt far
        // off; not seen from a tunnel.
        let (shine, bolt) = weather::lightning(
            self.weather.roll,
            self.world_seconds,
            self.weather.storm(self.args.storm),
        );
        // Nor held when the world stands still (paused, a photo).
        let shine = if sheltered || world_dt <= 0.0 {
            0.0
        } else {
            shine
        };
        if let Some(light) = self.scenery.as_mut().map(|s| &mut s.light) {
            light.flash(shine);
        }
        // What is heard: the bike in a ride, the world always, nothing
        // while the world stands still or a route gets ready.
        let struck = match bolt {
            Some(bolt) if shine > 0.0 && self.since_flash_s > 1.0 => Some(bolt.far_m),
            _ => None,
        };
        self.since_flash_s = if shine > 0.0 {
            0.0
        } else {
            self.since_flash_s + dt
        };
        if let Some(sound) = self.scenery.as_mut().map(|s| &mut s.sound) {
            let heard = rustine_game::sound::Heard {
                running: world_dt > 0.0 && self.menus.screen != Screen::Loading,
                on_bike: riding,
                speed_mps: self.session.motion.speed_mps,
                pedalling: self.session.cadence_rpm > 1.0 && self.session.power_w > 5.0,
                cadence_rpm: self.session.cadence_rpm,
                surface: self.session.surface,
                rain: rains,
                sheltered: self.tunnel_dark,
                struck,
                cue: self.workout.as_mut().and_then(Session::take_cue),
            };
            sound.frame(heard, self.config.sound.levels(), dt);
        }
        for (shape, node) in self
            .scenery
            .iter_mut()
            .flat_map(|s| s.bolts.iter_mut())
            .enumerate()
        {
            let shown = shine > 0.0 && bolt.is_some_and(|bolt| bolt.shape as usize == shape);
            if shown && let Some(bolt) = bolt {
                let away = Vec3::new(bolt.bearing.cos(), 0.0, bolt.bearing.sin()) * bolt.far_m;
                node.set_position(vector(eye + away - Vec3::Y * 120.0));
            }
            if node.is_visible() != shown {
                node.set_visible(shown);
            }
        }
        if let Some(light) = self.scenery.as_mut().map(|s| &mut s.light) {
            match &self.photo {
                Some(photo) => light.photo(photo.depth(), photo.exposure_factor()),
                None => {
                    let focus = if riding {
                        pose.position + Vec3::Y * 0.9
                    } else {
                        target
                    };
                    light.focus(eye.distance(focus));
                }
            }
        }
        // The others' lamps at night, as the rider's.
        let lit = (night >= EVENING).then_some(dim);
        if let Some(together) = self.scenery.as_mut().map(|s| &mut s.together) {
            // On the route only once it is ridden: not in a warm-up's laps.
            let road = route.as_deref().filter(|_| riding);
            together.step(
                &mut self.presence,
                &mut self.session,
                road,
                now,
                dt,
                eye,
                lit,
            );
        }
        if let Some(companions) = self.scenery.as_mut().map(|s| &mut s.companions) {
            let road = route.as_deref().filter(|_| riding);
            companions.step(self.company.as_ref(), &self.session, road, dt, eye, lit);
        }
        // The speed camera: the picture wider and its edges streaming the
        // faster the ride goes (the world's own speed, not the frame's).
        let view = self.config.hud.camera;
        let rushing = solids.is_some() && world_dt > 0.0;
        let rush = if rushing {
            camera::rush(view, self.session.motion.speed_mps)
        } else {
            0.0
        };
        self.felt = if solids.is_some() {
            self.felt + (rush - self.felt) * (1.0 - (-2.0 * dt).exp())
        } else {
            0.0
        };
        if let Some(blur) = self.scenery.as_mut().map(|s| &mut s.rush) {
            blur.show(if rushing { self.felt } else { 0.0 });
        }
        let fov = match &self.photo {
            Some(photo) => photo.fov_deg(),
            None if solids.is_some() => camera::fov_deg(view, self.felt, FOV_DEG),
            None => FOV_DEG,
        };
        let looking = Eye {
            at: eye,
            forward: (target - eye).normalize_or(Vec3::NEG_Z),
            half_fov: (fov / 2.0).to_radians(),
        };
        let mut shooting_star = false;
        if let Some(course) = &mut self.course {
            let stars = self.clock.daylight().weathered(&conditions).stars;
            let streak = self
                .meteors
                .step(world_dt, stars, looking.forward, looking.half_fov);
            shooting_star = streak.is_some();
            course.sky.meteor(streak, dim);
        }
        // What a ride kept saw that its seconds do not say: said with it.
        if riding && world_dt > 0.0 && self.recorder.keeping() && self.photo.is_none() {
            let daylight = self.clock.daylight();
            let seen = Seen {
                rainbow: self.weather.rainbow() * rustine_game::rainbow::seen(daylight.sun),
                shooting_star,
                lightning: self.since_flash_s == 0.0,
                snow: !sheltered && weather::falling(snows) > 0,
                night: daylight.night,
            };
            for souvenir in self.souvenirs.frame(&seen, world_dt) {
                self.recorder.saw(souvenir);
            }
        }
        let life = match &mut self.course {
            Some(course) => Some(&mut course.life),
            None => self
                .scenery
                .as_mut()
                .map(|s| &mut s.velodrome)
                .map(|(_, life)| life),
        };
        if self.args.still_life {
            // `--still-life`: nothing lives, and nothing is asked of it.
            if let Some(life) = life.filter(|life| life.root.is_visible()) {
                life.root.set_visible(false);
            }
        } else if let Some(life) = life {
            life.step(
                self.world_seconds,
                world_dt,
                pose.position,
                &looking,
                night,
                dim,
                conditions.rain,
            );
        }
        if let Some(camera) = self.scenery.as_mut().map(|s| &mut s.camera) {
            camera.set_position(vector(eye));
            camera.set_quaternion(quaternion(looking_to(target - eye, Vec3::Y)));
            if (camera.get_fov() - fov).abs() > 1e-3 {
                camera.set_fov(fov);
            }
        }
        if let Some(body) = self.scenery.as_mut().map(|s| &mut s.body) {
            let shown = self.photo.as_ref().is_none_or(|photo| photo.rider);
            if body.root.is_visible() != shown {
                body.root.set_visible(shown);
            }
        }

        self.signs
            .ride_on(route.as_deref(), self.session.road_m(), dt);
        // The menus and the HUD as large as the window is high.
        if let Some(mut window) = self.base().get_window() {
            let scale = ui_scale(window.get_size().y.max(0) as u32);
            if window.get_content_scale_factor() != scale {
                window.set_content_scale_factor(scale);
            }
        }
        let size = self
            .base()
            .get_viewport()
            .map(|v| v.get_visible_rect().size)
            .unwrap_or(Vector2::new(1600.0, 900.0));
        let mut hud = Hud::of(
            &self.session,
            &self.devices,
            &self.presence,
            self.company.as_ref(),
            route.as_deref(),
            self.signs.shown(),
            self.config.weight_kg,
            self.args.zones.unwrap_or(self.config.zones),
            rustine_game::devices::Uses::of(&self.config.trainer),
        );
        if let Some(warm_up) = &self.warm_up {
            hud.dark = hud.dark.max(warm_up.dark());
            hud.warm_up = warm_up.words(self.session.motion.distance_m);
        }
        hud.join = self.join.as_ref().map(|join| join.words()).or_else(|| {
            let left = self.meetup.as_ref()?.held_for(rustine_game::clock::now())?;
            Some(rustine_game::meetup::waiting(left))
        });
        if let Some(look) = &self.inspection {
            let road_m = self.session.road_m();
            let place = route
                .as_deref()
                .and_then(|route| rustine_game::inspect::Place::on(route, road_m));
            hud.inspecting(look, road_m, place.as_ref());
        }
        // How warm it is there, now.
        if let (Some(route), Some(month)) = (route.as_deref(), self.ride_month)
            && let Some(normals) = &route.normals
            && let Some(celsius) = weather::temperature(
                normals,
                month,
                self.clock.hour,
                &self.weather.conditions,
                route.altitude(self.session.road_m()) - route.mean_altitude(),
            )
        {
            hud.temperature(celsius);
        }
        if let Some(test) = &self.test {
            let zones = self.args.zones.unwrap_or(self.config.zones);
            hud.test = Some(test.words(self.session.motion.elapsed_s, zones));
        }
        if let Some(workout) = &self.workout {
            hud.session =
                Some(workout.strip(self.session.power_smooth_w, self.session.cadence_rpm));
        }
        // The laps done, on the boards that say them; looking a loop over,
        // those it went round. The velodrome's says the lap going on under
        // them, while riding. Their banners light up as it gets dark.
        let dim = painted_dim(&self.daylight());
        let looked = self.inspection.as_ref().map(Inspection::laps);
        match (
            &mut self.course,
            self.scenery.as_mut().map(|s| &mut s.scoreboard),
        ) {
            (Some(course), _) => {
                if let Some(board) = &mut course.board {
                    let laps =
                        looked.unwrap_or_else(|| self.session.laps_ridden(Some(&course.route)));
                    board.show(laps, None, night, dim);
                }
            }
            (None, Some(board)) => {
                let timed = (riding && looked.is_none())
                    .then(|| rustine_game::big_screen::chrono_text(&self.session.laps));
                board.show(
                    looked.unwrap_or_else(|| {
                        laps_done(
                            self.session.track_m() - f64::from(velodrome::finish_line_m()),
                            velodrome::LAP_M,
                        )
                    }),
                    timed.as_deref(),
                    night,
                    dim,
                )
            }
            _ => {}
        }
        // The velodrome's big screen, while it is there to be seen: the
        // ride's laps, the track's times, and the rider filmed.
        if let Some(screen) = self
            .scenery
            .as_mut()
            .map(|s| &mut s.big_screen)
            .filter(|_| self.course.is_none())
        {
            use rustine_game::big_screen::{self as big, Has, Page, Shown};
            self.menus.want_track_board(self.config.token.as_deref());
            let on_track = riding && self.inspection.is_none();
            let laps = &self.session.laps;
            // The ride's best lap the board would take, on it at once.
            let me = self
                .menus
                .user
                .as_ref()
                .map(|user| rustine_net::social::Rider {
                    username: user.username.clone(),
                    display_name: user.display_name.clone(),
                    country: user.country.clone(),
                });
            let live_board = match (self.menus.track_board(), &me, laps.best_on_board()) {
                (Some(board), Some(me), Some(lap)) if on_track => Some(big::with_ride(
                    board,
                    me,
                    Some(lap),
                    rustine_game::clock::now(),
                )),
                _ => None,
            };
            let board = live_board.as_ref().or(self.menus.track_board());
            let has = Has {
                riding: on_track,
                laps: laps.count(),
                // The rider filmed riding, or looking the track over.
                live: riding && !(self.args.low || self.config.low_graphics),
                ..Has::default()
            }
            .times(board);
            let (page, since) = big::paged(self.seconds, has, laps.running());
            let frame = big::frame(
                page,
                &Shown {
                    laps,
                    board,
                    me: self.menus.user.as_ref().map(|user| user.username.as_str()),
                    hour: self.clock.hour,
                    since,
                },
            );
            let live = match page {
                Page::Live(view) => rustine_game::camera::place(
                    view,
                    &pose,
                    None,
                    self.seconds as f32,
                    rustine_game::velodrome::camera_floor,
                )
                .map(|(target, eye)| (eye, target)),
                _ => None,
            };
            screen.show(frame, live, night, dim);
        }
        // What is known of the route once, for the HUD's map and profile.
        if let Some(route) = route.as_deref() {
            let key = (route.name.clone(), route.length as u32);
            if self.notes.as_ref().map(|(k, _)| k) != Some(&key) {
                self.notes = Some((key, rustine_game::hud_road::Notes::of(route)));
            }
        }
        if let Some(view) = self.scenery.as_mut().map(|s| &mut s.hud) {
            let shown = riding && !self.args.clean && self.photo.is_none();
            view.layer.set_visible(shown);
            if shown {
                let emote = self
                    .my_emote
                    .filter(|(_, at)| self.seconds - at < rustine_game::presence::EMOTE_SHOWN_S)
                    .map(|(emote, _)| emote);
                let more = rustine_game::hud::More::of(
                    &hud,
                    &self.session,
                    route.as_deref(),
                    self.notes.as_ref().map(|(_, notes)| notes),
                    &self.tally,
                    self.args.zones.unwrap_or(self.config.zones),
                    &self.config.hud,
                    emote,
                    self.menus.me(),
                );
                // "Terminer", while the mouse's pointer shows.
                view.pointer = !self.pointer_hidden && !self.menus.ending;
                view.show(&hud, &more, &self.config.hud, &self.icon_menu, size, dt);
            }
        }
        if let Some(view) = &mut self.view {
            let context = Context {
                menus: &self.menus,
                config: &self.config,
                devices: &self.devices,
                found: &self.found,
                fetching: self.fetching,
                overviews: &self.overviews,
                demo: self.args.demo,
                erg_offered: trainer::erg_offered(
                    self.devices.holds_power,
                    self.args.demo,
                    self.args.simulate_power,
                ),
                crashed: self.crashed,
                waiting: self.recorder.waiting.load(Ordering::SeqCst),
                screen: self.display.size(),
                display: &self.display,
                hud_screen: rustine_game::hud_layout::screen_of(size.x, size.y),
                gpu: self.gpu.clone(),
                cards: &self.cards,
                gpu_undone: crate::start::started().undone.as_deref(),
                driver: self.draws_with,
                by_itself: crate::start::driver(),
                driver_undone: self.driver_undone || crate::start::started().driver_undone,
                low_forced: self.args.low,
                updater: &self.updater,
                now: rustine_game::clock::now(),
                hello: self.hello.is_some(),
                world: self.scenery.is_some(),
            };
            view.show(&context, size);
        }
        // The Accueil draws no world to count the frames of.
        let quiet = self.args.clean || self.on_accueil();
        if let Some(fps) = &mut self.fps {
            let video = &self.config.video;
            let shown = (video.fps && !quiet, video.details && !quiet);
            // In a ride, under what the HUD has in the corner.
            let corner = self
                .scenery
                .as_ref()
                .map(|s| &s.hud)
                .map_or(0.0, |hud| hud.corner);
            fps.show(
                shown,
                self.presence.talk(),
                &self.devices,
                riding.then_some(corner),
                size,
                delta as f32,
            );
        }
        self.show_photo();

        // The frame's length, and how much of it this took: for the
        // technical details and a capture's measures.
        if let Some(fps) = &mut self.fps {
            fps.paced(frame_ms, began.elapsed().as_secs_f64() * 1000.0);
        }
        self.capture();
    }
}

impl RustineGame {
    /// The computer's graphics cards, said in the log, with what happened
    /// before the window (`start.rs`).
    fn list_cards(&mut self) {
        if let Some(said) = &crate::start::started().said {
            warn!("graphics card: {said}");
        }
        if let Some(alone) = &crate::start::started().alone {
            info!("{alone}");
        }
        let args: Vec<OsString> = std::env::args_os().skip(1).collect();
        if gpu::named(&args) {
            info!("graphics card: named on the command line");
        }
        // As what Godot draws with counts them. Where Direct3D 12 could
        // not start, Godot draws with Vulkan and says nothing of it.
        let draws_with = gpu::Driver::of_word(
            &RenderingServer::singleton()
                .get_current_rendering_driver_name()
                .to_string(),
        );
        if let gpu::Said::Driver(asked) = gpu::driver_said(&args)
            && draws_with != Some(asked)
        {
            warn!("graphics: {} was asked for and does not draw", asked.word());
            self.fell_back = asked == gpu::Driver::Direct3d12;
        }
        self.draws_with = draws_with;
        match crate::gpus::list(draws_with.unwrap_or(gpu::Driver::Vulkan)) {
            Ok(list) => {
                let said: Vec<String> = list
                    .iter()
                    .enumerate()
                    .map(|(k, card)| format!("#{k} {} ({:?})", card.name, card.kind))
                    .collect();
                info!("graphics cards: {}", said.join(", "));
                let drawing = (!gpu::named(&args)).then_some(self.gpu.as_str());
                self.cards = Cards::new(list, drawing);
            }
            Err(why) => warn!("the graphics cards could not be listed: {why}"),
        }
    }

    /// `--preview`: a screen that otherwise takes a server and an account
    /// in the right state to reach (development builds only).
    fn preview(&mut self) -> bool {
        #[cfg(debug_assertions)]
        if let Some(screen) = self.args.preview.clone() {
            // The update's screens, without a release to install.
            if let Some(stage) = rustine_game::update::preview(&screen) {
                self.updater.stage = stage;
                return true;
            }
            let shown = self.menus.preview(&screen, &mut self.found);
            // The trainer's delay being measured: a try done, the rider
            // pedalling; or four, measured.
            if let Some(tries) = match screen.as_str() {
                "trainer-measure" => Some(1),
                "trainer-measured" => Some(rustine_game::latency::TRIES),
                _ => None,
            } {
                let mut measure = rustine_game::latency::Calibration::new(7);
                let mut now = 0.0;
                for k in 0..tries {
                    while measure.felt_pct() == Some(0.0) {
                        now += 0.1;
                        measure.step(now, true);
                    }
                    now += 1.2 + 0.1 * k as f64;
                    measure.press(now);
                }
                measure.step(now + 0.1, true);
                self.menus.settings.latency = Some(measure);
            }
            // A page looked at is that page: a first start's way round
            // does not come up over it (it has its own previews).
            self.config.welcome = false;
            if screen == "training-plan" || screen == "home" {
                self.config.training = Some(rustine_game::menus::training::preview(
                    rustine_game::clock::now(),
                ));
            }
            // Routes that are nobody's have profiles that are nobody's.
            for found in &self.found {
                self.overviews
                    .put(found, rustine_game::overview::preview(found));
            }
            return shown;
        }
        false
    }

    /// A move made with the Ride's buttons: through the page as the keys
    /// would (Godot's own actions), from tab to tab, and back. In a ride,
    /// only B, which asks whether it is to end.
    fn step(&mut self, step: Move, riding: bool) {
        let asking = riding && self.menus.ending;
        if riding && !asking {
            // ▲ opens the icons' menu, which then takes the pad; closed,
            // B asks whether the ride is to end, and in a session right
            // goes on to its next step.
            if self.photo.is_none() && self.menu_press(step) {
                return;
            }
            match step {
                Move::Back => self.go_back(),
                Move::Right if self.workout.is_some() => self.skips_asked += 1,
                _ => {}
            }
            return;
        }
        // Placing an element of the HUD: the pad pushes it from one thing
        // it sticks to to the next; A or B puts it down.
        if self.hud_placing() {
            self.place_by(step);
            return;
        }
        let action = match step {
            Move::PrevTab | Move::NextTab => {
                if !riding {
                    let by = if step == Move::NextTab { 1 } else { -1 };
                    self.menus.next_tab(by, self.args.demo);
                }
                return;
            }
            Move::Back => "ui_cancel",
            Move::Accept => "ui_accept",
            Move::Up => "ui_up",
            Move::Down => "ui_down",
            Move::Left => "ui_left",
            Move::Right => "ui_right",
        };
        // The first move on a page gives the focus to its first choice.
        if step != Move::Back
            && let Some(view) = &mut self.view
            && view.focus_first()
        {
            return;
        }
        let mut input = Keyboard::singleton();
        for pressed in [true, false] {
            let mut event = InputEventAction::new_gd();
            event.set_action(action);
            event.set_pressed(pressed);
            input.parse_input_event(&event);
        }
    }

    /// Whether the HUD's page is placing an element with the pad.
    fn hud_placing(&self) -> bool {
        self.menus.screen == Screen::Settings
            && self.menus.settings_tab() == Tab::Hud
            && self.menus.settings.hud.placing
    }

    /// The screen the HUD is shown on, in its units: the window's.
    fn hud_screen(&self) -> (f32, f32) {
        let size = self
            .base()
            .get_viewport()
            .map(|v| v.get_visible_rect().size)
            .unwrap_or(Vector2::new(1600.0, 900.0));
        rustine_game::hud_layout::screen_of(size.x, size.y)
    }

    /// A move placing an element of the HUD.
    fn place_by(&mut self, step: Move) {
        use rustine_game::hud_layout::Push;
        let element = self.menus.settings.hud.element;
        let push = match step {
            Move::Left => Push::Left,
            Move::Right => Push::Right,
            Move::Up => Push::Up,
            Move::Down => Push::Down,
            Move::Accept | Move::Back => {
                self.menus.settings.hud.placing = false;
                return;
            }
            Move::PrevTab | Move::NextTab => return,
        };
        self.apply(Action::Change(Change::Hud(HudChange::Push(element, push))));
    }

    /// A press for the icons' menu of a ride: a camera taken is kept and
    /// said, a sign sent goes to those riding together and rises from the
    /// rider. Whether the menu took it.
    fn menu_press(&mut self, step: Move) -> bool {
        use rustine_game::icon_menu::{Item, Pressed};
        let look = self
            .config
            .hud
            .look(rustine_game::hud_layout::Element::Menu);
        match self.icon_menu.press(step, look, self.config.hud.camera) {
            Pressed::Ride => false,
            Pressed::Menu => true,
            Pressed::Took(Item::View(view)) => {
                let _ = Change::Hud(HudChange::Camera(view)).apply(&mut self.config);
                let _ = self.config.save();
                if let Some(hud) = self.scenery.as_mut().map(|s| &mut s.hud) {
                    hud.took(view);
                }
                true
            }
            Pressed::Took(Item::Emote(emote)) => {
                self.presence.emote(emote);
                self.my_emote = Some((emote, self.seconds));
                if let Some(hud) = self.scenery.as_mut().map(|s| &mut s.hud) {
                    hud.sent(emote);
                }
                true
            }
        }
    }

    /// The ride that begins has its rider's phone for a remote
    /// (`rustine_game::remote`): for who is signed in, on a server that
    /// relays it; never in a demo nor for a route looked over.
    fn remote_on(&mut self) {
        let relays = self
            .menus
            .server_info
            .as_ref()
            .is_some_and(|info| info.remote);
        if !self.args.demo
            && self.inspection.is_none()
            && relays
            && let (Some(server), Some(token)) =
                (self.config.server.clone(), self.config.token.clone())
        {
            self.remote.connect(&server, token);
        }
    }

    /// A frame of the phone's remote: the ride said to it, and what it
    /// asked done as the Ride's pad and the keys do it.
    fn remote_frame(&mut self, dt: f32, riding: bool) {
        if !riding {
            return;
        }
        let camera = self.config.hud.camera;
        let gear = self.devices.gears().then_some(self.devices.gear);
        let (session, course, workout) = (&self.session, &self.course, &self.workout);
        let asked = self.remote.step(dt, camera, gear, || {
            let strip = workout
                .as_ref()
                .map(|w| w.strip(session.power_smooth_w, session.cadence_rpm));
            rustine_game::remote::status(
                session,
                course.as_ref().map(|course| course.route.name.as_str()),
                camera,
                gear,
                strip.as_ref(),
            )
        });
        // Nothing while the ride asks whether it is to end, but its end.
        for ask in asked {
            info!("remote: the phone asks {ask:?}");
            match ask {
                RemoteAsked::End => {
                    self.apply(Action::EndRide);
                    return;
                }
                _ if self.menus.ending => {}
                RemoteAsked::Camera(view) => {
                    let _ = Change::Hud(HudChange::Camera(view)).apply(&mut self.config);
                    let _ = self.config.save();
                    if let Some(hud) = self.scenery.as_mut().map(|s| &mut s.hud) {
                        hud.took(view);
                    }
                }
                RemoteAsked::Emote(emote) => {
                    self.presence.emote(emote);
                    self.my_emote = Some((emote, self.seconds));
                    if let Some(hud) = self.scenery.as_mut().map(|s| &mut s.hud) {
                        hud.sent(emote);
                    }
                }
                RemoteAsked::Shift(by) => self.remote_shifts += by,
                // The phone asked its rider twice: both presses at once.
                RemoteAsked::Skip if self.workout.is_some() => self.skips_asked += 2,
                RemoteAsked::Skip => {}
                RemoteAsked::Photo => {
                    if !self.take_ride_photo() {
                        self.remote.done(RemoteDone::PhotoFailed);
                    }
                }
            }
        }
    }

    /// To ride beside `username`, who rides now (`rustine_game::join`):
    /// on the track, or on their route where this computer has it, from
    /// where they are, without a warm-up nor anything else of a ride's.
    fn join_rider(&mut self, username: &str) {
        use rustine_game::join::{Join, Place, place_of};
        let Some(riding) = self
            .menus
            .people
            .riding
            .iter()
            .find(|riding| riding.rider.username == username)
        else {
            return;
        };
        let path = match place_of(riding, &self.found) {
            Place::Velodrome => None,
            Place::Route(route) => Some(route.path.clone()),
            Place::Elsewhere => return,
        };
        self.join = Some(Join::new(riding));
        self.meetup = None;
        self.inspection = None;
        self.test = None;
        self.workout = None;
        self.warm_up = None;
        let route = path.is_some();
        let pick = path.clone().map_or(Pick::Velodrome, Pick::Route);
        self.menus.pick_road(pick, &self.found);
        self.chosen = path;
        let page = self.menus.routes_page(self.args.demo);
        self.menus.ride(&page, route);
    }

    /// To a ride with friends when it is time (`rustine_game::meetup`):
    /// on its road, the track or a route this computer has, without a
    /// warm-up nor anything else of a ride's; from the line, where its
    /// riders are held until its hour, or after it beside one of them who
    /// is on the road.
    fn go_to_meetup(&mut self, id: i64) {
        use rustine_game::join::{Join, Place};
        use rustine_game::meetup::{Riding, beside, place_of};
        let now = rustine_game::clock::now();
        let Some(meetup) = self
            .menus
            .people
            .meetups
            .iter()
            .find(|meetup| meetup.id == id && meetup.open(now))
        else {
            return;
        };
        let path = match place_of(meetup, &self.found) {
            Place::Velodrome => None,
            Place::Route(route) => Some(route.path.clone()),
            Place::Elsewhere => return,
        };
        let me = self.config.username.as_deref().unwrap_or_default();
        let riding = Riding::of(meetup, me);
        self.join = beside(meetup, &self.menus.people.riding, now).map(Join::new);
        info!(
            "meetup: to ride {} with {} others, {}{}{}",
            meetup.id,
            riding.riders.len(),
            match riding.held_for(now) {
                Some(left) => format!("off in {left} s"),
                None => "under way".to_string(),
            },
            if riding.together { ", together" } else { "" },
            if self.join.is_some() {
                ", beside one of them"
            } else {
                ""
            },
        );
        self.meetup = Some(riding);
        self.inspection = None;
        self.test = None;
        self.workout = None;
        self.warm_up = None;
        let route = path.is_some();
        let pick = path.clone().map_or(Pick::Velodrome, Pick::Route);
        self.menus.pick_road(pick, &self.found);
        self.chosen = path;
        let page = self.menus.routes_page(self.args.demo);
        self.menus.ride(&page, route);
    }

    /// Back from the screen up (Escape, B).
    fn go_back(&mut self) {
        // A first start's way round: a step back.
        if self.menus.screen == Screen::Welcome {
            self.menus.welcome_back(&self.config);
            return;
        }
        if self.menus.back(self.args.demo) == Back::GiveUp {
            self.give_up_loading();
        }
    }

    /// Whether the screen up may be arrived on: from the Accueil to a page
    /// that wants the world, once the Accueil has said hello, a few frames
    /// (the world is made in one, which stands still meanwhile).
    fn greeted(&mut self) -> bool {
        let wants_world = self.scenery.is_none()
            && self.screen_before.is_some()
            && !crate::menus::screens::on_splash(&self.menus, self.args.demo);
        if !wants_world {
            self.hello = None;
            return true;
        }
        let drawn = Engine::singleton().get_frames_drawn().max(0) as u64;
        match self.hello {
            None => {
                self.hello = Some(drawn);
                false
            }
            Some(from) if drawn >= from + 4 => {
                self.hello = None;
                true
            }
            Some(_) => false,
        }
    }

    /// What arriving on a screen does.
    fn arrive(&mut self, screen: Screen) {
        // Which screens followed one another, in the log: what a player
        // saw, when they say something did not show.
        info!(from = ?self.screen_before, "screen: {screen:?}");
        // The world, from the first page that wants it: the Accueil has
        // none, nor a game away in the notification area (it is made when
        // the game comes back).
        let on_splash = crate::menus::screens::on_splash(&self.menus, self.args.demo);
        if self.scenery.is_none() && !on_splash && !self.going.going() {
            let picture = Picture::of(
                self.args.low || self.config.low_graphics,
                &self.config.video,
            );
            self.build_scenery(&picture);
            self.window_follows_world();
        }
        let was_riding = self.course.is_some() || self.screen_before == Some(Screen::Ride);
        if screen == Screen::Ride {
            // A warm-up first: the route starts on its way, under the
            // weather and in the look it will have.
            if self.warm_up.is_some() && self.course.is_none() {
                self.start_loading();
            }
            self.enter_ride();
            return;
        }
        if screen == Screen::Loading {
            self.start_loading();
            return;
        }
        self.menus.ending = false;
        // Gone from the loading screen: what was on its way is not.
        self.stop_loading();
        if was_riding {
            self.leave_ride();
        }
        match screen {
            // Back on the menu with rides the server has not taken:
            // another try.
            Screen::Menu => {
                if self.recorder.waiting.load(Ordering::SeqCst) > 0
                    && let (Some(server), Some(token), Some(username)) = (
                        &self.config.server,
                        &self.config.token,
                        &self.config.username,
                    )
                {
                    self.recorder.send_waiting(server, token, username);
                }
            }
            // A fetching that went wrong is tried again when the routes
            // are looked at.
            Screen::Routes => self.shared.try_again(),
            _ => {}
        }
        // Back on the Accueil without anyone in: the world goes, until a
        // page wants it again. What a server asks of someone in (their
        // vault, a second factor) leaves it.
        if on_splash && self.menus.user.is_none() && self.scenery.is_some() {
            self.free_world();
        }
        // The window as the world is now, whatever let it go (« Changer
        // d'utilisateur » from the icon's menu finds it gone already).
        self.window_follows_world();
    }

    /// Whether the game is on the Accueil: no world yet, nor any to come
    /// at once (a demo has none).
    fn on_accueil(&self) -> bool {
        self.scenery.is_none() && !self.args.demo
    }

    /// Back from the notification area, once the window is out of the
    /// taskbar: the mode it is to have, the Accueil's or the world's (on
    /// the whole screen where the settings say). Looked at again a few
    /// frames later while it is still minimized, for a second at most.
    fn window_settles(&mut self) {
        use godot::classes::window::Mode;
        let Some((due, tries)) = self.window_due else {
            return;
        };
        let frame = Engine::singleton().get_process_frames();
        if frame < due {
            return;
        }
        let Some(mut window) = self.base().get_window() else {
            self.window_due = None;
            return;
        };
        if window.get_mode() == Mode::MINIMIZED && tries < 12 {
            self.window_due = Some((frame + WINDOW_SETTLES, tries + 1));
            return;
        }
        self.window_due = None;
        self.accueil_window = self.on_accueil();
        self.smooth_accueil();
        if self.config.video.fullscreen && !self.going.going() {
            let asked = self.asked_size();
            crate::video::window(&mut window, &self.config.video, asked, self.accueil_window);
        }
    }

    /// The window's cross (Alt+F4 on the whole screen), heard where the
    /// game has an icon in the notification area: the game goes there, as
    /// the settings say, else it ends. In a ride it asks first whether the
    /// ride is to end, as Escape does, and goes once it is over; on its
    /// way to a ride, it gives it up.
    fn cross(&mut self) {
        if !self.config.tray.on_close || self.args.demo {
            // Said, for whoever wonders why it did not stay.
            info!(
                "the game ends: {}",
                if self.args.demo {
                    "a demo"
                } else {
                    "the settings keep it out of the notification area"
                }
            );
            self.quit();
            return;
        }
        self.tell_staying = true;
        match self.menus.screen {
            Screen::Ride => {
                self.menus.ending = true;
                self.away_after_ride = true;
            }
            Screen::Loading => {
                self.give_up_loading();
                self.going.start();
            }
            _ => self.going.start(),
        }
    }

    /// Away, every frame: the server looked at as it is there, and what is
    /// new told (`rustine_game::away`), as the settings say. On the
    /// computer's clock: Godot's own runs at half speed there, as it gives
    /// a frame no more time than its physics' steps (8 × 1/60 s), and the
    /// game draws four a second.
    fn tell_while_away(&mut self) {
        if !self.going.away() {
            return;
        }
        let now = self.since_start.elapsed().as_secs_f64();
        self.menus.look_while_away(&self.config, now);
        if now >= self.update_again_at {
            self.update_again_at = now + UPDATE_AGAIN_S;
            self.updater.check_again();
        }
        let came = self.menus.came;
        let mut notes = Vec::new();
        if came.notices != self.came.notices
            && let Some(notices) = &self.menus.people.notices
        {
            notes.extend(self.watch.notices(notices));
        }
        if came.riding != self.came.riding {
            notes.extend(
                self.watch
                    .riding(&self.menus.people.riding, &self.found, now),
            );
        }
        if came.waiting != self.came.waiting
            && let Some(waiting) = &self.menus.admin_waiting
        {
            notes.extend(self.watch.waiting(waiting));
        }
        self.came = came;
        if let Some(offer) = offered(&self.updater.stage) {
            let notes_in = offer.notes_in(rustine_game::i18n::language().code());
            notes.extend(self.watch.update(offer.version, notes_in));
        }
        let Some(notifier) = self.notifier.as_ref().filter(|_| self.config.tray.notify) else {
            return;
        };
        for note in notes {
            notifier.show(note);
        }
    }

    /// The page a notification is about, once the game is in front: from
    /// the account's own pages only (`away::may_leave`).
    fn open_on(&mut self, opens: rustine_game::away::Opens) {
        use rustine_game::away::Opens;
        let page = match opens {
            Opens::Community => Screen::People,
            Opens::Home => Screen::Menu,
            Opens::Front => return,
        };
        if self.menus.user.is_some() && rustine_game::away::may_leave(self.menus.screen) {
            self.apply(Action::Go(page));
        }
    }

    /// The game's own « Quitter »: as the window's cross, where the game
    /// has an icon in the notification area (the owner's wish of
    /// 2026-12-04); the icon's menu is what ends it then.
    fn leave(&mut self) {
        if self.tray.is_some() {
            self.cross();
        } else {
            info!("the game ends: « Quitter », with no icon in the notification area");
            self.quit();
        }
    }

    /// Every frame: the way to the notification area, a step at a time
    /// (`rustine_game::tray`), and a ride the cross was pressed in, once
    /// it is over (or going on, if the player said so).
    fn go_away_on(&mut self) {
        if self.away_after_ride {
            match self.menus.screen {
                Screen::Ride if !self.menus.ending => {
                    self.away_after_ride = false;
                    self.tell_staying = false;
                }
                Screen::Ride | Screen::Loading => {}
                _ => {
                    self.away_after_ride = false;
                    self.going.start();
                }
            }
        }
        match self.going.frame() {
            Some(rustine_game::tray::Step::Say) => self.say_going(),
            Some(rustine_game::tray::Step::LetGo) => self.let_go(),
            Some(rustine_game::tray::Step::Hide) => self.hide(),
            None => {}
        }
    }

    /// The word that the game goes, over everything: the devices may take
    /// a few seconds to let go.
    fn say_going(&mut self) {
        let mut layer = CanvasLayer::new_alloc();
        layer.set_layer(120);
        let mut veil = godot::classes::ColorRect::new_alloc();
        veil.set_color(crate::menus::ui::seen(Color::from_rgba(
            0.0, 0.0, 0.0, 0.55,
        )));
        veil.set_anchors_preset(godot::classes::control::LayoutPreset::FULL_RECT);
        // In the menus' letters.
        veil.set_theme(&crate::menus::ui::theme());
        let mut word = godot::classes::Label::new_alloc();
        word.set_text(rustine_game::i18n::t("tray.going"));
        word.add_theme_font_size_override("font_size", 26);
        word.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
        word.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        word.set_anchors_preset(godot::classes::control::LayoutPreset::FULL_RECT);
        veil.add_child(&word);
        layer.add_child(&veil);
        self.base_mut().add_child(&layer);
        self.going_word = Some(layer);
    }

    fn drop_going_word(&mut self) {
        if let Some(mut layer) = self.going_word.take() {
            layer.queue_free();
        }
    }

    /// What the game holds of the outside let go: its devices first (the
    /// trainer handed back, as when the game ends), then its world and
    /// its sound with it; the player stays in.
    fn let_go(&mut self) {
        self.devices.stop();
        let world = self.scenery.is_some();
        if world {
            self.free_world();
        }
        info!(world, "notification area: the devices let go");
    }

    /// The window out of sight and of the taskbar (Godot will not hide
    /// its main window: minimized, and taking no focus, it leaves the
    /// taskbar), nothing drawn, and the game's frames a few a second. Its
    /// icon stays.
    fn hide(&mut self) {
        self.drop_going_word();
        if self.away.is_some() {
            return;
        }
        let mut ds = godot::classes::DisplayServer::singleton();
        ds.window_set_mode(WindowMode::MINIMIZED);
        ds.window_set_flag(WindowFlags::NO_FOCUS, true);
        RenderingServer::singleton().set_render_loop_enabled(false);
        let mut os = Os::singleton();
        let before = os.get_low_processor_usage_mode_sleep_usec();
        os.set_low_processor_usage_mode(true);
        os.set_low_processor_usage_mode_sleep_usec(AWAY_SLEEP_US);
        self.away = Some(before);
        info!("notification area: the game is away");
        // What the menus showed is not told again.
        self.menus.away = true;
        self.came = self.menus.came;
        let update = offered(&self.updater.stage).map(|offer| offer.version);
        self.watch.going(self.menus.people.notices.as_ref(), update);
        // The first time the window's cross, or « Quitter », sends it
        // there: it says it stays.
        if std::mem::take(&mut self.tell_staying) && !self.config.tray.told {
            self.config.tray.told = true;
            let _ = self.config.save();
            if let Some(notifier) = self.notifier.as_ref().filter(|_| self.config.tray.notify) {
                notifier.show(rustine_game::away::staying());
            }
        }
    }

    /// The game to the front, as the icon of the notification area asks:
    /// back from the notification area, its devices looked for again and
    /// its window as it is to be there; or back from the taskbar as it
    /// was, if it was minimized there.
    fn bring_to_front(&mut self) {
        use godot::classes::window::Mode;
        let let_go = self.going.back();
        self.away_after_ride = false;
        self.tell_staying = false;
        self.menus.back_from_away();
        self.drop_going_word();
        if let Some(before) = self.away.take() {
            let mut os = Os::singleton();
            os.set_low_processor_usage_mode(false);
            os.set_low_processor_usage_mode_sleep_usec(before);
            RenderingServer::singleton().set_render_loop_enabled(true);
            godot::classes::DisplayServer::singleton()
                .window_set_flag(WindowFlags::NO_FOCUS, false);
            // Out of the taskbar as it went, then, once it is, as it is to
            // be (`window_settles`): the Accueil's if the page up wants no
            // world, else as the settings say. Godot changes a window's
            // mode from the one it knows, and the mode asked of a window
            // still minimized kept the whole screen it went away with.
            let asked = self.asked_size();
            let was_whole = self.config.video.fullscreen && !self.accueil_window && asked.is_none();
            if let Some(mut window) = self.base().get_window()
                && window.get_mode() == Mode::MINIMIZED
            {
                window.set_mode(if was_whole {
                    Mode::FULLSCREEN
                } else {
                    Mode::WINDOWED
                });
            }
            self.window_due = Some((Engine::singleton().get_process_frames() + WINDOW_SETTLES, 0));
            info!("notification area: the game is back");
        }
        if let_go {
            self.devices.start(
                !self.args.no_bluetooth,
                self.args.adapter,
                self.config.trainer.trials,
            );
            // The page up arrived on again: its world made, if it wants
            // one.
            self.screen_before = None;
        }
        let whole =
            self.config.video.fullscreen && !self.accueil_window && self.asked_size().is_none();
        let Some(mut window) = self.base().get_window() else {
            return;
        };
        if window.get_mode() == Mode::MINIMIZED {
            window.set_mode(if whole {
                Mode::FULLSCREEN
            } else {
                Mode::WINDOWED
            });
        }
        // To the front, and the keyboard's (Godot 4.7's word for both).
        window.grab_focus();
    }

    /// What other games, or the installer, asked of this one, looked at
    /// twice a second.
    fn heard(&mut self) -> Option<instance::Ask> {
        let now = std::time::Instant::now();
        if self
            .heard_at
            .is_some_and(|at| now - at < std::time::Duration::from_millis(500))
        {
            return None;
        }
        self.heard_at = Some(now);
        crate::start::instance()?.asked()
    }

    /// The edges of the Accueil's shapes smoothed (its bands cut aslant,
    /// its hills, its sun: Godot smooths no polygon's edge by itself),
    /// on the Accueil only, which draws no world.
    fn smooth_accueil(&mut self) {
        let msaa = if self.accueil_window {
            Msaa::MSAA_4X
        } else {
            Msaa::DISABLED
        };
        if let Some(mut viewport) = self.base().get_viewport() {
            viewport.set_msaa_2d(msaa);
        }
    }

    /// The window follows the world: the Accueil's while there is none,
    /// as the settings say once there is. (Where they say a window, the
    /// Accueil's is that one already, and stays where the player put it.)
    fn window_follows_world(&mut self) {
        let accueil = self.on_accueil();
        if accueil == self.accueil_window {
            return;
        }
        self.accueil_window = accueil;
        self.smooth_accueil();
        // Away, or on its way, the window stays as it is: it is made as it
        // is to be when the game comes back (and once it is back).
        if !self.config.video.fullscreen || self.going.going() || self.window_due.is_some() {
            return;
        }
        let asked = self.asked_size();
        if let Some(mut window) = self.base().get_window() {
            crate::video::window(&mut window, &self.config.video, asked, accueil);
        }
    }

    /// The season of this run: the command line's (`--season`), else the
    /// settings', where "today" is the date's.
    fn season(&self) -> Season {
        self.args
            .season
            .unwrap_or(self.config.ambiance.season)
            .season()
    }

    /// How the velodrome looks: the season's, under snow when the
    /// weather held is snow (and on one start in three in winter).
    fn velodrome_look(&self) -> Look {
        let held = weather::held(self.args.weather, self.config.ambiance.weather);
        Look::of(
            self.season(),
            held == Some(Kind::Snow),
            weather::fresh_seed(),
        )
    }

    /// What the game draws of its world, made and put under the game's
    /// node, its clock started again: once a page wants it.
    fn build_scenery(&mut self, picture: &Picture) {
        let began = std::time::Instant::now();
        if self.world_since.is_none() {
            self.world_since = Some(Engine::singleton().get_frames_drawn());
        }
        let mut root = Node3D::new_alloc();
        root.set_name("Scenery");
        self.base_mut().add_child(&root);
        let mut materials = Materials::new();
        materials.windy = picture.wind && !self.args.calm;
        materials.show(picture.materials);
        let models = Models::new(&materials.lit);
        let (drawn, scoreboard, big_screen) = Scenery::velodrome(&materials, self.velodrome_look());
        let life = Life::velodrome(&models);
        root.add_child(&drawn.root);
        root.add_child(&life.root);
        let mut sound = crate::sound::Sound::new();
        root.add_child(&sound.node());
        sound.start();
        let car_lamps = [models.lamp.clone(), models.rear_lamp.clone()];
        // The rain and, in winter, the snow: drops and flakes of their
        // own in the full picture, layers of them otherwise.
        let mut falling = Falling::new();
        falling.of_their_own(self.drops_of_their_own(picture));
        root.add_child(&falling.root);
        // A storm's bolts of lightning, glowing, far off.
        let bolts = Scenery::bolts(weather::BOLTS, |node| root.add_child(node));
        let look = self.config.appearance.unwrap_or_default();
        // The riders (the rider's own, those riding together, the pacers)
        // are drawn as the rest; nothing shows them through what hides
        // them (a silhouette seen through trees and houses, 0.78 to 0.96,
        // looked like a fault).
        let riders = crate::mesh::material();
        let body = Body::new(&Colors::from(&look), &riders);
        root.add_child(&body.root);

        self.clock = Clock::starting(
            self.args.hour,
            self.config.ambiance.start_hour,
            self.season(),
        );
        let mut light = Light::new();
        if self.args.no_shadows {
            light.shadowless();
        }
        light.picture(picture);
        root.add_child(&light.sun);
        root.add_child(&light.node);
        light.set(&self.daylight(), self.haze(), 0.0);
        let night_lights = NightLights::new();
        root.add_child(&night_lights.root);
        let mut camera = Camera3D::new_alloc();
        camera.set_fov(FOV_DEG);
        camera.set_near(0.1);
        camera.set_far(6000.0);
        root.add_child(&camera);
        camera.make_current();
        let together = Together::new(&riders);
        root.add_child(&together.root);
        let companions = Companions::new(&riders);
        root.add_child(&companions.root);
        let hud = HudView::new();
        root.add_child(&hud.layer);
        let rush = RushView::new();
        root.add_child(&rush.layer);
        self.scenery = Some(Scenery {
            root,
            materials,
            models,
            velodrome: (drawn, life),
            scoreboard,
            big_screen,
            falling,
            bolts,
            body,
            light,
            night_lights,
            camera,
            together,
            companions,
            sound,
            car_lamps,
            hud,
            rush,
        });
        info!(ms = began.elapsed().as_millis() as u64, "the world: made");
    }

    /// The Accueil's pictures from now on: those kept for `server`, and
    /// what it has new.
    fn home_shots_of(&mut self, server: &str) {
        let (shots, kept) = HomeShots::start(server);
        crate::menus::splash::kept(kept);
        self.home_shots = shots;
    }

    /// The world let go, the game going on without it (its menus, its
    /// devices, what it asks the server): a loading stops, and a ride on
    /// its way ends first, kept as when the game ends. What the threads
    /// keep of Godot to draw it (the flags, the riders' pictures, the
    /// poster of a loading) goes with it, made again when asked.
    fn free_world(&mut self) {
        self.stop_loading();
        if self.course.is_some() || self.menus.screen == Screen::Ride {
            self.leave_ride();
        }
        self.leave_photo();
        if let Some(scenery) = self.scenery.take() {
            scenery.free();
        }
        crate::flags::forget();
        crate::menus::screens::avatar::forget();
        crate::menus::screens::achievements::forget();
        crate::menus::screens::loading::forget();
        crate::menus::splash::forget();
    }

    /// `--rebuild-world N`: the world let go, then made again, three
    /// seconds apart, N times; the log says what the game holds each time.
    #[cfg(debug_assertions)]
    fn rebuild_world_on(&mut self) {
        let Some(left) = self.args.rebuild_world else {
            return;
        };
        if self.seconds < self.rebuilt_at + 3.0 {
            return;
        }
        self.rebuilt_at = self.seconds;
        if self.scenery.is_some() {
            info!(
                "rebuild-world: before letting go, {}",
                crate::scenery::held()
            );
            self.free_world();
        } else {
            info!("rebuild-world: let go, {}", crate::scenery::held());
            let picture = Picture::of(
                self.args.low || self.config.low_graphics,
                &self.config.video,
            );
            self.build_scenery(&picture);
            self.args.rebuild_world = left.checked_sub(1).filter(|left| *left > 0);
            info!("rebuild-world: made again, {} more", left - 1);
        }
    }

    /// The velodrome made again: another season.
    fn velodrome_again(&mut self) {
        let look = self.velodrome_look();
        if let Some(scenery) = &mut self.scenery {
            scenery.velodrome_in(look);
        }
    }

    /// The weather a ride starts with, and the look of its world, as its
    /// season has them.
    fn decide_ride(&mut self) {
        let season = self.season();
        let held = weather::held(self.args.weather, self.config.ambiance.weather);
        let seed = weather::fresh_seed();
        // As the weather is there in that month, where the route says.
        let today = self.args.season.unwrap_or(self.config.ambiance.season) == SeasonChoice::Today;
        let normals = self
            .menus
            .loading
            .overview
            .as_ref()
            .and_then(|overview| overview.normals.as_ref());
        let month = Look::month_of(season, today);
        self.ride_month = Some(month);
        let local = weather::Local::of(normals, month);
        let weather = Weather::starting_at(held, seed, season, local);
        self.ride_look = Look::of_at(season, weather.kind == Kind::Snow, seed, local.cold);
        self.ride_weather = Some(weather);
    }

    /// The route chosen starts on its way to the screen: made ready on a
    /// thread, while the loading screen says how far it is.
    fn start_loading(&mut self) {
        self.stop_loading();
        if let Some(path) = self.chosen.take() {
            self.menus.loading = Default::default();
            // Its poster (a route of this computer the server shares too
            // has the server's), else what the poster the game draws is
            // made of.
            let lang = rustine_game::i18n::language();
            let found = self.found.iter().find(|found| found.path == path);
            self.menus.loading.poster = rustine_game::poster::of(&path, lang).or_else(|| {
                let found = found?;
                let dir = shared_routes::dir_of(self.config.server.as_deref()?)?;
                let twin = shared_routes::twin(&dir, &found.name, found.length_m)?;
                rustine_game::poster::of(&twin, lang)
            });
            self.menus.loading.overview = self
                .found
                .iter()
                .find(|found| found.path == path)
                .and_then(|found| match self.overviews.of(found) {
                    rustine_game::overview::Known::Read(overview) => Some(overview.clone()),
                    _ => None,
                });
            self.decide_ride();
            self.ride_path = Some(path.clone());
            // What a problem on the way is said to have happened on.
            reports::on_route(path.file_name().and_then(|name| name.to_str()));
            self.preparing = Some(prepare::start(path, self.ride_look));
        }
    }

    /// Whatever was on its way to the screen goes.
    fn stop_loading(&mut self) {
        self.preparing = None;
        if let Some(placing) = self.placing.take() {
            placing.free();
        }
    }

    /// The player does not wait: back to where the ride was asked, or out
    /// of a demo that went straight to it.
    fn give_up_loading(&mut self) {
        reports::on_route(None);
        if self.menus.ride_from == Screen::Ride {
            self.quit();
        } else {
            self.menus.screen = self.menus.ride_from;
        }
    }

    /// A frame of loading: what the thread said, then as much of the route
    /// into Godot as a frame allows; the ride once all of it is in.
    fn load_on(&mut self, delta: f32) {
        // Most of a frame, as long as the last ones were: where frames
        // are slow (a weak card, or software), each does more.
        let budget = if self.warm_up.is_some() {
            // A quarter of a frame: the ride goes on meanwhile.
            Duration::from_secs_f32((delta * 0.25).clamp(0.0, 0.04)).max(WARM_UP_FRAME)
        } else {
            Duration::from_secs_f32((delta * 0.75).clamp(0.0, 0.25)).max(LOADING_FRAME)
        };
        let until = Instant::now() + budget;
        // A thread gone without a word (a panic) is said to have failed.
        let said: Vec<Event> = self
            .preparing
            .as_ref()
            .map(prepare::drain)
            .unwrap_or_default();
        for event in said {
            match event {
                Event::Read {
                    name,
                    length_m,
                    climb_m,
                    mut facts,
                    normals,
                } => {
                    reports::on_route(Some(&name));
                    self.menus.loading.route = Some((name, length_m, climb_m));
                    // Under what it holds, its weather in the month of the
                    // ride.
                    if let Some(line) = normals
                        .as_ref()
                        .zip(self.ride_month)
                        .and_then(|(normals, month)| rustine_game::facts::climate(normals, month))
                    {
                        facts.push(line);
                    }
                    self.menus.loading.facts = facts;
                }
                Event::Step(step) => {
                    self.menus.loading.step = Some(step);
                    self.menus.loading.share = step.from();
                }
                Event::Ready(ready) => {
                    self.preparing = None;
                    self.placing = Some(Placing::new(*ready));
                    self.menus.loading.step = Some(Step::Placing);
                }
                Event::Failed(why) => {
                    self.preparing = None;
                    // In a warm-up the track stays the rider's.
                    if self.warm_up.is_some() {
                        warn!("the route of the warm-up: {why}");
                        self.route_failed = true;
                        return;
                    }
                    self.menus.error = Some(tr!("loading.failed", why = why));
                    self.give_up_loading();
                    return;
                }
            }
        }
        let (Some(placing), Some(material)) = (
            &mut self.placing,
            self.scenery.as_ref().map(|s| &s.materials),
        ) else {
            return;
        };
        if !placing.step(material, until) {
            self.menus.loading.share =
                Step::Placing.from() + (1.0 - Step::Placing.from()) * placing.share();
            return;
        }
        // In a warm-up the route waits, out of the scene, for the laps.
        if self.warm_up.is_some() {
            self.menus.loading.share = 1.0;
            self.route_ready = true;
            return;
        }
        let (Some(placing), Some(material), Some(models)) = (
            self.placing.take(),
            self.scenery.as_ref().map(|s| &s.materials),
            self.scenery.as_ref().map(|s| &s.models),
        ) else {
            return;
        };
        let course = placing.finish(material, models);
        self.base_mut().add_child(&course.root);
        self.course = Some(course);
        self.menus.screen = Screen::Ride;
        // `--photo` and `--press` count their seconds from here: the ride
        // on the route starts on the next frame.
        self.ride_began = self.seconds;
    }

    /// A ride starts: on the route that loaded, or the velodrome.
    fn enter_ride(&mut self) {
        self.telemetry.ride_started();
        let route = self.course.as_ref().map(|course| course.route.clone());
        if let Some((drawn, life)) = self.scenery.as_mut().map(|s| &mut s.velodrome) {
            let shown = route.is_none();
            drawn.root.set_visible(shown);
            life.root.set_visible(shown);
        }
        // Beside someone: from where they were along the road.
        let at_km = match (&self.join, route.as_deref()) {
            (Some(join), Some(route)) => join.start_km(route),
            _ => self.args.at,
        };
        self.session = RideSession::start(
            self.session.rider,
            self.config.weight_kg,
            route.as_deref(),
            at_km,
        );
        // `--drink`: a drink as soon as the ride lets the rider take one.
        if self.args.drink {
            self.session.worked_j = rustine_game::ride::DRINK_EVERY_J * 1.2;
        }
        if self.ride_weather.is_none() {
            self.decide_ride();
        }
        self.weather = self.ride_weather.take().unwrap_or_default();
        // A route with an hour of its own starts at it, if the player lets
        // it.
        let start_hour = route
            .as_ref()
            .and_then(|route| route.hour)
            .filter(|_| self.config.ambiance.route_hour)
            .unwrap_or(self.config.ambiance.start_hour);
        self.clock = Clock::starting(self.args.hour, start_hour, self.season());
        self.since_painted = PAINT_EVERY_S;
        self.signs.forget();
        self.tally.forget();
        self.icon_menu.close();
        self.my_emote = None;
        self.eye = None;
        self.ride_began = self.seconds;
        // A warm-up is ridden alone, and kept only if asked, as a ride of
        // its own: its route is kept from where it starts. A route looked
        // over is not kept.
        let warming = self.warm_up.is_some() && route.is_none();
        let keep = self.keeps_this_ride()
            && (!warming || self.config.warm_up.keep)
            && self.inspection.is_none();
        self.souvenirs = Watch::default();
        self.recorder.start(
            keep,
            self.config.server.as_deref(),
            self.config.username.as_deref(),
            route.as_deref(),
            warming,
            self.workout.as_ref().map(|w| (w.name(), w.run())),
        );
        // One with friends who stay together says so: it makes no time
        // on a board.
        if self.meetup.as_ref().is_some_and(|meetup| meetup.together) {
            self.recorder.together();
        }
        // Together only from the menu of a logged-in player: on the track,
        // or on a route with those who ride it where the server has them;
        // never in a warm-up's laps nor a route looked over.
        if !warming && self.inspection.is_none() {
            self.ride_together(route.as_deref());
        }
        self.remote_on();
        self.company = None;
        if !warming
            && self.inspection.is_none()
            && let Some(route) = &route
        {
            self.ride_with_company(route);
        }
        if !warming && let Some(route) = &route {
            self.paint_climbers(route);
        }
    }

    /// The names of the fastest up `route`'s climbs painted on its road,
    /// as its board says (once the routes' page has had it).
    fn paint_climbers(&mut self, route: &Route) {
        if let Some(mut painted) = self.painted.take() {
            painted.queue_free();
        }
        let room = rustine_net::ride::route_room(&route.name, route.length);
        let paints = match self.menus.boards.of_room(&room) {
            Some(board) => rustine_game::painted::painted(board, route),
            None => Vec::new(),
        };
        #[cfg(debug_assertions)]
        let paints = match &self.args.painted {
            Some(name) => rustine_game::painted::on_every_climb(route, name),
            None => paints,
        };
        if paints.is_empty() {
            return;
        }
        info!(
            names = paints.len(),
            "names painted before the climbs' tops"
        );
        let painted = crate::painted::draw(&paints, route);
        self.base_mut().add_child(&painted);
        self.painted = Some(painted);
    }

    /// The pacers and the ghosts chosen for `route` (`company.rs`), on its
    /// start line with the rider: on any ride of it but a test's or a
    /// session's, ghosts only with an account on a server that has them.
    fn ride_with_company(&mut self, route: &Route) {
        if self.test.is_some() || self.workout.is_some() {
            self.company = None;
            return;
        }
        let chosen = &self.config.company;
        let pacers = self
            .args
            .pacers
            .clone()
            .unwrap_or_else(|| chosen.pacers.clone());
        let mut company = Company::new(route, &pacers, &self.session);
        let ghosts = self
            .menus
            .server_info
            .as_ref()
            .is_some_and(|info| info.ghosts);
        if !self.args.demo
            && ghosts
            && let (Some(server), Some(token)) = (&self.config.server, &self.config.token)
        {
            company.fetch(server, token.clone(), route, &chosen.ghosts);
        }
        #[cfg(debug_assertions)]
        if let Some(seconds) = self.args.ghost_s {
            company.add_ghost(rustine_game::company::made_up_ghost(
                "Léa",
                seconds,
                route.length,
            ));
        }
        self.company = (!company.is_empty()).then_some(company);
    }

    /// Gets on the track, or on `route` with those who ride it, when the
    /// ride is a logged-in player's from the menu and the server has
    /// riders meet there.
    fn ride_together(&mut self, route: Option<&Route>) {
        let from_menu = self.menus.ride_from == Screen::Menu;
        let meets = route.is_none()
            || self
                .menus
                .server_info
                .as_ref()
                .is_some_and(|info| info.riding_routes);
        if !self.args.demo
            && from_menu
            && meets
            && let (Some(server), Some(token)) =
                (self.config.server.clone(), self.config.token.clone())
        {
            let virtual_riders = self.config.company.virtual_riders();
            self.presence.connect(&server, token, route, virtual_riders);
        }
    }

    /// Whether the ride is kept: one with an account on a server that
    /// keeps rides; a demo, or a try without an account, is not.
    fn keeps_this_ride(&self) -> bool {
        let from_an_account = match self.menus.ride_from {
            Screen::Menu => true,
            Screen::Training => self.menus.with_account(self.args.demo),
            _ => false,
        };
        !self.args.demo
            && from_an_account
            && self.config.token.is_some()
            && self.menus.keeps_rides()
    }

    /// The end of a warm-up, in the dark: the route into the scene, the
    /// velodrome hidden, the rider onto the road as they were riding, and
    /// the ride kept from there.
    fn onto_route(&mut self) {
        let (Some(placing), Some(material), Some(models)) = (
            self.placing.take(),
            self.scenery.as_ref().map(|s| &s.materials),
            self.scenery.as_ref().map(|s| &s.models),
        ) else {
            return;
        };
        // The warm-up's laps, when kept: a ride of their own, over.
        let laps = self.session.laps_ridden(None);
        self.recorder.finish(
            laps,
            self.config.server.as_deref(),
            self.config.token.as_deref(),
            self.config.username.as_deref(),
        );
        let course = placing.finish(material, models);
        self.base_mut().add_child(&course.root);
        let route = course.route.clone();
        self.course = Some(course);
        self.route_ready = false;
        if let Some((drawn, life)) = self.scenery.as_mut().map(|s| &mut s.velodrome) {
            drawn.root.set_visible(false);
            life.root.set_visible(false);
        }
        self.session =
            RideSession::onto(&self.session, self.config.weight_kg, &route, self.args.at);
        self.signs.forget();
        self.eye = None;
        let keep = self.keeps_this_ride();
        self.souvenirs = Watch::default();
        self.recorder.start(
            keep,
            self.config.server.as_deref(),
            self.config.username.as_deref(),
            Some(&route),
            false,
            self.workout.as_ref().map(|w| (w.name(), w.run())),
        );
        // The laps were ridden alone: the route is ridden with those who
        // ride it, and its company.
        self.ride_together(Some(&route));
        self.ride_with_company(&route);
        self.paint_climbers(&route);
    }

    /// The ride is over: its journal closed and sent, the others left,
    /// the route's world gone, the velodrome back.
    fn leave_ride(&mut self) {
        reports::on_route(None);
        // A route ridden whole, and kept: its stars are asked for. A loop
        // once round; a road to its end, which sent the rider back to its
        // start.
        if let Some(course) = &self.course
            && self.recorder.keeping()
        {
            let route = &course.route;
            let whole = self.session.laps_ridden(Some(route)) >= 1;
            // A session's own road is nobody else's: no stars.
            if whole && !route.session {
                self.menus.ask_rating(&route.name, route.length);
            }
        }
        // A test ridden to its end, and kept: what it says is offered.
        if let Some(outcome) = self.test.take().and_then(|test| test.outcome())
            && self.recorder.keeping()
        {
            self.menus.test_done(outcome);
        }
        // A session ridden: what it came to, on its summary, once the
        // ride is kept.
        self.skips_asked = 0;
        self.session_over_at = None;
        let mut session_done = None;
        if let Some(workout) = self.workout.take()
            && workout.ridden()
        {
            let kept = self.recorder.keeping();
            // The ramp test's word, offered as the FTP test's.
            if let Some(outcome) = workout.ramp_outcome().filter(|_| kept) {
                self.menus.test_done(outcome);
            }
            session_done = Some((workout.done(), kept));
        }
        // The laps ridden, which the ride's title says.
        let laps = self
            .session
            .laps_ridden(self.course.as_ref().map(|course| &*course.route));
        self.leave_photo();
        if let Some(re) = self.reseason.take() {
            re.free();
        }
        self.photo_weather = None;
        self.warm_up = None;
        self.join = None;
        self.meetup = None;
        self.inspection = None;
        self.inspect_asks.clear();
        self.route_ready = false;
        self.route_failed = false;
        let sent = self.recorder.finish(
            laps,
            self.config.server.as_deref(),
            self.config.token.as_deref(),
            self.config.username.as_deref(),
        );
        if let Some((done, kept)) = session_done {
            self.menus.session_done(done, kept);
        }
        // What the ride came to: its mean, highest and lowest, its curves,
        // what it achieved.
        if let Some(ride) = &sent {
            self.menus
                .ride_done(rustine_game::menus::recap::Recap::of(ride));
        }
        info!(
            kept = sent.is_some(),
            seconds = sent.as_ref().map_or(0, |ride| ride.samples.power_w.len()),
            then = ?self.menus.screen,
            "the ride is over"
        );
        self.presence.leave();
        // A picture of the ride not kept yet is let go with it.
        if std::mem::take(&mut self.ride_shot) {
            self.remote.done(RemoteDone::PhotoFailed);
            self.leave_photo();
        }
        self.remote.leave();
        self.remote_shifts = 0;
        self.company = None;
        if let Some(mut painted) = self.painted.take() {
            painted.queue_free();
        }
        if let Some(course) = self.course.take() {
            course.free();
        }
        if let Some((drawn, life)) = self.scenery.as_mut().map(|s| &mut s.velodrome) {
            drawn.root.set_visible(true);
            life.root.set_visible(true);
        }
        self.weather = Weather::default();
        self.clock = Clock::starting(
            self.args.hour,
            self.config.ambiance.start_hour,
            self.season(),
        );
        self.since_painted = PAINT_EVERY_S;
        self.eye = None;
        // A ride ended: what the game may tell of it, it tells.
        self.tell();
    }

    /// What the player did on a card.
    fn apply(&mut self, action: Action) {
        let m = &mut self.menus;
        match action {
            Action::Photo(ask) => self.photo_asks.push(ask),
            Action::Typed(Field::MfaCode, text) => {
                if let Some(step) = m.second.as_mut() {
                    step.code = text;
                }
            }
            Action::Typed(Field::RecoveryKey, text) => m.sealed.typed = text,
            Action::Typed(Field::Pin, text) => m.type_pin(&text, &mut self.config),
            Action::Typed(Field::NewPin, text) => m.type_new_pin(false, &text),
            Action::Typed(Field::NewPinAgain, text) => m.type_new_pin(true, &text),
            Action::RevealPassword => m.reveal_password(),
            Action::Typed(field, text) => {
                let slot = match field {
                    Field::Server => &mut m.server,
                    Field::Code => &mut m.code,
                    Field::Username => &mut m.username,
                    Field::DisplayName => &mut m.display_name,
                    Field::Email => &mut m.email,
                    Field::Password => &mut m.password,
                    Field::PasswordAgain => &mut m.password_again,
                    Field::Message => &mut m.message,
                    Field::RiderSearch => &mut m.people.query,
                    Field::Feedback => &mut m.feedback.text,
                    Field::ProposalName => &mut m.feedback.title,
                    Field::FirstName => &mut m.profile.first_name,
                    Field::LastName => &mut m.profile.last_name,
                    Field::ProfileName => &mut m.profile.display_name,
                    Field::Region => &mut m.profile.region,
                    Field::StravaUrl => &mut m.profile.strava_url,
                    // Above.
                    Field::MfaCode
                    | Field::RecoveryKey
                    | Field::Pin
                    | Field::NewPin
                    | Field::NewPinAgain => return,
                };
                *slot = text;
            }
            Action::Go(screen) => {
                m.switch_tab(screen);
                // Where the rider's plan stands, as the server says now,
                // and the player's own sessions, as their folder holds them.
                if screen == Screen::Training {
                    m.load_own();
                    if let Some(token) = self.config.token.clone() {
                        m.fetch_training(token);
                    }
                }
            }
            Action::CheckServer => {
                if !m.busy() && !m.server.trim().is_empty() {
                    m.picked = None;
                    m.check_server();
                }
            }
            Action::Pick(k) => {
                if let Some(instance) = m.directory.get(k).cloned() {
                    m.pick(&instance);
                }
            }
            Action::OtherServer(other) => {
                m.other_server = other;
                m.error = None;
            }
            Action::ChooseServer => m.choose_server(),
            Action::TryWithoutAccount => m.try_without_account(&self.found),
            Action::Show(screen) => {
                match screen {
                    Screen::Riders => m.back_to_riders(),
                    Screen::Routes => m.tried_from = None,
                    Screen::Register => m.error = None,
                    Screen::Locker => m.notice = None,
                    _ => {}
                }
                m.screen = screen;
            }
            Action::Login => {
                if !m.busy() {
                    m.login();
                }
            }
            Action::GiveCode => {
                if !m.busy() && m.second.as_ref().is_some_and(|step| step.ready()) {
                    m.give_code();
                }
            }
            Action::TrustComputer(trust) => {
                if let Some(step) = m.second.as_mut() {
                    step.trust = trust;
                }
            }
            Action::TrustAnyway => {
                if !m.busy() {
                    m.trust_anyway(&mut self.config);
                }
            }
            Action::UseKey => {
                if !m.busy() {
                    m.use_key();
                }
            }
            Action::StopKey => m.stop_key(),
            Action::OpenAccountPage => open_page(&m.page("/compte")),
            Action::EnrolLater => m.enrol_later(&self.config),
            Action::RecoveryNoted => {
                m.notice = None;
                m.recovery_noted();
            }
            Action::CopyRecovery => {
                if let Some(shown) = &m.sealed.recovery {
                    godot::classes::DisplayServer::singleton().clipboard_set(shown.0.as_str());
                    m.notice = Some(i18n::t("vault.key_copied").to_string());
                }
            }
            Action::SaveRecoveryAsk => self.save_recovery(),
            Action::SaveRecovery(path) => {
                let saved = match (&m.sealed.recovery, &self.config.username) {
                    (Some(shown), Some(username)) => {
                        let words = rustine_game::tr!(
                            "vault.file",
                            username = username,
                            server = rustine_game::api::normalize_server(&m.server),
                            key = shown.0.as_str()
                        );
                        write_chosen(&path, &words)
                    }
                    _ => Err("nothing to save".to_string()),
                };
                match saved {
                    Ok(()) => {
                        m.error = None;
                        m.notice = Some(rustine_game::tr!(
                            "vault.key_saved",
                            path = rustine_game::folders::shown(&path)
                        ));
                    }
                    Err(e) => {
                        warn!("vault: the recovery key not saved ({e})");
                        m.error = Some(i18n::t("vault.key_not_saved").to_string());
                    }
                }
            }
            Action::RenewRecovery => {
                if !m.busy() {
                    m.renew_recovery(&self.config);
                }
            }
            Action::UnlockVault => {
                if !m.busy() {
                    m.unlock_vault(&self.config);
                }
            }
            Action::StartVaultAgain => {
                if !m.busy() {
                    m.start_vault_again(&self.config);
                }
            }
            Action::VaultLater => m.vault_later(),
            Action::Shield => {
                if !m.busy() && !m.password.is_empty() {
                    m.shield(&self.config);
                }
            }
            Action::EnrolCheck => {
                if !m.busy() {
                    m.enrol_check(&self.config);
                }
            }
            Action::Setup => m.setup(),
            Action::Register => m.register(),
            Action::Resend => m.resend(),
            Action::Forgot => open_page(&m.page("/reset")),
            Action::Inspect(path) => {
                self.test = None;
                self.workout = None;
                // As a ride, without a warm-up, to look the route (or the
                // track) over.
                let route = path.is_some();
                let pick = path.clone().map_or(Pick::Velodrome, Pick::Route);
                m.pick_road(pick, &self.found);
                self.chosen = path;
                let page = self.menus.routes_page(self.args.demo);
                self.warm_up = None;
                self.join = None;
                self.meetup = None;
                self.inspection = Some(Inspection::default());
                // A route loads; the track is there.
                self.menus.ride(&page, route);
            }
            Action::Join(username) => self.join_rider(&username),
            Action::MeetupAnswer(id, yes) => {
                if let Some(token) = self.config.token.clone() {
                    m.answer_meetup(token, id, yes);
                }
            }
            Action::MeetupGo(id) => self.go_to_meetup(id),
            Action::Ride(path) => {
                self.join = None;
                self.meetup = None;
                self.inspection = None;
                self.test = None;
                self.workout = None;
                let route = path.is_some();
                // What is ridden stays picked, for the next ride.
                let pick = path.clone().map_or(Pick::Velodrome, Pick::Route);
                m.pick_road(pick, &self.found);
                self.chosen = path;
                let page = self.menus.routes_page(self.args.demo);
                // A route after a warm-up: straight to the track, the
                // route on its way meanwhile.
                let warm = route && self.config.warm_up.on;
                self.warm_up = warm.then(|| WarmUp::new(self.config.warm_up.laps()));
                self.menus.ride(&page, route && !warm);
            }
            Action::Select(pick) => {
                m.pick_road(pick, &self.found);
                m.switch_tab(Screen::Routes);
            }
            Action::Country(country) => m.look_at(country),
            Action::WarmUp(on) => {
                self.config.warm_up.on = on;
                let _ = self.config.save();
            }
            Action::WarmUpKeep(keep) => {
                self.config.warm_up.keep = keep;
                let _ = self.config.save();
            }
            Action::WarmUpLaps(by) => {
                let laps = self.config.warm_up.laps() as i32 + by;
                self.config.warm_up.laps = laps.clamp(1, 20) as u32;
                let _ = self.config.save();
            }
            Action::Pacer(tenths) => {
                self.config.company.toggle_pacer(tenths);
                let _ = self.config.save();
            }
            Action::VirtualRiders(on) => {
                self.config.company.no_virtual_riders = !on;
                let _ = self.config.save();
            }
            Action::Ghost(pick) => {
                self.config.company.toggle_ghost(pick);
                let _ = self.config.save();
            }
            Action::PickSession(key) => m.pick_session(key),
            Action::SessionFtp(watts) => m.training.ftp_w = Some(watts),
            Action::SessionRoad(road) => {
                m.training.road = road;
                m.training.session_road = None;
            }
            Action::SessionMadeRoad(land) => {
                m.training.road = None;
                m.training.session_road = Some(land);
            }
            Action::SessionErg(on) => m.training.erg = Some(on),
            Action::PickPlan(key) => m.pick_plan(key, &self.config),
            Action::PlanDay(day, on) => m.plan_day(day, on),
            Action::PlanRemind(on) => {
                m.plan_reminder(on.then_some(rustine_game::menus::training::FIRST_REMINDER_HOUR))
            }
            Action::PlanHour(hour) => m.plan_reminder(Some(hour)),
            Action::FollowPlan => m.follow_plan(self.config.token.clone()),
            Action::LeavePlan => m.leave_plan(self.config.token.clone()),
            Action::PickOwn(path) => m.pick_own(path),
            Action::PlanSession(key) => {
                m.pick_session(key);
                m.switch_tab(Screen::Training);
                m.load_own();
                if let Some(token) = self.config.token.clone() {
                    m.fetch_training(token);
                }
            }
            Action::ImportZwo => self.choose_zwo(),
            Action::ZwoFile(path) => m.import_own(&path),
            // A session, with its own warm-up: on the route chosen (it
            // loads) or the velodrome.
            Action::RideSession => {
                let zones = self.args.zones.unwrap_or(self.config.zones);
                let key = m.training.picked;
                let offered = trainer::erg_offered(
                    self.devices.holds_power,
                    self.args.demo,
                    self.args.simulate_power,
                );
                let erg = m.training.erg(offered);
                let ftp = m.training.ftp(zones);
                let session = match m.own_picked().cloned() {
                    Some(own) => Session::own(&own.name, own.workout, ftp),
                    None => Session::of(key, ftp),
                };
                self.workout = session.map(|session| if erg { session.in_erg() } else { session });
                if self.workout.is_some() {
                    self.inspection = None;
                    self.test = None;
                    self.warm_up = None;
                    self.join = None;
                    self.meetup = None;
                    let road = if let Some(land) = m.training.session_road {
                        // The road made for it, made now if it is not yet.
                        let weight = self
                            .config
                            .weight_kg
                            .unwrap_or(rustine_game::config::DEFAULT_WEIGHT_KG);
                        let workout = self.workout.as_ref().map(|w| w.run().workout);
                        let name = self.workout.as_ref().map(|w| w.name().to_string());
                        match (workout, name) {
                            (Some(workout), Some(name)) => {
                                match rustine_game::session_road::road_for(
                                    &name,
                                    &workout,
                                    m.training.ftp(zones),
                                    weight,
                                    land,
                                ) {
                                    Ok(found) => Some(found.path),
                                    Err(e) => {
                                        warn!("the session's road could not be made: {e}");
                                        None
                                    }
                                }
                            }
                            _ => None,
                        }
                    } else {
                        m.training
                            .road
                            .clone()
                            .filter(|path| self.found.iter().any(|f| &f.path == path))
                    };
                    self.chosen = road;
                    let route = self.chosen.is_some();
                    self.menus.ride_session(route);
                }
            }
            Action::EndRide => {
                if m.end_ride().is_none() {
                    self.quit();
                }
            }
            Action::Resume => m.ending = false,
            Action::Hover(pick) => m.pick_road(pick, &self.found),
            Action::StopLoading => self.give_up_loading(),
            Action::Sort(by) => {
                let sort = self.config.routes_sort.unwrap_or_default();
                self.config.routes_sort = Some(sorted_by(sort, by));
                let _ = self.config.save();
            }
            Action::BackFromRoutes => {
                if let Some(back) = m.routes_page(self.args.demo).back {
                    m.screen = back;
                }
            }
            Action::OpenRoutesFolder => {
                if let Some(dir) = roads::routes_dir() {
                    let _ = std::fs::create_dir_all(&dir);
                    logfile::show(&dir);
                }
            }
            Action::Quit => self.leave(),
            Action::LogOut => m.logout(self.config.token.clone()),
            Action::ChooseRider(index) => m.choose_rider(index, &mut self.config),
            Action::AddRider => m.add_rider(&mut self.config),
            Action::AskForget(index) => m.ask_forget(index),
            Action::ForgetRider => m.forget_rider(&mut self.config),
            Action::StepAside => m.step_aside(&mut self.config, &self.recorder),
            // Measured at the player's word only (`latency.rs`).
            Action::Measure(on) => {
                m.settings.latency = on.then(|| {
                    let seed = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(1, |d| d.as_nanos() as u64);
                    info!("trainer: its delay measured");
                    rustine_game::latency::Calibration::new(seed)
                });
            }
            Action::UseMeasure(ms) => {
                Change::Anticipation(ms).apply(&mut self.config);
                let _ = self.config.save();
                m.settings.latency = None;
            }
            Action::Felt => {
                if let Some(measure) = m.settings.latency.as_mut() {
                    measure.press(self.seconds);
                    if let Some(ms) = measure.result_ms() {
                        info!("trainer: its delay measured, {ms} ms ({:?})", measure.tries);
                    }
                }
            }
            Action::Unlock => m.unlock(&mut self.config),
            Action::CancelPin => m.cancel_pin(),
            Action::ForgotPin => m.forgot_pin(&mut self.config),
            Action::EditPin(open) => m.edit_pin(open),
            Action::SavePin => m.save_pin(),
            Action::RemovePin => m.remove_pin(),
            Action::Comment => m.open_comment(),
            Action::FeedbackLog(on) => m.feedback.with_log = on,
            Action::FeedbackDetails(on) => m.feedback.details = on,
            Action::SendFeedback => {
                if !m.busy() {
                    let system = system(&self.gpu, self.args.low || self.config.low_graphics);
                    m.send_feedback(self.config.token.clone(), system);
                }
            }
            Action::CloseFeedback => m.close_feedback(),
            Action::DeviceReport => m.report_device(),
            Action::Rate(stars) => {
                if !m.busy() {
                    m.rate(self.config.token.clone(), stars);
                }
            }
            Action::BoardEver(ever) => m.boards.ever = ever,
            Action::Consent(kind, on) => m.set_consent(self.config.token.clone(), kind, on),
            Action::AskConsent(kind, on) => m.privacy.asked = kind.set(m.privacy.asked, on),
            Action::Propose => self.choose_track(),
            Action::ProposeFile(path) => {
                if !self.menus.busy() {
                    self.menus.choose_track(path);
                }
            }
            Action::OpenRide(id) => {
                let ride = m
                    .rides
                    .latest
                    .iter()
                    .flatten()
                    .find(|ride| ride.id == id)
                    .cloned();
                if let Some(ride) = ride {
                    m.open_ride(ride, self.config.token.clone());
                }
            }
            Action::Settings(tab) => m.open_settings(tab, self.config.token.clone()),
            Action::Logs => logfile::open_dir(),
            Action::Colour(part, hex) => {
                // Tried on at once: the rider wears what is chosen.
                let mut look = self.config.appearance.unwrap_or_default();
                part.of(&mut look).0 = hex;
                self.config.appearance = Some(look);
                if let Some(body) = self.scenery.as_mut().map(|s| &mut s.body) {
                    body.recolor(&Colors::from(&look));
                }
            }
            Action::LockerGroup(group) => self.menus.locker_group = group,
            Action::Pattern(pattern) => {
                let mut look = self.config.appearance.unwrap_or_default();
                look.pattern = pattern;
                self.config.appearance = Some(look);
                if let Some(body) = self.scenery.as_mut().map(|s| &mut s.body) {
                    body.recolor(&Colors::from(&look));
                }
            }
            Action::Brakes(brakes) => {
                let mut look = self.config.appearance.unwrap_or_default();
                look.brakes = brakes;
                self.config.appearance = Some(look);
                if let Some(body) = self.scenery.as_mut().map(|s| &mut s.body) {
                    body.recolor(&Colors::from(&look));
                }
            }
            Action::Weight(kg) => {
                self.config.weight_kg = Some(kg);
                // A moment after the last change, into the vault.
                m.weight_changed();
            }
            Action::RiderCountry(code) => self.menus.choose_country(code),
            Action::SearchRiders => {
                if let Some(token) = self.config.token.clone() {
                    self.menus.search_riders(token);
                }
            }
            Action::Follow(username, on) => {
                if let Some(token) = self.config.token.clone() {
                    self.menus.follow(token, username, on);
                }
            }
            Action::LetFollow(username, on) => {
                if let Some(token) = self.config.token.clone() {
                    self.menus.let_follow(token, username, on);
                }
            }
            Action::FollowBack(on) => self.menus.people.follow_back_unticked = !on,
            Action::Bravo(id, on) => {
                if let Some(token) = self.config.token.clone() {
                    self.menus.bravo(token, id, on);
                }
            }
            Action::MailFollows(on) => {
                if let Some(token) = self.config.token.clone() {
                    let change = MailChange {
                        follows: Some(on),
                        ..MailChange::default()
                    };
                    self.menus.set_mails(token, change);
                }
            }
            Action::MailBravos(on) => {
                if let Some(token) = self.config.token.clone() {
                    let change = MailChange {
                        bravos: Some(on),
                        ..MailChange::default()
                    };
                    self.menus.set_mails(token, change);
                }
            }
            Action::MailFirsts(on) => {
                if let Some(token) = self.config.token.clone() {
                    let change = MailChange {
                        firsts: Some(on),
                        ..MailChange::default()
                    };
                    self.menus.set_mails(token, change);
                }
            }
            Action::MailNews(on) => {
                if let Some(token) = self.config.token.clone() {
                    let change = MailChange {
                        news: Some(on),
                        ..MailChange::default()
                    };
                    self.menus.set_mails(token, change);
                }
            }
            Action::SaveLocker => self.menus.save_locker(&self.config),
            Action::OpenProfile => self.menus.open_profile(),
            Action::SaveProfile => self.menus.save_profile(&self.config),
            Action::OpenFitness => self.menus.open_fitness(self.config.token.clone()),
            Action::OpenAchievements => self.menus.open_achievements(self.config.token.clone()),
            Action::Showcase(key) => self.menus.toggle_showcase(key, self.config.token.clone()),
            Action::Audience(audience) => {
                self.menus.set_audience(audience, self.config.token.clone())
            }
            Action::Ftp(watts) => self.menus.type_ftp(watts),
            Action::MaxHeart(bpm) => self.menus.type_max_heart(bpm),
            Action::BirthYear(year) => self.menus.fitness.birth_year = year,
            Action::Sex(sex) => self.menus.fitness.sex = sex.map(str::to_string),
            Action::FtpFromRides => self.menus.ftp_from_rides(),
            Action::HeartFromRides => self.menus.heart_from_rides(),
            Action::HeartFromAge => self.menus.heart_from_age(rustine_game::clock::now()),
            Action::SaveFitness => {
                if !self.menus.busy() {
                    self.menus.save_fitness(&self.config);
                }
            }
            Action::TakeOffer => self.menus.take_offer(self.config.token.clone()),
            Action::TakeTest => self.menus.take_test(self.config.token.clone()),
            Action::PutOffTest => self.menus.put_off_test(),
            // The test on the col: no warm-up laps, it has its own.
            Action::FitnessTest(whole) => {
                if let Some(path) = self.col.clone() {
                    self.inspection = None;
                    self.warm_up = None;
                    self.join = None;
                    self.meetup = None;
                    self.menus.pick_road(Pick::Route(path.clone()), &self.found);
                    self.chosen = Some(path);
                    let page = self.menus.routes_page(self.args.demo);
                    self.test = Some(FtpTest::new(whole));
                    self.workout = None;
                    self.menus.ride(&page, true);
                }
            }
            Action::DeclineOffer => self.menus.decline_offer(self.config.token.clone()),
            Action::PutOffOffer => self.menus.put_off_offer(),
            Action::ChooseAvatar => self.choose_picture(),
            Action::AvatarFile(path) => match avatar_png(&path) {
                Ok(png) => {
                    if let Some(token) = self.config.token.clone() {
                        self.menus.set_avatar(token, png);
                    }
                }
                Err(why) => {
                    warn!("avatar {}: {why}", path.display());
                    self.menus.error = Some(i18n::t("profile.avatar_failed").to_string());
                }
            },
            Action::RemoveAvatar => {
                if let Some(token) = self.config.token.clone() {
                    self.menus.remove_avatar(token);
                }
            }
            Action::Card(username) => {
                let token = self.config.token.clone();
                self.menus
                    .fetch_rider_achievements(username.clone(), token.clone());
                self.menus.open_card(username, token);
            }
            Action::CloseCard => self.menus.close_card(),
            // Only a page of Strava's own.
            Action::OpenStrava(page) => {
                if rustine_net::api::strava_athlete(&page).as_deref() == Some(page.as_str()) {
                    open_page(&page);
                }
            }
            Action::Tab(tab) => {
                m.settings.tab = tab;
                // Opened on another page: the server was not asked yet.
                if tab == Tab::Rides
                    && m.settings.connections.is_none()
                    && let Some(token) = self.config.token.clone()
                {
                    m.fetch_connections(token);
                }
            }
            Action::Change(change) => {
                // The HUD is changed as its page shows it: on this screen.
                if matches!(change, Change::Hud(hud) if !matches!(hud, HudChange::Camera(_))) {
                    let (w, h) = self.hud_screen();
                    self.config.hud = self.config.hud.laid_on(w, h);
                }
                let taken = change.apply(&mut self.config);
                if let Change::AtLogin(on) = change {
                    if exported() {
                        std::thread::spawn(move || rustine_game::autostart::set(on));
                    } else {
                        info!("autostart: only for an exported game, not Godot's own");
                    }
                }
                if matches!(change, Change::Hud(_)) {
                    self.menus.settings.hud.no_room = !taken;
                }
                let _ = self.config.save();
                // Another screen: the window goes there, then is made
                // again for it.
                if matches!(change, Change::Monitor(_)) {
                    self.put_on_screen();
                }
                // Another season: the velodrome has it at once.
                if matches!(change, Change::Season(_)) {
                    self.velodrome_again();
                }
                // Followed at once.
                if change.video() {
                    let picture = self.make_picture();
                    if let Some(light) = self.scenery.as_mut().map(|s| &mut s.light) {
                        light.picture(&picture);
                    }
                    let own = self.drops_of_their_own(&picture);
                    if let Some(falling) = self.scenery.as_mut().map(|s| &mut s.falling) {
                        falling.of_their_own(own);
                    }
                    if let Some(scenery) = &mut self.scenery {
                        scenery.materials.show(picture.materials);
                    }
                    // What sways in the wind, or no longer.
                    let windy = picture.wind && !self.args.calm;
                    if let Some(scenery) = &mut self.scenery
                        && scenery.materials.windy != windy
                    {
                        scenery.materials.windy = windy;
                        scenery.velodrome.0.blown(&scenery.materials);
                        if let Some(course) = &mut self.course {
                            course.drawn.blown(&scenery.materials);
                        }
                    }
                }
            }
            Action::HudSelect(element) => {
                m.settings.hud.element = element;
                m.settings.hud.placing = false;
            }
            Action::HudMagnets(on) => m.settings.hud.magnets = on,
            Action::HudPlacing(on) => m.settings.hud.placing = on,
            Action::WelcomeNext => m.welcome_next(&mut self.config),
            Action::WelcomeBack => m.welcome_back(&self.config),
            Action::WelcomeSkip => m.welcome_skip(&mut self.config),
            Action::LinkStrava => m.link_strava(&self.config),
            Action::StopWaiting => m.settings.linking = false,
            Action::Unlink => m.unlink_strava(&self.config),
            Action::StravaAuto(auto) => m.strava_auto(&self.config, auto),
            Action::Position(position) => m.export_position(&self.config, position),
            Action::LeaveSettings => m.leave_settings(),
            Action::CloseRide => m.close_ride(),
            Action::ConfirmDelete(asked) => m.confirm_delete(asked),
            Action::DeleteRide => m.delete_ride(&self.config),
            Action::SendStrava => m.send_to_strava(&self.config),
            Action::ViewStrava => {
                if let Some(url) = m.strava_page() {
                    open_page(&url);
                }
            }
            Action::SaveRide => {
                if let Some(file) = m.save_ride() {
                    keep_file(m, &file, false);
                }
            }
            Action::ToGarmin => {
                if let Some(file) = m.ride_to_garmin() {
                    keep_file(m, &file, true);
                    open_page(GARMIN_IMPORT);
                }
            }
            Action::Open(url) => open_page(url),
            Action::Install => {
                let offer = match &self.updater.stage {
                    Stage::Offered(offer) | Stage::Failed { offer, .. } => Some(offer.clone()),
                    _ => None,
                };
                if let Some(offer) = offer {
                    info!("the update is asked for, by its button");
                    self.updater.install(offer);
                }
            }
            Action::Later => self.updater.later(),
            Action::UpdateAgain => self.updater.offer_again(),
            Action::RestartOnGpu => {
                info!("the game again on the graphics card the settings name, by its button");
                match gpu::start_again(self.menus.user.is_some()) {
                    Ok(()) => self.quit(),
                    Err(why) => {
                        warn!("the game could not start again: {why}");
                        self.menus.error = Some(i18n::t("video.gpu_restart_failed").to_string());
                    }
                }
            }
            // Android installs it: handed to it again.
            Action::Restart if cfg!(target_os = "android") => {
                info!("the update is handed over again, by its button");
                self.updater.hand_again();
            }
            Action::Restart => {
                info!("the new game is asked for, by its button");
                // The new game starts; this one has done its time.
                if self.updater.restart(self.menus.user.is_some()) {
                    self.quit();
                }
            }
            Action::BackToMenu => {
                m.notice = None;
                m.error = None;
                m.screen = Screen::Menu;
            }
            Action::Language(lang) => {
                i18n::set_language(lang);
                self.config.language = Some(lang.code().to_string());
                let _ = self.config.save();
                // Signed in, the account's too: their mails and their
                // other devices follow.
                self.menus.language_chosen(&self.config);
            }
        }
    }

    /// The window's size asked on the command line (`--size`): a capture
    /// is made in a window of its own size, whatever the settings say,
    /// for its pictures to be alike.
    fn asked_size(&self) -> Option<(u32, u32)> {
        self.args.size.as_deref().and_then(parse_size).or(self
            .args
            .screenshot
            .is_some()
            .then_some(DEFAULT_SIZE))
    }

    /// The window and how the picture is smoothed, as the video settings
    /// say (`--size` and `--low` have their say): what of the picture is
    /// the light's, for it to take.
    fn make_picture(&mut self) -> Picture {
        let video = self.config.video;
        let asked = self.asked_size();
        if let Some(mut window) = self.base().get_window() {
            crate::video::window(&mut window, &video, asked, self.accueil_window);
        }
        let picture = Picture::of(self.args.low || self.config.low_graphics, &video);
        if let Some(mut viewport) = self.base().get_viewport() {
            crate::video::smoothing(&mut viewport, &picture);
        }
        // The screen's high dynamic range is the window's affair too.
        self.follow_hdr();
        picture
    }

    /// Hands the picture to the screen in its high dynamic range, or no
    /// longer: where the settings say so and the screen the window is on
    /// can show it now (`--hdr`: whatever both say). The window then
    /// keeps its picture as the light is up to the screen, the HUD and
    /// the menus too; without it the picture is exactly what it always
    /// was. Asked again whenever one of the three changes: nothing is
    /// told to Godot that it knows already.
    fn follow_hdr(&mut self) {
        let wanted = self.args.hdr || self.display.hdr_wanted(self.config.video.hdr);
        if wanted == self.hdr_asked {
            return;
        }
        let Some(mut window) = self.base().get_window() else {
            return;
        };
        self.hdr_asked = wanted;
        if wanted {
            window.set_use_hdr_2d(true);
            window.set_hdr_output_requested(true);
        } else {
            window.set_hdr_output_requested(false);
            window.set_use_hdr_2d(false);
        }
        // What is laid over the picture is mixed another way: its
        // colours are made again for it (the menus' pages by what they
        // are made from, the HUD here).
        if crate::menus::ui::as_light(wanted) {
            self.hud_again();
        }
        info!(
            "hdr: {}",
            if wanted {
                "asked for"
            } else {
                "no longer asked for"
            }
        );
    }

    /// The HUD made again, in its place under the menus: its colours are
    /// made for how the window mixes them.
    fn hud_again(&mut self) {
        let Some(scenery) = &mut self.scenery else {
            return;
        };
        let hud = HudView::new();
        scenery.root.add_child(&hud.layer);
        let mut layer = std::mem::replace(&mut scenery.hud, hud).layer;
        layer.queue_free();
    }

    /// What the screen the window is on says of its high dynamic range,
    /// in the log: how a player's screen is read from afar.
    fn say_hdr(&self) {
        let screen = godot::classes::DisplayServer::singleton();
        // (In a log's macro, `display` is the macro's own word.)
        let seen = &self.display;
        if seen.hdr_on {
            info!(
                "hdr: screen #{} shows it, white at {:.0} nits, the brightest {:.0}",
                seen.on,
                screen.window_get_hdr_output_current_reference_luminance(),
                screen.window_get_hdr_output_current_max_luminance(),
            );
        } else {
            info!(
                "hdr: screen #{} {}, drawing with {}",
                seen.on,
                if seen.hdr {
                    "can show it"
                } else {
                    "cannot show it now"
                },
                RenderingServer::singleton().get_current_rendering_driver_name(),
            );
        }
    }

    /// The computer's screens as the system says them now, the one the
    /// window is on and what it says of its high dynamic range
    /// (`rustine_game::window::Display`); what follows from a change.
    fn look_at_display(&mut self) {
        let now = self.display_now();
        let hdr = (now.hdr, now.hdr_on) != (self.display.hdr, self.display.hdr_on);
        self.display = now;
        // What is new only where there is a screen to choose, or one
        // that shows its high dynamic range.
        self.config.here = rustine_game::news::Here {
            screens: self.display.screens.len() > 1,
            hdr: self.display.hdr,
            // The menus say that one.
            ..self.config.here
        };
        if hdr || !self.hdr_said {
            self.hdr_said = true;
            self.say_hdr();
        }
        if hdr {
            self.follow_hdr();
        }
    }

    fn display_now(&self) -> Display {
        // `--preview video-screens`: a made-up computer with two;
        // `video-hdr`: the one the window is on shows its high dynamic
        // range.
        #[cfg(debug_assertions)]
        if let Some(made_up @ ("video-screens" | "video-hdr")) = self.args.preview.as_deref() {
            let hdr = made_up == "video-hdr";
            return Display {
                screens: vec![(1920, 1200), (3440, 1440)],
                main: 1,
                on: 1,
                hdr,
                hdr_on: hdr && self.config.video.hdr,
            };
        }
        let screens = godot::classes::DisplayServer::singleton();
        let place = |n: i32| usize::try_from(n).unwrap_or(0);
        // What the game draws with has its say: on Windows, only
        // Direct3D 12 hands a picture over so.
        let hdr_on = screens.has_feature(godot::classes::display_server::Feature::HDR_OUTPUT)
            && screens.window_is_hdr_output_enabled();
        let hdr = hdr_on
            || (screens.has_feature(godot::classes::display_server::Feature::HDR_OUTPUT)
                && screens.window_is_hdr_output_supported());
        Display {
            screens: (0..screens.get_screen_count())
                .map(|n| {
                    let size = screens.screen_get_size_ex().screen(n).done();
                    (size.x.max(0) as u32, size.y.max(0) as u32)
                })
                .collect(),
            main: place(screens.get_primary_screen()),
            on: self
                .base()
                .get_window()
                .map_or(0, |window| place(window.get_current_screen())),
            hdr,
            hdr_on,
        }
    }

    /// The window on the screen the settings say (the system's main one
    /// where they say none, or where the one they say is not there now).
    /// Not for a capture, whose pictures are to be alike wherever they
    /// are made.
    fn put_on_screen(&mut self) {
        if self.args.screenshot.is_some() {
            return;
        }
        let wanted = self.display.chosen(self.config.video.monitor);
        if wanted == self.display.on || wanted >= self.display.screens.len() {
            return;
        }
        if let Some(mut window) = self.base().get_window() {
            info!("window: on screen #{wanted}, as the settings say");
            window.set_current_screen(wanted as i32);
            self.display.on = wanted;
        }
    }

    /// Whether the rain and the snow are drops and flakes of their own
    /// (`falling.rs`): where the picture has them and a graphics card
    /// draws it, a processor being too slow for them (`--particles` has
    /// them all the same, to look at them without a card).
    fn drops_of_their_own(&self, picture: &Picture) -> bool {
        self.args.particles || (picture.falling && !rustine_game::gpu::software(&self.gpu))
    }

    /// The light of this hour, under this weather.
    fn daylight(&self) -> Daylight {
        let climate = self
            .course
            .as_ref()
            .map_or(rustine_world::Climate::Temperate, |course| {
                course.route.climate
            });
        self.clock
            .daylight()
            .weathered(&self.weather.conditions)
            .tinted(climate)
    }

    /// As far as the haze of the place lets one see, or the weather.
    fn haze(&self) -> (f32, f32) {
        let base = if self.course.is_some() {
            ROAD_HAZE_M
        } else {
            HAZE_M
        };
        self.weather.conditions.haze(base)
    }

    /// Saves the frames `--screenshot` asks for, and closes the game once
    /// they are on the disk.
    fn capture(&mut self) {
        // Loading a route is not what a capture waits for.
        let now = (self.seconds - self.loading_s) as f32;
        if let (Some(shots), Some(fps)) = (self.shots.as_mut(), self.fps.as_ref()) {
            // How long the game took to be there: Godot's clock starts
            // with it.
            shots.began(godot::classes::Time::singleton().get_ticks_msec() as f32 / 1000.0);
            let loading = (self.menus.screen == Screen::Loading).then_some(self.loading_s as f32);
            shots.measured(now, loading, || fps.frames());
        }
        let due = self.shots.as_mut().and_then(|shots| shots.due(now));
        if let Some(path) = due {
            let image = self
                .base()
                .get_viewport()
                .and_then(|viewport| viewport.get_texture())
                .and_then(|texture| texture.get_image());
            let saved = match image.and_then(for_a_file) {
                Some(image) => image.save_png(path.to_string_lossy().as_ref()) == Error::OK,
                None => false,
            };
            match (&self.shots, saved) {
                (Some(shots), true) => {
                    shots.saved().fetch_add(1, Ordering::SeqCst);
                }
                _ => warn!("cannot save {}", path.display()),
            }
        }
        if self.shots.as_mut().is_some_and(|shots| shots.finished(now)) {
            self.quit();
        }
    }

    /// A frame of the photo mode, before the world moves on: `--photo`'s
    /// next ask once the route is there; what was asked by the keys, the
    /// mouse and the panel; the arrows held; a picture on its way; a
    /// season on its way. Only while a route is looked over.
    fn photo_frame(&mut self, dt: f32, delta: f32) {
        self.keeping_on();
        // On a route once it is there, or on the track.
        let possible = self.inspection.is_some()
            && self.menus.screen == Screen::Ride
            && !self.menus.ending
            && (self.course.is_some() || self.chosen.is_none());
        if !possible {
            // A picture of the ride on its way, which a phone asked for,
            // goes on: it is no photo mode's.
            if self.ride_shot {
                self.shooting_on();
            } else {
                self.leave_photo();
            }
            self.photo_asks.clear();
            return;
        }
        // `--photo`: the mode three seconds into the ride, then an ask a
        // frame, waiting for a season or a picture on its way.
        if !self.photo_script.is_empty()
            && self.seconds - self.ride_began > 3.0
            && self.reseason.is_none()
            && self.shooting.is_none()
            && self.keeping.is_none()
        {
            if self.photo.is_none() {
                self.enter_photo();
            } else {
                let ask = self.photo_script.remove(0);
                self.photo_asks.push(ask);
            }
        }
        if let Some(view) = &mut self.photo_view {
            let asks = view.take();
            self.photo_asks.extend(asks);
        }
        let asks = std::mem::take(&mut self.photo_asks);
        if !asks.is_empty() {
            // The light again at once: an exposure, an hour.
            self.since_painted = PAINT_EVERY_S;
        }
        for ask in asks {
            let back = match &mut self.photo {
                Some(photo) => photo.ask(ask),
                None => (ask == PhotoAsk::Toggle).then_some(ask),
            };
            if let Some(ask) = back {
                self.shell_ask(ask);
            }
        }
        let keys = Keyboard::singleton();
        if self.turning && !keys.is_mouse_button_pressed(MouseButton::RIGHT) {
            self.turning = false;
        }
        // The arrows held move the camera, unless they move in the words
        // of a report.
        let typing = self.photo_view.as_ref().is_some_and(PhotoView::typing);
        if let Some(photo) = &mut self.photo
            && !typing
        {
            let on = |key: Key| f32::from(u8::from(keys.is_key_pressed(key)));
            let fast = if keys.is_key_pressed(Key::SHIFT) {
                4.0
            } else {
                1.0
            };
            let by = photo.pace() * fast * dt;
            let (right, ahead, up) = (
                on(Key::RIGHT) - on(Key::LEFT),
                on(Key::UP) - on(Key::DOWN),
                on(Key::PAGEUP) - on(Key::PAGEDOWN),
            );
            if right != 0.0 || ahead != 0.0 || up != 0.0 {
                photo.slide(right * by, ahead * by, up * by * 0.5);
            }
        }
        self.shooting_on();
        self.reseason_on(delta);
    }

    /// What the photo mode leaves to the game: in or out of it, the
    /// picture, its folder, the hour, the weather, the season.
    fn shell_ask(&mut self, ask: PhotoAsk) {
        match ask {
            PhotoAsk::Toggle => {
                if self.photo.is_some() {
                    self.leave_photo();
                } else {
                    self.enter_photo();
                }
            }
            PhotoAsk::Take => self.take_photo(None),
            // The report's form: only where the server takes reports.
            PhotoAsk::Report if self.menus.takes_route_reports() => {
                self.photo_report = match self.photo_report {
                    Some(_) => None,
                    None => Some(String::new()),
                };
            }
            PhotoAsk::ReportText(words) if self.menus.takes_route_reports() => {
                self.photo_report = Some(words);
            }
            PhotoAsk::SendReport => self.send_report(),
            PhotoAsk::Folder => {
                let dir = self.photos_dir();
                if let Err(why) = std::fs::create_dir_all(&dir) {
                    warn!("{}: {why}", dir.display());
                }
                open_page(&dir.to_string_lossy());
            }
            PhotoAsk::Hour(hour) => self.clock.hour = hour.rem_euclid(24.0),
            PhotoAsk::Weather(kind) => {
                self.photo_weather = Some(kind);
                self.weather =
                    Weather::starting(Some(kind), weather::fresh_seed(), self.clock.season);
                // Snow lies in winter while it snows: the world again.
                let look = Look {
                    season: self.ride_look.season,
                    snow: self.ride_look.season == Season::Winter && kind == Kind::Snow,
                };
                self.reseason_start(look);
            }
            PhotoAsk::Season(season) => {
                let look = Look {
                    season,
                    snow: season == Season::Winter && self.weather.kind == Kind::Snow,
                };
                self.reseason_start(look);
            }
            _ => {}
        }
    }

    /// Into the photo mode: the ride paused, the camera where it was,
    /// turning round the rider.
    fn enter_photo(&mut self) {
        if self.photo.is_some() {
            return;
        }
        let route = self.course.as_ref().map(|course| course.route.clone());
        if route.is_none() && self.chosen.is_some() {
            return;
        }
        if let Some(look) = &mut self.inspection {
            look.playing = false;
        }
        self.rider_was = (self.session.stand, self.session.lean, self.session.heading);
        let (_, _, pose) = self
            .session
            .pose(route.as_deref(), true, self.world_seconds);
        let pivot = pose.position + Vec3::Y;
        let eye = self
            .eye
            .unwrap_or(pivot - pose.forward * 8.0 + Vec3::Y * 3.0);
        self.photo = Some(Photo::from_view(eye, pivot, FOV_DEG));
        self.photo_weather = Some(self.weather.kind);
        self.photo_note = None;
        // What a report sent before became is not this photo's to say.
        self.photo_report = None;
        if self.menus.feedback.route_report != RouteReport::Sending {
            self.menus.feedback.route_report = RouteReport::Idle;
        }
        let view = PhotoView::new();
        self.base_mut().add_child(&view.layer);
        self.photo_view = Some(view);
        info!("photo mode, at {:.0} m", self.session.road_m());
    }

    /// Out of the photo mode: the game's camera, lens and light again.
    fn leave_photo(&mut self) {
        if self.photo.take().is_none() {
            return;
        }
        if let Some(view) = self.photo_view.take() {
            let mut layer = view.layer;
            layer.queue_free();
        }
        if let Some(shot) = self.shooting.take() {
            let mut viewport = shot.viewport;
            viewport.queue_free();
        }
        if let Some(light) = self.scenery.as_mut().map(|s| &mut s.light) {
            light.unphoto();
        }
        (self.photo_report, self.photo_report_handed) = (None, false);
        (self.session.stand, self.session.lean, self.session.heading) = self.rider_was;
        self.turning = false;
        self.since_painted = PAINT_EVERY_S;
    }

    /// Where the pictures go: `--photos`, else the pictures' folder of
    /// this computer, in one of Rustine's own.
    fn photos_dir(&self) -> PathBuf {
        if let Some(dir) = &self.args.photos {
            return dir.clone();
        }
        let pictures = Os::singleton()
            .get_system_dir(SystemDir::PICTURES)
            .to_string();
        let base = if pictures.is_empty() {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(PathBuf::from)
                .unwrap_or_default()
                .join("Pictures")
        } else {
            PathBuf::from(pictures)
        };
        base.join("Rustine")
    }

    /// What the report's form says, sent: the picture as the camera sees
    /// it, made a few frames later (`shooting_on`), with where it was
    /// seen; or why not.
    fn send_report(&mut self) {
        let Some(words) = self.photo_report.clone() else {
            return;
        };
        if self.shooting.is_some() || !self.menus.takes_route_reports() {
            return;
        }
        if self.menus.feedback.route_report == RouteReport::Sending {
            return;
        }
        let Some(photo) = &self.photo else {
            return;
        };
        let route = self.course.as_ref().map(|course| course.route.clone());
        // Where the camera is, as it is put (`photo_view`).
        let eye = match route.as_deref() {
            Some(route) => photo.eye_over(|x, z| route.grid.height(x, z)),
            None => photo.eye_over(environment::height),
        };
        let name = route.as_ref().map_or_else(
            || i18n::t("routes.velodrome").to_string(),
            |route| route.name.clone(),
        );
        let seen = photo::Seen {
            route: route.as_deref(),
            name: &name,
            road_m: self.session.road_m(),
            eye,
            target: photo.pivot,
            focal_mm: photo.focal_mm,
            hour: self.clock.hour,
            weather: self.weather.kind,
            season: self.clock.season,
        };
        let system = system(&self.gpu, self.args.low || self.config.low_graphics);
        match photo::route_report(&words, &seen, system) {
            Some(report) => {
                info!("photo: a report of the route, at {:.0} m", seen.road_m);
                self.menus.feedback.route_report = RouteReport::Idle;
                self.take_photo(Some(report));
            }
            None => self.photo_note = Some(i18n::t("photo.report_empty").to_string()),
        }
    }

    /// The picture: the world as the camera sees it, rendered apart at
    /// the size asked (larger than the window), at its finest (every
    /// edge smoothed eight times, the finest shadows and details) and
    /// nothing over it; saved a few frames later (`shooting_on`). For a
    /// report (`report`), as large as the window, some 1920 pixels across
    /// at most, and sent with it.
    fn take_photo(&mut self, report: Option<rustine_net::feedback::NewReport>) {
        // One at a time, until it is in its file.
        if self.shooting.is_some() || (report.is_none() && self.keeping.is_some()) {
            return;
        }
        let Some(photo) = &self.photo else {
            return;
        };
        let website = photo.for_website();
        let window_px = self.window_px();
        let (width, height) = match report {
            Some(_) => photo::report_size(window_px),
            None => photo.picture_size(window_px),
        };
        let Some(viewport) = self.rendered_apart(width, height) else {
            return;
        };
        let shot = match report {
            Some(report) => {
                info!("photo: {width} x {height}, for a report");
                self.photo_note = Some(i18n::t("photo.report_sending").to_string());
                Shot::Report(Box::new(report))
            }
            None => {
                let path = self.photo_path();
                info!("photo: {width} x {height}, to {}", path.display());
                self.photo_note = Some(i18n::t("photo.taking").to_string());
                Shot::File(path, website)
            }
        };
        self.shooting = Some(Shooting {
            viewport,
            frames: 6,
            shot,
        });
    }

    /// A picture of the ride as the game draws it, which a phone asked
    /// for (`rustine_game::remote`): the world as the ride's camera sees
    /// it, without the HUD, twice the window, kept with the photo mode's
    /// pictures. Whether it is on its way.
    fn take_ride_photo(&mut self) -> bool {
        if self.shooting.is_some() || self.keeping.is_some() {
            return false;
        }
        let window_px = self.window_px();
        let (width, height) = photo::ride_size(window_px);
        let Some(viewport) = self.rendered_apart(width, height) else {
            return false;
        };
        let path = self.photo_path();
        info!(
            "photo: {width} x {height}, of the ride, to {}",
            path.display()
        );
        self.ride_shot = true;
        self.shooting = Some(Shooting {
            viewport,
            frames: 6,
            shot: Shot::File(path, false),
        });
        true
    }

    /// The window's size, pixels.
    fn window_px(&self) -> (u32, u32) {
        let window = self
            .base()
            .get_window()
            .map_or(Vector2i::new(1600, 900), |window| window.get_size());
        (window.x.max(1) as u32, window.y.max(1) as u32)
    }

    /// Where a picture taken now is kept: the pictures' folder, under the
    /// road's name and the time.
    fn photo_path(&self) -> PathBuf {
        let route = self.course.as_ref().map_or_else(
            || i18n::t("routes.velodrome").to_string(),
            |course| course.route.name.clone(),
        );
        self.photos_dir()
            .join(photo::file_name(&route, rustine_game::clock::now()))
    }

    /// The world as the camera sees it, rendered apart `width` by
    /// `height` at its finest: the viewport it is rendered in, to read a
    /// few frames later (`shooting_on`). None without a world or a camera.
    fn rendered_apart(&mut self, width: u32, height: u32) -> Option<Gd<SubViewport>> {
        let camera = self.scenery.as_ref().map(|s| s.camera.clone())?;
        let world = self
            .base()
            .get_viewport()
            .and_then(|viewport| viewport.find_world_3d())?;
        let window = self
            .base()
            .get_window()
            .map_or(Vector2i::new(1600, 900), |window| window.get_size());
        let mut viewport = SubViewport::new_alloc();
        viewport.set_size(Vector2i::new(width as i32, height as i32));
        viewport.set_world_3d(&world);
        // Smoothed by rendering it larger and bringing it down (eight
        // samples a pixel would leave the lens's blur without the depth it
        // reads), as large as a texture may be.
        let larger = (8192.0 / width.max(height) as f32).clamp(1.0, 2.0);
        viewport.set_scaling_3d_mode(Scaling3DMode::BILINEAR);
        viewport.set_scaling_3d_scale(larger);
        viewport.set_msaa_3d(Msaa::DISABLED);
        viewport.set_screen_space_aa(ScreenSpaceAa::DISABLED);
        viewport.set_use_taa(false);
        viewport.set_mesh_lod_threshold(0.0);
        viewport.set_use_debanding(true);
        viewport.set_update_mode(UpdateMode::ALWAYS);
        let mut lens = Camera3D::new_alloc();
        lens.set_transform(camera.get_global_transform());
        lens.set_fov(camera.get_fov());
        lens.set_near(camera.get_near());
        lens.set_far(camera.get_far());
        // The lens's blur is so many pixels: as many more as the picture
        // has, for the same picture.
        if let Some(light) = self.scenery.as_ref().map(|s| &s.light) {
            let screen = window.y.max(1) as f32
                * self
                    .base()
                    .get_viewport()
                    .map_or(1.0, |viewport| viewport.get_scaling_3d_scale());
            let more = height as f32 * larger / screen;
            let attributes = light.lens();
            let mut copy = attributes.duplicate_resource();
            copy.set_dof_blur_amount((attributes.get_dof_blur_amount() * more).min(1.0));
            lens.set_attributes(&copy);
        }
        viewport.add_child(&lens);
        self.base_mut().add_child(&viewport);
        lens.make_current();
        RenderingServer::singleton().directional_shadow_atlas_set_size(8192, true);
        crate::light::sample_shadows(true);
        Some(viewport)
    }

    /// The picture being written, once it is: said on the photo mode's
    /// panel, or to the phone that asked for one of the ride.
    fn keeping_on(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let Some(keeping) = &self.keeping else {
            return;
        };
        let kept = match keeping.done.try_recv() {
            Ok(kept) => kept,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("its thread stopped".to_string()),
        };
        let Some(Keeping { path, of_ride, .. }) = self.keeping.take() else {
            return;
        };
        let said = match &kept {
            Ok(()) => tr!("photo.saved", path = path.display().to_string()),
            Err(why) => tr!("photo.failed", why = why.clone()),
        };
        info!("photo: {said}");
        if of_ride {
            self.remote.done(if kept.is_ok() {
                RemoteDone::PhotoKept
            } else {
                RemoteDone::PhotoFailed
            });
        } else {
            self.photo_note = Some(said);
        }
    }

    /// A picture on its way: written to its file once rendered.
    fn shooting_on(&mut self) {
        match &mut self.shooting {
            Some(shot) if shot.frames > 0 => {
                shot.frames -= 1;
                return;
            }
            Some(_) => {}
            None => return,
        }
        let Some(shot) = self.shooting.take() else {
            return;
        };
        let mut viewport = shot.viewport;
        let image = viewport
            .get_texture()
            .and_then(|texture| texture.get_image());
        match shot.shot {
            Shot::File(path, website) => {
                // The website's: its 16:9 middle, brought down to its size.
                let image = match image {
                    Some(image) if website => {
                        let (w, h) = (image.get_width(), image.get_height());
                        let (cw, ch) = photo::website_cut((w.max(1) as u32, h.max(1) as u32));
                        let (cw, ch) = (cw as i32, ch as i32);
                        image
                            .get_region(godot::builtin::Rect2i::new(
                                Vector2i::new((w - cw) / 2, (h - ch) / 2),
                                Vector2i::new(cw, ch),
                            ))
                            .map(|mut cut| {
                                cut.resize_ex(photo::WEBSITE.0 as i32, photo::WEBSITE.1 as i32)
                                    .interpolation(godot::classes::image::Interpolation::LANCZOS)
                                    .done();
                                cut
                            })
                    }
                    image => image,
                };
                let of_ride = std::mem::take(&mut self.ride_shot);
                let (tell, done) = std::sync::mpsc::channel();
                let file = path.clone();
                match image.and_then(rgb_of) {
                    Some((size, rgb)) => {
                        std::thread::spawn(move || {
                            let wrote = photo::write_png(&file, size, &rgb);
                            let _ = tell.send(wrote.map_err(|why| why.to_string()));
                        });
                    }
                    None => {
                        let _ = tell.send(Err("no picture".to_string()));
                    }
                }
                self.keeping = Some(Keeping {
                    done,
                    path,
                    of_ride,
                });
            }
            // A JPEG, under what a server takes: the menus send it.
            Shot::Report(report) => {
                let jpeg = image.map(|image| {
                    let at = |quality: f32| image.save_jpg_to_buffer_ex().quality(quality).done();
                    let mut bytes = at(photo::REPORT_QUALITY);
                    if bytes.len() > MAX_PICTURE_BYTES * 9 / 10 {
                        bytes = at(photo::REPORT_QUALITY_LOW);
                    }
                    bytes.to_vec()
                });
                match jpeg {
                    Some(jpeg) if !jpeg.is_empty() && jpeg.len() <= MAX_PICTURE_BYTES => {
                        info!("photo: the report's picture, {} bytes", jpeg.len());
                        self.photo_note = None;
                        self.photo_report_handed = true;
                        self.menus
                            .send_route_report(self.config.token.clone(), *report, jpeg);
                    }
                    _ => {
                        self.photo_note = Some(tr!("photo.report_failed", why = "JPEG"));
                    }
                }
            }
        }
        viewport.queue_free();
        let picture = self.make_picture();
        let fine = picture.fine_shadows;
        crate::light::sample_shadows(picture.even_shadows);
        RenderingServer::singleton()
            .directional_shadow_atlas_set_size(if fine { 4096 } else { 2048 }, true);
    }

    /// The route's world made again in `look` (another season, or snow
    /// that lies or not), behind the one shown; the hour and the weather
    /// of that season at once.
    fn reseason_start(&mut self, look: Look) {
        self.clock.season = look.season;
        self.weather.season = look.season;
        self.since_painted = PAINT_EVERY_S;
        if self.course.is_none() {
            // The velodrome: made again at once, small as it is.
            if let Some(scenery) = &mut self.scenery {
                scenery.velodrome_in(look);
            }
            self.ride_look = look;
            return;
        }
        if look == self.ride_look {
            if let Some(re) = self.reseason.take() {
                re.free();
            }
            return;
        }
        let Some(path) = self.ride_path.clone() else {
            return;
        };
        info!("photo mode: the route again in {look:?}");
        self.reseason = Some(Reseason {
            events: prepare::start(path, look),
            placing: None,
            look,
            share: 0.0,
        });
    }

    /// A frame of the world made again: what the thread said, then a
    /// little of it into Godot; once all of it is in, in place of the one
    /// shown.
    fn reseason_on(&mut self, delta: f32) {
        let Some(re) = &mut self.reseason else {
            return;
        };
        let said: Vec<Event> = re.events.try_iter().collect();
        let mut failed = None;
        for event in said {
            match event {
                Event::Step(step) => re.share = step.from(),
                Event::Ready(ready) => re.placing = Some(Placing::new(*ready)),
                Event::Failed(why) => failed = Some(why),
                Event::Read { .. } => {}
            }
        }
        if let Some(why) = failed {
            warn!("photo mode, another season: {why}");
            self.photo_note = Some(tr!("photo.failed", why = why));
            if let Some(re) = self.reseason.take() {
                re.free();
            }
            return;
        }
        let (Some(material), Some(re)) = (
            self.scenery.as_ref().map(|s| &s.materials),
            &mut self.reseason,
        ) else {
            return;
        };
        let Some(placing) = &mut re.placing else {
            return;
        };
        let until = Instant::now()
            + Duration::from_secs_f32((delta * 0.3).clamp(0.0, 0.03)).max(WARM_UP_FRAME);
        if !placing.step(material, until) {
            re.share = Step::Placing.from() + (1.0 - Step::Placing.from()) * placing.share();
            return;
        }
        let Some(Reseason {
            placing: Some(placing),
            look,
            ..
        }) = self.reseason.take()
        else {
            return;
        };
        let (Some(material), Some(models)) = (
            self.scenery.as_ref().map(|s| &s.materials),
            self.scenery.as_ref().map(|s| &s.models),
        ) else {
            return;
        };
        let course = placing.finish(material, models);
        self.base_mut().add_child(&course.root);
        if let Some(old) = self.course.replace(course) {
            old.free();
        }
        self.ride_look = look;
        self.photo_note = None;
        self.since_painted = PAINT_EVERY_S;
        info!("photo mode: the route in {look:?}");
    }

    /// The photo mode's panel, as the photo and the scene are.
    fn show_photo(&mut self) {
        let window = self
            .base()
            .get_window()
            .map_or(Vector2i::new(1600, 900), |window| window.get_size());
        // A report handed to the menus: once sent, its form closes; what
        // became of it is said.
        let report = self.menus.feedback.route_report.clone();
        if self.photo_report_handed && report != RouteReport::Sending {
            self.photo_report_handed = false;
            if report == RouteReport::Sent {
                self.photo_report = None;
            }
        }
        let note = match (&self.reseason, &report) {
            (Some(re), _) => Some(tr!(
                "photo.preparing",
                pct = format!("{:.0}", re.share * 100.0)
            )),
            (None, RouteReport::Sending) => Some(i18n::t("photo.report_sending").to_string()),
            (None, RouteReport::Sent) => Some(i18n::t("photo.report_sent").to_string()),
            (None, RouteReport::Failed(why)) => Some(tr!("photo.report_failed", why = why.clone())),
            (None, RouteReport::Idle) => self.photo_note.clone(),
        };
        let can_report = self.menus.takes_route_reports() && self.config.token.is_some();
        let place = if can_report && self.photo_report.is_some() {
            self.report_place()
        } else {
            String::new()
        };
        let scene = Scene {
            hour: self.clock.hour,
            weather: self.weather.kind,
            season: self.clock.season,
            window: (window.x.max(1) as u32, window.y.max(1) as u32),
            note,
            can_report,
            report: self.photo_report.clone(),
            place,
            sending: report == RouteReport::Sending || self.shooting.is_some(),
        };
        if let (Some(photo), Some(view)) = (&self.photo, &mut self.photo_view) {
            view.show(photo, &scene);
        }
    }

    /// Where a report would say it was seen, in the player's words: how
    /// far along the route, and where on Earth.
    fn report_place(&self) -> String {
        let route = self.course.as_ref().map(|course| &course.route);
        let road_m = self.session.road_m();
        let road_m = match route {
            Some(route) if route.closed && route.length > 0.0 => {
                road_m.rem_euclid(f64::from(route.length))
            }
            _ => road_m,
        };
        let km = i18n::number(road_m / 1000.0, 2);
        match route.and_then(|route| route.position(road_m)) {
            Some((lat, lon)) => tr!(
                "photo.report_place_geo",
                km = km,
                lat = i18n::number(lat, 5),
                lon = i18n::number(lon, 5)
            ),
            None => tr!("photo.report_place", km = km),
        }
    }

    fn quit(&mut self) {
        self.base().get_tree().quit();
    }

    /// Tells the server what the game is let, as far as the player lets
    /// it: nothing otherwise.
    fn tell(&mut self) {
        let consent = self.menus.consent();
        if !consent.any() || self.config.token.is_none() {
            return;
        }
        let fresh = self.config.computer.is_none();
        let computer = telemetry::computer(&mut self.config);
        if fresh {
            let _ = self.config.save();
        }
        let system = consent.system.then(|| computer_system(&self.gpu));
        if let Some(report) =
            self.telemetry
                .report(consent, &computer, system, &self.devices, &self.config)
        {
            self.menus.tell(self.config.token.clone(), report);
        }
    }

    /// The system's own window to choose a GPX file (Godot's, where the
    /// system has none): the file chosen is proposed for a route.
    /// The system's own window to choose a picture for the profile.
    fn choose_picture(&mut self) {
        let Some(view) = &self.view else {
            return;
        };
        let mut dialog = FileDialog::new_alloc();
        dialog.set_file_mode(FileMode::OPEN_FILE);
        dialog.set_access(Access::FILESYSTEM);
        dialog.set_use_native_dialog(true);
        dialog.set_title(i18n::t("profile.choose_title"));
        dialog
            .add_filter_ex("*.png, *.jpg, *.jpeg")
            .description(i18n::t("profile.filter"))
            .done();
        let pictures = Os::singleton().get_system_dir(SystemDir::PICTURES);
        if !pictures.is_empty() {
            dialog.set_current_dir(&pictures);
        }
        let actions = view.actions.clone();
        let mut chosen = dialog.clone();
        dialog
            .signals()
            .file_selected()
            .connect(move |path: GString| {
                actions
                    .borrow_mut()
                    .push(Action::AvatarFile(chosen_file(&path)));
                chosen.queue_free();
            });
        let mut left = dialog.clone();
        dialog
            .signals()
            .canceled()
            .connect(move || left.queue_free());
        self.base_mut().add_child(&dialog);
        dialog.popup_file_dialog();
    }

    /// Where to save the vault's recovery key: the system's own window,
    /// in the documents.
    fn save_recovery(&mut self) {
        let Some(view) = &self.view else {
            return;
        };
        let mut dialog = FileDialog::new_alloc();
        dialog.set_file_mode(FileMode::SAVE_FILE);
        dialog.set_access(Access::FILESYSTEM);
        dialog.set_use_native_dialog(true);
        dialog.set_title(i18n::t("vault.key_save"));
        dialog.set_current_file(i18n::t("vault.file_name"));
        dialog
            .add_filter_ex("*.txt")
            .description(i18n::t("vault.filter"))
            .done();
        let documents = Os::singleton().get_system_dir(SystemDir::DOCUMENTS);
        if !documents.is_empty() {
            dialog.set_current_dir(&documents);
        }
        let actions = view.actions.clone();
        let mut chosen = dialog.clone();
        dialog
            .signals()
            .file_selected()
            .connect(move |path: GString| {
                actions
                    .borrow_mut()
                    .push(Action::SaveRecovery(PathBuf::from(path.to_string())));
                chosen.queue_free();
            });
        let mut left = dialog.clone();
        dialog
            .signals()
            .canceled()
            .connect(move || left.queue_free());
        self.base_mut().add_child(&dialog);
        dialog.popup_file_dialog();
    }

    /// A `.zwo` file to take among the player's own sessions: the system's
    /// own window, in the downloads.
    fn choose_zwo(&mut self) {
        let Some(view) = &self.view else {
            return;
        };
        let mut dialog = FileDialog::new_alloc();
        dialog.set_file_mode(FileMode::OPEN_FILE);
        dialog.set_access(Access::FILESYSTEM);
        dialog.set_use_native_dialog(true);
        dialog.set_title(i18n::t("training.import_title"));
        dialog
            .add_filter_ex("*.zwo")
            .description(i18n::t("training.import_filter"))
            .done();
        let downloads = Os::singleton().get_system_dir(SystemDir::DOWNLOADS);
        if !downloads.is_empty() {
            dialog.set_current_dir(&downloads);
        }
        let actions = view.actions.clone();
        let mut chosen = dialog.clone();
        dialog
            .signals()
            .file_selected()
            .connect(move |path: GString| {
                actions
                    .borrow_mut()
                    .push(Action::ZwoFile(chosen_file(&path)));
                chosen.queue_free();
            });
        let mut left = dialog.clone();
        dialog
            .signals()
            .canceled()
            .connect(move || left.queue_free());
        self.base_mut().add_child(&dialog);
        dialog.popup_file_dialog();
    }

    fn choose_track(&mut self) {
        let Some(view) = &self.view else {
            return;
        };
        let mut dialog = FileDialog::new_alloc();
        dialog.set_file_mode(FileMode::OPEN_FILE);
        dialog.set_access(Access::FILESYSTEM);
        dialog.set_use_native_dialog(true);
        dialog.set_title(i18n::t("proposal.choose"));
        dialog
            .add_filter_ex("*.gpx")
            .description(i18n::t("proposal.filter"))
            .done();
        // Where tracks downloaded from a site are.
        let downloads = Os::singleton().get_system_dir(SystemDir::DOWNLOADS);
        if !downloads.is_empty() {
            dialog.set_current_dir(&downloads);
        }
        let actions = view.actions.clone();
        let mut chosen = dialog.clone();
        dialog
            .signals()
            .file_selected()
            .connect(move |path: GString| {
                actions
                    .borrow_mut()
                    .push(Action::ProposeFile(chosen_file(&path)));
                chosen.queue_free();
            });
        let mut left = dialog.clone();
        dialog
            .signals()
            .canceled()
            .connect(move || left.queue_free());
        self.base_mut().add_child(&dialog);
        dialog.popup_file_dialog();
    }
}

/// A picture chosen for the rider's profile, as the server takes it: a
/// square from its middle, `AVATAR_PX` across, a PNG (whatever the photo
/// said of itself, where it was taken, stays here).
fn avatar_png(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use godot::builtin::{PackedByteArray, Rect2i, Vector2i};
    use godot::classes::Image;
    use godot::classes::image::{Format, Interpolation};
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() > 64 << 20 {
        return Err("too large a file".to_string());
    }
    let buffer = PackedByteArray::from(bytes.as_slice());
    let mut image = Image::new_gd();
    let read = if bytes.starts_with(b"\x89PNG") {
        image.load_png_from_buffer(&buffer)
    } else {
        image.load_jpg_from_buffer(&buffer)
    };
    if read != godot::global::Error::OK {
        return Err(format!("not a picture ({read:?})"));
    }
    let (width, height) = (image.get_width(), image.get_height());
    let side = width.min(height);
    if side < 32 {
        return Err("too small a picture".to_string());
    }
    let mut square = image
        .get_region(Rect2i::new(
            Vector2i::new((width - side) / 2, (height - side) / 2),
            Vector2i::new(side, side),
        ))
        .ok_or("no square in it")?;
    let px = rustine_net::api::AVATAR_PX as i32;
    if side > px {
        square
            .resize_ex(px, px)
            .interpolation(Interpolation::LANCZOS)
            .done();
    }
    square.convert(Format::RGB8);
    let png = square.save_png_to_buffer();
    Ok(png.to_vec())
}

/// Events as if from the keys and the mouse (none: a wait), each with the
/// frames to wait after it.
type Presses = Vec<(Option<Gd<InputEvent>>, u32)>;

/// The events `--press` says (`Args::press`).
fn pressed(text: &str) -> Result<Presses, String> {
    // Over the picture, right of the photo mode's panel.
    let at = Vector2::new(1200.0, 450.0);
    let key = |code: Key, down: bool| {
        let mut event = InputEventKey::new_gd();
        event.set_keycode(code);
        event.set_physical_keycode(code);
        event.set_pressed(down);
        event.upcast::<InputEvent>()
    };
    let button = |index: MouseButton, down: bool, ctrl: bool| {
        let mut event = InputEventMouseButton::new_gd();
        event.set_button_index(index);
        event.set_pressed(down);
        event.set_ctrl_pressed(ctrl);
        event.set_position(at);
        event.set_global_position(at);
        event.upcast::<InputEvent>()
    };
    let mut events = Vec::new();
    for token in text
        .split(',')
        .map(str::trim)
        .filter(|token| !token.is_empty())
    {
        if let Some(drag) = token.strip_prefix("drag:") {
            let (across, down) = drag
                .split_once(':')
                .and_then(|(a, d)| Some((a.parse::<f32>().ok()?, d.parse::<f32>().ok()?)))
                .ok_or_else(|| format!("drag:across:down: {token}"))?;
            events.push((Some(button(MouseButton::RIGHT, true, false)), 1));
            let mut motion = InputEventMouseMotion::new_gd();
            motion.set_relative(Vector2::new(across, down));
            motion.set_position(at + Vector2::new(across, down));
            motion.set_global_position(at + Vector2::new(across, down));
            motion.set_button_mask(MouseButtonMask::RIGHT);
            events.push((Some(motion.upcast()), 1));
            events.push((Some(button(MouseButton::RIGHT, false, false)), 6));
            continue;
        }
        if let Some(frames) = token.strip_prefix("wait*") {
            let frames: u32 = frames.parse().map_err(|_| format!("wait*N: {token}"))?;
            events.push((None, frames));
            continue;
        }
        let (wheel, ctrl) = if let Some(rest) = token.strip_prefix("ctrlwheel") {
            (Some(rest), true)
        } else {
            (token.strip_prefix("wheel"), false)
        };
        if let Some(rest) = wheel {
            let notches: i32 = rest.parse().map_err(|_| format!("wheel+N: {token}"))?;
            let index = if notches > 0 {
                MouseButton::WHEEL_UP
            } else {
                MouseButton::WHEEL_DOWN
            };
            for _ in 0..notches.abs() {
                events.push((Some(button(index, true, ctrl)), 1));
                events.push((Some(button(index, false, ctrl)), 1));
            }
            continue;
        }
        let (name, held) = match token.split_once('*') {
            Some((name, held)) => (
                name,
                held.parse::<u32>().map_err(|_| format!("key*N: {token}"))?,
            ),
            None => (token, 1),
        };
        let code = match name {
            "enter" => Key::ENTER,
            "escape" => Key::ESCAPE,
            "tab" => Key::TAB,
            "space" => Key::SPACE,
            "left" => Key::LEFT,
            "right" => Key::RIGHT,
            "up" => Key::UP,
            "down" => Key::DOWN,
            "pageup" => Key::PAGEUP,
            "pagedown" => Key::PAGEDOWN,
            "[" => Key::BRACKETLEFT,
            "]" => Key::BRACKETRIGHT,
            "p" => Key::P,
            "h" => Key::H,
            "g" => Key::G,
            "c" => Key::C,
            "f" => Key::F,
            "r" => Key::R,
            _ => return Err(format!("no such key: {name}")),
        };
        events.push((Some(key(code, true)), held));
        events.push((Some(key(code, false)), 6));
    }
    Ok(events)
}

/// What the computer is, for what the game may tell (`telemetry.rs`).
fn computer_system(gpu: &str) -> System {
    let os = Os::singleton();
    let rendering = RenderingServer::singleton();
    let display = godot::classes::DisplayServer::singleton();
    let ram_mb = os
        .get_memory_info()
        .get(&"physical".to_variant())
        .and_then(|bytes| bytes.try_to::<i64>().ok())
        .map_or(0, |bytes| (bytes.max(0) as u64) >> 20);
    let screen = display.window_get_current_screen();
    let size = display.screen_get_size_ex().screen(screen).done();
    let hz = display.screen_get_refresh_rate_ex().screen(screen).done();
    let driver: Vec<String> = os
        .get_video_adapter_driver_info()
        .to_vec()
        .iter()
        .map(ToString::to_string)
        .collect();
    let os_version = format!("{} {}", os.get_distribution_name(), os.get_version());
    System {
        os: os.get_name().to_string(),
        os_version: os_version.trim().to_string(),
        cpu: os.get_processor_name().to_string(),
        threads: os.get_processor_count().max(0) as u32,
        ram_mb,
        gpu: gpu.to_string(),
        gpu_vendor: rendering.get_video_adapter_vendor().to_string(),
        graphics_api: format!(
            "{} {} · {} · {}",
            rendering.get_current_rendering_driver_name(),
            rendering.get_video_adapter_api_version(),
            rendering.get_current_rendering_method(),
            driver.join(" ")
        ),
        screen: format!("{}×{} @ {hz:.0} Hz", size.x, size.y),
        fps: None,
        bluetooth: None,
    }
}

/// What the game runs on, for a report: the system and its version, the
/// graphics card, the full picture or the light mode.
fn system(gpu: &str, low: bool) -> String {
    let os = Os::singleton();
    let mode = if low { "light mode" } else { "full picture" };
    format!("{} {} · {gpu} · {mode}", os.get_name(), os.get_version())
}

/// A picture read from the window, as a file holds one. Where the window
/// keeps its picture as the light is (for a screen in its high dynamic
/// range), it is read in floating numbers, linear: made eight bits along
/// sRGB's curve (`screenshot::srgb8`). Else as it is.
fn for_a_file(mut image: Gd<godot::classes::Image>) -> Option<Gd<godot::classes::Image>> {
    use godot::classes::Image;
    use godot::classes::image::Format;
    if !matches!(
        image.get_format(),
        Format::RGBH | Format::RGBAH | Format::RGBF | Format::RGBAF
    ) {
        return Some(image);
    }
    image.convert(Format::RGBAF);
    let data = image.get_data();
    let (numbers, _) = data.as_slice().as_chunks::<4>();
    let light: Vec<f32> = numbers
        .iter()
        .map(|number| f32::from_le_bytes(*number))
        .collect();
    let bytes =
        godot::builtin::PackedByteArray::from(rustine_game::screenshot::srgb8(&light).as_slice());
    Image::create_from_data(
        image.get_width(),
        image.get_height(),
        false,
        Format::RGBA8,
        &bytes,
    )
}

/// Opens a page or a folder with what the system opens it with, once the
/// frame's step is over: on Windows the system delivers the window's
/// messages while it opens, and a message that reached the game in the
/// middle of one of its steps was a panic (`already bound`).
fn open_page(url: &str) {
    let url = url.to_string();
    Os::singleton().run_deferred_gd(move |mut os| {
        if os.shell_open(&url) != Error::OK {
            // Never its fragment nor its query: a token may be there, or
            // where a route goes.
            warn!(
                "cannot open {}",
                url.split(['#', '?']).next().unwrap_or_default()
            );
        }
    });
}

impl RustineGame {
    /// Android: the version downloaded and checked goes to the system,
    /// which asks the player and installs it over this game; what it
    /// says of it, the updater hears.
    #[cfg(target_os = "android")]
    fn hand_over_update(&mut self) {
        use crate::android::Handing;
        if let Some(file) = self.updater.to_hand_over() {
            match crate::android::hand_over_update(&file) {
                Ok(()) => {}
                Err(Handing::Sources) => self.updater.not_handed(true, "sources"),
                Err(Handing::Failed(why)) => {
                    warn!("android: the update was not handed over ({why})");
                    self.updater.not_handed(false, &why);
                }
            }
        }
        if matches!(self.updater.stage, Stage::Ready(_))
            && let Some(said) = crate::android::update_said()
        {
            self.updater.system_said(&said);
        }
    }
}

/// A picture's size and its bytes, red, green and blue: what a thread may
/// take, which a picture of Godot's is not.
fn rgb_of(mut image: Gd<godot::classes::Image>) -> Option<((u32, u32), Vec<u8>)> {
    image.convert(godot::classes::image::Format::RGB8);
    let size = (image.get_width() as u32, image.get_height() as u32);
    let rgb = image.get_data().to_vec();
    (!rgb.is_empty() && rgb.len() == size.0 as usize * size.1 as usize * 3).then_some((size, rgb))
}

/// The file the system's window chose: on Android, where it is a
/// document's address ("content://…") that only the system opens, a copy
/// of it among the game's own files; a file to write there stays its
/// address (`write_chosen`).
fn chosen_file(path: &GString) -> PathBuf {
    let path = path.to_string();
    #[cfg(target_os = "android")]
    if path.starts_with("content://") {
        match crate::android::copy_chosen(&path) {
            Ok(copy) => return copy,
            Err(why) => warn!("a document chosen does not open: {why}"),
        }
    }
    PathBuf::from(path)
}

/// Writes `text` where the system's window said: a file, or on Android a
/// document's address.
fn write_chosen(path: &std::path::Path, text: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    if let Some(uri) = path.to_str().filter(|p| p.starts_with("content://")) {
        return crate::android::write_chosen(uri, text);
    }
    std::fs::write(path, text.as_bytes()).map_err(|e| e.to_string())
}

/// A ride's file written (`for_garmin`: for Garmin Connect's import page):
/// shown in its folder; on Android, whose game's files are its own, handed
/// to the tablet's downloads.
fn keep_file(m: &mut Menus, file: &std::path::Path, for_garmin: bool) {
    #[cfg(target_os = "android")]
    m.ride_handed(file, crate::android::to_downloads(file), for_garmin);
    #[cfg(not(target_os = "android"))]
    {
        let _ = (m, for_garmin);
        logfile::point_at(file);
    }
}

/// Whether this is an exported game, whose executable is the game's
/// (not Godot's own, running the project: what the computer would start
/// is then not the game).
fn exported() -> bool {
    Os::singleton().has_feature("template")
}

/// The newer version the updater knows of, offered or put off.
fn offered(stage: &Stage) -> Option<&rustine_game::update::Offer> {
    match stage {
        Stage::Available(offer) | Stage::Offered(offer) => Some(offer),
        _ => None,
    }
}

/// What the game was told: what follows `--`, and what Godot left of the
/// rest (the installer's light-mode shortcut says `rustine.exe --low`). Godot's
/// own words are not the game's, and are let be.
pub(crate) fn command_line() -> Args {
    let os = Os::singleton();
    let mut words = vec!["rustine".to_string()];
    for said in [os.get_cmdline_args(), os.get_cmdline_user_args()] {
        words.extend(said.as_slice().iter().map(|word| word.to_string()));
    }
    debug!("command line: {words:?}");
    let read = Args::command()
        .ignore_errors(true)
        .try_get_matches_from(&words)
        .and_then(|matches| Args::from_arg_matches(&matches));
    match read {
        Ok(args) => args,
        Err(e) => {
            warn!("command line {words:?}: {e}");
            Args::parse_from(["rustine"])
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// Every file of the shell whose threads keep something of Godot has
    /// it let go when the game leaves the tree: else Windows unloads the
    /// library after Godot has stopped, and the game panics as it closes.
    /// And when the world is let go: else what it drew stays.
    #[test]
    fn kept_by_threads_is_let_go_at_exit() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let game = std::fs::read_to_string(src.join("game.rs")).unwrap();
        let body = |name: &str| {
            let start = game.find(&format!("fn {name}(")).unwrap();
            game[start..start + game[start..].find("\n    }\n").unwrap()].to_string()
        };
        let (exit_tree, free_world) = (body("exit_tree"), body("free_world"));
        let mut files = vec![src.clone()];
        let mut checked = 0;
        while let Some(path) = files.pop() {
            if path.is_dir() {
                files.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let Some(at) = text.find("\nthread_local! {") else {
                continue;
            };
            let block = &text[at..at + text[at..].find("\n}").unwrap()];
            if !block.contains("Gd<") {
                continue;
            }
            let module = path
                .strip_prefix(&src)
                .unwrap()
                .with_extension("")
                .to_string_lossy()
                .replace(['/', '\\'], "::");
            let call = format!("crate::{module}::forget();");
            assert!(exit_tree.contains(&call), "exit_tree must call {call}");
            assert!(free_world.contains(&call), "free_world must call {call}");
            checked += 1;
        }
        assert!(checked >= 3, "{checked} files keep textures");
    }
}
