//! The velodrome's big screens, as a stadium's: opposite the stand, behind
//! the wall of the back straight, and behind the middle of each bend,
//! higher, over its banked wall (`screens`), walls of lights in colour,
//! [`WIDE`] by [`HIGH`] of them, all showing the same, written in the lap
//! counter's letters
//! (`lap_board::glyph`). In a ride it shows in turn the lap going on and
//! the last three, the ride's best lap, the track's best times over 90
//! days and since the beginning with their riders' names and flags (the
//! server's board of `rustine_net::ride::track_room`; a name too long for
//! its room slides there and back), and what a camera
//! sees of the rider, from above, beside and in front; for a while after
//! each lap, the laps. In the menus, the track's name and the hour, and
//! the times. A game shell lights the lights as a [`Frame`] says, puts the
//! flags where it says, and films the rider from where [`Page::Live`]
//! says, under the frame's words.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Quat, Vec3};
use rustine_net::routes::{BOARD_SIZE, Board, Time};
use rustine_net::social::Rider;

use crate::camera::View;
use crate::geometry::{FlatMesh, rgb};
use crate::i18n::{self, t};
use crate::lap_board::{glyph, plain};
use crate::tr;
use crate::velodrome::{BANK_BEND_DEG, BANK_STRAIGHT_DEG, LAP_M, RADIUS_M, WIDTH_M, straight_m};

/// The lights, across and up.
pub const WIDE: usize = 144;
pub const HIGH: usize = 72;
/// A flag's lights, across and up (the flags are 4 by 3).
pub const FLAG_WIDE: usize = 8;
pub const FLAG_HIGH: usize = 6;
/// The lights' size, metres, and how high their bottom is over the
/// ground: over the wall, seen from the stand; behind a bend, over its
/// wall, which its banking carries up (5.8 m round its middle).
pub const WIDE_M: f32 = 12.0;
pub const HIGH_M: f32 = 6.0;
pub const BOTTOM_M: f32 = 3.4;
const BEND_BOTTOM_M: f32 = 6.6;
/// How far behind the back straight's wall the screen stands, metres:
/// short of where people walk round the track (`life::PROMENADE_M`).
const BEHIND_WALL_M: f32 = 3.0;
/// The box round the lights: how much wider, and how deep.
const RIM_M: f32 = 0.3;
const DEPTH_M: f32 = 0.6;
/// The banner over it, in Rustine's colours: how high.
const BANNER_M: f32 = 0.9;

/// Where a screen stands: the ground under its middle, the angle it is
/// turned by (its face, which looks to +z unturned, towards the track),
/// and how high its lights' bottom is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub foot: Vec3,
    pub turn: f32,
    pub bottom_m: f32,
}

/// The screens, all showing the same: behind the back straight's wall,
/// facing the stand; behind the middle of each bend's, facing the
/// infield, higher (the owner's wish of 2026-12-02). Each short of where
/// people walk round the track (`life::PROMENADE_M`).
pub fn screens() -> [Placed; 3] {
    let wall_z = RADIUS_M + WIDTH_M * BANK_STRAIGHT_DEG.to_radians().cos() + 0.15;
    let back = Placed {
        foot: Vec3::new(
            0.0,
            crate::environment::GROUND_LEVEL,
            wall_z + BEHIND_WALL_M + DEPTH_M / 2.0,
        ),
        turn: PI,
        bottom_m: BOTTOM_M,
    };
    let bend_wall = RADIUS_M + WIDTH_M * BANK_BEND_DEG.to_radians().cos() + 0.15;
    let x = straight_m() / 2.0 + bend_wall + BEHIND_WALL_M + DEPTH_M / 2.0;
    let bend = |x: f32, turn: f32| Placed {
        foot: Vec3::new(x, crate::environment::GROUND_LEVEL, 0.0),
        turn,
        bottom_m: BEND_BOTTOM_M,
    };
    [back, bend(x, -FRAC_PI_2), bend(-x, FRAC_PI_2)]
}

impl Placed {
    /// The middle of the lights round the foot, their face to +z: a game
    /// shell lays them there, [`WIDE_M`] by [`HIGH_M`].
    pub fn lights_at(&self) -> Vec3 {
        Vec3::new(0.0, self.bottom_m + HIGH_M / 2.0, DEPTH_M / 2.0 + 0.01)
    }

    /// The banner's box over the lights, round the foot: its middle and
    /// half its size.
    fn banner_box_at(&self) -> (Vec3, Vec3) {
        let top = self.bottom_m + HIGH_M + RIM_M;
        (
            Vec3::new(0.0, top + BANNER_M / 2.0, 0.0),
            Vec3::new(WIDE_M / 2.0 + RIM_M, BANNER_M / 2.0, DEPTH_M / 2.0 - 0.05),
        )
    }

    /// Where the banner's name is written round the foot, and how high a
    /// letter is.
    pub fn banner_at(&self) -> (Vec3, f32) {
        let (middle, half) = self.banner_box_at();
        (Vec3::new(0.0, middle.y, half.z + 0.02), BANNER_M * 0.62)
    }

