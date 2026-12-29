//! What the rider sees while riding, in words and figures: a band of the
//! power (and what it is a kilo) between the legs and the heart on one
//! side, the speed and the road's slope (or the laps) on the other, with
//! distance, time, height and the virtual gear under it; who else is on
//! the track, the place just entered, the route's profile and its map
//! (where the rider and the others are on it), and without a trainer
//! where the power comes from. A game shell lays it out ([`Hud::of`]
//! every frame).

use rustine_world::{Route, Surface};

use crate::company::Company;
use crate::config::DEFAULT_WEIGHT_KG;
use crate::devices::Devices;
use crate::i18n::{number, t};
use crate::inspect::{self, Inspection, PACES, Place, pace_words};
use crate::map::Plan;
use crate::presence::{Course, Link, Other, Presence};
use crate::ride::{PowerSource, RideSession};
use crate::tr;
use crate::trainer::Gear;
use crate::zones::{Zone, Zones};

/// Riders named in the list of who is on the track, at most: the HUD's
/// layout says how many it shows ahead and behind (`ladder`).
const RIDERS_SHOWN: usize = 32;
/// How long a place's name is shown once entered, seconds.
const SIGN_S: f32 = 7.0;
/// Points of the profile, about.
const PROFILE_POINTS: usize = 280;

/// A figure: what it is, its value, its unit (may be empty), and the
/// zone it is in, the colour it is drawn in (`zones.rs`).
#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    pub name: String,
    pub value: String,
    pub unit: String,
    pub zone: Option<Zone>,
    /// Its mean since the start, "moy. 138", where the element of the
    /// power and the figures shows one (`More::of`).
    pub mean: Option<String>,
}

fn figure(name: &str, value: String, unit: &str) -> Figure {
    Figure {
        name: name.to_string(),
        value,
        unit: unit.to_string(),
        zone: None,
        mean: None,
    }
}

/// The others on the track or the route, or why there are none to see.
#[derive(Debug, Clone, PartialEq)]
pub enum Others {
    Nobody,
    Word(String),
    /// Where they are, then each of them, the furthest ahead first; and
    /// how many more, left out as further from the rider.
    Riders {
        title: String,
        rows: Vec<Row>,
        hidden: usize,
    },
}

/// Another rider in the list of who is there.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    /// Their country's code, for its flag, when they say it.
    pub country: Option<String>,
    /// Where they are, in words, and metres ahead (behind, below zero).
    pub gap: String,
    pub gap_m: f32,
    pub speed: String,
    /// A lap of the route's board, ridden again.
    pub ghost: bool,
    /// The sign they sent, while it shows.
    pub emote: Option<rustine_net::ride::Emote>,
}

/// Who rides here, around the rider: the nearest ahead (the furthest
/// first, to be shown above the rider) and behind (the nearest first, to
/// be shown under), and how many more each way.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ladder {
    pub ahead: Vec<Row>,
    pub behind: Vec<Row>,
    pub more_ahead: usize,
    pub more_behind: usize,
}

/// Of `rows`, the furthest ahead first, at most `ahead` ahead of the
/// rider and `behind` behind; level with the rider counts as ahead.
pub fn ladder(rows: &[Row], ahead: usize, behind: usize) -> Ladder {
    let mut before: Vec<&Row> = rows.iter().filter(|r| r.gap_m >= 0.0).collect();
    let mut after: Vec<&Row> = rows.iter().filter(|r| r.gap_m < 0.0).collect();
    before.sort_by(|a, b| a.gap_m.total_cmp(&b.gap_m));
    after.sort_by(|a, b| b.gap_m.total_cmp(&a.gap_m));
    let more_ahead = before.len().saturating_sub(ahead);
    let more_behind = after.len().saturating_sub(behind);
    before.truncate(ahead);
    after.truncate(behind);
    Ladder {
        ahead: before.into_iter().rev().cloned().collect(),
        behind: after.into_iter().cloned().collect(),
        more_ahead,
        more_behind,
    }
}

/// A distance between riders, short: "+38 m", "−1,2 km", "à côté".
pub fn gap_short(gap_m: f32) -> String {
    let far = gap_m.abs();
    if far < 2.0 {
        return t("hud.beside").to_string();
    }
    let sign = if gap_m > 0.0 { "+" } else { "−" };
    if far < 1000.0 {
        format!("{sign}{far:.0} m")
    } else {
        format!("{sign}{} km", number(f64::from(far) / 1000.0, 1))
    }
}

/// Of `rows`, the `room` nearest to the rider, in their order.
pub fn nearest(rows: &[Row], room: usize) -> Vec<&Row> {
    let mut by_near: Vec<usize> = (0..rows.len()).collect();
    by_near.sort_by(|a, b| rows[*a].gap_m.abs().total_cmp(&rows[*b].gap_m.abs()));
    by_near.truncate(room);
    by_near.sort_unstable();
    by_near.into_iter().map(|k| &rows[k]).collect()
}

/// The route's profile, and where the rider is on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// The line, in pieces of one surface (paved or not): each point
    /// from 0 to 1 along (x) and up (y, from the lowest point to the
    /// highest).
    pub pieces: Vec<(Vec<(f32, f32)>, bool)>,
    /// Where the rider is, the same way.
    pub here: (f32, f32),
    /// Where the others riding it are.
    pub others: Vec<(f32, f32)>,
    /// How far along, of how far, the climb, and the surface off the
    /// asphalt.
    pub caption: String,
    /// Where the route's data comes from.
    pub source: Option<String>,
}

