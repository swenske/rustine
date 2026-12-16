//! Riding together: the others on the track, or on the route ridden, as
//! the server relays them (see `rustine_net::ride`): those who ride the
//! same route meet on it ([`Course`]).
//!
//! A thread holds the connection for as long as the ride lasts, and tries
//! again when it drops. The game tells it where its rider is, ten times a
//! second, and when on its own clock; it draws the others where they said
//! they were, a little further: between two words a rider keeps its
//! speed, and a word is put at the time it was said, whatever the delays
//! on its way (a word relayed twice is taken once), so that a rider moves
//! on smoothly rather than by jerks.
//!
//! What the game shell does: join when a ride starts, hear the server and
//! tell it where its rider is every frame, draw the others where
//! [`Presence::place`] puts them, and leave when the ride ends.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Mutex;
use std::sync::mpsc::{self, TryRecvError};
use std::time::{Duration, Instant};

use glam::{Quat, Vec3};
use rustine_net::api::PREFIX;
use rustine_net::appearance::Appearance;
use rustine_net::countries::is_country;
use rustine_net::ride::{
    ClientMessage, Emote, PATH, ROUTE_QUERY, Rider as Who, RiderState, STATES_PER_SECOND,
    ServerMessage, VIRTUAL_QUERY, route_room,
};
use rustine_world::Route;
use tracing::info;
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::http::header::AUTHORIZATION;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error as WsError, HandshakeError, Message, WebSocket};

use crate::api::normalize_server;
use crate::passing::{self, Near};
use crate::ride::{self, RideSession};
use crate::route;
use crate::velodrome::{LAP_M, RIDING_LINE_M, WIDTH_M};

/// A virtual rider's line: right of a road (left of where a rider starts
/// on it), or at the bottom of the track, and its lane's further left or
/// up, metres; each game chooses it, as the server says none.
const VIRTUAL_IN_M: f32 = 0.8;
const VIRTUAL_APART_M: f32 = 0.45;
/// The lines a virtual rider keeps to on the track, from its inner edge.
const VIRTUAL_TRACK_M: (f32, f32) = (0.35, WIDTH_M - 0.6);
/// As a pacer (`company.rs`): it goes round one slower from this far
/// behind until this far past, this far aside, this quickly across.
const VIRTUAL_PASS_FROM_M: f32 = 6.0;
const VIRTUAL_PASSED_M: f32 = 2.5;
const VIRTUAL_ASIDE_M: f32 = 0.9;
const VIRTUAL_ACROSS_MPS: f32 = 0.6;

/// How long a rider is drawn riding on after its last word, seconds.
const KEEPS_GOING_S: f64 = 1.5;
/// Further than this from where it says it is, a rider is put there at
/// once rather than brought there, metres.
const SNAP_M: f64 = 25.0;
/// How quickly what is drawn closes in on what was said, 1/s.
const CATCH_UP: f32 = 3.0;
/// How long the shortest way a word took is remembered, seconds: the two
/// games' clocks may drift apart (one of 0.63 lost 0.4 % of the time, its
/// rider seen stopped after a while), and the way between them grow
/// longer; a word put at the time it was said follows them.
const CLOCK_WINDOW_S: f64 = 30.0;
/// Names are shown above the riders closer than this, metres: fading
/// out from [`NAMES_FADE_FROM_M`].
pub const NAMES_WITHIN_M: f32 = 60.0;
pub const NAMES_FADE_FROM_M: f32 = 42.0;
/// A name is at its full size this close, metres, and smaller further,
/// though much more slowly than a sign would be (four fifths of its size
/// twice as far), down to [`NAMES_SMALLEST`] of it: the letters of a
/// smaller one were too small to read.
const NAMES_FULL_M: f32 = 10.0;
const NAMES_SHRINK: f32 = 0.35;
const NAMES_SMALLEST: f32 = 0.6;
/// The steps its size takes: each makes its letters again.
const NAME_STEPS: f32 = 20.0;

/// How a rider's name shows `distance_m` from the camera: its size, a
/// share of its full one, and how much of it shows (1 whole, fading to
/// 0 at [`NAMES_WITHIN_M`]); none further.
pub fn name_look(distance_m: f32) -> Option<(f32, f32)> {
    if distance_m.is_nan() || distance_m >= NAMES_WITHIN_M {
        return None;
    }
    let size = (NAMES_FULL_M / distance_m.max(0.1))
        .powf(NAMES_SHRINK)
        .clamp(NAMES_SMALLEST, 1.0);
    let size = (size * NAME_STEPS).round() / NAME_STEPS;
    let shown = ((NAMES_WITHIN_M - distance_m) / (NAMES_WITHIN_M - NAMES_FADE_FROM_M)).min(1.0);
    Some((size, shown))
}
/// Where a rider's head is, from the ground between its wheels: up the
/// bike and towards its front, metres.
pub const HEAD_M: (f32, f32) = (1.5, 0.3);
/// How far above its head a rider's name floats, metres.
pub const NAME_ABOVE_M: f32 = 0.45;
/// A ride that has not gone further than this is still on the start
/// line: seconds and metres.
const START: (f64, f64) = (5.0, 10.0);
/// Letters of a name shown on the track.
const NAME_CHARS: usize = 24;

/// For reaching the server, and for each of the handshakes that follow.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the thread waits for the server's word before looking at what
/// the game has to say.
const POLL: Duration = Duration::from_millis(40);
/// The server says something every 15 s at least: after this long without
/// a word, the connection is dead.
const SILENCE: Duration = Duration::from_secs(40);
const RETRY_FIRST: Duration = Duration::from_secs(2);
const RETRY_LAST: Duration = Duration::from_secs(20);
/// How often the game asks the server how long a word takes to go and
/// come back (a WebSocket ping, which it answers by itself).
const PING_EVERY: Duration = Duration::from_secs(2);

/// How the link to the others stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Link {
    /// Riding alone: no account, or the demo.
    #[default]
    Off,
    Connecting,
    Online,
    /// The connection dropped; another try is on its way.
    Lost,
    /// This server relays no rides: it is older than the game.
    Unsupported,
    /// The server no longer knows this session.
    Refused,
}

/// Where a rider is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Drawn {
    distance_m: f64,
    lateral_m: f32,
    heading: f32,
    /// Into the bend of a route's road (`ride::lean_into`).
    lean: f32,
}

impl Drawn {
    fn at(said: &RiderState) -> Self {
        Self {
            distance_m: said.distance_m,
            lateral_m: said.lateral_m,
            heading: said.heading,
            lean: 0.0,
        }
    }

    /// A frame later. `said` is the rider's last word, `age_s` old: since
    /// then it rode on at its speed, for a while at least, and what is
    /// drawn closes in on that without a jump.
    fn follow(&mut self, said: &RiderState, age_s: f64, dt: f32) {
        let speed = f64::from(said.speed_mps);
        let target = said.distance_m + speed * age_s.clamp(0.0, KEEPS_GOING_S);
        if (target - self.distance_m).abs() > SNAP_M {
            *self = Self {
                distance_m: target,
                ..Self::at(said)
            };
            return;
        }
        // Without news for too long, it has stopped as far as we know.
        let riding = if age_s < KEEPS_GOING_S { speed } else { 0.0 };
        let k = 1.0 - (-CATCH_UP * dt).exp();
        let rode = self.distance_m + riding * f64::from(dt);
        self.distance_m = rode + (target - rode) * f64::from(k);
        self.lateral_m += (said.lateral_m - self.lateral_m) * k;
        self.heading += (said.heading - self.heading) * k;
    }
}