    /// The screen's frame round its foot, its face to +z: its legs in
    /// their concrete feet and the box round the lights, dark (the banner
    /// over it is [`Placed::banner_box`]).
    pub fn mesh(&self) -> FlatMesh {
        let mut m = FlatMesh::new();
        let block = |m: &mut FlatMesh, center: Vec3, half: Vec3, color: u32| {
            m.cuboid(center, half, Quat::IDENTITY, rgb(color));
        };
        let middle = self.bottom_m + HIGH_M / 2.0;
        for x in [-WIDE_M * 0.32, WIDE_M * 0.32] {
            block(
                &mut m,
                Vec3::new(x, middle / 2.0, -0.1),
                Vec3::new(0.22, middle / 2.0, 0.22),
                0x3a3d44,
            );
            block(
                &mut m,
                Vec3::new(x, 0.15, -0.1),
                Vec3::new(0.5, 0.3, 0.5),
                0xa8a39a,
            );
        }
        block(
            &mut m,
            Vec3::new(0.0, middle, 0.0),
            Vec3::new(WIDE_M / 2.0 + RIM_M, HIGH_M / 2.0 + RIM_M, DEPTH_M / 2.0),
            0x202226,
        );
        m
    }

    /// The banner's box in Rustine's colours, round the foot: a game shell
    /// lights it from inside once it is dark, as the lap counter's.
    pub fn banner_box(&self) -> FlatMesh {
        let (middle, half) = self.banner_box_at();
        let mut m = FlatMesh::new();
        m.cuboid(
            middle,
            half,
            Quat::IDENTITY,
            rgb(crate::lap_board::BANNER_ORANGE),
        );
        m
    }

    /// The whole screen where it stands, in the world: what a camera
    /// keeps out of.
    pub fn placed_mesh(&self) -> FlatMesh {
        let mut m = self.mesh();
        m.append(self.banner_box());
        m.placed(self.foot, self.turn)
    }
}

/// A ride's laps of the track, on its own clock, from the moment it passed
/// the finish line to the next: each line found between the two frames
/// round it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Laps {
    /// When the rider passed each line, seconds of the ride's clock.
    lines: Vec<f64>,
    /// Where the last frame was (metres past the first line, laps adding
    /// up; less before it) and when.
    last: Option<(f64, f64)>,
    /// Each lap done that the board would not take (the trainer did not
    /// follow the grade enough all along it, or the power was not a
    /// trainer's: [`Laps::mark`]), and whether the lap going on is one.
    off_board: Vec<bool>,
    off_board_now: bool,
}

impl Laps {
    /// A frame of the ride: the rider `past_line_m` metres past the
    /// finish line, the ride's clock at `clock_s`.
    pub fn step(&mut self, past_line_m: f64, clock_s: f64) {
        if let Some((m0, t0)) = self.last
            && past_line_m > m0
        {
            let lap = f64::from(LAP_M);
            let first = (m0 / lap).floor() as i64 + 1;
            let last = (past_line_m / lap).floor() as i64;
            for k in first.max(0)..=last {
                let share = (k as f64 * lap - m0) / (past_line_m - m0);
                if !self.lines.is_empty() {
                    self.off_board.push(self.off_board_now);
                }
                self.off_board_now = false;
                self.lines.push(t0 + share * (clock_s - t0));
            }
        }
        self.last = Some((past_line_m, clock_s));
    }

    /// A frame of the ride, after [`Laps::step`]: whether the board would
    /// take it (the trainer followed the grade as much as a lap of a board
    /// must, `rustine_net::activity::MIN_GRADE_PCT`, and the power was a
    /// trainer's). A lap with a frame it would not take goes on no board.
    pub fn mark(&mut self, on_board: bool) {
        self.off_board_now |= !on_board;
    }

    /// The fastest lap done that the board would take, seconds.
    pub fn best_on_board(&self) -> Option<f64> {
        self.done()
            .zip(&self.off_board)
            .filter(|(_, off)| !**off)
            .map(|(seconds, _)| seconds)
            .min_by(f64::total_cmp)
    }

    /// How many laps are done.
    pub fn count(&self) -> usize {
        self.lines.len().saturating_sub(1)
    }

    /// The laps done, seconds each, the first first.
    pub fn done(&self) -> impl DoubleEndedIterator<Item = f64> + ExactSizeIterator + '_ {
        self.lines.windows(2).map(|pair| pair[1] - pair[0])
    }

    /// The lap going on, seconds since its line: none before the first.
    pub fn running(&self) -> Option<f64> {
        Some((self.last?.1 - *self.lines.last()?).max(0.0))
    }

    /// The fastest lap done: its number from 1, and its seconds.
    pub fn best(&self) -> Option<(usize, f64)> {
        self.done()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, seconds)| (k + 1, seconds))
    }
}

/// How long the lap counter's chrono holds a lap's time once its line is
/// passed, seconds: long enough for the rider to read it.
pub const CHRONO_HOLD_S: f64 = 3.0;

/// What the lap counter's second panel says: the lap going on, to the
/// hundredth; for [`CHRONO_HOLD_S`] after a line, the lap just done
/// (the owner's wish of 2026-12-02); before the first line, dashes.
pub fn chrono_text(laps: &Laps) -> String {
    match (laps.running(), laps.done().next_back()) {
        (Some(running), Some(done)) if running < CHRONO_HOLD_S => lap_text(done),
        (Some(running), _) => lap_text(running),
        _ => "--".to_string(),
    }
}

/// A board's time in hundredths of a second, as near as it says.
fn hundredths(time: &Time) -> u64 {
    time.time_cs.map_or_else(
        || {
            time.time_ds
                .map_or(u64::from(time.time_s) * 100, |ds| u64::from(ds) * 10)
        },
        u64::from,
    )
}