/// The route seen from above, and who is where on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Map {
    pub plan: Plan,
    /// Where the rider is, in the plan's box.
    pub here: (f32, f32),
    /// Where the others riding it are.
    pub others: Vec<(f32, f32)>,
}

/// Looking a route over, all the HUD shows of the ride but the map and
/// the profile: whether it plays, its paces and the one taken, and the
/// road's slope (on the track, the laps), where the rider is along it in
/// metres, and its height.
#[derive(Debug, Clone, PartialEq)]
pub struct InspectBar {
    pub playing: bool,
    /// The paces' words, "1×" to "5×", and the one taken.
    pub paces: Vec<String>,
    pub pace: usize,
    pub figures: Vec<Figure>,
    /// Paused on a road somewhere on Earth: maps of the world to open
    /// there (`inspect::Place`), none else…
    pub maps: Vec<inspect::Map>,
    /// …and the place's latitude and longitude, to copy.
    pub coordinates: Option<String>,
}

/// The band at the top of the picture: the power in the middle, large,
/// and what goes with it on either side and under it.
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    /// The power, and what it is a kilo.
    pub power: Figure,
    pub per_kg: String,
    /// Left of the power: the legs and the heart.
    pub west: Vec<Figure>,
    /// Right of it: the speed, and the road's slope or the laps.
    pub east: Vec<Figure>,
    /// Under it, smaller: distance, time, altitude, the gear.
    pub line: Vec<Figure>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hud {
    /// How dark the picture is on the way from the end of a road back to
    /// its start (the figures stay).
    pub dark: f32,
    pub band: Band,
    /// The brakes are on.
    pub brake: Option<String>,
    /// Where a warm-up stands (the game's to say).
    pub warm_up: Option<String>,
    /// Who the rider joins, and how long they are carried beside them
    /// still (`join.rs`; the game's to say).
    pub join: Option<String>,
    /// Where the FTP test stands, what it asks (`ftp_test.rs`; the game's
    /// to say).
    pub test: Option<String>,
    /// The session ridden: its steps, where the rider is in it, what it
    /// asks (`session.rs`; the game's to say).
    pub session: Option<crate::session::Strip>,
    /// Looking the route over: its bar, which stands for the ride's
    /// figures ([`Hud::inspecting`]).
    pub inspect: Option<InspectBar>,
    pub others: Others,
    /// How the bike's devices stand: how many are connected, what is
    /// missing of what the rider rides with. None where the game looks
    /// for no device.
    pub devices: Option<crate::devices::Standing>,
    /// The place just entered, as a road sign would say it.
    pub place: Option<String>,
    pub profile: Option<Profile>,
    pub map: Option<Map>,
    /// At the bottom: without a trainer, where the power comes from;
    /// looking a route over, what the keys do.
    pub bottom: Option<String>,
    /// The power is the player's to set, by touch (`crate::TOUCH`): no
    /// trainer gives it, and no keys are there to.
    pub by_hand: bool,
}

/// Where another rider is, in words.
pub fn gap_text(gap_m: f32) -> String {
    if gap_m.abs() < 2.0 {
        t("hud.level").to_string()
    } else if gap_m > 0.0 {
        tr!("hud.ahead", m = format!("{gap_m:.0}"))
    } else {
        tr!("hud.behind", m = format!("{:.0}", -gap_m))
    }
}

