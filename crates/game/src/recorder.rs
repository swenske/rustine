//! What is kept of a ride with an account: a line a second, written to a
//! journal as the ride goes, then sent to the server.
//!
//! The journal is what is sent: when a ride ends, at the next login, or
//! when the game starts again after a window closed in the middle of a
//! ride. A journal stays on this computer until its server has taken it;
//! it is tied to the account and the server it was ridden for, and is not
//! sent to another.
//!
//! A ride starts being kept when the rider first moves, and what it keeps
//! ends when the rider last moved: waiting at the roadside is not riding.
//! Time is the ride's own (a slow computer stretches it, it does not skip
//! seconds), one line for each of its seconds (`ride::Seconds`). Once it
//! is over, its title says its laps, when it has more than one
//! ([`titled`]). A ride that follows a session says which in its first
//! line, and where the rider went on to the next step early (`skip`), for
//! the server to judge it as the game did.

//!
//! What the game shell does: start a recording when a ride starts, write
//! each second, finish when the ride ends, and try again on the menu.

use std::collections::hash_map::RandomState;
use std::fs::{self, File, TryLockError};
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use rustine_net::activity::{Climb, MAX_TITLE_CHARS, NewActivity, Samples, Source, Souvenir};
use rustine_workout::WorkoutRun;
use rustine_world::Route;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::api::{ApiError, Client};
use crate::i18n::t;
use crate::ride::{PowerSource, RideSession, Seconds, second_of};
use crate::{clock, tr, trn, velodrome};

/// The first line of a journal: whose ride it is, and what it is called.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Head {
    server: String,
    username: String,
    id: String,
    started_at: i64,
    utc_offset_s: i32,
    title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    route: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    country: Option<String>,
    /// The route's length, whole metres: which route, and its laps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    route_length_m: Option<u32>,
    /// Where along the route the ride began, when not on its line
    /// (`RideSession::began_m`): its laps are timed from the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    route_from_m: Option<u32>,
    /// Its climbs, where they are timed (`poi::climb_spans`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    climbs: Vec<Climb>,
    /// The session it follows, as it starts (`session.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    workout: Option<WorkoutRun>,
    /// Ridden with friends who stay together (`crate::meetup`): it makes
    /// no time on a board.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    together: bool,
}

/// One second of a ride, as a journal's line holds it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Second {
    distance_dm: u32,
    speed_cms: u16,
    power_w: u16,
    cadence_rpm: u8,
    heart_bpm: Option<u8>,
    altitude_dm: Option<i32>,
    position: Option<(i32, i32)>,
    source: Source,
    /// How much of the grade the trainer followed; none in a journal of a
    /// game before 0.50.
    grade_pct: Option<u8>,
}

impl Second {
    fn line(&self) -> String {
        let or_nothing = |value: Option<i64>| value.map_or(String::new(), |v| v.to_string());
        format!(
            "{},{},{},{},{},{},{},{},{},{}",
            self.distance_dm,
            self.speed_cms,
            self.power_w,
            self.cadence_rpm,
            or_nothing(self.heart_bpm.map(i64::from)),
            or_nothing(self.altitude_dm.map(i64::from)),
            or_nothing(self.position.map(|p| i64::from(p.0))),
            or_nothing(self.position.map(|p| i64::from(p.1))),
            self.source.as_str(),
            or_nothing(self.grade_pct.map(i64::from)),
        )
    }

    fn read(line: &str) -> Option<Self> {
        // Games before 0.50 wrote nine parts, without the grade.
        let parts: Vec<&str> = line.split(',').collect();
        if parts.len() != 9 && parts.len() != 10 {
            return None;
        }
        let number = |k: usize| parts[k].parse::<i64>().ok();
        let position = match (number(6), number(7)) {
            (Some(lat), Some(lon)) => Some((i32::try_from(lat).ok()?, i32::try_from(lon).ok()?)),
            _ => None,
        };
        Some(Self {
            distance_dm: u32::try_from(number(0)?).ok()?,
            speed_cms: u16::try_from(number(1)?).ok()?,
            power_w: u16::try_from(number(2)?).ok()?,
            cadence_rpm: u8::try_from(number(3)?).ok()?,
            heart_bpm: number(4).and_then(|v| u8::try_from(v).ok()),
            altitude_dm: number(5).and_then(|v| i32::try_from(v).ok()),
            position,
            source: Source::from_text(parts[8]),
            grade_pct: parts
                .get(9)
                .and_then(|v| v.parse::<u8>().ok())
                .map(|pct| pct.min(100)),
        })
    }

    /// Not riding: stopped, and not pushing.
    fn still(&self) -> bool {
        self.speed_cms < 50 && self.power_w == 0
    }
}

/// A ride being kept.
struct Recording {
    head: Head,
    journal: Option<File>,
    path: PathBuf,
    /// The seconds written so far, from where the rider first moved.
    seconds: Seconds,
    /// What the ride saw (`souvenirs.rs`): each a line of the journal.
    souvenirs: Vec<Souvenir>,
    /// Steps of its session left before the rider set off.
    skipped_before: usize,
    /// Whether the trainer held the power asked (ERG) before the rider
    /// set off, said once the journal is opened.
    erg_before: Option<bool>,
    /// The laps of a warm-up on the track, kept as a ride of their own.
    warm_up: bool,
}