/// Where riders meet: the track, or the road of a route.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Course {
    #[default]
    Track,
    /// A route's road: how long it is, and whether it is a loop.
    Road { length_m: f64, closed: bool },
}

impl Course {
    pub fn of(route: Option<&Route>) -> Self {
        match route {
            Some(route) => Self::Road {
                length_m: f64::from(route.length),
                closed: route.closed,
            },
            None => Self::Track,
        }
    }

    /// Where this game's rider is on it, metres: what the others are told.
    pub fn mine(self, session: &RideSession) -> f64 {
        match self {
            Self::Track => session.track_m(),
            Self::Road { .. } => session.road_m(),
        }
    }

    /// How far ahead of `mine` (positive) or behind it another rider is,
    /// metres: the short way round on the track or a loop.
    pub fn gap_m(self, theirs: f64, mine: f64) -> f32 {
        match self {
            Self::Track => gap_m(theirs, mine),
            Self::Road {
                length_m,
                closed: true,
            } if length_m > 0.0 => {
                let gap = (theirs - mine).rem_euclid(length_m);
                (if gap > length_m / 2.0 {
                    gap - length_m
                } else {
                    gap
                }) as f32
            }
            Self::Road { .. } => (theirs - mine) as f32,
        }
    }
}

/// How far ahead of `mine` (positive) or behind it another rider is on
/// the track, the short way round, metres.
fn gap_m(theirs: f64, mine: f64) -> f32 {
    let lap = f64::from(LAP_M);
    let gap = (theirs - mine).rem_euclid(lap);
    (if gap > lap / 2.0 { gap - lap } else { gap }) as f32
}

/// A virtual rider's line a frame of `dt` later, `at` where it is drawn
/// along the `course` and its speed, `line` its line until now: its own
/// lane (`id`'s), at the right of `road` or at the bottom of the track;
/// or, coming up behind someone slower on it (`before`: each one's
/// number, place along, speed and line), round them, by the left of a
/// road (by its right where there is no room) and up the banking of the
/// track, as the pacers do; moving across a little at a time.
fn virtual_line(
    course: Course,
    id: u64,
    at: (f64, f32),
    line: Option<f32>,
    before: &[(u64, f64, f32, f32)],
    road: Option<&Route>,
    dt: f32,
) -> f32 {
    let (d, speed) = at;
    let lane = (id % 3) as f32 * VIRTUAL_APART_M;
    let (low, high, own) = match road {
        Some(route) => {
            let (low, high) = route::lines(route, d);
            (low, high, (high - VIRTUAL_IN_M - lane).max(low))
        }
        None => (VIRTUAL_TRACK_M.0, VIRTUAL_TRACK_M.1, RIDING_LINE_M + lane),
    };
    let caught = before
        .iter()
        .filter(|(other, theirs, their_speed, their_line)| {
            let gap = course.gap_m(*theirs, d);
            *other != id
                && *their_speed < speed
                && (-VIRTUAL_PASSED_M..VIRTUAL_PASS_FROM_M).contains(&gap)
                && (their_line - own).abs() < passing::ROOM_M
        })
        .map(|(_, _, _, their_line)| *their_line);
    let wanted = match (caught.clone().reduce(f32::min), caught.reduce(f32::max)) {
        (Some(leftmost), Some(rightmost)) => match road {
            Some(_) if leftmost - VIRTUAL_ASIDE_M >= low => leftmost - VIRTUAL_ASIDE_M,
            Some(_) if rightmost + VIRTUAL_ASIDE_M <= high => rightmost + VIRTUAL_ASIDE_M,
            Some(_) => low,
            None if rightmost + VIRTUAL_ASIDE_M <= high => rightmost + VIRTUAL_ASIDE_M,
            None => (leftmost - VIRTUAL_ASIDE_M).max(low),
        },
        _ => own,
    };
    let Some(line) = line else {
        return wanted;
    };
    let most = VIRTUAL_ACROSS_MPS * dt;
    (line + (wanted - line).clamp(-most, most)).clamp(low, high)
}

/// The country a rider says they are from, for its flag beside their
/// name: one a list knows only.
pub fn country_of(who: &Who) -> Option<String> {
    who.country.clone().filter(|c| is_country(c))
}

/// A name as the track shows it.
pub fn short(name: &str) -> String {
    if name.chars().count() <= NAME_CHARS {
        return name.to_string();
    }
    let mut cut: String = name.chars().take(NAME_CHARS - 1).collect();
    cut.push('…');
    cut
}

/// How long a sign shows over the rider who sent it, seconds.
pub const EMOTE_SHOWN_S: f64 = 4.0;

/// Another rider on the track.
pub struct Remote {
    pub who: Who,
    /// Its last word, and when it was true (the game's clock, seconds).
    pub said: Option<(RiderState, f64)>,
    /// The sign it sent last, and when it came (the game's clock).
    pub emote: Option<(Emote, f64)>,
    drawn: Drawn,
    clock: Clock,
    /// A virtual rider's line, as this game chose it once drawn.
    line: Option<f32>,
}

impl Remote {
    fn new(who: Who) -> Self {
        Self {
            who,
            said: None,
            emote: None,
            drawn: Drawn::default(),
            clock: Clock::default(),
            line: None,
        }
    }

    /// The sign it shows `now` (the game's clock), if any.
    pub fn emote_at(&self, now: f64) -> Option<Emote> {
        self.emote
            .filter(|(_, at)| now - at < EMOTE_SHOWN_S)
            .map(|(emote, _)| emote)
    }

    /// Its word `state`, come `now` (the game's clock, seconds): put at
    /// the time it was said when it says when, else now. A word older
    /// than the last, or the same again, says nothing new.
    fn take(&mut self, state: RiderState, now: f64) {
        let when = match state.at_s {
            Some(at) => {
                let before = self.said.and_then(|(said, _)| said.at_s);
                if before.is_some_and(|before| at <= before) {
                    return;
                }
                self.clock.time_of(at, now)
            }
            None => now,
        };
        if self.said.is_none() {
            self.drawn = Drawn::at(&state);
        }
        self.said = Some((state, when));
    }
}

/// Another game's clock, against this one's.
#[derive(Debug, Clone, Default)]
struct Clock {
    /// The words of the last [`CLOCK_WINDOW_S`]: when each came (this
    /// game's clock) and how long it seemed to take, its own clock's
    /// time against this one's; only those that may yet be the shortest.
    took: VecDeque<(f64, f64)>,
}

impl Clock {
    /// When `at` on the other game's clock was on this one's, from a word
    /// said then and come `now`: what to add to its time to make it this
    /// game's is the shortest a word took over the last
    /// [`CLOCK_WINDOW_S`], whatever the two clocks did before; never later
    /// than now.
    fn time_of(&mut self, at: f64, now: f64) -> f64 {
        let took = now - at;
        while self
            .took
            .front()
            .is_some_and(|(came, _)| now - came > CLOCK_WINDOW_S)
        {
            self.took.pop_front();
        }
        while self.took.back().is_some_and(|(_, t)| *t >= took) {
            self.took.pop_back();
        }
        self.took.push_back((now, took));
        let offset = self.took.front().map_or(took, |(_, t)| *t);
        (at + offset).min(now)
    }
}