impl Hud {
    /// What to show now. `place`: the place just entered ([`Signs`]);
    /// `uses`: what the rider rides with, for the devices' sign;
    /// `weight_kg`: the cyclist's, for the watts a kilo (none: the weight
    /// assumed); `zones`: what colours the power and the heart (the
    /// power's zone is that of the last seconds', which a pedal stroke
    /// does not change).
    #[allow(clippy::too_many_arguments)]
    pub fn of(
        session: &RideSession,
        devices: &Devices,
        presence: &Presence,
        company: Option<&Company>,
        route: Option<&Route>,
        place: Option<&str>,
        weight_kg: Option<f32>,
        zones: Zones,
        uses: crate::devices::Uses,
    ) -> Self {
        let weight = weight_kg.unwrap_or(DEFAULT_WEIGHT_KG).max(1.0);
        // Those riding the route together, and the pacers and ghosts of
        // this rider's.
        let ridden = presence.others(session);
        let company = match (company, route) {
            (Some(company), Some(route)) => company.others(session, route),
            _ => Vec::new(),
        };
        let all: Vec<&Other> = ridden.iter().chain(&company).collect();
        let power = Figure {
            zone: zones.power(session.power_smooth_w).map(Zone::Power),
            ..figure(t("hud.power"), format!("{:.0}", session.power_w), "W")
        };
        let per_kg = tr!(
            "hud.per_kg",
            wkg = number(f64::from(session.power_w / weight), 1)
        );
        let mut west = vec![figure(
            t("hud.cadence"),
            format!("{:.0}", session.cadence_rpm),
            t("hud.cadence_unit"),
        )];
        if let Some(hr) = session.heart_rate {
            west.push(Figure {
                zone: zones.heart(hr).map(Zone::Heart),
                ..figure(t("hud.heart"), hr.to_string(), "bpm")
            });
        }
        let mut east = vec![figure(
            t("hud.speed"),
            number(f64::from(session.motion.speed_kmh()), 1),
            "km/h",
        )];
        east.push(match route {
            Some(_) => figure(
                t("hud.grade"),
                number(f64::from(session.grade) * 100.0, 1),
                "%",
            ),
            None => figure(t("hud.laps"), session.laps().to_string(), ""),
        });
        let elapsed = session.motion.elapsed_s as u64;
        let mut line = vec![
            figure(
                t("hud.distance"),
                number(session.motion.distance_m / 1000.0, 2),
                "km",
            ),
            figure(
                t("hud.time"),
                format!(
                    "{}:{:02}:{:02}",
                    elapsed / 3600,
                    elapsed / 60 % 60,
                    elapsed % 60
                ),
                "",
            ),
        ];
        if let Some(route) = route {
            line.push(figure(
                t("hud.altitude"),
                format!("{:.0}", route.altitude(session.road_m())),
                "m",
            ));
        }
        if devices.gears() {
            line.push(figure(
                t("hud.gear"),
                devices.gear.0.to_string(),
                &format!("/ {}", Gear::COUNT),
            ));
        }
        // With a trainer, nothing: the rider knows where the power comes
        // from, and the controllers say what they do.
        let bottom = match session.source {
            PowerSource::Trainer => None,
            PowerSource::Estimated => Some(t("hud.source_estimated").to_string()),
            PowerSource::Simulated => Some(t("hud.source_simulated").to_string()),
            PowerSource::Keyboard => Some(t("hud.source_keyboard").to_string()),
        };
        let by_hand = crate::TOUCH
            && matches!(
                session.source,
                PowerSource::Simulated | PowerSource::Keyboard
            );
        Self {
            dark: session.dark.clamp(0.0, 1.0),
            band: Band {
                power,
                per_kg,
                west,
                east,
                line,
            },
            brake: (session.brake > 0.05).then(|| t("hud.brake").to_string()),
            warm_up: None,
            join: None,
            test: None,
            session: None,
            inspect: None,
            others: others(&ridden, &company, presence),
            devices: devices.standing(uses),
            place: route.and(place).map(str::to_string),
            profile: route.map(|route| profile(route, session, &all)),
            map: route.and_then(|route| map(route, session, &all)),
            bottom,
            by_hand,
        }
    }
}

impl Hud {
    /// The air's temperature where the rider is (`weather::temperature`),
    /// after the altitude.
    pub fn temperature(&mut self, celsius: f32) {
        let after = t("hud.altitude");
        let at = self
            .band
            .line
            .iter()
            .position(|f| f.name == after)
            .map_or(self.band.line.len(), |k| k + 1);
        self.band.line.insert(
            at,
            figure(
                t("hud.temperature"),
                format!("{}", celsius.round() as i32),
                "°C",
            ),
        );
    }

    /// Looking the route over rather than riding it: its bar, with the
    /// distance in metres, and the keys for it; `place`, where on Earth
    /// the road is (`inspect::Place`), which the bar says and opens maps
    /// of once paused.
    pub fn inspecting(&mut self, inspection: &Inspection, road_m: f64, place: Option<&Place>) {
        let name = t("hud.distance");
        if let Some(distance) = self.band.line.iter_mut().find(|f| f.name == name) {
            distance.value = number(road_m, 0);
            distance.unit = "m".to_string();
        }
        // The track's laps, those it went round.
        let laps = t("hud.laps");
        if let Some(figure) = self.band.east.iter_mut().find(|f| f.name == laps) {
            figure.value = inspection.laps().to_string();
        }
        let wanted = [t("hud.grade"), laps, name, t("hud.altitude")];
        let figures = wanted
            .iter()
            .filter_map(|name| {
                self.band
                    .east
                    .iter()
                    .chain(&self.band.line)
                    .find(|f| f.name == *name)
                    .cloned()
            })
            .collect();
        self.inspect = Some(InspectBar {
            playing: inspection.playing,
            paces: (0..PACES.len()).map(pace_words).collect(),
            pace: inspection.pace(),
            figures,
            maps: place
                .filter(|_| !inspection.playing)
                .map(Place::maps)
                .unwrap_or_default(),
            coordinates: place
                .filter(|_| !inspection.playing)
                .map(Place::coordinates),
        });
        self.bottom = Some(t("hud.hint_inspect").to_string());
        // Looking over a route is no riding: no power to set.
        self.by_hand = false;
    }
}

/// Who is there: those riding together (`ridden`), the furthest ahead
/// first, and the rider's company; else why there is nobody to see.
fn others(ridden: &[Other], company: &[Other], presence: &Presence) -> Others {
    let on_track = presence.course() == Course::Track && company.is_empty();
    let mut others: Vec<&Other> = ridden.iter().chain(company).collect();
    others.sort_by(|a, b| b.gap_m.total_cmp(&a.gap_m));
    let word = match presence.link() {
        // The pacers and the ghosts are there whatever the link.
        _ if !company.is_empty() => None,
        Link::Off => None,
        Link::Connecting if on_track => Some(t("hud.connecting")),
        Link::Connecting => Some(t("hud.connecting_road")),
        Link::Lost => Some(t("hud.lost")),
        Link::Unsupported => Some(t("hud.unsupported")),
        Link::Refused => Some(t("hud.refused")),
        Link::Online if others.is_empty() && on_track => Some(t("hud.alone")),
        Link::Online if others.is_empty() => Some(t("hud.alone_road")),
        Link::Online => None,
    };
    if let Some(word) = word {
        return Others::Word(word.to_string());
    }
    if others.is_empty() {
        return Others::Nobody;
    }
    let rows: Vec<Row> = others
        .iter()
        .map(|other| Row {
            name: other.name.clone(),
            country: other.country.clone(),
            gap: gap_text(other.gap_m),
            gap_m: other.gap_m,
            // A virtual rider says it is one.
            speed: if other.virtual_rider {
                tr!(
                    "hud.virtual_speed",
                    speed = format!("{:.0}", other.speed_kmh)
                )
            } else {
                format!("{:.0} km/h", other.speed_kmh)
            },
            ghost: other.ghost,
            emote: other.emote,
        })
        .collect();
    Others::Riders {
        title: if on_track {
            t("hud.riders")
        } else {
            t("hud.riders_road")
        }
        .to_string(),
        rows: nearest(&rows, RIDERS_SHOWN).into_iter().cloned().collect(),
        hidden: rows.len().saturating_sub(RIDERS_SHOWN),
    }
}