/// A journal's line that says what the ride saw: `souvenir,rainbow`.
const SOUVENIR: &str = "souvenir,";
/// A journal's line that says the rider went on to the next step of the
/// session there.
const SKIP: &str = "skip";
/// A journal's line that says the trainer took the power of the session
/// to hold there (`erg,1`, ERG), or let it go (`erg,0`).
const ERG: &str = "erg,";
/// A journal's last line, once the ride is over: what it is called, its
/// laps said (`title,Tour du lac (3 tours)`).
const TITLE: &str = "title,";

/// What a ride on `name` is called once over, `laps` ridden: the name,
/// and its laps from `from` of them; the name shortened if the whole would
/// be too long a title.
pub fn titled(name: &str, from: u32, laps: u32) -> String {
    if laps < from.max(1) {
        return name.to_string();
    }
    let title = trn!("ride_title.laps", laps, name = name);
    let over = title.chars().count().saturating_sub(MAX_TITLE_CHARS);
    if over == 0 {
        return title;
    }
    let kept = name.chars().count().saturating_sub(over + 1);
    let name: String = name.chars().take(kept).chain(['…']).collect();
    trn!("ride_title.laps", laps, name = name)
}

/// What a ride is called once over, `laps` ridden: on the velodrome (no
/// route), its laps from the first, whatever was ridden there (a warm-up,
/// a session, a ride of its own); on a road, a loop's from the second, and
/// a session's ride says the session, not the laps.
fn finished_title(head: &Head, warm_up: bool, laps: u32) -> String {
    let track = head.route.is_none();
    let laps = if head.workout.is_some() && !track {
        0
    } else {
        laps
    };
    let from = if warm_up || track { 1 } else { 2 };
    titled(&head.title, from, laps)
}

#[derive(Default)]
pub struct Recorder {
    ride: Option<Recording>,
    /// How many rides reached the server since the game started: the menu
    /// reads its list again when this changes.
    pub sent: Arc<AtomicUsize>,
    /// How many rides of the account logged in this computer still held
    /// when it last tried to send them: the menu says so.
    pub waiting: Arc<AtomicUsize>,
    /// The vault of the account logged in, once open: rides go sealed in it
    /// too (`crate::vault`).
    pub sealing: Arc<Mutex<Option<crate::vault::Open>>>,
}

/// Where the journals are: `%LOCALAPPDATA%\Rustine\data\rides` on Windows,
/// `~/.local/share/rustine/rides` on Linux.
fn dir() -> Option<PathBuf> {
    crate::folders::data().map(|dir| dir.join("rides"))
}

/// A name for a ride that no other ride has: 32 hexadecimal digits, from
/// what the standard library uses to key its tables.
fn new_id() -> String {
    let draw = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", draw(), draw())
}

/// A ride's journal read again as it is sent, before it is (once the
/// server has it, it is gone): let go first, as Windows' locks are no
/// mere word, and a journal still held could not be read there (games up
/// to 0.90 showed no summary on Windows).
fn read_back(journal: File, path: &Path) -> Option<NewActivity> {
    drop(journal);
    match read_journal(path) {
        Journal::Ride(_, ride) => Some(*ride),
        Journal::Going | Journal::Nothing => None,
    }
}

/// What a file of the journals' directory holds.
#[derive(Debug, PartialEq)]
enum Journal {
    /// A ride ready to send, and whose it is.
    Ride(Box<Head>, Box<NewActivity>),
    /// A ride still being written, by this game or by another window.
    Going,
    /// Nothing to send: not a journal, or too short a ride.
    Nothing,
}

// File locks are newer than the Rust the workspace names; the game's
// engine asks for a newer one still.
fn read_journal(path: &Path) -> Journal {
    let Ok(file) = File::open(path) else {
        return Journal::Nothing;
    };
    // A ride being written holds its journal (see `record`).
    if matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock)) {
        return Journal::Going;
    }
    match ride_of(file) {
        Some((head, ride)) => Journal::Ride(Box::new(head), Box::new(ride)),
        None => Journal::Nothing,
    }
}

