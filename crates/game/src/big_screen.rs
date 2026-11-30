//! The velodrome's big screen, as a stadium's: opposite the stand, behind
//! the wall of the back straight, a wall of lights in colour, [`WIDE`] by
//! [`HIGH`] of them, written in the lap counter's letters
//! (`lap_board::glyph`). In a ride it shows in turn the lap going on and
//! the last three, the ride's best lap, the track's best times over 90
//! days and since the beginning with their riders' names and flags (the
//! server's board of `rustine_net::ride::track_room`), and what a camera
//! sees of the rider, from above, beside and in front; for a while after
//! each lap, the laps. In the menus, the track's name and the hour, and
//! the times. A game shell lights the lights as a [`Frame`] says, puts the
//! flags where it says, and films the rider from where [`Page::Live`]
//! says, under the frame's words.

use std::f32::consts::PI;

use glam::{Quat, Vec3};
use rustine_net::routes::{Board, Time};

use crate::camera::View;
use crate::geometry::{FlatMesh, rgb};
use crate::i18n::{self, t};
use crate::lap_board::{glyph, plain};
use crate::tr;
use crate::velodrome::{BANK_STRAIGHT_DEG, LAP_M, RADIUS_M, WIDTH_M};

/// The lights, across and up.
pub const WIDE: usize = 144;
pub const HIGH: usize = 72;
/// A flag's lights, across and up (the flags are 4 by 3).
pub const FLAG_WIDE: usize = 8;
pub const FLAG_HIGH: usize = 6;
/// The lights' size, metres, and how high their bottom is over the
/// ground: over the wall, seen from the stand.
pub const WIDE_M: f32 = 12.0;
pub const HIGH_M: f32 = 6.0;
pub const BOTTOM_M: f32 = 3.4;
/// How far behind the back straight's wall the screen stands, metres:
/// short of where people walk round the track (`life::PROMENADE_M`).
const BEHIND_WALL_M: f32 = 3.0;
/// The box round the lights: how much wider, and how deep.
const RIM_M: f32 = 0.3;
const DEPTH_M: f32 = 0.6;
/// The banner over it, in Rustine's colours: how high.
const BANNER_M: f32 = 0.9;

/// The screen's foot (the ground under its middle) and the angle it is
/// turned by, its face (which looks to +z unturned) towards the stand.
pub fn placed() -> (Vec3, f32) {
    let wall_z = RADIUS_M + WIDTH_M * BANK_STRAIGHT_DEG.to_radians().cos() + 0.15;
    (
        Vec3::new(
            0.0,
            crate::environment::GROUND_LEVEL,
            wall_z + BEHIND_WALL_M + DEPTH_M / 2.0,
        ),
        PI,
    )
}

/// The middle of the lights round the foot, their face to +z: a game
/// shell lays them there, [`WIDE_M`] by [`HIGH_M`].
pub fn lights_at() -> Vec3 {
    Vec3::new(0.0, BOTTOM_M + HIGH_M / 2.0, DEPTH_M / 2.0 + 0.01)
}

/// Where the banner's name is written round the foot, and how high a
/// letter is.
pub fn banner_at() -> (Vec3, f32) {
    let top = BOTTOM_M + HIGH_M + RIM_M;
    (
        Vec3::new(0.0, top + BANNER_M / 2.0, DEPTH_M / 2.0 + 0.02),
        BANNER_M * 0.62,
    )
}