fn map(route: &Route, session: &RideSession, others: &[&Other]) -> Option<Map> {
    let plan = Plan::of_route(route)?;
    let seen = |distance: f64| {
        let position = route.along(distance).position;
        plan.at([position[0], position[2]])
    };
    let road_m = session.road_m();
    Some(Map {
        here: seen(road_m),
        others: others
            .iter()
            .map(|other| seen(road_m + f64::from(other.gap_m)))
            .collect(),
        plan,
    })
}

fn profile(route: &Route, session: &RideSession, others: &[&Other]) -> Profile {
    let (low, high) = route
        .line
        .iter()
        .fold((f32::MAX, f32::MIN), |(low, high), p| {
            (low.min(p[2]), high.max(p[2]))
        });
    let span = (high - low).max(20.0);
    let count = route.line.len();
    let at = |k: usize| {
        (
            k as f32 / (count - 1).max(1) as f32,
            (route.line[k][2] - low) / span,
        )
    };
    // Pale where the road is paved, the colour of sand where it is not.
    let every = (count / PROFILE_POINTS).max(1);
    let samples: Vec<usize> = (0..count).step_by(every).collect();
    let paved = |k: usize| route.surfaces[k] == Surface::Paved;
    let mut pieces = Vec::new();
    let mut from = 0;
    while from + 1 < samples.len() {
        let mut to = from + 1;
        while to + 1 < samples.len() && paved(samples[to]) == paved(samples[from]) {
            to += 1;
        }
        pieces.push((
            samples[from..=to].iter().map(|k| at(*k)).collect(),
            paved(samples[from]),
        ));
        from = to;
    }
    let length = f64::from(route.length);
    let point = |road_m: f64| {
        let along = if route.closed {
            road_m.rem_euclid(length)
        } else {
            road_m.clamp(0.0, length)
        };
        at((((along / length) * (count - 1) as f64) as usize).min(count - 1))
    };
    let done = session.road_m().rem_euclid(length);
    let road_m = session.road_m();
    let others = others
        .iter()
        .map(|other| point(road_m + f64::from(other.gap_m)))
        .collect();
    let (done_km, total_km) = (
        number(done / 1000.0, 1),
        number(f64::from(route.length) / 1000.0, 1),
    );
    let climb = format!("{:.0}", route.climb);
    let off_asphalt = match session.surface {
        Surface::Paved => None,
        Surface::Gravel => Some(t("hud.surface_gravel")),
        Surface::Track => Some(t("hud.surface_track")),
        Surface::Path => Some(t("hud.surface_path")),
    };
    let caption = match off_asphalt {
        Some(surface) => tr!(
            "hud.of_route_on",
            done = done_km,
            total = total_km,
            climb = climb,
            surface = surface
        ),
        None => tr!(
            "hud.of_route",
            done = done_km,
            total = total_km,
            climb = climb
        ),
    };
    Profile {
        pieces,
        here: point(road_m),
        others,
        caption,
        // All of them: whose data a route is made of is said while it is
        // ridden (OpenStreetMap's licence asks it as well).
        source: (!route.sources.is_empty()).then(|| route.sources.join(" · ")),
    }
}

/// Further than this from a frame to the next is a jump (the inspection, a
/// start by a friend along the road), not riding.
const JUMP_M: f64 = 60.0;

/// The places a ride enters, as road signs: each named for a while.
#[derive(Debug, Clone, Default)]
pub struct Signs {
    entered: Option<(String, f32)>,
    before: f64,
}

impl Signs {
    /// The rider now at `now_m` along the road, `dt` seconds later.
    pub fn ride_on(&mut self, route: Option<&Route>, now_m: f64, dt: f32) {
        let from = std::mem::replace(&mut self.before, now_m);
        // After a jump, the sign just passed, if there is one: none of
        // those jumped over.
        if (now_m - from).abs() > JUMP_M {
            self.entered = None;
        }
        let from = from.max(now_m - JUMP_M);
        let Some(route) = route else {
            return;
        };
        if let Some(name) = route.sign_between(from, now_m).filter(|_| now_m > from) {
            self.entered = Some((name.to_string(), SIGN_S));
        } else if let Some((_, left)) = &mut self.entered {
            *left -= dt;
            if *left <= 0.0 {
                self.entered = None;
            }
        }
    }

    /// The place just entered, while it is named.
    pub fn shown(&self) -> Option<&str> {
        self.entered.as_ref().map(|(name, _)| name.as_str())
    }