/// The track's board as it stands with the ride's best lap the board
/// would take (`lap_s`, [`Laps::best_on_board`]) put in, where it beats
/// the rider's own (`me`), in both lists: the screen says it at once,
/// rather than once the server has the ride (the owner's wish of
/// 2026-12-02). The server's own word replaces it then.
pub fn with_ride(board: &Board, me: &Rider, lap_s: Option<f64>, at: i64) -> Board {
    let Some(lap_s) = lap_s.filter(|s| *s > 0.0) else {
        return board.clone();
    };
    let lap = Time {
        rank: 0,
        rider: me.clone(),
        time_s: lap_s.round() as u32,
        at,
        time_ds: Some((lap_s * 10.0).round() as u32),
        time_cs: Some((lap_s * 100.0).round() as u32),
    };
    let mut board = board.clone();
    put_in(&mut board.recent, &mut board.mine_recent, &lap);
    put_in(&mut board.ever, &mut board.mine_ever, &lap);
    board
}

/// [`with_ride`] for one list and the rider's own.
fn put_in(times: &mut Vec<Time>, mine: &mut Option<Time>, lap: &Time) {
    let own = times
        .iter()
        .position(|t| t.rider.username == lap.rider.username);
    let was = own.map(|k| &times[k]).or(mine.as_ref());
    if was.is_some_and(|was| hundredths(was) <= hundredths(lap)) {
        return;
    }
    let was_rank = was.map(|was| was.rank);
    if let Some(k) = own {
        times.remove(k);
    }
    let at = times.partition_point(|t| hundredths(t) <= hundredths(lap));
    let mut lap = lap.clone();
    if at < BOARD_SIZE {
        times.insert(at, lap.clone());
        times.truncate(BOARD_SIZE);
        for (k, time) in times.iter_mut().enumerate() {
            time.rank = k as u32 + 1;
        }
        lap.rank = at as u32 + 1;
    } else {
        // Beyond those shown: no lower than it was, nor among them.
        lap.rank = was_rank.map_or(times.len() as u32 + 1, |rank| {
            rank.max(BOARD_SIZE as u32 + 1)
        });
    }
    *mine = Some(lap);
}

/// What the screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// The track's name and the hour: in the menus.
    Welcome,
    /// The lap going on and the last three.
    Laps,
    /// The ride's fastest lap.
    Best,
    /// The track's best times: over 90 days, or since the beginning.
    Times { ever: bool },
    /// What a camera sees of the rider, from there.
    Live(View),
}

/// What there is to show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Has {
    /// A ride on the track, rather than the menus.
    pub riding: bool,
    /// The laps the ride has done.
    pub laps: usize,
    /// Times over 90 days, and others since the beginning.
    pub recent: bool,
    pub ever: bool,
    /// A rider on the track, and a camera to film them with: a ride, or
    /// the track looked over (the owner's wish of 2026-12-02).
    pub live: bool,
}

impl Has {
    /// What a board says, of the times there are to show: those since the
    /// beginning only where they are not the last 90 days' again.
    pub fn times(mut self, board: Option<&Board>) -> Self {
        self.recent = board.is_some_and(|b| !b.recent.is_empty());
        self.ever = board.is_some_and(|b| !b.ever.is_empty() && b.ever != b.recent);
        self
    }
}

/// How long a page shows, seconds; the camera stays so long in each of
/// its places; after a lap, the laps show so long whatever else would.
const PAGE_S: f64 = 7.0;
const LIVE_S: f64 = 4.0;
const AFTER_LAP_S: f64 = 5.0;
/// Where the camera films from, in turn.
pub const LIVE_VIEWS: [View; 3] = [View::Drone, View::Side, View::Front];

/// The page shown `seconds` into the game (the pages go round with the
/// game's own clock), the lap going on `running` seconds old.
pub fn page(seconds: f64, has: Has, running: Option<f64>) -> Page {
    paged(seconds, has, running).0
}

/// [`page`], and how long it has shown, seconds.
pub fn paged(seconds: f64, has: Has, running: Option<f64>) -> (Page, f64) {
    if has.riding
        && has.laps > 0
        && let Some(since) = running.filter(|s| *s < AFTER_LAP_S)
    {
        return (Page::Laps, since);
    }
    let mut pages: Vec<(Page, f64)> = Vec::new();
    if has.riding {
        pages.push((Page::Laps, PAGE_S));
        if has.laps > 0 {
            pages.push((Page::Best, PAGE_S));
        }
    } else {
        pages.push((Page::Welcome, PAGE_S));
    }
    if has.recent {
        pages.push((Page::Times { ever: false }, PAGE_S));
    }
    if has.ever {
        pages.push((Page::Times { ever: true }, PAGE_S));
    }
    if has.live {
        pages.extend(LIVE_VIEWS.map(|view| (Page::Live(view), LIVE_S)));
    }
    let total: f64 = pages.iter().map(|(_, s)| s).sum();
    let mut at = seconds.rem_euclid(total);
    for (page, long) in &pages {
        if at < *long {
            return (*page, at);
        }
        at -= long;
    }
    (pages[0].0, 0.0)
}

/// What the screen is lit from.
#[derive(Debug, Clone, Copy)]
pub struct Shown<'a> {
    pub laps: &'a Laps,
    /// The track's board, once the server gave it.
    pub board: Option<&'a Board>,
    /// The player's own name, to light their times in green.
    pub me: Option<&'a str>,
    /// The hour in the world, from midnight.
    pub hour: f32,
    /// How long the page has shown, seconds ([`paged`]): where a long
    /// name has slid to.
    pub since: f64,
}