/// What riding together does, for the technical details (`details.rs`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Talk {
    pub link: Link,
    /// How long a word took to the server and back, milliseconds.
    pub latency_ms: Option<f32>,
    /// Positions told the server, and heard of the others, a second.
    pub sent_per_s: f32,
    pub heard_per_s: f32,
    pub riders: usize,
}

/// Positions told and heard over the second going on, and over the last.
#[derive(Debug, Clone, Copy, Default)]
struct Counts {
    sent: u32,
    heard: u32,
    window_s: f32,
    rates: (f32, f32),
}

/// Another rider, for the list of who is there.
pub struct Other {
    pub name: String,
    /// Their country, for its flag ([`country_of`]).
    pub country: Option<String>,
    /// Ahead (positive) or behind, metres.
    pub gap_m: f32,
    pub speed_kmh: f32,
    /// A lap of the route's board, ridden again (`company.rs`).
    pub ghost: bool,
    /// One of the server's virtual riders: a lap of the board ridden
    /// again under a made-up name.
    pub virtual_rider: bool,
    /// The sign they sent, while it shows.
    pub emote: Option<Emote>,
}

/// What changed among the others, for the game shell to draw: a body to
/// make in these colours, or one to take away. In order: a rider who
/// comes back is gone first.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Came(u64, Appearance),
    Gone(u64),
}

/// Where another rider is to be drawn now, and how fast its wheels and
/// cranks turn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub id: u64,
    pub position: Vec3,
    pub rotation: Quat,
    pub speed_mps: f32,
    pub cadence_rpm: f32,
    /// The sign it sent, while it shows.
    pub emote: Option<Emote>,
}

struct Connection {
    outgoing: mpsc::Sender<ClientMessage>,
    events: Mutex<mpsc::Receiver<Event>>,
}

#[derive(Default)]
pub struct Presence {
    link: Link,
    /// Where this game rides with the others.
    course: Course,
    /// Dropping it is what ends the thread.
    connection: Option<Connection>,
    riders: HashMap<u64, Remote>,
    /// Seconds since the server was last told where this game's rider is.
    since_told: f32,
    counts: Counts,
    latency_ms: Option<f32>,
    /// The game's clock when the others were last placed, seconds.
    now: f64,
}

impl Presence {
    pub fn link(&self) -> Link {
        self.link
    }

    /// The others, by their number on the server.
    pub fn riders(&self) -> &HashMap<u64, Remote> {
        &self.riders
    }

    /// Where this game rides with the others.
    pub fn course(&self) -> Course {
        self.course
    }

    /// What riding together does, while it does: none riding alone.
    pub fn talk(&self) -> Option<Talk> {
        self.connection.as_ref()?;
        Some(Talk {
            link: self.link,
            latency_ms: self.latency_ms,
            sent_per_s: self.counts.rates.0,
            heard_per_s: self.counts.rates.1,
            riders: self.riders.len(),
        })
    }

    /// The others, the furthest ahead first, for this game's rider.
    pub fn others(&self, session: &RideSession) -> Vec<Other> {
        let mine_m = self.course.mine(session);
        let mut others: Vec<Other> = self
            .riders
            .values()
            .filter_map(|remote| {
                let (said, _) = remote.said?;
                Some(Other {
                    name: short(&remote.who.display_name),
                    country: country_of(&remote.who),
                    gap_m: self.course.gap_m(remote.drawn.distance_m, mine_m),
                    speed_kmh: said.speed_mps * 3.6,
                    ghost: false,
                    virtual_rider: remote.who.virtual_rider,
                    emote: remote.emote_at(self.now),
                })
            })
            .collect();
        others.sort_by(|a, b| b.gap_m.total_cmp(&a.gap_m));
        others
    }

    /// Where the rider of this user name is drawn now along the course,
    /// its line and its speed: none while it is not there, or has not
    /// said where it is (`crate::join`).
    pub fn where_is(&self, username: &str) -> Option<(f64, f32, f32)> {
        self.riders
            .values()
            .filter(|remote| remote.who.username == username)
            .find_map(|remote| {
                let (said, _) = remote.said?;
                Some((
                    remote.drawn.distance_m,
                    remote.drawn.lateral_m,
                    said.speed_mps,
                ))
            })
    }

    /// The others as this game's rider goes round them
    /// (`crate::passing`): how far ahead of the rider each is drawn or
    /// behind, its line, its speed. None while the rider is not where
    /// they are (on the track, `on_track`, or a route's road).
    pub fn near(&self, session: &RideSession, on_track: bool) -> Vec<Near> {
        if (self.course == Course::Track) != on_track {
            return Vec::new();
        }
        let mine = self.course.mine(session);
        self.riders
            .values()
            .filter_map(|remote| {
                let (said, _) = remote.said?;
                Some(Near {
                    gap_m: self.course.gap_m(remote.drawn.distance_m, mine),
                    lateral_m: remote.drawn.lateral_m,
                    speed_mps: said.speed_mps,
                })
            })
            .collect()
    }

    /// The others on a route's road, as cars see them: how far along it
    /// each is drawn, its line, and its speed. None on the track.
    pub fn on_the_road(&self) -> Vec<(f64, f32, f32)> {
        if self.course == Course::Track {
            return Vec::new();
        }
        self.riders
            .values()
            .filter_map(|remote| {
                let (said, _) = remote.said?;
                Some((
                    remote.drawn.distance_m,
                    remote.drawn.lateral_m,
                    said.speed_mps,
                ))
            })
            .collect()
    }

    /// Gets on the track of this server, or on `route` with those who
    /// ride it, with this session, on a thread of its own; with the
    /// server's virtual riders where `virtual_riders` asks for them.
    pub fn connect(
        &mut self,
        server: &str,
        token: String,
        route: Option<&Route>,
        virtual_riders: bool,
    ) {
        let Some(url) = track_url(server) else {
            return;
        };
        let url = ride_url(&url, route, virtual_riders);
        self.course = Course::of(route);
        let (outgoing, from_game) = mpsc::channel();
        let (to_game, events) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("presence".to_string())
            .spawn(move || link(&url, &token, &from_game, &to_game));
        if thread.is_ok() {
            self.connection = Some(Connection {
                outgoing,
                events: Mutex::new(events),
            });
            self.link = Link::Connecting;
        }
    }

    /// Leaves the track: the thread ends, and the others are gone (their
    /// bodies are the game shell's to take away).
    pub fn leave(&mut self) {
        self.riders.clear();
        self.counts = Counts::default();
        self.latency_ms = None;
        self.connection = None;
        self.link = Link::Off;
        self.course = Course::Track;
    }

    fn add(&mut self, who: Who, changes: &mut Vec<Change>) {
        self.remove(who.id, changes);
        changes.push(Change::Came(who.id, who.appearance));
        // Out of sight until it says where it is.
        self.riders.insert(who.id, Remote::new(who));
    }

    fn remove(&mut self, id: u64, changes: &mut Vec<Change>) {
        if self.riders.remove(&id).is_some() {
            changes.push(Change::Gone(id));
        }
    }

    fn clear(&mut self, changes: &mut Vec<Change>) {
        for (id, _) in self.riders.drain() {
            changes.push(Change::Gone(id));
        }
    }