    /// A new ride: no place entered yet.
    pub fn forget(&mut self) {
        self.entered = None;
    }
}

/// What the HUD's elements show besides [`Hud`], as the layout asks
/// (`hud_layout.rs`): worked out every frame by [`More::of`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct More {
    /// The figures chosen, with what they say now; those the ride does
    /// not have (the heart without a strap, the gear without a trainer
    /// that has them, the altitude on the track) left out.
    pub figures: Vec<(crate::hud_layout::Figure, Figure)>,
    /// "moy. 231 W".
    pub mean: String,
    /// The power's zone now, 1 to 7; none without an FTP.
    pub zone: Option<u8>,
    /// Seconds in each zone of power; none without an FTP.
    pub zone_s: Option<[f32; 7]>,
    pub ladder: Ladder,
    /// Every rider here, for the ruler: name, flag, gap, ghost, sign.
    pub everyone: Vec<Row>,
    /// The power and the heart of the last minutes, a second each, the
    /// oldest first; and what colours them.
    pub seconds: Vec<(f32, Option<u16>)>,
    pub zones: Zones,
    /// The road ahead, on a route.
    pub road: Option<RoadAhead>,
    /// The sign this rider sent, while it shows.
    pub emote: Option<rustine_net::ride::Emote>,
    /// Who the rider is, where an account says: their own row of who
    /// rides here bears their name and their flag, as the others' do.
    pub me: Option<Me>,
}

/// The rider's own name and country, as the others see them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Me {
    pub name: String,
    pub country: Option<String>,
}

/// What the map and the profile say of a route, besides `Map` and
/// `Profile`.
#[derive(Debug, Clone, PartialEq)]
pub struct RoadAhead {
    pub name: String,
    /// "4,3 / 25,0 km".
    pub along: String,
    pub altitude: String,
    pub ahead: crate::hud_road::Ahead,
    /// The whole route's profile in bars: height from 0 to 1, steepness.
    pub bars: Vec<(f32, crate::hud_road::Steep)>,
    /// How far along the rider is, 0 to 1.
    pub done: f32,
    /// The road ridden since the start (of the lap), in the map's box.
    pub trail: Vec<(f32, f32)>,
    /// The way the road goes, in the map's box: across and down.
    pub forward: (f32, f32),
    /// Drinking water (true) and cafés, in the map's box.
    pub stops: Vec<((f32, f32), bool)>,
    /// The hairpins, in the map's box, in their order.
    pub hairpins: Vec<(f32, f32)>,
    /// How many metres the map's side is.
    pub side_m: f32,
}

impl More {
    /// What the elements show of `hud` now: the ride `session` on `route`
    /// (none on the track) and what was worked out of it once (`notes`),
    /// what it added up to (`tally`), the zones the account says, the
    /// layout the player made, the rider's own sign, and who they are
    /// (`me`, nobody without an account).
    #[allow(clippy::too_many_arguments)]
    pub fn of(
        hud: &Hud,
        session: &RideSession,
        route: Option<&Route>,
        notes: Option<&crate::hud_road::Notes>,
        tally: &crate::tally::Tally,
        zones: Zones,
        layout: &crate::hud_layout::Layout,
        emote: Option<rustine_net::ride::Emote>,
        me: Option<Me>,
    ) -> Self {
        use crate::hud_layout::Figure as F;
        let band = &hud.band;
        let named = |key: &'static str| {
            let name = t(key);
            band.west
                .iter()
                .chain(&band.east)
                .chain(&band.line)
                .find(|f| f.name == name)
                .cloned()
        };
        let mean = |value: String| Some(tr!("hud.mean_value", value = value));
        let mut figures = Vec::new();
        for chosen in layout.figures_shown() {
            let shown = match chosen {
                // Beside what they say now, their means since the start,
                // as the power's.
                F::Cadence => named("hud.cadence").map(|f| Figure {
                    mean: tally
                        .mean_cadence_rpm()
                        .and_then(|rpm| mean(format!("{rpm:.0}"))),
                    ..f
                }),
                F::Heart => named("hud.heart").map(|f| Figure {
                    mean: tally
                        .mean_heart_bpm()
                        .and_then(|bpm| mean(format!("{bpm:.0}"))),
                    ..f
                }),
                F::Speed => named("hud.speed").map(|f| Figure {
                    mean: mean(number(f64::from(tally.mean_speed_kmh()), 1)),
                    ..f
                }),
                // On the track, its laps.
                F::Grade => named("hud.grade").or_else(|| named("hud.laps")),
                F::Distance => named("hud.distance"),
                F::Time => named("hud.time"),
                F::Climbed => route
                    .map(|_| figure(t("hud.climbed"), format!("{:.0}", tally.climbed_m()), "m")),
                F::Altitude => named("hud.altitude"),
                F::Temperature => named("hud.temperature"),
                F::Gear => named("hud.gear"),
                F::Other => None,
            };
            if let Some(shown) = shown {
                figures.push((chosen, shown));
            }
        }
        let rows = match &hud.others {
            Others::Riders { rows, .. } => rows.clone(),
            _ => Vec::new(),
        };
        let minutes = usize::from(layout.minutes.clamp(1, 5)) * 60;
        let road = match (route, notes, &hud.map) {
            (Some(route), Some(notes), Some(map)) => {
                let road_m = session.road_m();
                let length = f64::from(route.length);
                let along = if route.closed {
                    road_m.rem_euclid(length)
                } else {
                    road_m.clamp(0.0, length)
                };
                let forward = route.along(along).forward;
                let at = |d: f64| {
                    let p = route.along(d).position;
                    map.plan.at([p[0], p[2]])
                };
                Some(RoadAhead {
                    name: route.name.clone(),
                    along: tr!(
                        "hud.along",
                        done = number(along / 1000.0, 1),
                        total = number(length / 1000.0, 1)
                    ),
                    altitude: format!("{:.0} m", route.altitude(along)),
                    ahead: notes.ahead(route, road_m),
                    bars: notes.bars.clone(),
                    done: (along / length.max(1.0)) as f32,
                    trail: (0..=TRAIL_POINTS)
                        .map(|k| at(along * k as f64 / TRAIL_POINTS as f64))
                        .collect(),
                    forward: (forward[0], forward[1]),
                    stops: notes
                        .stops
                        .iter()
                        .filter(|_| layout.stops)
                        .map(|(p, water)| (map.plan.at(*p), *water))
                        .collect(),
                    hairpins: notes.hairpins.iter().map(|d| at(*d)).collect(),
                    side_m: map.plan.side_m(),
                })
            }
            _ => None,
        };
        Self {
            figures,
            mean: tr!("hud.mean", w = format!("{:.0}", tally.mean_w())),
            zone: zones.power(session.power_smooth_w),
            zone_s: zones.ftp_w.map(|_| tally.zone_s()),
            ladder: ladder(&rows, layout.ahead(), layout.behind()),
            everyone: rows,
            seconds: tally
                .last(minutes)
                .map(|second| (second.power_w, second.heart))
                .collect(),
            zones,
            road,
            emote,
            me,
        }
    }
}