/// The lights of a page: each light's colour, row by row from the top
/// left (black is out), and the flags to lay over them.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub lights: Vec<[u8; 3]>,
    /// A country's code (`rustine_net::countries`) and where its top left
    /// light is.
    pub flags: Vec<(String, usize, usize)>,
}

const ORANGE: [u8; 3] = [232, 112, 82];
const AMBER: [u8; 3] = [255, 186, 72];
const WHITE: [u8; 3] = [255, 242, 226];
const GREEN: [u8; 3] = [112, 232, 128];
const RED: [u8; 3] = [240, 56, 52];
const DIM: [u8; 3] = [120, 56, 40];

/// Where the rows of a list start, from the top.
const TITLE_Y: i32 = 2;
const RULE_Y: i32 = 11;
/// Where a list's names start, and where its times end, across; the dark
/// lights at least between a name's room and the widest time.
const NAME_X: i32 = 32;
const TIME_RIGHT: i32 = 137;
const NAME_GAP: i32 = 5;
/// A name too long for its room stands so long at each end, seconds,
/// and slides so many lights a second, or faster where it has far to go,
/// so that its end shows within [`NAME_SLIDE_S`].
const NAME_HOLD_S: f64 = 1.2;
const NAME_SPEED: f64 = 18.0;
const NAME_SLIDE_S: f64 = 3.5;

impl Frame {
    fn new() -> Self {
        Self {
            lights: vec![[0; 3]; WIDE * HIGH],
            flags: Vec::new(),
        }
    }

    fn light(&mut self, x: i32, y: i32, color: [u8; 3]) {
        if (0..WIDE as i32).contains(&x) && (0..HIGH as i32).contains(&y) {
            self.lights[y as usize * WIDE + x as usize] = color;
        }
    }

    /// How many lights across `text` takes, each of its lights `scale`
    /// lights square.
    fn wide(text: &str, scale: i32) -> i32 {
        ((plain(text).chars().count() as i32 * 6) - 1).max(0) * scale
    }

    /// Writes `text` from `x` (its left) and `y` (its top).
    fn write(&mut self, text: &str, x: i32, y: i32, scale: i32, color: [u8; 3]) {
        self.write_within(text, x, y, scale, color, (0, WIDE as i32 - 1));
    }

    /// [`Frame::write`], lighting only the columns from `room.0` to
    /// `room.1`.
    fn write_within(
        &mut self,
        text: &str,
        x: i32,
        y: i32,
        scale: i32,
        color: [u8; 3],
        room: (i32, i32),
    ) {
        for (n, c) in plain(text).chars().enumerate() {
            let left = x + n as i32 * 6 * scale;
            for (row, line) in glyph(c).iter().enumerate() {
                for (column, on) in line.chars().enumerate() {
                    if on != '#' {
                        continue;
                    }
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let at = left + column as i32 * scale + dx;
                            if (room.0..=room.1).contains(&at) {
                                self.light(at, y + row as i32 * scale + dy, color);
                            }
                        }
                    }
                }
            }
        }
    }

    fn centred(&mut self, text: &str, y: i32, scale: i32, color: [u8; 3]) {
        let x = (WIDE as i32 - Self::wide(text, scale)) / 2;
        self.write(text, x, y, scale, color);
    }

    /// Writes `text` so that it ends at `right`.
    fn ending(&mut self, text: &str, right: i32, y: i32, color: [u8; 3]) {
        self.write(text, right + 1 - Self::wide(text, 1), y, 1, color);
    }

    /// A page's title, and the line under it.
    fn titled(&mut self, title: &str) {
        self.centred(title, TITLE_Y, 1, ORANGE);
        for x in 4..WIDE as i32 - 4 {
            self.light(x, RULE_Y, DIM);
        }
    }
}

/// How many lights a name `beyond` lights wider than its room has slid
/// to the left, `since` seconds into its page: it stands at its start,
/// slides until its end shows, stands, and comes back.
fn slid(beyond: i32, since: f64) -> i32 {
    if beyond <= 0 {
        return 0;
    }
    let far = f64::from(beyond);
    let speed = NAME_SPEED.max(far / NAME_SLIDE_S);
    let slide = far / speed;
    let at = since.max(0.0) % (2.0 * (NAME_HOLD_S + slide));
    let lights = if at < NAME_HOLD_S {
        0.0
    } else if at < NAME_HOLD_S + slide {
        (at - NAME_HOLD_S) * speed
    } else if at < 2.0 * NAME_HOLD_S + slide {
        far
    } else {
        far - (at - 2.0 * NAME_HOLD_S - slide) * speed
    };
    (lights.floor() as i32).clamp(0, beyond)
}

/// A lap's time to the hundredth, in the language's way: `18,66`,
/// `1:02,47`.
pub fn lap_text(seconds: f64) -> String {
    parts_text((seconds.max(0.0) * 100.0).round() as u64, 100)
}

/// A time of `parts` `per_s`ths of a second (10 or 100), with as many
/// figures after the point.
fn parts_text(parts: u64, per_s: u64) -> String {
    let point = i18n::number(0.5, 1).chars().nth(1).unwrap_or('.');
    let (whole, part) = (parts / per_s, parts % per_s);
    let (minutes, seconds) = (whole / 60, whole % 60);
    let figures = if per_s >= 100 { 2 } else { 1 };
    if minutes > 0 {
        format!("{minutes}:{seconds:02}{point}{part:0figures$}")
    } else {
        format!("{seconds}{point}{part:0figures$}")
    }
}