    /// Takes what the server said: who is there, who came, who left,
    /// where they are. `now` is the game's clock, seconds; `session` is
    /// this game's ride, on `route` (none on the track), moved on the start
    /// line next to those already there.
    pub fn hear(
        &mut self,
        now: f64,
        session: &mut RideSession,
        route: Option<&Route>,
    ) -> Vec<Change> {
        let mut changes = Vec::new();
        let Some(connection) = self.connection.as_ref() else {
            return changes;
        };
        let events: Vec<Event> = match connection.events.lock() {
            Ok(events) => events.try_iter().collect(),
            Err(_) => return changes,
        };
        if events.is_empty() {
            return changes;
        }
        let before = self.link;
        for event in events {
            match event {
                Event::Lost => {
                    // Who is still there will be said again.
                    self.clear(&mut changes);
                    self.link = Link::Lost;
                    self.latency_ms = None;
                }
                Event::Latency(ms) => self.latency_ms = Some(ms),
                Event::Ended(link) => {
                    self.clear(&mut changes);
                    self.connection = None;
                    self.link = link;
                }
                Event::Message(ServerMessage::Welcome { riders, .. }) => {
                    self.clear(&mut changes);
                    self.link = Link::Online;
                    // Still on the start line: next to those already there.
                    let starting = session.motion.elapsed_s < START.0;
                    match route.filter(|_| self.course != Course::Track) {
                        Some(route) if starting && session.motion.speed_mps < 2.0 => {
                            session.lateral_m =
                                ride::start_beside(route, session.road_m(), riders.len());
                        }
                        Some(_) => {}
                        None if starting && session.motion.distance_m < START.1 => {
                            session.lateral_m = ride::start_line(riders.len());
                        }
                        None => {}
                    }
                    for who in riders {
                        self.add(who, &mut changes);
                    }
                }
                Event::Message(ServerMessage::Joined { rider }) => {
                    info!("track: {} is here", rider.username);
                    self.add(rider, &mut changes);
                }
                Event::Message(ServerMessage::Left { id }) => {
                    if let Some(remote) = self.riders.get(&id) {
                        info!("track: {} left", remote.who.username);
                    }
                    self.remove(id, &mut changes);
                }
                Event::Message(ServerMessage::States { riders }) => {
                    self.counts.heard += riders.len() as u32;
                    for position in riders {
                        if let Some(remote) = self.riders.get_mut(&position.id) {
                            // Never taken at a stranger's word, whatever
                            // relayed it.
                            let state = position.state.bounded();
                            if remote.said.is_none() {
                                info!(
                                    "track: {} is {:.0} m along",
                                    remote.who.username, state.distance_m
                                );
                            }
                            remote.take(state, now);
                        }
                    }
                }
                Event::Message(ServerMessage::Emote { id, emote }) => {
                    if let Some(remote) = self.riders.get_mut(&id) {
                        remote.emote = Some((emote, now));
                    }
                }
                Event::Message(ServerMessage::Unknown) => {}
            }
        }
        if self.link != before {
            info!("track: {:?}, {} other(s)", self.link, self.riders.len());
        }
        changes
    }

    /// Tells the server where this game's rider is, ten times a second,
    /// and when: `now`, the game's clock, seconds; `dt` is the time since
    /// the last call, seconds.
    pub fn tell(&mut self, now: f64, dt: f32, session: &RideSession) {
        let Some(connection) = &self.connection else {
            return;
        };
        let counts = &mut self.counts;
        counts.window_s += dt;
        if counts.window_s >= 1.0 {
            counts.rates = (
                counts.sent as f32 / counts.window_s,
                counts.heard as f32 / counts.window_s,
            );
            (counts.sent, counts.heard, counts.window_s) = (0, 0, 0.0);
        }
        self.since_told += dt;
        if self.since_told < 1.0 / STATES_PER_SECOND as f32 {
            return;
        }
        self.since_told = 0.0;
        self.counts.sent += 1;
        let _ = connection.outgoing.send(ClientMessage::State(RiderState {
            distance_m: self.course.mine(session),
            at_s: Some(now),
            ..session.state()
        }));
    }

    /// Sends the others a sign, if riding with them.
    pub fn emote(&mut self, emote: Emote) {
        if let Some(connection) = &self.connection {
            let _ = connection.outgoing.send(ClientMessage::Emote { emote });
        }
    }

    /// Moves the others, a frame of `dt` seconds later: where they said
    /// they were, carried to `now` (the game's clock, seconds), on the
    /// track or on `route`'s road. Those that have not said yet are not
    /// drawn. The virtual riders' lines are this game's to choose: round
    /// the others and this game's rider (`mine`: how far along it is, its
    /// speed and its line) when they come up behind them.
    pub fn place(
        &mut self,
        now: f64,
        dt: f32,
        route: Option<&Route>,
        mine: Option<(f64, f32, f32)>,
    ) -> Vec<Placed> {
        self.now = now;
        let mut placed = Vec::new();
        let road = route.filter(|_| self.course != Course::Track);
        if road.is_none() && self.course != Course::Track {
            return placed;
        }
        // Where each was, before this frame: who a virtual rider goes
        // round (this game's rider by a number the server gives nobody).
        let before: Vec<(u64, f64, f32, f32)> = self
            .riders
            .iter()
            .filter_map(|(&id, remote)| {
                let (said, _) = remote.said?;
                Some((
                    id,
                    remote.drawn.distance_m,
                    said.speed_mps,
                    remote.drawn.lateral_m,
                ))
            })
            .chain(mine.map(|(d, speed, line)| (0, d, speed, line)))
            .collect();
        let course = self.course;
        for (&id, remote) in &mut self.riders {
            let Some((said, at)) = remote.said else {
                continue;
            };
            let age = now - at;
            remote.drawn.follow(&said, age, dt);
            if remote.who.virtual_rider {
                let line = virtual_line(
                    course,
                    id,
                    (remote.drawn.distance_m, said.speed_mps),
                    remote.line,
                    &before,
                    road,
                    dt,
                );
                let step = remote.line.map_or(0.0, |was| line - was);
                remote.line = Some(line);
                remote.drawn.lateral_m = line;
                remote.drawn.heading =
                    (step / dt.max(1e-3) / said.speed_mps.max(1.0)).clamp(-0.2, 0.2);
            }
            let riding = if age < KEEPS_GOING_S {
                said.speed_mps
            } else {
                0.0
            };
            if let Some(route) = road {
                let wanted = ride::lean_into(route, remote.drawn.distance_m, riding);
                remote.drawn.lean = ride::ease_lean(remote.drawn.lean, wanted, dt);
            }
            let drawn = remote.drawn;
            let (position, rotation) = match road {
                Some(route) => {
                    let (position, rotation, _, _) =
                        ride::on_road(route, drawn.distance_m, drawn.lateral_m, drawn.heading);
                    (position, ride::leaned(rotation, drawn.lean))
                }
                None => {
                    let (position, rotation, _) =
                        ride::on_track(drawn.distance_m, drawn.lateral_m, drawn.heading);
                    (position, rotation)
                }
            };
            let (speed_mps, cadence_rpm) = if age < KEEPS_GOING_S {
                (said.speed_mps, said.cadence_rpm)
            } else {
                (0.0, 0.0)
            };
            placed.push(Placed {
                id,
                position,
                rotation,
                speed_mps,
                cadence_rpm,
                emote: remote.emote_at(now),
            });
        }
        placed
    }
}