/// A journal's ride, without the seconds spent standing at its end. None
/// for what is not a journal, or a ride too short to keep.
fn ride_of(file: File) -> Option<(Head, NewActivity)> {
    let mut lines = BufReader::new(file).lines();
    let head: Head = serde_json::from_str(&lines.next()?.ok()?).ok()?;
    // A line cut short by a crash ends the ride where it was whole. What
    // the ride saw is said between its seconds.
    let mut seconds: Vec<Second> = Vec::new();
    let mut souvenirs: Vec<Souvenir> = Vec::new();
    let mut skips: Vec<u32> = Vec::new();
    let (mut erg, mut in_erg) = (Vec::new(), false);
    let mut title = None;
    for line in lines.map_while(Result::ok) {
        if let Some(said) = line.strip_prefix(TITLE) {
            title = Some(said.to_string());
            continue;
        }
        if line == SKIP {
            skips.push(seconds.len() as u32);
            continue;
        }
        if let Some(said) = line.strip_prefix(ERG) {
            let on = said == "1";
            if on != in_erg {
                in_erg = on;
                erg.push(seconds.len() as u32);
            }
            continue;
        }
        if let Some(said) = line.strip_prefix(SOUVENIR) {
            let souvenir = Souvenir::from_text(said);
            if souvenir != Souvenir::Unknown && !souvenirs.contains(&souvenir) {
                souvenirs.push(souvenir);
            }
            continue;
        }
        // What a newer game says that this one does not know is let go;
        // a line cut short is the last.
        if let Some(second) = Second::read(&line) {
            seconds.push(second);
        }
    }
    while seconds.last().is_some_and(Second::still) {
        seconds.pop();
    }
    // The steps left during the seconds standing at the end changed
    // nothing: they are left early where the ride ends (and so is the
    // trainer's power held, or let go).
    let end = |at: &[u32]| at.iter().map(|s| (*s).min(seconds.len() as u32)).collect();
    let workout = head.workout.clone().map(|run| WorkoutRun {
        skips: end(&skips),
        erg: end(&erg),
        ..run
    });
    // A strap may miss a beat; a road has a height and a place all along,
    // or has none.
    let with_heart = seconds.iter().any(|s| s.heart_bpm.is_some());
    let with_altitude = seconds.iter().all(|s| s.altitude_dm.is_some());
    let with_position = seconds.iter().all(|s| s.position.is_some());
    let column = |with: bool, value: fn(&Second) -> i32| -> Vec<i32> {
        if with {
            seconds.iter().map(value).collect()
        } else {
            Vec::new()
        }
    };
    let samples = Samples {
        distance_dm: seconds.iter().map(|s| s.distance_dm).collect(),
        speed_cms: seconds.iter().map(|s| s.speed_cms).collect(),
        power_w: seconds.iter().map(|s| s.power_w).collect(),
        cadence_rpm: seconds.iter().map(|s| s.cadence_rpm).collect(),
        heart_bpm: if with_heart {
            seconds.iter().map(|s| s.heart_bpm.unwrap_or(0)).collect()
        } else {
            Vec::new()
        },
        altitude_dm: column(with_altitude, |s| s.altitude_dm.unwrap_or(0)),
        lat_e7: column(with_position, |s| s.position.map_or(0, |p| p.0)),
        lon_e7: column(with_position, |s| s.position.map_or(0, |p| p.1)),
        grade_pct: if seconds.iter().all(|s| s.grade_pct.is_some()) {
            seconds.iter().map(|s| s.grade_pct.unwrap_or(0)).collect()
        } else {
            Vec::new()
        },
    };
    if samples.check().is_err() || !samples.worth_keeping() {
        return None;
    }
    // Where the power came from: where most of its seconds did.
    let count = |source: Source| seconds.iter().filter(|s| s.source == source).count();
    let source = [
        Source::Trainer,
        Source::Estimated,
        Source::Keyboard,
        Source::Simulated,
    ]
    .into_iter()
    .max_by_key(|source| count(*source))
    .unwrap_or_default();
    let ride = NewActivity {
        together: head.together,
        workout,
        souvenirs,
        climbs: head.climbs.clone(),
        sealed: None,
        id: head.id.clone(),
        started_at: head.started_at,
        utc_offset_s: Some(head.utc_offset_s),
        // Its laps said, once it was over; else as it started.
        title: title.unwrap_or_else(|| head.title.clone()),
        route: head.route.clone(),
        country: head.country.clone(),
        source,
        route_length_m: head.route_length_m,
        route_from_m: head.route_from_m,
        samples,
    };
    Some((head, ride))
}

/// Whose journals to send, and where.
struct Errand {
    dir: PathBuf,
    server: String,
    token: String,
    username: String,
    sent: Arc<AtomicUsize>,
    waiting: Arc<AtomicUsize>,
    sealing: Arc<Mutex<Option<crate::vault::Open>>>,
}

/// Only one sending at a time: a ride that ends while the journals of the
/// last run are still going does not send them twice. What is asked
/// meanwhile waits in `NEXT`, the latest word only: the thread at work
/// takes it when it is done.
static SENDING: AtomicBool = AtomicBool::new(false);
static NEXT: Mutex<Option<Errand>> = Mutex::new(None);

/// What a look through the journals did.
#[derive(Debug, Default, PartialEq, Eq)]
struct Pass {
    /// Rides the server took.
    sent: usize,
    /// Rides of this account still here: not taken this time.
    waiting: usize,
}

/// What becomes of a journal once the server has answered.
#[derive(Debug, PartialEq, Eq)]
enum Fate {
    /// Kept by the server: the journal has done its work.
    Sent,
    /// Refused as it is, for good: set aside, not tried again.
    Refused,
    /// Not now (no network, a server in trouble, a session to renew).
    Later,
}

fn fate(answer: &Result<(), ApiError>) -> Fate {
    match answer {
        Ok(()) => Fate::Sent,
        Err(ApiError::Refused {
            status: 400 | 409 | 413 | 422,
            ..
        }) => Fate::Refused,
        Err(_) => Fate::Later,
    }
}

/// Sends the journals of this account on this server, each through
/// `send`, and tidies up after each.
fn send_journals(
    dir: &Path,
    server: &str,
    username: &str,
    send: impl Fn(&NewActivity) -> Result<(), ApiError>,
) -> Pass {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "rec"))
        .collect();
    files.sort();
    let mut pass = Pass::default();
    // Once the server could not be asked, the rest only gets counted.
    let mut reachable = true;
    for path in files {
        let (head, ride) = match read_journal(&path) {
            Journal::Ride(head, ride) => (head, ride),
            Journal::Going => continue,
            Journal::Nothing => {
                // Nothing worth sending, whoever it was for.
                let _ = fs::remove_file(&path);
                continue;
            }
        };
        if head.server != server || head.username != username {
            continue;
        }
        if !reachable {
            pass.waiting += 1;
            continue;
        }
        match fate(&send(&ride)) {
            Fate::Sent => {
                let _ = fs::remove_file(&path);
                pass.sent += 1;
            }
            Fate::Refused => {
                warn!("ride {} refused by the server: set aside", head.id);
                let _ = fs::rename(&path, path.with_extension("rejected"));
            }
            Fate::Later => {
                reachable = false;
                pass.waiting += 1;
            }
        }
    }
    pass
}

