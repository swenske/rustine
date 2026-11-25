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
use crate::inspect::Inspection;
use crate::map::Plan;
use crate::presence::{Course, Link, Other, Presence};
use crate::ride::{PowerSource, RideSession};
use crate::tr;
use crate::trainer::Gear;
use crate::zones::{Zone, Zones};

/// Riders named in the list of who is on the track.
const RIDERS_SHOWN: usize = 8;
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
}

fn figure(name: &str, value: String, unit: &str) -> Figure {
    Figure {
        name: name.to_string(),
        value,
        unit: unit.to_string(),
        zone: None,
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
    /// Where the FTP test stands, what it asks (`ftp_test.rs`; the game's
    /// to say).
    pub test: Option<String>,
    /// The session ridden: its steps, where the rider is in it, what it
    /// asks (`session.rs`; the game's to say).
    pub session: Option<crate::session::Strip>,
    /// Where the route is looked over from, and how it plays
    /// ([`Hud::inspecting`]).
    pub inspect: Option<String>,
    pub others: Others,
    /// The Ride's controllers are asleep: what to do.
    pub controllers_asleep: Option<String>,
    /// The heart rate monitor gives no heart rate: what to do.
    pub heart_silent: Option<String>,
    /// The place just entered, as a road sign would say it.
    pub place: Option<String>,
    pub profile: Option<Profile>,
    pub map: Option<Map>,
    /// At the bottom: without a trainer, where the power comes from;
    /// looking a route over, what the keys do.
    pub bottom: Option<String>,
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
            PowerSource::Simulated => Some(t("hud.source_simulated").to_string()),
            PowerSource::Keyboard => Some(t("hud.source_keyboard").to_string()),
        };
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
            test: None,
            session: None,
            inspect: None,
            others: others(&ridden, &company, presence),
            controllers_asleep: (devices.bluetooth_on() && devices.controllers.is_empty())
                .then(|| t("hud.controllers_asleep").to_string()),
            heart_silent: devices
                .heart_silent
                .then(|| t("devices.heart_silent_hint").to_string()),
            place: route.and(place).map(str::to_string),
            profile: route.map(|route| profile(route, session, &all)),
            map: route.and_then(|route| map(route, session, &all)),
            bottom,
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

    /// Looking the route over rather than riding it: the distance in
    /// metres, where the rider is and how it plays, and the keys for it.
    pub fn inspecting(&mut self, inspection: &Inspection, road_m: f64) {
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
        self.inspect = Some(inspection.words(road_m));
        self.bottom = Some(t("hud.hint_inspect").to_string());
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
            speed: format!("{:.0} km/h", other.speed_kmh),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn names(figures: &[Figure]) -> Vec<&str> {
        figures.iter().map(|f| f.name.as_str()).collect()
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
        );
        hud.inspecting(&Inspection::default(), 432.6);
        let distance = &hud.band.line[0];
        assert_eq!(
            (distance.value.as_str(), distance.unit.as_str()),
            ("433", "m")
        );
        assert_eq!(hud.inspect.as_deref(), Some("Inspection · ⏸ 433 m"));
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
    fn the_nearest_riders_are_those_kept() {
        let row = |gap_m: f32| Row {
            name: format!("{gap_m}"),
            country: None,
            gap: String::new(),
            gap_m,
            speed: String::new(),
        };
        let rows = [row(900.0), row(40.0), row(-5.0), row(-300.0), row(-2000.0)];
        let kept: Vec<f32> = nearest(&rows, 3).iter().map(|r| r.gap_m).collect();
        assert_eq!(kept, [40.0, -5.0, -300.0]);
        assert_eq!(nearest(&rows, 0).len(), 0);
        assert_eq!(nearest(&rows, 9).len(), 5);
    }
}