/// The screen's frame round its foot, its face to +z: its legs in their
/// concrete feet, the box round the lights, dark, and the banner over it.
pub fn mesh() -> FlatMesh {
    let mut m = FlatMesh::new();
    let block = |m: &mut FlatMesh, center: Vec3, half: Vec3, color: u32| {
        m.cuboid(center, half, Quat::IDENTITY, rgb(color));
    };
    let middle = BOTTOM_M + HIGH_M / 2.0;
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
    let top = BOTTOM_M + HIGH_M + RIM_M;
    block(
        &mut m,
        Vec3::new(0.0, top + BANNER_M / 2.0, 0.0),
        Vec3::new(WIDE_M / 2.0 + RIM_M, BANNER_M / 2.0, DEPTH_M / 2.0 - 0.05),
        0xe76f51,
    );
    m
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
                self.lines.push(t0 + share * (clock_s - t0));
            }
        }
        self.last = Some((past_line_m, clock_s));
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
    /// A camera to film the rider with.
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
    if has.riding && has.laps > 0 && running.is_some_and(|s| s < AFTER_LAP_S) {
        return Page::Laps;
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
    if has.riding && has.live {
        pages.extend(LIVE_VIEWS.map(|view| (Page::Live(view), LIVE_S)));
    }
    let total: f64 = pages.iter().map(|(_, s)| s).sum();
    let mut at = seconds.rem_euclid(total);
    for (page, long) in &pages {
        if at < *long {
            return *page;
        }
        at -= long;
    }
    pages[0].0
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
        for (n, c) in plain(text).chars().enumerate() {
            let left = x + n as i32 * 6 * scale;
            for (row, line) in glyph(c).iter().enumerate() {
                for (column, on) in line.chars().enumerate() {
                    if on != '#' {
                        continue;
                    }
                    for dy in 0..scale {
                        for dx in 0..scale {
                            self.light(
                                left + column as i32 * scale + dx,
                                y + row as i32 * scale + dy,
                                color,
                            );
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

/// The first `n` letters of `text`.
fn cut(text: &str, n: usize) -> String {
    plain(text).chars().take(n).collect()
}

/// A lap's time to the tenth, in the language's way: `18,7`, `1:02,4`.
pub fn lap_text(seconds: f64) -> String {
    tenths_text((seconds.max(0.0) * 10.0).round() as u64)
}

fn tenths_text(ds: u64) -> String {
    let point = i18n::number(0.5, 1).chars().nth(1).unwrap_or('.');
    let (minutes, rest) = (ds / 600, ds % 600);
    let (seconds, tenth) = (rest / 10, rest % 10);
    if minutes > 0 {
        format!("{minutes}:{seconds:02}{point}{tenth}")
    } else {
        format!("{seconds}{point}{tenth}")
    }
}

/// A time of the board: to the tenth where the server knows it.
pub fn time_text(time: &Time) -> String {
    match time.time_ds {
        Some(ds) => tenths_text(u64::from(ds)),
        None if time.time_s >= 60 => format!("{}:{:02}", time.time_s / 60, time.time_s % 60),
        None => time.time_s.to_string(),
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
                for (row, time) in rows.iter().enumerate() {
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
                    f.write(&cut(&time.rider.display_name, 11), 32, y, 1, ink);
                    f.ending(&time_text(time), 137, y, figures);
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
            ..riding
        };
        let shown: Vec<Page> = (0..80).map(|s| page(f64::from(s), menus, None)).collect();
        assert!(shown.contains(&Page::Welcome));
        assert!(
            !shown
                .iter()
                .any(|p| matches!(p, Page::Live(_) | Page::Laps))
        );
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
    fn times_are_written_to_the_tenth_in_the_language() {
        assert_eq!(lap_text(18.66), "18,7");
        assert_eq!(lap_text(62.4), "1:02,4");
        assert_eq!(time_text(&time(1, "a", None, None)), "19");
    }

    #[test]
    fn every_page_lights_something_and_the_live_leaves_the_picture_free() {
        let laps = ridden(12.5, 0.1, 70.0);
        let shown = Shown {
            laps: &laps,
            board: None,
            me: None,
            hour: 9.25,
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
    fn the_screen_stands_behind_the_back_straight_facing_the_stand() {
        let (foot, turn) = placed();
        let wall_z = RADIUS_M + WIDTH_M * BANK_STRAIGHT_DEG.to_radians().cos();
        assert!(foot.z > wall_z + 1.0);
        assert!(foot.z + DEPTH_M < wall_z + crate::life::PROMENADE_M - 2.0);
        // Its face, +z turned, looks to -z: the stand.
        let face = Quat::from_rotation_y(turn) * Vec3::Z;
        assert!(face.z < -0.99);
        // Its lights' bottom over the wall's top, as the stand sees it.
        let wall_top = WIDTH_M * BANK_STRAIGHT_DEG.to_radians().sin() + 1.0;
        assert!(BOTTOM_M > wall_top + 0.5);
        assert!(mesh().triangle_count() > 30);
    }
}
