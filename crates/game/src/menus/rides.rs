//! What was ridden: the latest rides on the home page and the list of
//! them, and one of them looked at closely, with its file to take
//! elsewhere and its way to Strava.

use std::fs;
use std::path::{Path, PathBuf};

use directories::UserDirs;
use rustine_net::activity::{ActivityDetail, ActivitySummary, Samples, Source, fit, garmin_fit};
use rustine_net::connections::{Export, ExportError, ExportState};
use rustine_net::social::Bravos;

use super::settings::strava_page;
use super::{Menus, Reply, Screen};
use crate::api::Client;
use crate::clock;
use crate::config::Config;
use crate::i18n::{number, t};
use crate::{tr, trn};

/// As many rides as the home page shows.
pub const LATEST: usize = 4;
/// As many rides as the list of rides holds: those asked of the server.
pub const LISTED: usize = 30;
/// What the home page adds up: the rides of the last seven days.
const WEEK_S: i64 = 7 * 86_400;

/// The texts that name the months, January first.
pub(crate) const MONTHS: [&str; 12] = [
    "month.january",
    "month.february",
    "month.march",
    "month.april",
    "month.may",
    "month.june",
    "month.july",
    "month.august",
    "month.september",
    "month.october",
    "month.november",
    "month.december",
];

/// Where a file is handed over by hand: the pages of the two sites most
/// rides go to. Garmin offers independent applications no other way in.
pub const GARMIN_IMPORT: &str = "https://connect.garmin.com/app/import-data";
pub const STRAVA_IMPORT: &str = "https://www.strava.com/upload/select";

/// Seconds between two looks at a ride on its way to Strava.
const LOOK_EVERY_S: f64 = 3.0;

/// The rides of the rider logged in, as far as the menus know them.
#[derive(Default)]
pub struct Rides {
    /// The latest, the most recent first; none until the server said.
    pub latest: Option<Vec<ActivitySummary>>,
    /// The server could not say.
    pub failed: bool,
    /// The one being looked at.
    pub shown: Option<Shown>,
    /// The screen it was opened from, to go back to: the home page (none)
    /// or the list.
    pub back: Option<Screen>,
    /// How many rides this game had sent when the list was last asked for.
    pub sent_seen: usize,
}

/// A ride being looked at.
pub struct Shown {
    pub summary: ActivitySummary,
    /// Its seconds, once the server gave them.
    pub detail: Option<ActivityDetail>,
    /// Why they will not come.
    pub failed: Option<String>,
    /// Deleting it was asked for, and waits for a yes.
    pub confirm: bool,
    /// Where its file was saved.
    pub notice: Option<String>,
    /// Who gave it a bravo, once the server said (only asked for a ride
    /// that has some).
    pub bravos: Option<Bravos>,
    /// When to ask again where it stands at Strava, while it is on its
    /// way there.
    next_look: f64,
}

impl Shown {
    pub fn new(summary: ActivitySummary) -> Self {
        Self {
            summary,
            detail: None,
            failed: None,
            confirm: false,
            notice: None,
            bravos: None,
            next_look: 0.0,
        }
    }
}

impl Rides {
    /// A ride's standing at Strava changed: wherever the ride shows.
    pub fn set_export(&mut self, id: i64, export: Export) {
        if let Some(shown) = self.shown.as_mut().filter(|s| s.summary.id == id) {
            shown.summary.strava = Some(export.clone());
        }
        let listed = self.latest.iter_mut().flatten().find(|ride| ride.id == id);
        if let Some(ride) = listed {
            ride.strava = Some(export);
        }
    }
}

/// What the menu says of the latest rides.
pub enum Latest<'a> {
    /// Still asking.
    Waiting,
    /// The server could not say.
    Failed,
    None,
    Rides(&'a [ActivitySummary]),
}

impl Rides {
    /// The few the home page shows.
    pub fn latest(&self) -> Latest<'_> {
        self.first(LATEST)
    }

    /// All of those the server gave, for the list.
    pub fn listed(&self) -> Latest<'_> {
        self.first(LISTED)
    }

    fn first(&self, count: usize) -> Latest<'_> {
        match &self.latest {
            Some(list) if list.is_empty() => Latest::None,
            Some(list) => Latest::Rides(&list[..list.len().min(count)]),
            None if self.failed => Latest::Failed,
            None => Latest::Waiting,
        }
    }
}