/// A time of the board: to the hundredth where the server knows it, else
/// to the tenth (a lap kept before), else in seconds.
pub fn time_text(time: &Time) -> String {
    match (time.time_cs, time.time_ds) {
        (Some(cs), _) => parts_text(u64::from(cs), 100),
        (None, Some(ds)) => parts_text(u64::from(ds), 10),
        _ if time.time_s >= 60 => format!("{}:{:02}", time.time_s / 60, time.time_s % 60),
        _ => time.time_s.to_string(),
    }
}

/// The lights of `page`.
pub fn frame(page: Page, shown: &Shown<'_>) -> Frame {
    let mut f = Frame::new();
    match page {
        Page::Welcome => {
            f.centred(t("routes.velodrome"), 6, 1, ORANGE);
            let hour = shown.hour.rem_euclid(24.0);
            let (h, m) = (hour.floor() as u32, ((hour.fract()) * 60.0).floor() as u32);
            f.centred(&format!("{h:02}:{m:02}"), 22, 3, AMBER);
            f.centred(t("big_screen.welcome"), 56, 1, WHITE);
        }
        Page::Laps => {
            f.titled(t("big_screen.laps"));
            let best = shown.laps.best().map(|(k, _)| k);
            let running = shown.laps.running();
            f.write(t("big_screen.running"), 6, 16, 1, GREEN);
            f.ending(
                &running.map_or_else(|| "--".to_string(), lap_text),
                137,
                16,
                GREEN,
            );
            for (row, (k, seconds)) in shown.laps.done().enumerate().rev().take(3).enumerate() {
                let y = 29 + row as i32 * 13;
                let color = if best == Some(k + 1) { AMBER } else { WHITE };
                f.write(&tr!("big_screen.lap", n = k + 1), 6, y, 1, color);
                f.ending(&lap_text(seconds), 137, y, color);
            }
        }
        Page::Best => {
            f.titled(t("big_screen.best"));
            if let Some((k, seconds)) = shown.laps.best() {
                f.centred(&lap_text(seconds), 20, 3, AMBER);
                f.centred(&tr!("big_screen.lap", n = k), 52, 1, WHITE);
            }
        }
        Page::Times { ever } => {
            f.titled(t("big_screen.times"));
            f.centred(
                t(if ever {
                    "big_screen.ever"
                } else {
                    "big_screen.recent"
                }),
                15,
                1,
                DIM.map(|c| c.saturating_add(70)),
            );
            if let Some(board) = shown.board {
                let (times, mine) = if ever {
                    (&board.ever, &board.mine_ever)
                } else {
                    (&board.recent, &board.mine_recent)
                };
                let me = |time: &Time| shown.me == Some(time.rider.username.as_str());
                let mut rows: Vec<&Time> = times.iter().take(3).collect();
                // The player's own, under the first three when it is not
                // among them.
                if let Some(own) = mine
                    .as_ref()
                    .filter(|own| !rows.iter().any(|t| me(t)) && own.rank > 3)
                {
                    rows.push(own);
                }
                // The names' room, the same for every row: up to the
                // widest time.
                let said: Vec<String> = rows.iter().map(|time| time_text(time)).collect();
                let widest = said.iter().map(|t| Frame::wide(t, 1)).max().unwrap_or(0);
                let room = (NAME_X, TIME_RIGHT - widest - NAME_GAP);
                for (row, (time, said)) in rows.iter().zip(&said).enumerate() {
                    let y = 26 + row as i32 * 11 + i32::from(row == 3) * 2;
                    let (ink, figures) = if me(time) {
                        (GREEN, GREEN)
                    } else {
                        (WHITE, AMBER)
                    };
                    f.ending(&time.rank.to_string(), 17, y, figures);
                    if let Some(code) = &time.rider.country {
                        f.flags.push((code.clone(), 21, y as usize));
                    }
                    let name = &time.rider.display_name;
                    let beyond = Frame::wide(name, 1) - (room.1 - room.0 + 1);
                    let x = NAME_X - slid(beyond, shown.since);
                    f.write_within(name, x, y, 1, ink, room);
                    f.ending(said, TIME_RIGHT, y, figures);
                }
            }
        }
        Page::Live(_) => {
            // A red dot and the word, over the picture.
            for (x, y) in [
                (1, 0),
                (2, 0),
                (0, 1),
                (1, 1),
                (2, 1),
                (3, 1),
                (0, 2),
                (1, 2),
                (2, 2),
                (3, 2),
                (1, 3),
                (2, 3),
            ] {
                f.light(5 + x, 4 + y, RED);
            }
            f.write(t("big_screen.live"), 11, 2, 1, RED);
        }
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustine_net::social::Rider;

    /// A ride round the track at `speed` m/s from 20 m before the line,
    /// frames of `dt` seconds, for `seconds`.
    fn ridden(speed: f64, dt: f64, seconds: f64) -> Laps {
        let mut laps = Laps::default();
        for n in 0..=(seconds / dt).round() as usize {
            let t = n as f64 * dt;
            laps.step(-20.0 + speed * t, t);
        }
        laps
    }

    #[test]
    fn a_lap_is_timed_from_line_to_line_between_frames() {
        // 12.5 m/s: laps of 20 s, whatever the frames.
        for dt in [1.0 / 60.0, 0.1, 0.7] {
            let laps = ridden(12.5, dt, 70.0);
            assert_eq!(laps.count(), 3, "{dt}");
            for lap in laps.done() {
                assert!((lap - 20.0).abs() < 1e-6, "{dt}: {lap}");
            }
            assert!(
                laps.best()
                    .is_some_and(|(k, s)| (1..=3).contains(&k) && (s - 20.0).abs() < 1e-6)
            );
        }
        // Before the line, no lap goes on; once over it, one does.
        let laps = ridden(10.0, 0.1, 1.5);
        assert_eq!((laps.count(), laps.running()), (0, None));
        let laps = ridden(10.0, 0.1, 3.0);
        assert!((laps.running().unwrap() - 1.0).abs() < 1e-6);
        // Stopped, the clock stands too: nothing more.
        let mut laps = ridden(12.5, 0.1, 30.0);
        laps.step(355.0, 30.0);
        laps.step(355.0, 31.0);
        assert_eq!(laps.count(), 1);
    }

    #[test]
    fn the_chrono_runs_and_holds_each_lap_three_seconds() {
        // 12.5 m/s from 20 m before the line: the first line at 1.6 s,
        // laps of 20 s.
        assert_eq!(chrono_text(&ridden(12.5, 0.1, 1.0)), "--");
        assert_eq!(chrono_text(&ridden(12.5, 0.1, 11.6)), "10,00");
        // Over the line: the lap just done, three seconds, then on.
        assert_eq!(chrono_text(&ridden(12.5, 0.1, 22.6)), "20,00");
        assert_eq!(chrono_text(&ridden(12.5, 0.1, 24.5)), "20,00");
        assert_eq!(chrono_text(&ridden(12.5, 0.1, 25.6)), "4,00");
    }

    #[test]
    fn the_ride_s_best_lap_goes_on_the_board_at_once_where_it_beats_the_rider_s() {
        let me = Rider {
            username: "léa".to_string(),
            display_name: "Léa".to_string(),
            country: Some("DE".to_string()),
        };
        let board = Board {
            recent: vec![
                time(1, "Séb", Some("FR"), Some(178)),
                time(2, "Ana", Some("ES"), Some(181)),
                time(3, "Jules", None, Some(190)),
            ],
            mine_recent: None,
            ever: vec![
                time(1, "Séb", Some("FR"), Some(170)),
                time(2, "Léa", Some("DE"), Some(175)),
            ],
            mine_ever: Some(time(2, "Léa", Some("DE"), Some(175))),
            ..Board::default()
        };
        // No lap the board would take: as it was.
        assert_eq!(with_ride(&board, &me, None, 0), board);
        // 18,05: second over 90 days; since the beginning, slower than
        // her own, which stays.
        let now = with_ride(&board, &me, Some(18.05), 99);
        let names = |times: &[Time]| -> Vec<(u32, String)> {
            times
                .iter()
                .map(|t| (t.rank, t.rider.display_name.clone()))
                .collect()
        };
        assert_eq!(
            names(&now.recent),
            [(1, "Séb"), (2, "Léa"), (3, "Ana"), (4, "Jules")].map(|(r, n)| (r, n.to_string()))
        );
        assert_eq!(now.recent[1].time_cs, Some(1805));
        assert_eq!(now.mine_recent.as_ref().map(|t| t.rank), Some(2));
        assert_eq!(now.ever, board.ever);
        // 16,90: first everywhere, once.
        let now = with_ride(&board, &me, Some(16.9), 99);
        assert_eq!(now.ever[0].rider.username, "léa");
        assert_eq!(now.ever.len(), 2, "{:?}", names(&now.ever));
        assert_eq!(names(&now.ever)[1], (2, "Séb".to_string()));
        assert_eq!(now.mine_ever.as_ref().map(|t| t.rank), Some(1));
        // Behind a full list: hers, ranked after it.
        let full = Board {
            recent: (1..=5)
                .map(|k| time(k, &format!("R{k}"), None, Some(170 + k)))
                .collect(),
            ..Board::default()
        };
        let now = with_ride(&full, &me, Some(19.0), 99);
        assert_eq!(now.recent, full.recent);
        assert_eq!(now.mine_recent.as_ref().map(|t| t.rank), Some(6));
    }

    #[test]
    fn a_lap_the_board_would_not_take_is_not_the_best_on_it() {
        let mut laps = Laps::default();
        // Laps of 20 s, but the second one ridden with the power held
        // for a few frames, and faster.
        let mut t = 0.0;
        let mut m = -20.0;
        while t < 70.0 {
            let speed = if (21.6..41.6).contains(&t) {
                13.0
            } else {
                12.5
            };
            laps.step(m, t);
            laps.mark(!(30.0..30.5).contains(&t));
            m += speed * 0.1;
            t += 0.1;
        }
        assert_eq!(laps.count(), 3);
        let best = laps.best().unwrap().1;
        let on_board = laps.best_on_board().unwrap();
        assert!(
            best < 19.5 && (on_board - 20.0).abs() < 0.05,
            "{best} {on_board}"
        );
    }

    #[test]
    fn the_pages_go_round_and_the_laps_show_after_each() {
        let riding = Has {
            riding: true,
            laps: 2,
            recent: true,
            ever: true,
            live: true,
        };
        let shown: Vec<Page> = (0..80)
            .map(|s| page(f64::from(s) * 0.5, riding, Some(30.0)))
            .collect();
        for wanted in [
            Page::Laps,
            Page::Best,
            Page::Times { ever: false },
            Page::Times { ever: true },
            Page::Live(View::Drone),
            Page::Live(View::Side),
            Page::Live(View::Front),
        ] {
            assert!(shown.contains(&wanted), "{wanted:?}");
        }
        // Just after a lap, whatever the time.
        for s in 0..40 {
            assert_eq!(page(f64::from(s), riding, Some(2.0)), Page::Laps);
        }
        // No lap done, no best; no camera in the menus, which welcome.
        let first = Has { laps: 0, ..riding };
        assert!((0..80).all(|s| page(f64::from(s), first, None) != Page::Best));
        let menus = Has {
            riding: false,
            live: false,
            ..riding
        };
        let shown: Vec<Page> = (0..80).map(|s| page(f64::from(s), menus, None)).collect();
        assert!(shown.contains(&Page::Welcome));
        assert!(
            !shown
                .iter()
                .any(|p| matches!(p, Page::Live(_) | Page::Laps))
        );
        // The track looked over: the welcome and the rider filmed, no
        // laps.
        let looked_over = Has {
            riding: false,
            laps: 0,
            ..riding
        };
        let shown: Vec<Page> = (0..80)
            .map(|s| page(f64::from(s) * 0.5, looked_over, None))
            .collect();
        assert!(shown.contains(&Page::Welcome) && shown.contains(&Page::Live(View::Side)));
        assert!(!shown.iter().any(|p| matches!(p, Page::Laps | Page::Best)));
        // Nothing but the welcome without a board.
        let alone = Has::default();
        assert!((0..80).all(|s| page(f64::from(s), alone, None) == Page::Welcome));
    }

    fn time(rank: u32, name: &str, country: Option<&str>, ds: Option<u32>) -> Time {
        Time {
            rank,
            rider: Rider {
                username: name.to_lowercase(),
                display_name: name.to_string(),
                country: country.map(str::to_string),
            },
            time_s: ds.map_or(19, |ds| (ds + 5) / 10),
            at: 0,
            time_ds: ds,
            time_cs: None,
        }
    }

    /// The rows of lights `y` to `y + 7` with any light on, as text.
    fn lit_rows(f: &Frame) -> Vec<usize> {
        (0..HIGH)
            .filter(|y| {
                f.lights[y * WIDE..(y + 1) * WIDE]
                    .iter()
                    .any(|l| *l != [0; 3])
            })
            .collect()
    }

    #[test]
    fn the_times_show_names_flags_and_the_player_in_green() {
        let recent = vec![
            time(1, "Séb", Some("FR"), Some(178)),
            time(2, "Ana", Some("ES"), Some(181)),
            time(3, "Jules", None, None),
        ];
        let board = Board {
            recent: recent.clone(),
            ever: recent,
            mine_recent: Some(time(7, "Léa", Some("DE"), Some(194))),
            ..Board::default()
        };
        let laps = Laps::default();
        let shown = Shown {
            laps: &laps,
            board: Some(&board),
            me: Some("léa"),
            hour: 14.5,
            since: 0.0,
        };
        let f = frame(Page::Times { ever: false }, &shown);
        // A flag for each rider who says their country, theirs included.
        let codes: Vec<&str> = f.flags.iter().map(|(c, _, _)| c.as_str()).collect();
        assert_eq!(codes, ["FR", "ES", "DE"]);
        assert!(
            f.flags
                .iter()
                .all(|(_, x, y)| x + FLAG_WIDE <= WIDE && y + FLAG_HIGH <= HIGH)
        );
        // The player's own line in green, the others' not.
        let row = |y: usize| &f.lights[y * WIDE..(y + 7) * WIDE];
        let (_, _, own_y) = f.flags[2];
        assert!(row(own_y).contains(&GREEN));
        assert!(!row(f.flags[0].2).contains(&GREEN));
        // Everything within the lights, the title on top.
        assert_eq!(lit_rows(&f)[0], TITLE_Y as usize);
        // The same board since the beginning is not shown again.
        let has = Has::default().times(Some(&board));
        assert!(has.recent && !has.ever);
    }

    #[test]
    fn times_are_written_to_the_hundredth_in_the_language() {
        assert_eq!(lap_text(18.664), "18,66");
        assert_eq!(lap_text(62.405), "1:02,41");
        assert_eq!(lap_text(20.0), "20,00");
        assert_eq!(lap_text(60.996), "1:01,00");
        // The board's: to the hundredth where the server knows it, to the
        // tenth for a lap kept before, else the seconds.
        let tenths = time(1, "a", None, Some(187));
        assert_eq!(time_text(&tenths), "18,7");
        let hundredths = Time {
            time_cs: Some(1866),
            ..tenths.clone()
        };
        assert_eq!(time_text(&hundredths), "18,66");
        assert_eq!(
            time_text(&Time {
                time_cs: Some(6207),
                ..tenths
            }),
            "1:02,07"
        );
        assert_eq!(time_text(&time(1, "a", None, None)), "19");
    }

    #[test]
    fn a_name_too_long_slides_there_and_back_within_its_room() {
        // A short name stands still.
        assert!((0..100).all(|k| slid(0, f64::from(k) * 0.1) == 0));
        assert_eq!(slid(-12, 3.0), 0);
        // A long one stands, slides to its end, stands, comes back.
        let beyond = 40;
        let at: Vec<i32> = (0..120)
            .map(|k| slid(beyond, f64::from(k) * 0.05))
            .collect();
        assert_eq!(at[0], 0);
        assert_eq!(at[(NAME_HOLD_S / 0.05) as usize - 1], 0);
        assert!(at.contains(&beyond));
        assert!(at.windows(2).all(|w| (w[1] - w[0]).abs() <= 2), "{at:?}");
        let end = at.iter().position(|x| *x == beyond).unwrap();
        assert!(f64::from(end as u32) * 0.05 <= NAME_HOLD_S + NAME_SLIDE_S + 0.05);
        assert!(at[end..].iter().any(|x| *x < beyond), "and back");
        // Far to go, faster: its end shows as soon.
        let far = (0..200)
            .map(|k| f64::from(k) * 0.05)
            .find(|s| slid(300, *s) == 300)
            .unwrap();
        assert!(far <= NAME_HOLD_S + NAME_SLIDE_S + 0.1, "{far}");

        // On the screen, the name never lights beyond its room, which the
        // widest time leaves, and shows its end in turn.
        let long = "Bartholomew Featherstonehaugh";
        let board = Board {
            recent: vec![
                Time {
                    time_cs: Some(1866),
                    ..time(1, long, Some("GB"), Some(187))
                },
                time(2, "Ana", Some("ES"), Some(191)),
            ],
            ..Board::default()
        };
        let laps = Laps::default();
        let lit_at = |since: f64| {
            let f = frame(
                Page::Times { ever: false },
                &Shown {
                    laps: &laps,
                    board: Some(&board),
                    me: None,
                    hour: 12.0,
                    since,
                },
            );
            let y = f.flags[0].2;
            (0..WIDE as i32)
                .filter(|x| (y..y + 7).any(|y| f.lights[y * WIDE + *x as usize] == WHITE))
                .collect::<Vec<i32>>()
        };
        let widest = Frame::wide("18,66", 1);
        let room = (NAME_X, TIME_RIGHT - widest - NAME_GAP);
        let first = lit_at(0.0);
        assert!(first.iter().all(|x| (room.0..=room.1).contains(x)));
        // (Twelve letters fit, the twelfth the space after the first name.)
        assert!(first.contains(&NAME_X) && *first.last().unwrap() > room.1 - 12);
        let slid_far = lit_at(NAME_HOLD_S + NAME_SLIDE_S + 0.1);
        assert!(slid_far.iter().all(|x| (room.0..=room.1).contains(x)));
        assert_ne!(first, slid_far);
        // Its last letter, an H, ends where the room does.
        assert!(slid_far.contains(&room.1) || slid_far.contains(&(room.1 - 1)));
    }

    #[test]
    fn every_page_lights_something_and_the_live_leaves_the_picture_free() {
        let laps = ridden(12.5, 0.1, 70.0);
        let shown = Shown {
            laps: &laps,
            board: None,
            me: None,
            hour: 9.25,
            since: 0.0,
        };
        for page in [
            Page::Welcome,
            Page::Laps,
            Page::Best,
            Page::Times { ever: true },
        ] {
            let f = frame(page, &shown);
            assert_eq!(f.lights.len(), WIDE * HIGH);
            assert!(f.lights.iter().any(|l| *l != [0; 3]), "{page:?}");
        }
        let live = frame(Page::Live(View::Side), &shown);
        assert!(lit_rows(&live).iter().all(|y| *y < 12));
        // The best lap, in amber.
        let laps_page = frame(Page::Laps, &shown);
        assert!(laps_page.lights.contains(&AMBER));
    }

    #[test]
    fn the_screens_stand_behind_the_back_straight_and_the_bends_facing_in() {
        let [back, east, west] = screens();
        let wall_z = RADIUS_M + WIDTH_M * BANK_STRAIGHT_DEG.to_radians().cos();
        assert!(back.foot.z > wall_z + 1.0);
        assert!(back.foot.z + DEPTH_M < wall_z + crate::life::PROMENADE_M - 2.0);
        // Its face, +z turned, looks to -z: the stand.
        let face = |p: &Placed| Quat::from_rotation_y(p.turn) * Vec3::Z;
        assert!(face(&back).z < -0.99);
        // Its lights' bottom over the wall's top, as the stand sees it.
        let wall_top = WIDTH_M * BANK_STRAIGHT_DEG.to_radians().sin() + 1.0;
        assert!(back.bottom_m > wall_top + 0.5);
        // Behind each bend's middle, out of the track and short of the
        // promenade, facing the infield, over its higher wall.
        let bend_top = WIDTH_M * BANK_BEND_DEG.to_radians().sin() + 1.0;
        for (screen, side) in [(east, 1.0), (west, -1.0)] {
            let from_bend = screen.foot.x * side - straight_m() / 2.0;
            let wall = RADIUS_M + WIDTH_M * BANK_BEND_DEG.to_radians().cos();
            assert!(from_bend > wall + 1.0, "{from_bend}");
            assert!(
                from_bend + DEPTH_M < wall + crate::life::PROMENADE_M - 2.0,
                "{from_bend}"
            );
            assert!(screen.foot.z.abs() < 1e-3);
            assert!(face(&screen).x * side < -0.99);
            assert!(screen.bottom_m > bend_top + 0.5);
            assert!(screen.foot.y == crate::environment::height(screen.foot.x, 0.0));
        }
        for screen in screens() {
            assert!(screen.mesh().triangle_count() > 30);
            // The banner's words on its box, in front of it.
            let (words, letter) = screen.banner_at();
            assert!(words.y > screen.bottom_m + HIGH_M && letter < BANNER_M);
            // Where it stands, as a camera keeps out of it: all of it
            // within its size of its foot.
            let placed = screen.placed_mesh();
            assert!(placed.corners().all(|p| (p - screen.foot).length() < 17.0));
            assert!(placed.corners().any(|p| (p - screen.foot).length() > 6.0));
        }
    }
}