// The connection, in its thread.

/// What the thread tells the game.
enum Event {
    Message(ServerMessage),
    /// How long a ping took to the server and back, milliseconds.
    Latency(f32),
    /// The connection dropped, or could not be made; another try follows.
    Lost,
    /// No more tries, and why.
    Ended(Link),
}

/// How a connection ended.
enum End {
    /// The game left the ride.
    Left,
    Lost,
    Ended(Link),
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

/// The address of a server's track: encrypted when the server is.
fn track_url(server: &str) -> Option<String> {
    let base = normalize_server(server);
    let (scheme, rest) = base.split_once("://")?;
    let scheme = match scheme {
        "https" => "wss",
        "http" => "ws",
        _ => return None,
    };
    Some(format!("{scheme}://{rest}{PREFIX}{PATH}"))
}

/// The address of the room of `route` (none, the track) at a server's
/// track's `url`, asking for its virtual riders where `virtual_riders`.
fn ride_url(url: &str, route: Option<&Route>, virtual_riders: bool) -> String {
    let mut query = Vec::new();
    if let Some(route) = route {
        query.push(format!(
            "{ROUTE_QUERY}={}",
            route_room(&route.name, route.length)
        ));
    }
    if virtual_riders {
        query.push(format!("{VIRTUAL_QUERY}=1"));
    }
    if query.is_empty() {
        url.to_string()
    } else {
        format!("{url}?{}", query.join("&"))
    }
}

/// A read or a write that ran out of time, not a broken connection.
fn timed_out(e: &WsError) -> bool {
    matches!(e, WsError::Io(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
}

/// Reaches the server and gets on its track. Also returns a second handle
/// on the connection, to set how long reads may wait.
fn open(url: &str, token: &str) -> Result<(Socket, TcpStream), End> {
    let mut request = url
        .into_client_request()
        .map_err(|_| End::Ended(Link::Unsupported))?;
    let bearer =
        HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| End::Ended(Link::Refused))?;
    request.headers_mut().insert(AUTHORIZATION, bearer);
    let uri = request.uri();
    let encrypted = uri.scheme_str() == Some("wss");
    let host = uri
        .host()
        .ok_or(End::Ended(Link::Unsupported))?
        .trim_matches(['[', ']'])
        .to_string();
    let port = uri.port_u16().unwrap_or(if encrypted { 443 } else { 80 });
    let stream = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|_| End::Lost)?
        .find_map(|address| TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).ok())
        .ok_or(End::Lost)?;
    let _ = stream.set_nodelay(true);
    // Neither handshake (TLS, then WebSocket) may hang.
    let timeouts = stream
        .set_read_timeout(Some(CONNECT_TIMEOUT))
        .and_then(|()| stream.set_write_timeout(Some(CONNECT_TIMEOUT)));
    let control = stream.try_clone();
    let (Ok(()), Ok(control)) = (timeouts, control) else {
        return Err(End::Lost);
    };
    match tungstenite::client_tls(request, stream) {
        Ok((socket, _)) => Ok((socket, control)),
        Err(HandshakeError::Failure(WsError::Http(response))) => {
            Err(match response.status().as_u16() {
                401 | 403 => End::Ended(Link::Refused),
                // A Rustine server from before riders met.
                404 | 405 => End::Ended(Link::Unsupported),
                // Restarting, or a proxy without its server: it will come back.
                _ => End::Lost,
            })
        }
        Err(_) => Err(End::Lost),
    }
}

/// Says the game's word and listens to the server's, until one of them
/// is gone.
fn converse(
    mut socket: Socket,
    control: &TcpStream,
    from_game: &mpsc::Receiver<ClientMessage>,
    to_game: &mpsc::Sender<Event>,
) -> End {
    // Short waits for the server, so that the game's word leaves in time.
    if control.set_read_timeout(Some(POLL)).is_err() {
        return End::Lost;
    }
    let mut heard = Instant::now();
    // Pings carry when they left, microseconds since the connection began.
    let began = Instant::now();
    let mut pinged = Instant::now();
    loop {
        if pinged.elapsed() >= PING_EVERY {
            pinged = Instant::now();
            let at = began.elapsed().as_micros() as u64;
            if socket
                .send(Message::Ping(at.to_le_bytes().to_vec().into()))
                .is_err()
            {
                return End::Lost;
            }
        }
        // Only the latest state matters; every sign goes.
        let mut latest = None;
        let mut signs = Vec::new();
        loop {
            match from_game.try_recv() {
                Ok(ClientMessage::State(state)) => latest = Some(state),
                Ok(sign) => signs.push(sign),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    let _ = socket.close(None);
                    let _ = socket.flush();
                    return End::Left;
                }
            }
        }
        for word in latest.map(ClientMessage::State).into_iter().chain(signs) {
            if let Ok(json) = serde_json::to_string(&word)
                && socket.send(Message::text(json)).is_err()
            {
                return End::Lost;
            }
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                heard = Instant::now();
                // What this build cannot read is skipped: the server may
                // be newer.
                if let Ok(message) = serde_json::from_str::<ServerMessage>(text.as_str())
                    && to_game.send(Event::Message(message)).is_err()
                {
                    return End::Left;
                }
            }
            Ok(Message::Close(_)) => return End::Lost,
            // The answer to one of the game's pings.
            Ok(Message::Pong(said)) => {
                heard = Instant::now();
                if let Ok(at) = <[u8; 8]>::try_from(said.as_ref()) {
                    let now = began.elapsed().as_micros() as u64;
                    let took = now.saturating_sub(u64::from_le_bytes(at));
                    if took < 60_000_000 {
                        let _ = to_game.send(Event::Latency(took as f32 / 1000.0));
                    }
                }
            }
            // The server's pings: the library answers them.
            Ok(_) => heard = Instant::now(),
            Err(e) if timed_out(&e) => {}
            Err(_) => return End::Lost,
        }
        if heard.elapsed() > SILENCE {
            return End::Lost;
        }
    }
}