impl Errand {
    fn run(self) {
        let client = Client::patient(&self.server);
        let pass = send_journals(&self.dir, &self.server, &self.username, |ride| {
            // Sealed too, where the account's vault is open here: the
            // server keeps only that.
            let open = self
                .sealing
                .lock()
                .ok()
                .and_then(|open| open.clone())
                .filter(|open| open.username == self.username);
            let sealed = open.and_then(|open| {
                crate::vault::seal_ride(&open, &ride.id, &ride.samples)
                    .map_err(|e| warn!("{}", e.message()))
                    .ok()
            });
            let ride = match sealed {
                Some(sealed) => &NewActivity {
                    sealed: Some(sealed),
                    ..ride.clone()
                },
                None => ride,
            };
            client.keep_activity(&self.token, ride).map(|kept| {
                info!("ride kept by the server as number {}", kept.id);
            })
        });
        self.waiting.store(pass.waiting, Ordering::SeqCst);
        self.sent.fetch_add(pass.sent, Ordering::SeqCst);
    }
}

/// The thread that sends: one errand after the other, until none is left.
fn errands() {
    loop {
        let next = NEXT.lock().ok().and_then(|mut next| next.take());
        match next {
            Some(errand) => errand.run(),
            None => {
                SENDING.store(false, Ordering::SeqCst);
                // Asked for between that look and that word? Then this
                // thread goes on, unless another already took over.
                let asked = NEXT.lock().is_ok_and(|next| next.is_some());
                if !asked || SENDING.swap(true, Ordering::SeqCst) {
                    return;
                }
            }
        }
    }
}

impl Recorder {
    /// Sends, behind the player's back, the rides this computer still
    /// holds for this account.
    pub fn send_waiting(&self, server: &str, token: &str, username: &str) {
        let Some(dir) = dir() else {
            return;
        };
        let errand = Errand {
            dir,
            server: server.to_string(),
            token: token.to_string(),
            username: username.to_string(),
            sent: self.sent.clone(),
            waiting: self.waiting.clone(),
            sealing: self.sealing.clone(),
        };
        match NEXT.lock() {
            Ok(mut next) => *next = Some(errand),
            Err(_) => return,
        }
        if SENDING.swap(true, Ordering::SeqCst) {
            // The thread at work takes it when it is done.
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("rides".to_string())
            .spawn(errands);
        if spawned.is_err() {
            SENDING.store(false, Ordering::SeqCst);
        }
    }

    /// Another session: what waited was the last one's.
    pub fn forget_session(&self) {
        self.waiting.store(0, Ordering::SeqCst);
    }
}

/// Where the power of a second comes from.
fn source_of(source: PowerSource) -> Source {
    match source {
        PowerSource::Trainer => Source::Trainer,
        PowerSource::Estimated => Source::Estimated,
        PowerSource::Keyboard => Source::Keyboard,
        PowerSource::Simulated => Source::Simulated,
    }
}

impl Recorder {
    /// A ride starts: kept if it is to be (`keep`: a ride started from the
    /// menu of an account, on a server that keeps rides; not a demo, nor a
    /// try without an account), for this server and account. A
    /// `warm_up`'s laps of the track, kept as a ride of their own, are
    /// called so; a ride that follows a `session` (its name, and what it
    /// is) by its name and the road's.
    pub fn start(
        &mut self,
        keep: bool,
        server: Option<&str>,
        username: Option<&str>,
        route: Option<&Route>,
        warm_up: bool,
        session: Option<(&str, WorkoutRun)>,
    ) {
        self.ride = None;
        let (Some(server), Some(username), Some(dir)) = (server, username, dir()) else {
            return;
        };
        if !keep {
            return;
        }
        let id = new_id();
        let now = clock::now();
        self.ride = Some(Recording {
            head: Head {
                server: server.to_string(),
                username: username.to_string(),
                id: id.clone(),
                started_at: now,
                utc_offset_s: clock::local_offset_s(now),
                // In the rider's own language: the route's name, or the
                // track's (a warm-up's).
                title: {
                    let road = match route {
                        Some(route) => route.name.clone(),
                        None if warm_up => t("ride_title.warm_up").to_string(),
                        None => t("routes.velodrome").to_string(),
                    };
                    match &session {
                        Some((name, run)) => {
                            let title = tr!(
                                "ride_title.session",
                                emoji = crate::workouts::emoji(&run.key),
                                session = name,
                                place = road
                            );
                            title.chars().take(MAX_TITLE_CHARS).collect()
                        }
                        None => road,
                    }
                },
                route: route.map(|r| r.name.clone()),
                country: route.map_or(Some(rustine_world::LISTENBOURG.to_string()), |r| {
                    r.country.clone()
                }),
                // A session's own road has no board, nor climbs timed.
                route_length_m: route
                    .filter(|r| !r.session)
                    .map(|r| r.length.round().max(0.0) as u32),
                // Said once the rider sets off, with where they are then.
                route_from_m: None,
                climbs: route
                    .filter(|r| !r.session)
                    .map(crate::poi::climb_spans)
                    .unwrap_or_default(),
                workout: session.map(|(_, run)| run),
                together: false,
            },
            journal: None,
            path: dir.join(format!("{id}.rec")),
            seconds: Seconds::default(),
            souvenirs: Vec::new(),
            skipped_before: 0,
            erg_before: None,
            warm_up,
        });
    }