/// Where the riders go on the ruler of look B, `height` high, the rider
/// in its middle: each one's mark at its gap to scale (the square root of
/// its distance, up to `RULER_M`), and its name moved off the others' so
/// that none covers another, those ahead above the rider's own, those
/// behind under it. In `rows`' order: (mark, name), from the top.
pub fn ruler(rows: &[Row], height: f32) -> Vec<(f32, f32)> {
    let middle = height / 2.0;
    let reach = middle - 12.0;
    let mark = |gap: f32| middle - gap.signum() * reach * (gap.abs().min(RULER_M) / RULER_M).sqrt();
    let mut out: Vec<(f32, f32)> = rows
        .iter()
        .map(|r| (mark(r.gap_m), mark(r.gap_m)))
        .collect();
    let spread = |out: &mut Vec<(f32, f32)>, which: Vec<usize>, low: f32, high: f32| {
        let mut order = which;
        order.sort_by(|a, b| out[*a].0.total_cmp(&out[*b].0));
        let mut before = f32::MIN;
        for (k, i) in order.iter().enumerate() {
            let floor = if k == 0 { low } else { before + RULER_ROW };
            out[*i].1 = out[*i].0.max(floor);
            before = out[*i].1;
        }
        let mut after = f32::MAX;
        for (k, i) in order.iter().enumerate().rev() {
            let ceiling = if k + 1 == order.len() {
                high
            } else {
                after - RULER_ROW
            };
            out[*i].1 = out[*i].1.min(ceiling);
            after = out[*i].1;
        }
    };
    let ahead: Vec<usize> = (0..rows.len()).filter(|k| rows[*k].gap_m >= 0.0).collect();
    let behind: Vec<usize> = (0..rows.len()).filter(|k| rows[*k].gap_m < 0.0).collect();
    spread(&mut out, ahead, 13.0, middle - 32.0);
    spread(&mut out, behind, middle + 32.0, height - 13.0);
    out
}

/// How many points the road ridden is drawn with on the map.
const TRAIL_POINTS: usize = 80;