/// What the rides of the last seven days add up to.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Week {
    pub rides: usize,
    pub distance_m: f32,
    pub moving_s: u32,
    pub climb_m: f32,
}

/// The rides started in the seven days before `now` (seconds since
/// 1970), as far as the list goes.
pub fn week(rides: &[ActivitySummary], now: i64) -> Week {
    rides
        .iter()
        .filter(|ride| (0..WEEK_S).contains(&(now - ride.started_at)))
        .fold(Week::default(), |week, ride| Week {
            rides: week.rides + 1,
            distance_m: week.distance_m + ride.distance_m,
            moving_s: week.moving_s + ride.moving_s,
            climb_m: week.climb_m + ride.climb_m,
        })
}

/// A ride's day, as a line of the list says it.
pub fn day(ride: &ActivitySummary) -> String {
    day_of(ride.started_at, ride.utc_offset_s)
}

/// The day of a ride started at `started_at`, `utc_offset_s` east of UTC.
pub fn day_of(started_at: i64, utc_offset_s: Option<i32>) -> String {
    let at = started_at_on(started_at, utc_offset_s);
    tr!("activity.day", day = at.day, month = month(&at))
}

/// How many rides this computer still holds for the server, in words.
pub fn waiting(count: usize) -> Option<String> {
    (count > 0).then(|| trn!("menu.rides_waiting", count))
}

/// Why a ride is not at Strava, in the player's words.
pub fn failure(export: &Export) -> String {
    match export.error {
        Some(ExportError::NotLinked) => t("activity.strava_not_linked").to_string(),
        Some(ExportError::Unauthorized) => t("activity.strava_unauthorized").to_string(),
        Some(ExportError::Unreachable) => t("activity.strava_unreachable").to_string(),
        Some(ExportError::Refused) => match export.detail.as_deref() {
            Some(detail) => tr!("activity.strava_refused", detail = detail),
            None => t("activity.strava_failed").to_string(),
        },
        Some(ExportError::Unknown) | None => t("activity.strava_failed").to_string(),
    }
}

/// When a ride started, on the clock it was ridden by.
fn started(ride: &ActivitySummary) -> clock::Shown {
    started_at_on(ride.started_at, ride.utc_offset_s)
}

fn started_at_on(started_at: i64, utc_offset_s: Option<i32>) -> clock::Shown {
    let offset = utc_offset_s.unwrap_or_else(|| clock::local_offset_s(started_at));
    clock::shown(started_at, offset)
}

fn month(at: &clock::Shown) -> &'static str {
    t(MONTHS[(at.month as usize).clamp(1, 12) - 1])
}

/// A ride in a line of the menu: its day, how far, how long, how high.
pub fn brief(ride: &ActivitySummary) -> String {
    brief_of(&day(ride), ride.distance_m, ride.moving_s, ride.climb_m)
}

/// A ride's day, how far, how long, how high, in a line.
pub fn brief_of(day: &str, distance_m: f32, moving_s: u32, climb_m: f32) -> String {
    let km = number(f64::from(distance_m) / 1000.0, 1);
    let time = clock::span(moving_s);
    if climb_m >= 1.0 {
        tr!(
            "menu.ride_detail_climb",
            day = day,
            km = km,
            time = time,
            climb = format!("{climb_m:.0}")
        )
    } else {
        tr!("menu.ride_detail", day = day, km = km, time = time)
    }
}

/// The bravos the rider's followers gave a ride, and, once the server
/// said, who: none without any.
pub fn bravos_line(shown: &Shown) -> Option<String> {
    let count = shown.summary.bravos;
    if count == 0 {
        return None;
    }
    Some(match &shown.bravos {
        Some(bravos) if !bravos.who.is_empty() => {
            let who: Vec<&str> = bravos.who.iter().map(|r| r.display_name.as_str()).collect();
            trn!("activity.bravos_who", bravos.count, who = who.join(", "))
        }
        _ => trn!("activity.bravos", count),
    })
}