    /// The ride that starts is one with friends who stay together
    /// (`crate::meetup`): said before the rider sets off, as its journal
    /// is opened then.
    pub fn together(&mut self) {
        if let Some(ride) = &mut self.ride {
            ride.head.together = true;
            info!("the ride is one whose riders stay together: it makes no time on a board");
        }
    }

    /// The rider went on to the next step of the session now: said in the
    /// journal between its seconds (before the rider set off, as soon as
    /// it is opened).
    pub fn skip(&mut self) {
        let Some(ride) = &mut self.ride else {
            return;
        };
        match &mut ride.journal {
            Some(file) => {
                let _ = writeln!(file, "{SKIP}");
            }
            None => ride.skipped_before += 1,
        }
    }

    /// The trainer holds the power of the session asked (ERG) from now on,
    /// or no longer: said in the journal between its seconds (before the
    /// rider set off, as soon as it is opened).
    pub fn erg(&mut self, on: bool) {
        let Some(ride) = &mut self.ride else {
            return;
        };
        match &mut ride.journal {
            Some(file) => {
                let _ = writeln!(file, "{ERG}{}", u8::from(on));
            }
            None => ride.erg_before = Some(on),
        }
    }

    /// Writes the second that has just gone by, if one has, the trainer
    /// then following `grade_pct` of the road's grade
    /// (`trainer::followed_pct`).
    pub fn record(&mut self, session: &RideSession, route: Option<&Route>, grade_pct: u8) {
        let Some(ride) = &mut self.ride else {
            return;
        };
        if ride.seconds.counted() >= rustine_net::activity::MAX_SAMPLES {
            return;
        }
        // Nothing to keep until the rider moves; the ride starts then.
        let Some(written) = ride.seconds.tick(session) else {
            return;
        };
        // Where the rider is at this frame, and was at the second itself.
        let now_m = session.motion.distance_m;
        let at_m = ride.seconds.at_m();
        let (from_m, _) = ride.seconds.from().unwrap_or((now_m, 0.0));
        if ride.journal.is_none() {
            let opened = ride
                .path
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| File::create(&ride.path));
            let Ok(mut file) = opened else {
                warn!("cannot keep this ride in {}", ride.path.display());
                self.ride = None;
                return;
            };
            let now = clock::now();
            ride.head.started_at = now;
            ride.head.utc_offset_s = clock::local_offset_s(now);
            // A ride that began along its route (beside another rider,
            // once on its own) says where: its laps are timed from the
            // line.
            let began_m = session.began_m.round().max(0.0) as u32;
            ride.head.route_from_m = match (&ride.head.route, ride.head.route_length_m) {
                (Some(_), length) => length
                    .filter(|length| began_m > 0 && began_m < *length)
                    .map(|_| began_m),
                // On the track, how far past the finish line it set off:
                // its laps are timed from the line.
                (None, _) => {
                    let set_off = session.track_m() - (now_m - from_m);
                    let past = (set_off - f64::from(crate::velodrome::finish_line_m()))
                        .rem_euclid(f64::from(crate::velodrome::LAP_M));
                    Some(past.round() as u32 % crate::velodrome::LAP_M as u32).filter(|m| *m > 0)
                }
            };
            let head = serde_json::to_string(&ride.head).unwrap_or_default();
            let _ = writeln!(file, "{head}");
            // What was seen before the rider set off.
            for souvenir in &ride.souvenirs {
                let _ = writeln!(file, "{SOUVENIR}{}", souvenir.as_str());
            }
            // And the steps left before.
            for _ in 0..ride.skipped_before {
                let _ = writeln!(file, "{SKIP}");
            }
            if let Some(on) = ride.erg_before {
                let _ = writeln!(file, "{ERG}{}", u8::from(on));
            }
            // Held for as long as the ride goes: nothing sends it meanwhile.
            let _ = file.try_lock();
            ride.journal = Some(file);
        }
        let (altitude_dm, position) = match route {
            Some(route) => (
                Some((route.altitude(session.road_m()) * 10.0).round() as i32),
                route.position(session.road_m()),
            ),
            None => (
                None,
                Some(velodrome::position(session.track_m(), session.lateral_m)),
            ),
        };
        let tick = second_of(session);
        let second = Second {
            distance_dm: ((at_m - from_m).max(0.0) * 10.0).round() as u32,
            speed_cms: (session.motion.speed_mps.clamp(0.0, 40.0) * 100.0).round() as u16,
            power_w: tick.power_w,
            cadence_rpm: tick.cadence_rpm,
            heart_bpm: session.heart_rate.map(|bpm| bpm.min(250) as u8),
            altitude_dm,
            position: position
                .map(|(lat, lon)| ((lat * 1e7).round() as i32, (lon * 1e7).round() as i32)),
            source: source_of(session.source),
            grade_pct: Some(grade_pct.min(100)),
        };
        if let Some(file) = &mut ride.journal {
            let _ = writeln!(file, "{}", second.line());
            // On the disk every ten seconds: a window that closes loses little.
            if written % 10 == 9 {
                let _ = file.flush();
                let _ = file.sync_data();
            }
        }
    }