/// The thread: one connection after another, until the game leaves the
/// ride or the server says there is no point.
fn link(
    url: &str,
    token: &str,
    from_game: &mpsc::Receiver<ClientMessage>,
    to_game: &mpsc::Sender<Event>,
) {
    // rustls wants its cryptography named once per process (ureq names
    // its own): aws-lc-rs, as everywhere else in the game.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let mut wait = RETRY_FIRST;
    loop {
        let end = match open(url, token) {
            Ok((socket, control)) => {
                wait = RETRY_FIRST;
                converse(socket, &control, from_game, to_game)
            }
            Err(end) => end,
        };
        match end {
            End::Left => return,
            End::Ended(link) => {
                let _ = to_game.send(Event::Ended(link));
                return;
            }
            End::Lost => {
                if to_game.send(Event::Lost).is_err() {
                    return;
                }
            }
        }
        // Another try in a moment, unless the game left meanwhile.
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if matches!(from_game.try_recv(), Err(TryRecvError::Disconnected)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        wait = (wait * 2).min(RETRY_LAST);
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpListener};

    use tungstenite::handshake::server::{Request, Response};

    use super::*;

    #[test]
    fn names_shrink_further_and_fade_away() {
        // Close: whole, and whole size.
        assert_eq!(name_look(3.0), Some((1.0, 1.0)));
        assert_eq!(name_look(NAMES_FULL_M), Some((1.0, 1.0)));
        // Twice as far, four fifths of the size; four times, three fifths,
        // which it keeps further; nearer always at least as large.
        assert_eq!(name_look(20.0), Some((0.8, 1.0)));
        assert_eq!(name_look(40.0), Some((NAMES_SMALLEST, 1.0)));
        assert_eq!(name_look(55.0).map(|(size, _)| size), Some(NAMES_SMALLEST));
        let mut before = 2.0;
        for d in 1..60 {
            let (size, shown) = name_look(d as f32).unwrap();
            assert!(size <= before && size >= NAMES_SMALLEST, "{d} m");
            assert!(shown > 0.0 && shown <= 1.0, "{d} m");
            before = size;
        }
        // Fading out, then none.
        let (_, half) = name_look((NAMES_FADE_FROM_M + NAMES_WITHIN_M) / 2.0).unwrap();
        assert!((half - 0.5).abs() < 0.01, "{half}");
        assert_eq!(name_look(NAMES_WITHIN_M), None);
        assert_eq!(name_look(120.0), None);
        assert_eq!(name_look(f32::NAN), None);
    }

    /// Runs the thread against `address`, as the game does.
    fn linked(
        address: SocketAddr,
    ) -> (
        mpsc::Sender<ClientMessage>,
        mpsc::Receiver<Event>,
        std::thread::JoinHandle<()>,
    ) {
        let (outgoing, from_game) = mpsc::channel();
        let (to_game, events) = mpsc::channel();
        let url = format!("ws://{address}{PREFIX}{PATH}");
        let thread = std::thread::spawn(move || link(&url, "TOKEN", &from_game, &to_game));
        (outgoing, events, thread)
    }

    /// A server that answers its first caller with this status, and no
    /// track.
    fn answering(status: &'static str) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                let answer = format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\n\r\n");
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        address
    }

    #[test]
    fn the_token_that_opens_a_ride_never_reaches_the_log() {
        let token = "a-session-token-to-ride-with";
        let open_once = |quiet: bool| {
            // A server that hangs up: the request has gone by then.
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("ws://{}/api/v1/ride/ws", listener.local_addr().unwrap());
            std::thread::spawn(move || drop(listener.accept()));
            crate::logfile::logged(quiet, || assert!(open(&url, token).is_err()))
        };
        let told = open_once(false);
        assert!(told.contains(token), "tungstenite says it at trace: {told}");
        let told = open_once(true);
        assert!(!told.contains(token), "{told}");
    }

    // The handshake callback's error type is the library's.
    #[allow(clippy::result_large_err)]
    #[test]
    fn the_thread_gets_on_the_track_and_leaves_with_the_game() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut bearer = None;
            let mut socket =
                tungstenite::accept_hdr(stream, |request: &Request, response: Response| {
                    bearer = request
                        .headers()
                        .get(AUTHORIZATION)
                        .and_then(|value| value.to_str().ok())
                        .map(str::to_string);
                    Ok(response)
                })
                .unwrap();
            socket
                .send(Message::text(r#"{"type":"welcome","you":1,"riders":[]}"#))
                .unwrap();
            socket
                .send(Message::text(r#"{"type":"fireworks"}"#))
                .unwrap();
            // The game's word, until its goodbye.
            let mut states = Vec::new();
            loop {
                match socket.read() {
                    Ok(Message::Text(text)) => states.push(text.as_str().to_string()),
                    Ok(Message::Close(_)) | Err(_) => break,
                    Ok(_) => {}
                }
            }
            (bearer, states)
        });

        let (outgoing, events, thread) = linked(address);
        let welcome = events.recv_timeout(Duration::from_secs(5));
        assert!(matches!(
            welcome,
            Ok(Event::Message(ServerMessage::Welcome { you: 1, .. }))
        ));
        // What a newer server says and this game does not know is handed
        // over as such, not as an end.
        assert!(matches!(
            events.recv_timeout(Duration::from_secs(5)),
            Ok(Event::Message(ServerMessage::Unknown))
        ));
        outgoing
            .send(ClientMessage::State(said(10.0, 9.0)))
            .unwrap();
        outgoing
            .send(ClientMessage::Emote { emote: Emote::Wave })
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        // The ride is over: the thread says goodbye and ends.
        drop(outgoing);
        thread.join().unwrap();
        let (bearer, states) = server.join().unwrap();
        assert_eq!(bearer.as_deref(), Some("Bearer TOKEN"));
        assert_eq!(states.len(), 2, "{states:?}");
        assert!(
            states[0].starts_with(r#"{"type":"state","distance_m":10.0"#),
            "{states:?}"
        );
        assert_eq!(states[1], r#"{"type":"emote","emote":"wave"}"#);
    }

    #[test]
    fn a_refusal_ends_the_tries() {
        // The session is no longer known; the server is from before
        // riders met.
        for (status, why) in [
            ("401 Unauthorized", Link::Refused),
            ("404 Not Found", Link::Unsupported),
        ] {
            let (_outgoing, events, thread) = linked(answering(status));
            let Ok(Event::Ended(link)) = events.recv_timeout(Duration::from_secs(5)) else {
                panic!("{status}: not an end");
            };
            assert_eq!(link, why);
            thread.join().unwrap();
        }
    }

    /// The encrypted way, which nothing local exercises: against a real
    /// HTTPS server that has no track, the handshake must succeed and the
    /// refusal be read as an end, not as a lost connection.
    /// `RUSTINE_TEST_TLS_SERVER=www.example.org cargo test -p rustine-game encrypted -- --ignored`
    #[test]
    #[ignore = "needs the network, and a server to name"]
    fn an_encrypted_server_without_a_track_is_told_apart() {
        let server = std::env::var("RUSTINE_TEST_TLS_SERVER").expect("RUSTINE_TEST_TLS_SERVER");
        let url = track_url(&server).unwrap();
        assert!(url.starts_with("wss://"), "{url}");
        let (_outgoing, from_game) = mpsc::channel();
        let (to_game, events) = mpsc::channel();
        let thread = std::thread::spawn(move || link(&url, "TOKEN", &from_game, &to_game));
        match events.recv_timeout(Duration::from_secs(30)) {
            Ok(Event::Ended(link)) => assert!(matches!(link, Link::Unsupported | Link::Refused)),
            Ok(Event::Lost) => panic!("the connection or its handshake failed"),
            Ok(Event::Message(_) | Event::Latency(_)) => panic!("a track, there?"),
            Err(_) => panic!("no answer in time"),
        }
        thread.join().unwrap();
    }

    #[test]
    fn an_absent_server_is_tried_again_until_the_game_leaves() {
        // Nothing listens there: the port was only just given back.
        let address = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let (outgoing, events, thread) = linked(address);
        assert!(matches!(
            events.recv_timeout(Duration::from_secs(5)),
            Ok(Event::Lost)
        ));
        drop(outgoing);
        thread.join().unwrap();
    }

    fn said(distance_m: f64, speed_mps: f32) -> RiderState {
        RiderState {
            distance_m,
            lateral_m: 1.5,
            heading: 0.0,
            speed_mps,
            power_w: 220.0,
            cadence_rpm: 88.0,
            at_s: None,
        }
    }

    #[test]
    fn the_track_is_where_the_server_is() {
        assert_eq!(
            track_url("rustine.example.org").as_deref(),
            Some("wss://rustine.example.org/api/v1/ride/ws")
        );
        assert_eq!(
            track_url("192.0.2.10:7425").as_deref(),
            Some("ws://192.0.2.10:7425/api/v1/ride/ws")
        );
        assert_eq!(
            track_url("https://rustine.example.org/").as_deref(),
            Some("wss://rustine.example.org/api/v1/ride/ws")
        );
        assert_eq!(track_url("ftp://rustine.example.org"), None);
    }

    #[test]
    fn on_a_route_gaps_go_along_its_road() {
        let lap = f64::from(LAP_M);
        assert_eq!(Course::of(None), Course::Track);
        assert_eq!(Course::Track.gap_m(lap - 5.0, 5.0), gap_m(lap - 5.0, 5.0));
        // A loop: the short way round it, laps aside.
        let lake = Course::Road {
            length_m: 1000.0,
            closed: true,
        };
        assert_eq!(lake.gap_m(990.0, 10.0), -20.0);
        assert_eq!(lake.gap_m(2_040.0, 10.0), 30.0);
        // A road with ends: as far as it is, ahead or behind.
        let col = Course::Road {
            length_m: 1000.0,
            closed: false,
        };
        assert_eq!(col.gap_m(990.0, 10.0), 980.0);
        assert_eq!(col.gap_m(10.0, 990.0), -980.0);
    }

    #[test]
    fn the_others_are_drawn_on_the_road_of_the_route_ridden() {
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let mut presence = Presence {
            course: Course::of(Some(&route)),
            ..Presence::default()
        };
        let who = Who {
            id: 7,
            username: "lea".to_string(),
            display_name: "Léa".to_string(),
            appearance: Appearance::default(),
            country: None,
            virtual_rider: false,
        };
        presence.riders.insert(
            7,
            Remote {
                said: Some((said(300.0, 8.0), 10.0)),
                drawn: Drawn::at(&said(300.0, 8.0)),
                ..Remote::new(who)
            },
        );
        let placed = presence.place(10.0, 1.0 / 60.0, Some(&route), None);
        assert_eq!(placed.len(), 1);
        let (on_road, ..) = ride::on_road(&route, 300.0, 1.5, 0.0);
        assert!(placed[0].position.distance(on_road) < 0.5);
        // Without the route (it is not there yet), nobody is drawn on the
        // track instead.
        assert!(presence.place(10.0, 1.0 / 60.0, None, None).is_empty());
        // The cars see them where they ride, and the list where they are.
        let road = presence.on_the_road();
        assert_eq!(road.len(), 1);
        assert!((road[0].0 - 300.0).abs() < 1.0);
        let mut session =
            RideSession::start(rustine_sim::Rider::default(), None, Some(&route), 0.25);
        session.motion.elapsed_s = 60.0;
        let others = presence.others(&session);
        assert!((others[0].gap_m - 50.0).abs() < 1.0, "{}", others[0].gap_m);
        // Gone round where they ride, on the road and not on the track.
        let near = presence.near(&session, false);
        assert_eq!(near.len(), 1);
        assert!((near[0].gap_m - 50.0).abs() < 1.0 && near[0].lateral_m == 1.5);
        assert!(presence.near(&session, true).is_empty());
        // Gone from the route: back to the track.
        presence.leave();
        assert_eq!(presence.course(), Course::Track);
        assert!(presence.on_the_road().is_empty());
    }

    #[test]
    fn a_virtual_rider_keeps_its_lane_and_goes_up_round_a_slower_one() {
        let mut presence = Presence::default();
        let who = Who {
            id: 9,
            username: "~9".to_string(),
            display_name: "Lucie Martin".to_string(),
            appearance: Appearance::default(),
            country: Some("FR".to_string()),
            virtual_rider: true,
        };
        // The server says no line: it rides its own, at the bottom.
        let fast = RiderState {
            lateral_m: 0.0,
            ..said(100.0, 14.0)
        };
        presence.riders.insert(
            9,
            Remote {
                said: Some((fast, 10.0)),
                drawn: Drawn::at(&fast),
                ..Remote::new(who)
            },
        );
        let dt = 1.0 / 60.0;
        let line = |placed: &[Placed]| placed[0].position;
        let alone = presence.place(10.0, dt, None, Some((50.0, 10.0, 0.6)));
        let own = presence.riders[&9].line.unwrap();
        assert!((own - RIDING_LINE_M).abs() < 0.5, "{own}");
        let _ = line(&alone);
        // This game's rider 4 m ahead on its line, slower: up the banking.
        for _ in 0..120 {
            presence.place(10.0, dt, None, Some((104.0, 10.0, own)));
        }
        let up = presence.riders[&9].line.unwrap();
        assert!(up > own + VIRTUAL_ASIDE_M - 0.05, "{up}");
        // In the list, a virtual rider says it is one.
        let session = RideSession::start(rustine_sim::Rider::default(), None, None, 0.25);
        assert!(presence.others(&session)[0].virtual_rider);
    }

    #[test]
    fn a_virtual_rider_whose_outing_is_over_goes_and_the_one_in_its_place_comes() {
        let (to_game, events) = mpsc::channel();
        let (outgoing, _from_game) = mpsc::channel();
        let mut presence = Presence {
            connection: Some(Connection {
                outgoing,
                events: Mutex::new(events),
            }),
            ..Presence::default()
        };
        let mut session = RideSession::start(rustine_sim::Rider::default(), None, None, 0.25);
        let bot = |id: u64, name: &str| Who {
            id,
            username: format!("~{id}"),
            display_name: name.to_string(),
            appearance: Appearance::default(),
            country: Some("IT".to_string()),
            virtual_rider: true,
        };
        let send = |message| to_game.send(Event::Message(message)).unwrap();
        let at = |id, distance_m, speed_mps| rustine_net::ride::Position {
            id,
            state: said(distance_m, speed_mps),
        };
        send(ServerMessage::Welcome {
            you: 1,
            riders: vec![bot(7, "Chiara Gallo")],
        });
        send(ServerMessage::States {
            riders: vec![at(7, 300.0, 12.0)],
        });
        let changes = presence.hear(1.0, &mut session, None);
        assert!(changes.contains(&Change::Came(7, Appearance::default())));
        assert_eq!(presence.others(&session).len(), 1);
        // Its ride over, it leaves as a rider does; another comes, from a
        // standing start.
        send(ServerMessage::Left { id: 7 });
        send(ServerMessage::Joined {
            rider: bot(8, "Urs Favre"),
        });
        send(ServerMessage::States {
            riders: vec![at(8, 120.0, 0.5)],
        });
        let changes = presence.hear(2.0, &mut session, None);
        assert_eq!(
            changes,
            vec![Change::Gone(7), Change::Came(8, Appearance::default())]
        );
        let others = presence.others(&session);
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].name, "Urs Favre");
        assert!(others[0].virtual_rider);
        let placed = presence.place(2.0, 1.0 / 60.0, None, None);
        assert_eq!(placed.len(), 1);
    }

    #[test]
    fn a_game_asks_for_the_virtual_riders_of_its_room_only_when_it_wants_them() {
        let url = "wss://rustine.example.org/api/v1/ride/ws";
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let room = route_room(&route.name, route.length);
        assert_eq!(ride_url(url, None, false), url);
        assert_eq!(ride_url(url, None, true), format!("{url}?virtual=1"));
        assert_eq!(
            ride_url(url, Some(&route), true),
            format!("{url}?route={room}&virtual=1")
        );
        assert_eq!(
            ride_url(url, Some(&route), false),
            format!("{url}?route={room}")
        );
    }

    #[test]
    fn gaps_go_the_short_way_round() {
        let lap = f64::from(LAP_M);
        assert_eq!(gap_m(130.0, 100.0), 30.0);
        assert_eq!(gap_m(100.0, 130.0), -30.0);
        // Laps ridden do not count: only where each is on the track.
        assert_eq!(gap_m(100.0 + 3.0 * lap, 130.0), -30.0);
        // Just behind, across the line.
        assert!((gap_m(lap - 5.0, 5.0) + 10.0).abs() < 1e-3);
    }

    #[test]
    fn long_names_are_cut() {
        assert_eq!(short("Léa"), "Léa");
        let cut = short("Un nom vraiment beaucoup trop long pour la piste");
        assert_eq!(cut.chars().count(), NAME_CHARS);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn a_rider_s_country_is_one_a_list_knows() {
        let who = |country: Option<&str>| Who {
            id: 1,
            username: "lea".to_string(),
            display_name: "Léa".to_string(),
            appearance: Appearance::default(),
            country: country.map(str::to_string),
            virtual_rider: false,
        };
        assert_eq!(country_of(&who(Some("FR"))).as_deref(), Some("FR"));
        assert_eq!(country_of(&who(None)), None);
        // What no list knows is not shown.
        assert_eq!(country_of(&who(Some("<b>"))), None);
    }

    #[test]
    fn a_rider_is_drawn_riding_between_its_words() {
        // 10 m/s, a word every 200 ms, sixty frames a second.
        let dt = 1.0 / 60.0;
        let mut last = said(100.0, 10.0);
        let mut drawn = Drawn::at(&last);
        let (mut age, mut previous) = (0.0, drawn.distance_m);
        for frame in 1..=600u32 {
            let t = f64::from(frame) * f64::from(dt);
            age += f64::from(dt);
            if frame % 12 == 0 {
                last = said(100.0 + 10.0 * t, 10.0);
                age = 0.0;
            }
            drawn.follow(&last, age, dt);
            // Never backwards, never far from where it really is.
            assert!(drawn.distance_m >= previous, "frame {frame}");
            assert!(
                (drawn.distance_m - (100.0 + 10.0 * t)).abs() < 0.5,
                "frame {frame}"
            );
            previous = drawn.distance_m;
        }
    }

    #[test]
    fn a_rider_moves_on_smoothly_whatever_its_words_take_on_their_way() {
        // 10 m/s, a word every 100 ms said when, 30 ms to the server,
        // which relays the last it has a little more often than ten times
        // a second (some twice), each 20 to 250 ms on its way; sixty
        // frames a second.
        let dt = 1.0 / 60.0;
        let mut remote = Remote::new(Who {
            id: 1,
            username: "lea".to_string(),
            display_name: "Léa".to_string(),
            appearance: Appearance::default(),
            country: None,
            virtual_rider: false,
        });
        // Its clock is 1000 s ahead of this one.
        let truth = |t: f64| 100.0 + 10.0 * t;
        let word = |t: f64| RiderState {
            at_s: Some(1000.0 + t),
            ..said(truth(t), 10.0)
        };
        let mut arrivals: Vec<(f64, RiderState)> = Vec::new();
        for k in 0..220u32 {
            let relayed = f64::from(k) * 0.097 + 0.037;
            // The last word said before the relay.
            let said_at = ((relayed - 0.03) * 10.0).floor() / 10.0;
            let took = 0.02 + 0.23 * ((f64::from(k) * 2.399).sin() * 0.5 + 0.5);
            arrivals.push((relayed + took, word(said_at.max(0.0))));
        }
        arrivals.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut next = 0;
        let mut previous: Option<f64> = None;
        for frame in 1..=1080u32 {
            let now = f64::from(frame) * f64::from(dt);
            while next < arrivals.len() && arrivals[next].0 <= now {
                remote.take(arrivals[next].1, now);
                next += 1;
            }
            let Some((state, when)) = remote.said else {
                continue;
            };
            remote.drawn.follow(&state, now - when, dt);
            if now > 1.0 {
                // As fast as it rides, frame after frame: no jerks.
                let step = remote.drawn.distance_m - previous.unwrap();
                assert!(
                    (step / f64::from(dt) - 10.0).abs() < 1.5,
                    "frame {frame}: {step}"
                );
                // And about where it was a word's shortest way ago (50 to
                // 130 ms): never the 250 ms of the slowest.
                let behind = truth(now - 0.05) - remote.drawn.distance_m;
                assert!((-0.2..0.9).contains(&behind), "frame {frame}: {behind}");
            }
            previous = Some(remote.drawn.distance_m);
        }
    }

    #[test]
    fn a_clock_that_drifts_away_is_followed() {
        // Its clock loses 0.4 % of the time (as an f32 one did), then
        // gains as much; its words take 40 to 90 ms, ten a second, for
        // an hour.
        let mut clock = Clock::default();
        let mut worst: f64 = 0.0;
        for k in 0..36_000u32 {
            let now = f64::from(k) * 0.1;
            let theirs = if now < 1800.0 {
                500.0 + now * 0.996
            } else {
                500.0 + 1800.0 * 0.996 + (now - 1800.0) * 1.004
            };
            let took = 0.04 + 0.05 * (f64::from(k) * 1.7).sin().abs();
            let came = now + took;
            let when = clock.time_of(theirs, came);
            assert!(when <= came);
            if now > 60.0 {
                worst = worst.max(came - when);
            }
        }
        // Never seen as said much longer ago than it was: never stopped.
        assert!(worst < 0.4, "{worst}");
        assert!(worst < KEEPS_GOING_S);
    }

    #[test]
    fn a_silent_rider_stops_and_a_far_one_is_put_in_place() {
        let dt = 1.0 / 60.0;
        let word = said(100.0, 10.0);
        let mut drawn = Drawn::at(&word);
        for frame in 1..=600u32 {
            drawn.follow(&word, f64::from(frame) * f64::from(dt), dt);
        }
        // It rode on for a moment, then waits there.
        let stopped = 100.0 + 10.0 * KEEPS_GOING_S;
        assert!(
            (drawn.distance_m - stopped).abs() < 0.05,
            "{}",
            drawn.distance_m
        );

        // Its next word comes from half a lap away: no ride across the track.
        let far = RiderState {
            lateral_m: 3.0,
            ..said(240.0, 10.0)
        };
        drawn.follow(&far, 0.0, dt);
        assert_eq!(drawn.distance_m, 240.0);
        assert_eq!(drawn.lateral_m, 3.0);
        // A line change is followed smoothly.
        let higher = RiderState {
            lateral_m: 5.0,
            ..said(240.0, 10.0)
        };
        drawn.follow(&higher, 0.0, dt);
        assert!(drawn.lateral_m > 3.0 && drawn.lateral_m < 3.3);
    }
}