/// The session a ride followed, as the server judged it: its name, its
/// score and its stars, and how much of it the trainer held the power;
/// none for a ride that followed none.
pub fn session_lines(ride: &ActivitySummary) -> Option<(String, Option<String>)> {
    let session = ride.session.as_ref()?;
    let stars: String = (0..3)
        .map(|k| {
            if k < rustine_workout::run::stars(session.score) {
                '★'
            } else {
                '☆'
            }
        })
        .collect();
    let line = if session.key.is_empty() {
        tr!("activity.session_own", score = session.score, stars = stars)
    } else {
        tr!(
            "activity.session",
            name = crate::workouts::name(&session.key),
            score = session.score,
            stars = stars
        )
    };
    let erg = (session.erg_pm > 0).then(|| {
        tr!(
            "session_done.erg",
            pct = (u32::from(session.erg_pm) + 5) / 10
        )
    });
    Some((line, erg))
}

/// The day and the time a ride started, and what its power came from.
pub fn headline(ride: &ActivitySummary) -> String {
    let at = started(ride);
    let when = tr!(
        "activity.when",
        day = at.day,
        month = month(&at),
        year = at.year,
        hour = at.hour,
        minute = format!("{:02}", at.minute)
    );
    match ride.source {
        Source::Trainer => tr!("activity.on_trainer", when = when),
        Source::Keyboard => tr!("activity.on_keyboard", when = when),
        Source::Estimated => tr!("activity.estimated", when = when),
        Source::Simulated => tr!("activity.simulated", when = when),
        Source::Unknown => when,
    }
}

/// What a ride adds up to: a name, a number, its unit.
pub fn figures(ride: &ActivitySummary) -> Vec<(&'static str, String, &'static str)> {
    let whole = |value: f32| format!("{value:.0}");
    let mut all = vec![
        (
            t("activity.distance"),
            number(f64::from(ride.distance_m) / 1000.0, 1),
            "km",
        ),
        (t("activity.time"), clock::span(ride.moving_s), ""),
    ];
    if ride.climb_m >= 1.0 {
        all.push((t("activity.climb"), whole(ride.climb_m), "m"));
    }
    if ride.moving_s > 0 {
        let kmh = f64::from(ride.distance_m) / f64::from(ride.moving_s) * 3.6;
        all.push((t("activity.speed"), number(kmh, 1), "km/h"));
    }
    if let Some(watts) = ride.avg_power_w {
        all.push((t("activity.power"), watts.to_string(), "W"));
    }
    if let Some(watts) = ride.max_power_w {
        all.push((t("activity.power_max"), watts.to_string(), "W"));
    }
    if let Some(rpm) = ride.avg_cadence_rpm {
        all.push((
            t("activity.cadence"),
            rpm.to_string(),
            t("hud.cadence_unit"),
        ));
    }
    if let Some(bpm) = ride.avg_heart_bpm {
        all.push((t("activity.heart"), bpm.to_string(), "bpm"));
    }
    if let Some(bpm) = ride.max_heart_bpm {
        all.push((t("activity.heart_max"), bpm.to_string(), "bpm"));
    }
    all.push((t("activity.energy"), ride.energy_kj.to_string(), "kJ"));
    all
}

/// A column of a ride brought down to at most `points` values: the mean
/// of each stretch.
pub fn means<T: Copy + Into<f64>>(values: &[T], points: usize) -> Vec<f32> {
    let points = points.clamp(1, values.len().max(1));
    (0..points)
        .filter_map(|k| {
            let from = k * values.len() / points;
            let to = ((k + 1) * values.len() / points).clamp(from, values.len());
            let stretch = &values[from..to];
            let sum: f64 = stretch.iter().map(|v| (*v).into()).sum();
            (!stretch.is_empty()).then_some((sum / stretch.len() as f64) as f32)
        })
        .collect()
}

/// The heart, without the holes a strap leaves: a second that says
/// nothing takes the one before.
pub fn beats(heart_bpm: &[u8]) -> Vec<u8> {
    let first = heart_bpm.iter().copied().find(|bpm| *bpm > 0).unwrap_or(0);
    heart_bpm
        .iter()
        .scan(first, |last, bpm| {
            if *bpm > 0 {
                *last = *bpm;
            }
            Some(*last)
        })
        .collect()
}

fn bounds(values: &[f32]) -> (f32, f32) {
    values.iter().fold((f32::MAX, f32::MIN), |(low, high), v| {
        (low.min(*v), high.max(*v))
    })
}

/// A ride's chart, from its first second to its last, each part from 0
/// (bottom, left) to 1 (top, right): the ground it went over (a bar for
/// each point, its top), and over it the power and the heart, each to its
/// own scale.
pub struct Chart {
    pub ground: Vec<f32>,
    pub power: Vec<f32>,
    /// None without a heart strap.
    pub heart: Option<Vec<f32>>,
}

