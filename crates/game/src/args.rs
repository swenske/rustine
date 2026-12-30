//! What the game is told on its command line.

use std::path::PathBuf;

use clap::Parser;

use crate::config::{SeasonChoice, WeatherChoice};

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
    /// In demo mode, a heart beating this fast where no strap says
    /// otherwise: to see its zone on the HUD.
    #[arg(long, hide = true)]
    pub demo_heart: Option<u16>,
    /// With --demo: the FTP test (the whole of it), as if this many
    /// seconds of it had gone by (`--fitness-test-at`).
    #[arg(long, hide = true)]
    pub fitness_test: bool,
    #[arg(long, hide = true, default_value_t = 0.0)]
    pub fitness_test_at: f64,
    /// With --demo: a session of the catalogue, by its key (`seiler_4x8`),
    /// as if this many seconds of it had gone by (`--session-at`).
    #[arg(long, hide = true)]
    pub session: Option<String>,
    #[arg(long, hide = true, default_value_t = 0)]
    pub session_at: u32,
    /// With --session: on the road made for it (`session_road.rs`), in
    /// the land `--session-land` says (mountains, desert, volcano, city).
    #[arg(long, hide = true)]
    pub session_road: bool,
    #[arg(long, hide = true, value_parser = land_of, default_value = "mountains")]
    pub session_land: rustine_world::corridor::Landscape,
    /// The FTP and the highest heart rate the HUD's zones are made of in
    /// this run, as `WATTS,BPM`, whatever the account says.
    #[arg(long, hide = true, value_parser = zones_of)]
    pub zones: Option<crate::zones::Zones>,
    /// Simulate power even with a trainer connected, e.g. to try the
    /// controllers without pedalling.
    #[arg(long)]
    pub simulate_power: bool,
    /// Do not use Bluetooth.
    #[arg(long)]
    pub no_bluetooth: bool,
    /// Start in the notification area, as the computer starts the game
    /// (`autostart.rs`), where the game has an icon there.
    #[arg(long)]
    pub tray: bool,
    /// Bluetooth adapter to use, by index.
    #[arg(long, default_value_t = 0)]
    pub adapter: usize,
    /// Save a screenshot to this file, then quit.
    #[arg(long)]
    pub screenshot: Option<PathBuf>,
    /// Seconds to wait before the screenshot.
    #[arg(long, default_value_t = 8.0)]
    pub screenshot_after: f32,
    /// With --screenshot: what the frames before it took (as its log
    /// says) is added to this file too, a line a run, with the graphics
    /// card, the picture and the options: several runs told apart once
    /// they are all over, when the log has only the last two.
    #[arg(long, hide = true)]
    pub measure: Option<PathBuf>,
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
    /// With --demo and --route: this many laps of the velodrome first,
    /// while the route gets ready.
    #[arg(long, hide = true)]
    pub warm_up: Option<u32>,
    /// With --demo and --route: look the route over rather than ride it
    /// (and in a debug build, with `--preview ride` and `--route`, on a
    /// server: the photo mode reports to it).
    #[arg(long, hide = true)]
    pub inspect: bool,
    /// With --demo and --route: these pacers ride along, their power a
    /// kilo in tenths of a watt (`25,30`), whatever the settings say.
    #[arg(long, hide = true, value_delimiter = ',')]
    pub pacers: Option<Vec<u8>>,
    /// With --demo and --route: a ghost made up, riding a lap of the route
    /// in this many seconds at a steady speed.
    #[arg(long, hide = true)]
    pub ghost_s: Option<u32>,
    /// With --demo and --route: this name painted before the top of every
    /// climb, as if it were the fastest up each.
    #[arg(long, hide = true)]
    pub painted: Option<String>,
    /// Moves made as if with the Ride's buttons, one every 0.8 s from the
    /// fifth second on (`up`, `down`, `left`, `right`, `a`, `b`, `prev`,
    /// `next`): the menus driven from the bike, without one.
    #[arg(long, hide = true, value_delimiter = ',', value_parser = crate::nav::parse_move)]
    pub moves: Vec<crate::nav::Move>,
    /// The season of this run, the same way.
    #[arg(long, hide = true, value_enum)]
    pub season: Option<SeasonChoice>,
    /// Look at the ride from high above: to see the country a route
    /// crosses.
    #[arg(long, hide = true)]
    pub high: bool,
    /// Look at the ride from beside the road, low on the ground: to see a
    /// bridge from the bank.
    #[arg(long, hide = true)]
    pub aside: bool,
    /// A rain of this run is a storm: to see its lightning.
    #[arg(long, hide = true)]
    pub storm: bool,
    /// Look down at the road from just above the rider: to see how the
    /// other ways meet it.
    #[arg(long, hide = true)]
    pub above: bool,
    /// Look from a point at another, as a player's report says where its
    /// picture was taken (`eye`, then `target`): X,Y,Z,X,Y,Z. The rider
    /// goes on along the road (`--at`).
    #[arg(
        long,
        hide = true,
        value_delimiter = ',',
        num_args = 6,
        allow_negative_numbers = true
    )]
    pub look: Vec<f32>,
    /// On the velodrome, look at the ride from the stand, at the big
    /// screen across the track: to see what it shows.
    #[arg(long, hide = true)]
    pub stand: bool,
    /// The world alone, without the HUD: pictures of the game, for the
    /// website.
    #[arg(long, hide = true)]
    pub clean: bool,
    /// Nothing lives nor drives (no people, animals, birds, boats nor
    /// cars): against a run with them, what they cost a frame.
    #[arg(long, hide = true)]
    pub still_life: bool,
    /// The rider drinks from the bottle as soon as the ride lets them (at
    /// an easy pace), rather than once some work is done: how a drink
    /// looks, captured.
    #[arg(long, hide = true)]
    pub drink: bool,
    /// The window's picture is kept as the light is up to the screen
    /// (the HUD and the menus mixed over the world as light mixes), and
    /// the screen is asked for its high dynamic range, whatever the
    /// settings say; the log says what the screen answers. To look at
    /// what HDR changes without a screen that shows it: a capture is then
    /// the picture an ordinary screen gets. On Windows the screen's own
    /// answer needs Godot's `--rendering-driver d3d12`.
    #[arg(long, hide = true)]
    pub hdr: bool,
    /// Nothing casts a shadow: against a run with them, what the sun's
    /// and the moon's shadows cost a frame.
    #[arg(long, hide = true)]
    pub no_shadows: bool,
    /// The rain and the snow as drops and flakes of their own even where
    /// a processor draws the picture, or in the light mode: to look at
    /// them without a graphics card.
    #[arg(long, hide = true)]
    pub particles: bool,
    /// No wind: nothing sways, whatever the weather and the settings. A
    /// series of frames then shows what flickers, not what the wind
    /// moves.
    #[arg(long, hide = true)]
    pub calm: bool,
    /// With --inspect: the photo mode, and what is asked of it once the
    /// route is there (`photo::script`).
    #[arg(long, hide = true)]
    pub photo: Option<String>,
    /// Where the photo mode's pictures go, rather than the pictures'
    /// folder.
    #[arg(long, hide = true)]
    pub photos: Option<PathBuf>,
    /// Keys and the mouse, as if pressed and moved, four seconds into a
    /// ride (on a route, or the velodrome), one after the other (`,`
    /// between), on whatever screen follows: a key's name (`p`, `h`,
    /// `enter`, `escape`, `tab`, `left`, `pageup`, `[`…), held so many frames
    /// with `*N`; `wait*N` nothing for N frames; `wheel+N` or `wheel-N`
    /// notches (`ctrlwheel` with Ctrl); `drag:across:down` with the right
    /// button: the photo mode, or the end of a ride, tried as a person
    /// would.
    #[arg(long, hide = true)]
    pub press: Option<String>,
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
    /// settings, without an account; `video-screens` on a computer made
    /// up with two screens, `video-hdr` one of which shows its high
    /// dynamic range), `trainer` (the trainer's, the same)
    /// or `settings-video` (`settings-hud`, the HUD's page,
    /// `settings-general` the window's and the start's, under the
    /// bar of an account); `ride` starts a ride as
    /// soon as the menu is reached, `join` goes to ride beside the first
    /// of those followed who rides, `meetup` to the first ride with
    /// friends it is time for, `latest` opens the latest ride,
    /// `connections` the account's settings, `ride-done` what a ride
    /// came to. Development builds only.
    #[cfg(debug_assertions)]
    #[arg(long, hide = true)]
    pub preview: Option<String>,
    /// The picture shows how far each pixel has moved since the frame
    /// before, as what smooths the picture over the frames is told
    /// (Godot's motion vectors): to see whether what sways in the wind is
    /// followed. Development builds only.
    #[cfg(debug_assertions)]
    #[arg(long, hide = true)]
    pub motion_vectors: bool,
    /// The world let go and made again this many times, three seconds
    /// apart, the log saying each time how many nodes, objects and how
    /// much video memory the game holds: what one leaves behind adds up.
    /// Development builds only.
    #[cfg(debug_assertions)]
    #[arg(long, hide = true)]
    pub rebuild_world: Option<u32>,
    /// The game put away in the notification area this many seconds
    /// after it started, as the window's cross on the Accueil does, and
    /// brought back as many seconds later, as its icon does: the devices
    /// let go and looked for again, the window gone and back, where no
    /// icon is there to click. Development builds only.
    #[cfg(debug_assertions)]
    #[arg(long, hide = true)]
    pub away: Option<f64>,
}

/// `WATTS,BPM`, either empty: an FTP and a highest heart rate.
/// A land as `--session-land` says it.
fn land_of(text: &str) -> Result<rustine_world::corridor::Landscape, String> {
    rustine_world::corridor::Landscape::ALL
        .into_iter()
        .find(|land| land.tag() == text)
        .ok_or_else(|| format!("{text}: mountains, desert, volcano or city"))
}

fn zones_of(text: &str) -> Result<crate::zones::Zones, String> {
    let (ftp, heart) = text
        .split_once(',')
        .ok_or_else(|| "WATTS,BPM, as 250,185".to_string())?;
    let number = |part: &str| -> Result<Option<u16>, String> {
        let part = part.trim();
        if part.is_empty() {
            Ok(None)
        } else {
            part.parse()
                .map(Some)
                .map_err(|_| format!("not a number: {part}"))
        }
    };
    Ok(crate::zones::Zones {
        ftp_w: number(ftp)?,
        max_heart_bpm: number(heart)?,
    })
}