    /// The ride saw `souvenir` (`souvenirs.rs`): said in its journal,
    /// once.
    pub fn saw(&mut self, souvenir: Souvenir) {
        let Some(ride) = &mut self.ride else {
            return;
        };
        if ride.souvenirs.contains(&souvenir) {
            return;
        }
        ride.souvenirs.push(souvenir);
        info!(souvenir = souvenir.as_str(), "the ride saw it");
        if let Some(file) = &mut ride.journal {
            let _ = writeln!(file, "{SOUVENIR}{}", souvenir.as_str());
        }
    }

    /// Whether the ride going on is kept.
    pub fn keeping(&self) -> bool {
        self.ride.is_some()
    }

    /// The ride is over, `laps` ridden (`RideSession::laps_ridden`): its
    /// journal says what it is called, is closed, and sent. What is sent,
    /// to say what the ride came to (`menus::recap`); none for a ride not
    /// kept, or too short to be.
    pub fn finish(
        &mut self,
        laps: u32,
        server: Option<&str>,
        token: Option<&str>,
        username: Option<&str>,
    ) -> Option<NewActivity> {
        let ride = self.ride.take()?;
        let mut kept = None;
        if let Some(mut file) = ride.journal {
            let title = finished_title(&ride.head, ride.warm_up, laps);
            if title != ride.head.title {
                let _ = writeln!(file, "{TITLE}{}", title.replace(['\n', '\r'], " "));
            }
            let _ = file.flush();
            let _ = file.sync_data();
            kept = read_back(file, &ride.path);
        }
        if let (Some(server), Some(token), Some(username)) = (server, token, username) {
            self.send_waiting(server, token, username);
        }
        kept
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn head(username: &str) -> Head {
        Head {
            server: "https://rustine.example.org".to_string(),
            username: username.to_string(),
            id: new_id(),
            started_at: 1_794_400_000,
            utc_offset_s: 3600,
            title: "Le tour".to_string(),
            route: Some("Le tour".to_string()),
            country: Some("FR".to_string()),
            route_length_m: Some(12_000),
            route_from_m: None,
            climbs: vec![Climb {
                from_m: 2000,
                to_m: 6000,
            }],
            workout: None,
            together: false,
        }
    }

    /// A journal of so many seconds at 9 m/s, then so many standing.
    fn journal(dir: &Path, head: &Head, riding: u32, standing: u32, ended: bool) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let path = dir.join(format!("{}.rec", head.id));
        let mut text = serde_json::to_string(head).unwrap() + "\n";
        for k in 0..riding + standing {
            let moving = k < riding;
            let second = Second {
                distance_dm: k.min(riding) * 90,
                speed_cms: if moving { 900 } else { 0 },
                power_w: if moving { 200 } else { 0 },
                cadence_rpm: if moving { 90 } else { 0 },
                heart_bpm: (k % 7 != 0).then_some(140),
                altitude_dm: Some(1000 + k as i32),
                position: Some((485_000_000 + k as i32, 22_500_000)),
                source: if k < 10 {
                    Source::Keyboard
                } else {
                    Source::Trainer
                },
                grade_pct: Some(if k < 10 { 0 } else { 50 }),
            };
            text += &(second.line() + "\n");
        }
        if !ended {
            // The window closed in the middle of a line.
            text += "1234,90";
        }
        fs::write(&path, text).unwrap();
        path
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rustine-rides-{name}-{}", new_id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_second_goes_to_a_line_and_back() {
        let whole = Second {
            distance_dm: 12_345,
            speed_cms: 912,
            power_w: 245,
            cadence_rpm: 88,
            heart_bpm: Some(151),
            altitude_dm: Some(-12),
            position: Some((485_012_345, -22_500_001)),
            source: Source::Trainer,
            grade_pct: Some(50),
        };
        assert_eq!(
            whole.line(),
            "12345,912,245,88,151,-12,485012345,-22500001,trainer,50"
        );
        assert_eq!(Second::read(&whole.line()), Some(whole));
        let bare = Second {
            heart_bpm: None,
            altitude_dm: None,
            position: None,
            source: Source::Simulated,
            grade_pct: Some(0),
            ..whole
        };
        assert_eq!(bare.line(), "12345,912,245,88,,,,,simulated,0");
        assert_eq!(Second::read(&bare.line()), Some(bare));
        // A line of a game before 0.50 says nothing of the grade.
        assert_eq!(
            Second::read("12345,912,245,88,,,,,trainer"),
            Some(Second {
                grade_pct: None,
                source: Source::Trainer,
                ..bare
            })
        );
        for broken in [
            "",
            "1,2,3",
            "x,912,245,88,,,,,trainer",
            "1,2,3,999,,,,,trainer",
        ] {
            assert_eq!(Second::read(broken), None, "{broken}");
        }
        assert_eq!(new_id().len(), 32);
        assert_ne!(new_id(), new_id());
    }