impl Chart {
    /// For `points` points across.
    pub fn of(samples: &Samples, points: usize) -> Self {
        let ground = means(&samples.altitude_dm, points);
        let ground = if ground.is_empty() {
            Vec::new()
        } else {
            let (low, high) = bounds(&ground);
            // Ten metres of relief at least: a flat road is drawn flat.
            let span = (high - low).max(100.0);
            ground
                .iter()
                .map(|dm| 0.08 + 0.55 * (dm - low) / span)
                .collect()
        };
        let scaled = |values: Vec<f32>, low: f32, high: f32| {
            let span = (high - low).max(1.0);
            values
                .iter()
                .map(|value| ((value - low) / span).clamp(0.0, 1.0))
                .collect::<Vec<_>>()
        };
        let heart = means(&beats(&samples.heart_bpm), points);
        let heart = heart.iter().any(|bpm| *bpm > 0.0).then(|| {
            let (low, high) = bounds(&heart);
            scaled(heart.clone(), low - 25.0, high + 5.0)
        });
        let power = means(&samples.power_w, points);
        let (_, most) = bounds(&power);
        let power = scaled(power, 0.0, most.max(100.0) * 1.05);
        Self {
            ground,
            power,
            heart,
        }
    }
}

/// Where a ride's file goes: the player's downloads, where files to hand
/// to a website are looked for; else beside the game's own files.
fn export_dir() -> Option<PathBuf> {
    UserDirs::new()
        .and_then(|dirs| dirs.download_dir().map(Path::to_path_buf))
        .or_else(|| crate::folders::data().map(|dir| dir.join("exports")))
}

/// The name of a ride's file: the day and the time it started.
pub fn file_name(ride: &ActivitySummary) -> String {
    let at = started(ride);
    format!(
        "rustine-{:04}-{:02}-{:02}-{:02}{:02}.fit",
        at.year, at.month, at.day, at.hour, at.minute
    )
}