/// How far the ruler reaches each way, metres, and how far apart its
/// names keep.
pub const RULER_M: f32 = 1500.0;
pub const RULER_ROW: f32 = 27.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// A rider with controllers and a heart rate monitor.
    const USES: crate::devices::Uses = crate::devices::Uses {
        controllers: true,
        heart: true,
    };

    fn names(figures: &[Figure]) -> Vec<&str> {
        figures.iter().map(|f| f.name.as_str()).collect()
    }

    #[test]
    fn a_jump_names_none_of_the_places_it_passes() {
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let length = f64::from(route.length);
        // Where a sign stands, to the metre.
        let sign = (1..length as u32)
            .map(f64::from)
            .find(|at| route.sign_between(at - 1.0, *at).is_some())
            .expect("a place with a sign");
        let mut signs = Signs::default();
        signs.ride_on(Some(&route), (sign - 0.5).max(0.0), 0.1);
        signs.ride_on(Some(&route), sign + 0.5, 0.1);
        assert!(signs.shown().is_some(), "ridden past");
        // Far beyond it, from its start.
        let far = sign + 2.0 * JUMP_M;
        assert!(route.sign_between(sign + 1.0, far).is_none() && far < length);
        let mut signs = Signs::default();
        signs.ride_on(Some(&route), far, 0.1);
        assert_eq!(signs.shown(), None);
    }

    #[test]
    fn the_band_says_the_power_and_what_it_is_a_kilo() {
        let session = RideSession {
            power_w: 245.0,
            cadence_rpm: 92.0,
            ..RideSession::default()
        };
        let devices = Devices::default();
        let hud = Hud::of(
            &session,
            &devices,
            &Presence::default(),
            None,
            None,
            None,
            Some(70.0),
            Zones::default(),
            USES,
        );
        assert_eq!(hud.band.power.value, "245");
        assert_eq!(hud.band.per_kg, "3,5 W/kg");
        // The weight assumed without one.
        let assumed = Hud::of(
            &session,
            &devices,
            &Presence::default(),
            None,
            None,
            None,
            None,
            Zones::default(),
            USES,
        );
        assert_eq!(assumed.band.per_kg, "3,3 W/kg");
        // On the track: the laps, no altitude, no gear without a trainer
        // that has them, no heart without a strap.
        assert_eq!(names(&hud.band.west), ["CADENCE"]);
        assert_eq!(names(&hud.band.east), ["VITESSE", "TOURS"]);
        assert_eq!(names(&hud.band.line), ["DISTANCE", "TEMPS"]);
        assert!(hud.profile.is_none() && hud.map.is_none());
        let strapped = RideSession {
            heart_rate: Some(142),
            ..session
        };
        let hud = Hud::of(
            &strapped,
            &devices,
            &Presence::default(),
            None,
            None,
            None,
            None,
            Zones::default(),
            USES,
        );
        assert_eq!(names(&hud.band.west), ["CADENCE", "CARDIO"]);
        // Without zones, no colour; with them, the power's of its last
        // seconds, the heart's of its beats.
        assert_eq!(hud.band.west[1].zone, None);
        let zones = Zones {
            ftp_w: Some(250),
            max_heart_bpm: Some(190),
        };
        let riding = RideSession {
            power_w: 400.0,
            power_smooth_w: 240.0,
            ..strapped
        };
        let hud = Hud::of(
            &riding,
            &devices,
            &Presence::default(),
            None,
            None,
            None,
            None,
            zones,
            USES,
        );
        assert_eq!(hud.band.power.value, "400");
        assert_eq!(hud.band.power.zone, Some(Zone::Power(4)));
        assert_eq!(hud.band.west[1].zone, Some(Zone::Heart(3)));
        assert_eq!(hud.band.west[0].zone, None);
    }

    #[test]
    fn looking_a_route_over_says_metres() {
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let session = RideSession::default();
        let mut hud = Hud::of(
            &session,
            &Devices::default(),
            &Presence::default(),
            None,
            Some(&route),
            None,
            None,
            Zones::default(),
            USES,
        );
        let place = Place::on(&route, 432.6);
        hud.inspecting(&Inspection::default(), 432.6, place.as_ref());
        let distance = &hud.band.line[0];
        assert_eq!(
            (distance.value.as_str(), distance.unit.as_str()),
            ("433", "m")
        );
        // Its bar: paused, at 1×, the slope, the metres and the height.
        let bar = hud.inspect.as_ref().expect("a bar");
        assert!(!bar.playing);
        assert_eq!(bar.paces, ["1×", "2×", "3×", "5×"]);
        assert_eq!(bar.pace, 0);
        let names: Vec<&str> = bar.figures.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["PENTE", "DISTANCE", "ALTITUDE"]);
        assert_eq!(bar.figures[1].value, "433");
        // Paused somewhere on Earth: its maps, the IGN's in France, and
        // where it is; playing, none.
        assert_eq!(bar.maps.len(), 4);
        assert_eq!(bar.coordinates, place.as_ref().map(Place::coordinates));
        let mut playing = Inspection::default();
        playing.ask(crate::inspect::Ask::Toggle, 0.0, 100.0, false);
        hud.inspecting(&playing, 432.6, place.as_ref());
        let bar = hud.inspect.as_ref().unwrap();
        assert!(bar.maps.is_empty() && bar.coordinates.is_none());
        hud.inspecting(&Inspection::default(), 432.6, None);
        let bar = hud.inspect.as_ref().unwrap();
        assert!(bar.maps.is_empty() && bar.coordinates.is_none());
        // Whose data the route is made of: all of them.
        let source = hud
            .profile
            .as_ref()
            .and_then(|p| p.source.as_deref())
            .unwrap();
        assert!(
            source.starts_with("IGN")
                && source.contains("© OpenStreetMap (ODbL)")
                && source.ends_with(
                    "Météo-France: fiches climatologiques 1991-2020 (Licence Ouverte 2.0)"
                ),
            "{source}"
        );
        assert!(hud.bottom.unwrap().contains("Espace"));
    }

    #[test]
    fn the_map_shows_where_the_rider_is_on_the_route() {
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let mut session = RideSession::default();
        let at = |session: &RideSession| {
            Hud::of(
                session,
                &Devices::default(),
                &Presence::default(),
                None,
                Some(&route),
                None,
                None,
                Zones::default(),
                USES,
            )
            .map
            .unwrap()
        };
        let map = at(&session);
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() + (a.1 - b.1).abs() < 0.01;
        assert!(near(map.here, map.plan.start), "{:?}", map.here);
        assert!(map.others.is_empty());
        // Halfway: somewhere else, in the box.
        session.motion.distance_m = f64::from(route.length) / 2.0;
        let map = at(&session);
        assert!(!near(map.here, map.plan.start));
        assert!((0.0..=1.0).contains(&map.here.0) && (0.0..=1.0).contains(&map.here.1));
    }

    #[test]
    fn the_pacers_and_the_ghosts_are_among_the_others() {
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let session = RideSession::start(Default::default(), None, Some(&route), 0.0);
        let mut company = Company::new(&route, &[20, 30], &session);
        company.add_ghost(crate::company::made_up_ghost("Léa", 300, route.length));
        let hud = Hud::of(
            &session,
            &Devices::default(),
            &Presence::default(),
            Some(&company),
            Some(&route),
            None,
            None,
            Zones::default(),
            USES,
        );
        // On the route, whoever is riding together; the furthest ahead
        // first.
        let Others::Riders {
            title,
            rows,
            hidden,
        } = hud.others
        else {
            panic!("{:?}", hud.others);
        };
        assert_eq!(title, "SUR CE PARCOURS");
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Pierre Kiroule · 3,0 W/kg",
                "Jean Peuplu · 2,0 W/kg",
                "Léa · fantôme"
            ]
        );
        assert_eq!(hidden, 0);
        assert_eq!(hud.map.unwrap().others.len(), 3);
        assert_eq!(hud.profile.unwrap().others.len(), 3);
    }

    #[test]
    fn the_ruler_keeps_names_apart_and_on_their_side() {
        let row = |gap_m: f32| Row {
            name: String::new(),
            country: None,
            gap: String::new(),
            gap_m,
            speed: String::new(),
            ghost: false,
            emote: None,
        };
        let rows = [
            row(4.0),
            row(30.0),
            row(60.0),
            row(-3.0),
            row(-9.0),
            row(-2000.0),
        ];
        let marks = ruler(&rows, 340.0);
        for (k, (mark, name)) in marks.iter().enumerate() {
            if rows[k].gap_m >= 0.0 {
                assert!(
                    *mark <= 170.0 && *name <= 170.0 - 32.0 + 0.01,
                    "{k} {mark} {name}"
                );
            } else {
                assert!(
                    *mark >= 170.0 && *name >= 170.0 + 32.0 - 0.01,
                    "{k} {mark} {name}"
                );
            }
        }
        // None covers another.
        let mut names: Vec<f32> = marks.iter().map(|(_, n)| *n).collect();
        names.sort_by(f32::total_cmp);
        assert!(
            names.windows(2).all(|w| w[1] - w[0] >= RULER_ROW - 0.01),
            "{names:?}"
        );
        // Beyond its reach, at its end.
        assert!((marks[5].0 - (340.0 - 12.0)).abs() < 0.01);
    }

    #[test]
    fn more_says_what_the_layout_chose() {
        use crate::hud_layout::{Figure as F, Layout};
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let session = RideSession {
            cadence_rpm: 90.0,
            ..RideSession::default()
        };
        let hud = Hud::of(
            &session,
            &Devices::default(),
            &Presence::default(),
            None,
            Some(&route),
            None,
            None,
            Zones::default(),
            USES,
        );
        let notes = crate::hud_road::Notes::of(&route);
        let mut layout = Layout::default();
        let more = More::of(
            &hud,
            &session,
            Some(&route),
            Some(&notes),
            &crate::tally::Tally::default(),
            Zones::default(),
            &layout,
            None,
            None,
        );
        let chosen: Vec<F> = more.figures.iter().map(|(f, _)| *f).collect();
        // No strap, no gears, no temperature said: not there.
        assert_eq!(
            chosen,
            [
                F::Cadence,
                F::Speed,
                F::Grade,
                F::Distance,
                F::Time,
                F::Climbed,
                F::Altitude
            ]
        );
        assert_eq!(more.figures[0].1.value, "90");
        assert_eq!(more.zone_s, None);
        let road = more.road.expect("on a route");
        assert_eq!(road.bars.len(), crate::hud_road::BARS);
        assert!(road.side_m > 10.0);
        layout.shown = vec![F::Speed];
        let more = More::of(
            &hud,
            &session,
            None,
            None,
            &crate::tally::Tally::default(),
            Zones::default(),
            &layout,
            None,
            None,
        );
        assert_eq!(more.figures.len(), 1);
        assert!(more.road.is_none());
    }

    #[test]
    fn the_nearest_riders_are_those_kept() {
        let row = |gap_m: f32| Row {
            name: format!("{gap_m}"),
            country: None,
            gap: String::new(),
            gap_m,
            speed: String::new(),
            ghost: false,
            emote: None,
        };
        let rows = [row(900.0), row(40.0), row(-5.0), row(-300.0), row(-2000.0)];
        let kept: Vec<f32> = nearest(&rows, 3).iter().map(|r| r.gap_m).collect();
        assert_eq!(kept, [40.0, -5.0, -300.0]);
        assert_eq!(nearest(&rows, 0).len(), 0);
        assert_eq!(nearest(&rows, 9).len(), 5);
        // Ahead above, nearest next to the rider; behind under.
        let around = ladder(&rows, 1, 2);
        let gaps = |rows: &[Row]| rows.iter().map(|r| r.gap_m).collect::<Vec<_>>();
        assert_eq!(gaps(&around.ahead), [40.0]);
        assert_eq!(gaps(&around.behind), [-5.0, -300.0]);
        assert_eq!((around.more_ahead, around.more_behind), (1, 1));
        let all = ladder(&rows, 5, 5);
        assert_eq!(gaps(&all.ahead), [900.0, 40.0]);
        assert_eq!((all.more_ahead, all.more_behind), (0, 0));
        assert_eq!(gap_short(38.4), "+38 m");
        assert_eq!(gap_short(-1234.0), "−1,2 km");
        assert_eq!(gap_short(0.5), "à côté");
    }
}