    #[test]
    fn a_journal_becomes_a_ride_without_its_last_standing() {
        let dir = scratch("read");
        let path = journal(&dir, &head("lea"), 120, 45, true);
        let Journal::Ride(read, ride) = read_journal(&path) else {
            panic!("not a ride");
        };
        assert_eq!(read.username, "lea");
        assert_eq!(ride.samples.len(), 120);
        assert_eq!(ride.samples.check(), Ok(()));
        assert_eq!(ride.title, "Le tour");
        assert_eq!(ride.route_length_m, Some(12_000));
        assert_eq!(ride.climbs, read.climbs, "its route's climbs, to be timed");
        assert_eq!(ride.utc_offset_s, Some(3600));
        // Ten seconds on the keys, the rest on the trainer: a trainer ride.
        assert_eq!(ride.source, Source::Trainer);
        // The strap missed a beat now and then: 0 there, not a hole.
        assert_eq!(ride.samples.heart_bpm.len(), 120);
        assert_eq!(ride.samples.heart_bpm[0], 0);
        assert!(ride.samples.has_position());
        assert_eq!(
            (ride.samples.grade_pct[0], ride.samples.grade_pct[119]),
            (0, 50),
            "the grade followed, second by second"
        );
        // Cut short by a closed window: whole up to the last whole line.
        let cut = journal(&dir, &head("lea"), 90, 0, false);
        let Journal::Ride(_, whole) = read_journal(&cut) else {
            panic!("not a ride");
        };
        assert_eq!(whole.samples.len(), 90);
        // What the ride saw, said between its seconds, once each; what a
        // newer game saw is let go.
        let mut text = fs::read_to_string(&path).unwrap();
        let at = text.match_indices('\n').nth(40).unwrap().0 + 1;
        text.insert_str(at, "souvenir,rainbow\nsouvenir,aurora\nsouvenir,rainbow\n");
        text.push_str("souvenir,night\n");
        fs::write(&path, text).unwrap();
        let Journal::Ride(_, saw) = read_journal(&path) else {
            panic!("not a ride");
        };
        assert_eq!(saw.samples.len(), 120);
        assert_eq!(saw.souvenirs, [Souvenir::Rainbow, Souvenir::Night]);
        assert!(ride.souvenirs.is_empty());
        assert_eq!(saw.title, "Le tour", "no laps said");
        // Over, its laps said: the title it ends with.
        let mut text = fs::read_to_string(&path).unwrap();
        text.push_str("title,Le tour (3 tours)\n");
        fs::write(&path, text).unwrap();
        let Journal::Ride(first, named) = read_journal(&path) else {
            panic!("not a ride");
        };
        assert_eq!(named.title, "Le tour (3 tours)");
        assert_eq!(first.title, "Le tour");
        assert_eq!(named.samples.len(), 120);
        assert!(!named.together);
        // One with friends who stayed together says so, and no older
        // journal does.
        let together = Head {
            together: true,
            ..head("lea")
        };
        let said = journal(&dir, &together, 120, 0, true);
        assert!(
            fs::read_to_string(&said)
                .unwrap()
                .contains("\"together\":true")
        );
        assert!(!fs::read_to_string(&path).unwrap().contains("together"));
        let Journal::Ride(_, drawn) = read_journal(&said) else {
            panic!("not a ride");
        };
        assert!(drawn.together);
        // Half a minute is not a ride; nor is a file of something else.
        let brief = journal(&dir, &head("lea"), 30, 0, true);
        assert_eq!(read_journal(&brief), Journal::Nothing);
        fs::write(dir.join("other.rec"), "not a journal").unwrap();
        assert_eq!(read_journal(&dir.join("other.rec")), Journal::Nothing);
        assert_eq!(read_journal(&dir.join("none.rec")), Journal::Nothing);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_session_s_ride_says_where_its_steps_were_left_early_and_its_power_held() {
        let dir = scratch("session");
        let entry = rustine_workout::catalogue::find("seiler_4x8").unwrap();
        let run = WorkoutRun {
            key: entry.key.to_string(),
            version: entry.version,
            ftp_w: 250,
            workout: entry.workout(),
            skips: Vec::new(),
            erg: Vec::new(),
        };
        let followed = Head {
            workout: Some(run.clone()),
            ..head("lea")
        };
        let path = journal(&dir, &followed, 120, 45, true);
        // Left early before the rider set off, after 40 seconds, and
        // while standing at the end; the power held by the trainer from 57
        // seconds (said twice) to 75, and again while standing at the end;
        // and a line of a newer game.
        let mut lines: Vec<String> = fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        lines.insert(1, "skip".to_string());
        lines.insert(42, "skip".to_string());
        lines.insert(60, "erg,1".to_string());
        lines.insert(70, "erg,1".to_string());
        lines.insert(80, "erg,0".to_string());
        lines.insert(90, "bias,3".to_string());
        lines.insert(150, "skip".to_string());
        lines.insert(160, "erg,1".to_string());
        fs::write(&path, lines.join("\n") + "\n").unwrap();
        let Journal::Ride(_, ride) = read_journal(&path) else {
            panic!("not a ride");
        };
        assert_eq!(ride.samples.len(), 120, "nothing lost for a line not known");
        assert_eq!(
            ride.workout,
            Some(WorkoutRun {
                skips: vec![0, 40, 120],
                erg: vec![57, 75, 120],
                ..run
            })
        );
        // A ride without one says none.
        let plain = journal(&dir, &head("lea"), 120, 0, true);
        let Journal::Ride(_, ride) = read_journal(&plain) else {
            panic!("not a ride");
        };
        assert_eq!(ride.workout, None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_title_says_the_laps_when_more_than_one() {
        // Tests read French.
        assert_eq!(titled("Tour du lac", 2, 0), "Tour du lac");
        assert_eq!(titled("Tour du lac", 2, 1), "Tour du lac");
        assert_eq!(titled("Tour du lac", 2, 3), "Tour du lac (3 tours)");
        // A warm-up's, however many.
        let warm_up = t("ride_title.warm_up");
        assert_eq!(warm_up, "Échauffement au Vélodrome de Lurenberg");
        assert_eq!(titled(warm_up, 1, 0), warm_up);
        assert_eq!(
            titled(warm_up, 1, 1),
            "Échauffement au Vélodrome de Lurenberg (1 tour)"
        );
        assert_eq!(
            titled(warm_up, 1, 4),
            "Échauffement au Vélodrome de Lurenberg (4 tours)"
        );
        // A name so long the laps would not fit: shortened, not the laps.
        let long = "é".repeat(MAX_TITLE_CHARS - 3);
        let title = titled(&long, 2, 12);
        assert_eq!(title.chars().count(), MAX_TITLE_CHARS);
        assert!(title.ends_with("… (12 tours)"), "{title}");
    }

    #[test]
    fn on_the_velodrome_a_title_says_its_laps_whatever_was_ridden() {
        let track = |title: &str| Head {
            title: title.to_string(),
            route: None,
            route_length_m: None,
            climbs: Vec::new(),
            ..head("lea")
        };
        // A ride of its own, from the first lap.
        assert_eq!(
            finished_title(&track("Vélodrome de Lurenberg"), false, 1),
            "Vélodrome de Lurenberg (1 tour)"
        );
        // A session there too.
        let entry = rustine_workout::catalogue::find("seiler_4x8").unwrap();
        let session = Head {
            workout: Some(WorkoutRun {
                key: entry.key.to_string(),
                version: entry.version,
                ftp_w: 250,
                workout: entry.workout(),
                skips: Vec::new(),
                erg: Vec::new(),
            }),
            ..track("4 × 8 min · Vélodrome de Lurenberg")
        };
        assert_eq!(
            finished_title(&session, false, 37),
            "4 × 8 min · Vélodrome de Lurenberg (37 tours)"
        );
        // On a road, a session says the session; a loop, from two laps.
        let road = Head {
            workout: session.workout.clone(),
            ..head("lea")
        };
        assert_eq!(finished_title(&road, false, 3), "Le tour");
        assert_eq!(finished_title(&head("lea"), false, 1), "Le tour");
        assert_eq!(finished_title(&head("lea"), false, 2), "Le tour (2 tours)");
    }

    #[test]
    fn a_ride_over_is_read_again_once_its_journal_is_let_go() {
        let dir = scratch("back");
        let head = head("lea");
        let path = journal(&dir, &head, 90, 0, true);
        // Held as a ride holds it while it goes.
        let held = File::options().append(true).open(&path).unwrap();
        held.try_lock().unwrap();
        assert_eq!(read_journal(&path), Journal::Going);
        let ride = read_back(held, &path).expect("the ride, for its summary");
        assert_eq!(ride.samples.power_w.len(), 90);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn journals_are_sent_to_whom_they_are_for_and_kept_until_taken() {
        let dir = scratch("send");
        let server = "https://rustine.example.org";
        let mine = journal(&dir, &head("lea"), 120, 0, true);
        let theirs = journal(&dir, &head("tom"), 120, 0, true);
        let brief = journal(&dir, &head("lea"), 20, 0, true);
        let seen = RefCell::new(Vec::new());
        let take = |ride: &NewActivity| {
            seen.borrow_mut().push(ride.id.clone());
            Ok(())
        };
        // No network: everything stays for later.
        let down = |_: &NewActivity| Err(ApiError::Network("down".to_string()));
        let waits = Pass {
            sent: 0,
            waiting: 1,
        };
        assert_eq!(send_journals(&dir, server, "lea", down), waits);
        assert!(mine.exists() && theirs.exists());
        // A ride still going, here or in another window, is left alone.
        let going = File::options().append(true).open(&mine).unwrap();
        going.try_lock().unwrap();
        assert_eq!(read_journal(&mine), Journal::Going);
        assert_eq!(send_journals(&dir, server, "lea", take), Pass::default());
        assert!(mine.exists() && seen.borrow().is_empty());
        drop(going);
        // What was no ride is gone already, whoever looked.
        assert!(!brief.exists());
        // The server takes Léa's ride; Tom's waits for Tom.
        let taken = Pass {
            sent: 1,
            waiting: 0,
        };
        assert_eq!(send_journals(&dir, server, "lea", take), taken);
        assert_eq!(seen.borrow().len(), 1);
        assert!(!mine.exists() && theirs.exists());
        // Nor is it sent to another server under the same name.
        assert_eq!(
            send_journals(&dir, "https://elsewhere.example.org", "tom", take),
            Pass::default()
        );
        assert!(theirs.exists());
        // Refused for good: set aside, not tried at every start.
        let no = |_: &NewActivity| {
            Err(ApiError::Refused {
                status: 400,
                code: None,
                message: String::new(),
            })
        };
        assert_eq!(send_journals(&dir, server, "tom", no), Pass::default());
        assert!(!theirs.exists() && theirs.with_extension("rejected").exists());
        assert_eq!(fate(&Ok(())), Fate::Sent);
        let expired = Err(ApiError::Refused {
            status: 401,
            code: None,
            message: String::new(),
        });
        assert_eq!(fate(&expired), Fate::Later);
        let _ = fs::remove_dir_all(&dir);
    }
}