/// Writes the ride as a FIT file, with or without where it went, and
/// says where the file is. For Garmin Connect, the file says it comes
/// from a Garmin device, or the ride would not count in the rider's
/// training load there (`rustine_proto::fit::Maker::GarminEdge830`).
fn save(detail: &ActivityDetail, position: bool, for_garmin: bool) -> Result<PathBuf, String> {
    let dir = export_dir().ok_or_else(|| "no directory".to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(file_name(&detail.summary));
    let file = if for_garmin {
        garmin_fit(detail, position)
    } else {
        fit(detail, position)
    };
    fs::write(&path, file).map_err(|e| e.to_string())?;
    Ok(path)
}

/// What the ride's screen says once its file is written: where it is; for
/// Garmin Connect, which file to drop onto its import page.
fn written(path: &Path, for_garmin: bool) -> String {
    if for_garmin {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        tr!("activity.garmin_ready", file = name)
    } else {
        tr!("activity.saved", file = path.display())
    }
}

/// What the ride's screen offers about Strava.
pub enum StravaLine {
    /// The server has no application there.
    Nothing,
    /// On its way.
    Queued,
    /// There: the way to its page.
    Sent,
    /// Not there, why, and the way to send it again.
    Failed(String),
    /// Not sent yet: the way to send it (an account is linked).
    Send,
    /// Not sent, and no account linked: what to do.
    Hint,
}

impl Menus {
    /// What the ride's screen says of Strava.
    pub fn strava_line(&self) -> StravaLine {
        let offered = self.server_info.as_ref().is_some_and(|info| info.strava);
        let Some(shown) = &self.rides.shown else {
            return StravaLine::Nothing;
        };
        if !offered {
            return StravaLine::Nothing;
        }
        match shown
            .summary
            .strava
            .as_ref()
            .map(|export| (export, export.state))
        {
            Some((_, ExportState::Queued)) => StravaLine::Queued,
            Some((_, ExportState::Sent)) => StravaLine::Sent,
            Some((export, ExportState::Failed)) => StravaLine::Failed(failure(export)),
            Some((_, ExportState::Unknown)) => StravaLine::Nothing,
            None if self.settings.linked() => StravaLine::Send,
            None => StravaLine::Hint,
        }
    }

    /// While the ride looked at is on its way to Strava, asks after it now
    /// and then (`now`: the game's clock, seconds).
    pub fn look_after_strava(&mut self, config: &Config, now: f64) {
        let session = config.server.clone().zip(config.token.clone());
        let look = self.rides.shown.as_mut().and_then(|shown| {
            let on_its_way = shown
                .summary
                .strava
                .as_ref()
                .is_some_and(|export| export.state == ExportState::Queued);
            (on_its_way && now >= shown.next_look).then(|| {
                shown.next_look = now + LOOK_EVERY_S;
                shown.summary.id
            })
        });
        if let Some((id, (server, token))) = look.zip(session) {
            self.run_quietly(move || Reply::Export {
                id,
                asked: false,
                answer: Client::new(&server).export_state(&token, id),
            });
        }
    }

    /// Back from a ride to where it was opened.
    pub fn close_ride(&mut self) {
        self.rides.shown = None;
        self.error = None;
        self.screen = self.rides.back.take().unwrap_or(Screen::Menu);
    }

    /// Asks for a yes before deleting (`true`), or takes it back.
    pub fn confirm_delete(&mut self, asked: bool) {
        if let Some(shown) = &mut self.rides.shown {
            shown.confirm = asked;
        }
    }

    /// Writes the ride's file; says where it is, to show it.
    pub fn save_ride(&mut self) -> Option<PathBuf> {
        self.write_ride(false)
    }

    /// Writes the ride's file for Garmin Connect, which offers no other way
    /// in than its import page: says where it is, to show it beside that
    /// page, and which file to drop there.
    pub fn ride_to_garmin(&mut self) -> Option<PathBuf> {
        self.write_ride(true)
    }

    /// By touch (Android), the file written was handed to the tablet's
    /// downloads (`to`: their folder's name, else why not): what the ride's
    /// screen says in place of where the game wrote it.
    pub fn ride_handed(&mut self, file: &Path, to: Result<String, String>, for_garmin: bool) {
        let name = file.file_name().map_or_else(
            || file.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        match to {
            Ok(folder) => {
                if let Some(shown) = &mut self.rides.shown {
                    shown.notice = Some(if for_garmin {
                        tr!("activity.garmin_handed", file = name, folder = folder)
                    } else {
                        tr!("activity.handed", file = name, folder = folder)
                    });
                }
            }
            Err(why) => {
                if let Some(shown) = &mut self.rides.shown {
                    shown.notice = None;
                }
                self.error = Some(tr!("activity.save_failed", detail = why));
            }
        }
    }

    fn write_ride(&mut self, for_garmin: bool) -> Option<PathBuf> {
        let position = self.settings.with_position();
        let saved = self
            .rides
            .shown
            .as_ref()
            .and_then(|shown| shown.detail.as_ref())
            .map(|detail| save(detail, position, for_garmin));
        match saved {
            Some(Ok(path)) => {
                self.error = None;
                if let Some(shown) = &mut self.rides.shown {
                    shown.notice = Some(written(&path, for_garmin));
                }
                Some(path)
            }
            Some(Err(why)) => {
                self.error = Some(tr!("activity.save_failed", detail = why));
                None
            }
            None => None,
        }
    }

    /// Deletes the ride looked at.
    pub fn delete_ride(&mut self, config: &Config) {
        let session = config.server.clone().zip(config.token.clone());
        let id = self.rides.shown.as_ref().map(|shown| shown.summary.id);
        if let (Some(id), Some((server, token))) = (id, session) {
            self.run(move || {
                Reply::RideDeleted(id, Client::new(&server).delete_activity(&token, id))
            });
        }
    }

    /// Sends the ride looked at to Strava.
    pub fn send_to_strava(&mut self, config: &Config) {
        let session = config.server.clone().zip(config.token.clone());
        let Some(shown) = self.rides.shown.as_ref() else {
            return;
        };
        let id = shown.summary.id;
        // A sealed ride goes with its samples, opened here.
        let samples = match (shown.summary.sealed, &shown.detail) {
            (false, _) => None,
            (true, Some(detail)) if !detail.samples.is_empty() => Some(detail.samples.clone()),
            (true, _) => {
                self.error = Some(t("vault.ride_locked").to_string());
                return;
            }
        };
        if let Some((server, token)) = session {
            self.run(move || Reply::Export {
                id,
                asked: true,
                answer: Client::new(&server).export_to_strava(&token, id, samples.as_ref()),
            });
        }
    }

    /// The ride's page at Strava, which is at Strava: nothing else is
    /// opened.
    pub fn strava_page(&self) -> Option<String> {
        self.rides
            .shown
            .as_ref()
            .and_then(|shown| shown.summary.strava.as_ref())
            .and_then(|export| export.url.clone())
            .filter(|url| strava_page(url))
    }
}

/// Rides that are nobody's, to look at the screens that show some.
#[cfg(debug_assertions)]
pub fn preview() -> Rides {
    // Fifty-eight minutes over two hills.
    let mut samples = Samples::default();
    let mut metres = 0.0;
    for second in 0..3480 {
        let s = f64::from(second);
        let hill = (s / 554.0).sin();
        let speed = 7.6 - 2.6 * (s / 554.0).cos() + 0.4 * (s / 37.0).sin();
        metres += speed;
        samples.distance_dm.push((metres * 10.0) as u32);
        samples.speed_cms.push((speed * 100.0) as u16);
        let power = 195.0 + 55.0 * (s / 554.0).cos() + 22.0 * (s / 53.0).sin();
        samples
            .power_w
            .push((power + 12.0 * (s / 7.0).sin()) as u16);
        samples
            .cadence_rpm
            .push((86.0 + 6.0 * (s / 120.0).sin()) as u8);
        let heart = 141.0 + 16.0 * (s / 554.0 - 0.5).cos() + 3.0 * (s / 45.0).sin();
        samples.heart_bpm.push(heart as u8);
        let altitude = 152.0 + 85.0 * hill + 9.0 * (s / 170.0).sin();
        samples.altitude_dm.push((altitude * 10.0) as i32);
    }
    let ride = |id: i64, title: &str, started_at: i64, source: Source, samples: &Samples| {
        let totals = samples.totals();
        ActivitySummary {
            id,
            started_at,
            utc_offset_s: Some(3600),
            title: title.to_string(),
            route: None,
            country: None,
            source,
            elapsed_s: totals.elapsed_s,
            moving_s: totals.moving_s,
            distance_m: totals.distance_m,
            climb_m: totals.climb_m,
            avg_power_w: totals.avg_power_w,
            max_power_w: totals.max_power_w,
            avg_heart_bpm: totals.avg_heart_bpm,
            max_heart_bpm: totals.max_heart_bpm,
            avg_cadence_rpm: totals.avg_cadence_rpm,
            energy_kj: totals.energy_kj,
            has_position: samples.has_position(),
            strava: None,
            bravos: 0,
            sealed: false,
            session: None,
        }
    };
    // Shorter ones, and one on the track: no hill there.
    let part = |seconds: usize, flat: bool| Samples {
        distance_dm: samples.distance_dm[..seconds].to_vec(),
        speed_cms: samples.speed_cms[..seconds].to_vec(),
        power_w: samples.power_w[..seconds].to_vec(),
        cadence_rpm: samples.cadence_rpm[..seconds].to_vec(),
        heart_bpm: samples.heart_bpm[..seconds].to_vec(),
        altitude_dm: if flat {
            Vec::new()
        } else {
            samples.altitude_dm[..seconds].to_vec()
        },
        ..Samples::default()
    };
    // Tuesday 10 November 2026, 18:42 in Paris, and the days before.
    let evening = 1_794_332_520;
    let day = 86_400;
    let mut hills = ride(5, "La corniche", evening, Source::Trainer, &samples);
    hills.strava = Some(Export {
        state: ExportState::Sent,
        url: Some("https://www.strava.com/activities/1".to_string()),
        ..Export::default()
    });
    let latest = vec![
        hills.clone(),
        ride(
            4,
            t("routes.velodrome"),
            evening - day - 3_000,
            Source::Trainer,
            &part(1500, true),
        ),
        ride(
            3,
            "Tour du lac",
            evening - 3 * day + 2_000,
            Source::Trainer,
            &part(2700, false),
        ),
        ride(
            2,
            "Les trois clochers",
            evening - 6 * day,
            Source::Keyboard,
            &part(900, false),
        ),
        ride(
            1,
            "Tour du lac",
            evening - 9 * day - 7_000,
            Source::Trainer,
            &part(3100, false),
        ),
    ];
    Rides {
        latest: Some(latest),
        failed: false,
        back: None,
        shown: Some(Shown {
            detail: Some(ActivityDetail {
                summary: hills.clone(),
                samples,
                client_id: None,
                seal: None,
            }),
            ..Shown::new(hills)
        }),
        sent_seen: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ride() -> ActivitySummary {
        ActivitySummary {
            id: 7,
            // 2026-11-11 08:05 UTC.
            started_at: 1_794_384_300,
            utc_offset_s: Some(3600),
            title: "Tour du lac".to_string(),
            route: Some("Tour du lac".to_string()),
            country: Some("FR".to_string()),
            source: Source::Trainer,
            elapsed_s: 3800,
            moving_s: 3723,
            distance_m: 24_640.0,
            climb_m: 180.4,
            avg_power_w: Some(185),
            max_power_w: Some(420),
            avg_heart_bpm: None,
            max_heart_bpm: None,
            avg_cadence_rpm: Some(88),
            energy_kj: 703,
            has_position: true,
            strava: None,
            bravos: 0,
            sealed: false,
            session: None,
        }
    }

    #[test]
    fn a_ride_says_the_session_it_followed_as_the_server_judged_it() {
        assert_eq!(session_lines(&ride()), None);
        let judged = rustine_net::activity::SessionResult {
            key: "seiler_4x8".to_string(),
            ftp_w: 250,
            score: 87,
            power_pm: Some(880),
            cadence_pm: None,
            completion_pm: 1000,
            erg_pm: 0,
        };
        let followed = ActivitySummary {
            session: Some(judged.clone()),
            ..ride()
        };
        assert_eq!(
            session_lines(&followed),
            Some(("Séance Seiler 4 × 8 : 87/100 ★★☆".to_string(), None))
        );
        // The rider's own, held by the trainer most of it.
        let own = ActivitySummary {
            session: Some(rustine_net::activity::SessionResult {
                key: String::new(),
                erg_pm: 904,
                ..judged
            }),
            ..ride()
        };
        let (line, erg) = session_lines(&own).unwrap();
        assert_eq!(line, "Ta séance : 87/100 ★★☆");
        assert!(erg.unwrap().contains("90 %"));
    }

    #[test]
    fn a_ride_says_its_bravos_and_who_gave_them() {
        let mut shown = Shown::new(ride());
        assert_eq!(bravos_line(&shown), None);
        shown.summary.bravos = 2;
        assert_eq!(bravos_line(&shown).as_deref(), Some("2 bravos"));
        let who = |name: &str| rustine_net::social::Rider {
            username: name.to_lowercase(),
            display_name: name.to_string(),
            country: None,
        };
        shown.bravos = Some(Bravos {
            count: 2,
            given: false,
            who: vec![who("Léa"), who("Tom")],
        });
        assert_eq!(bravos_line(&shown).as_deref(), Some("2 bravos : Léa, Tom"));
    }

    #[test]
    fn the_week_adds_up_the_last_seven_days() {
        let at = |started_at: i64, distance_m: f32| ActivitySummary {
            started_at,
            distance_m,
            ..ride()
        };
        let now = 1_794_384_300 + 3600;
        let day = 86_400;
        let rides = [
            at(now - 3600, 24_640.0),
            at(now - 6 * day, 10_000.0),
            // Eight days ago, and one said to be to come: not this week.
            at(now - 8 * day, 50_000.0),
            at(now + 60, 5_000.0),
        ];
        let w = week(&rides, now);
        assert_eq!(w.rides, 2);
        assert_eq!(w.distance_m, 34_640.0);
        assert_eq!(w.moving_s, 2 * 3723);
        assert_eq!(week(&[], now), Week::default());
    }

    #[test]
    fn the_home_page_shows_a_few_and_the_list_all() {
        let mut rides = Rides::default();
        assert!(matches!(rides.latest(), Latest::Waiting));
        rides.latest = Some((0..12).map(|id| ActivitySummary { id, ..ride() }).collect());
        let Latest::Rides(few) = rides.latest() else {
            panic!("rides")
        };
        assert_eq!(few.len(), LATEST);
        let Latest::Rides(all) = rides.listed() else {
            panic!("rides")
        };
        assert_eq!(all.len(), 12);
    }

    #[test]
    fn a_ride_goes_back_where_it_was_opened() {
        let mut m = Menus {
            screen: Screen::Rides,
            ..Menus::default()
        };
        m.open_ride(ride(), None);
        assert_eq!(m.screen, Screen::Activity);
        m.close_ride();
        assert_eq!(m.screen, Screen::Rides);
        m.screen = Screen::Menu;
        m.open_ride(ride(), None);
        m.close_ride();
        assert_eq!(m.screen, Screen::Menu);
        assert_eq!(day(&ride()), "11 novembre");
    }

    #[test]
    fn a_ride_that_did_not_get_to_strava_says_why() {
        let failed = |error, detail: Option<&str>| Export {
            state: ExportState::Failed,
            error,
            detail: detail.map(str::to_string),
            ..Export::default()
        };
        assert_eq!(
            failure(&failed(
                Some(ExportError::Refused),
                Some("The file is empty")
            )),
            "Strava n'en a pas voulu : The file is empty"
        );
        assert_eq!(
            failure(&failed(Some(ExportError::Unauthorized), None)),
            "Pas envoyée : Strava ne reconnaît plus le lien. Relie ton compte dans Paramètres."
        );
        for odd in [Some(ExportError::Unknown), None, Some(ExportError::Refused)] {
            assert_eq!(failure(&failed(odd, None)), "Pas envoyée vers Strava.");
        }
        let mut rides = Rides {
            latest: Some(vec![ride()]),
            shown: Some(Shown::new(ride())),
            ..Rides::default()
        };
        let sent = Export {
            state: ExportState::Sent,
            ..Export::default()
        };
        rides.set_export(7, sent.clone());
        rides.set_export(8, failed(None, None));
        assert_eq!(rides.shown.unwrap().summary.strava, Some(sent.clone()));
        assert_eq!(rides.latest.unwrap()[0].strava, Some(sent));
    }

    #[test]
    fn every_month_has_its_name() {
        for key in MONTHS {
            assert_ne!(t(key), key);
        }
    }

    #[test]
    fn a_ride_is_told_in_a_line_and_in_a_headline() {
        let ride = ride();
        assert_eq!(brief(&ride), "11 novembre · 24,6 km · 1:02:03 · 180 m D+");
        assert_eq!(headline(&ride), "11 novembre 2026 à 9:05 · au home-trainer");
        let flat = ActivitySummary {
            climb_m: 0.0,
            source: Source::Unknown,
            ..ride.clone()
        };
        assert_eq!(brief(&flat), "11 novembre · 24,6 km · 1:02:03");
        assert_eq!(headline(&flat), "11 novembre 2026 à 9:05");
        assert_eq!(file_name(&ride), "rustine-2026-11-11-0905.fit");
    }

    #[test]
    fn only_what_a_ride_has_is_shown() {
        let ride = ride();
        let names: Vec<&str> = figures(&ride).iter().map(|f| f.0).collect();
        assert_eq!(
            names,
            [
                "DISTANCE",
                "TEMPS",
                "DÉNIVELÉ",
                "VITESSE MOY.",
                "PUISSANCE MOY.",
                "PUISSANCE MAX",
                "CADENCE MOY.",
                "ÉNERGIE"
            ]
        );
        let speed = &figures(&ride)[3];
        assert_eq!((speed.1.as_str(), speed.2), ("23,8", "km/h"));
        let with_strap = ActivitySummary {
            avg_heart_bpm: Some(142),
            max_heart_bpm: Some(171),
            ..ride
        };
        assert_eq!(figures(&with_strap).len(), 10);
    }

    #[test]
    fn a_chart_takes_the_mean_of_each_stretch() {
        let values: Vec<u16> = (0..100).collect();
        assert_eq!(means(&values, 4), [12.0, 37.0, 62.0, 87.0]);
        assert_eq!(means(&[5u8, 7], 10), [5.0, 7.0]);
        assert!(means::<u8>(&[], 10).is_empty());
        assert_eq!(
            beats(&[0, 0, 120, 0, 125, 0]),
            [120, 120, 120, 120, 125, 125]
        );
        assert_eq!(beats(&[0, 0]), [0, 0]);
    }

    #[test]
    fn a_file_for_garmin_says_which_to_drop_onto_its_page() {
        let path = Path::new("/home/someone/Downloads/rustine-2026-11-17-1830.fit");
        let garmin = written(path, true);
        assert!(
            garmin.contains("rustine-2026-11-17-1830.fit") && garmin.contains("Garmin Connect")
        );
        assert!(!garmin.contains("/home/someone"));
        assert!(written(path, false).contains("/home/someone/Downloads"));
    }
}
