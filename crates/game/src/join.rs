//! Going to ride beside someone followed who rides now
//! (`rustine_net::social::RidingNow`, as the home page lists them): the
//! ride starts on their road, where they were when the server last said,
//! and once riding together has them there, the rider is carried beside
//! them for a quarter of a minute, at their speed whatever the legs do,
//! the time to get going; a count says how long is left. Then the ride is
//! the rider's own: its clock starts there (`RideSession::begin_again`),
//! and nothing of what came before is kept.
//!
//! A ride begun so starts where another was, not on the line: it says
//! where (`NewActivity::route_from_m`), and its laps and climbs are timed
//! from the line as any ride's, the stretch before it first comes to the
//! line left out: a lap goes on a board once the route is ridden whole
//! after that.

use rustine_net::ride::route_room;
use rustine_net::social::RidingNow;
use rustine_world::Route;

use crate::i18n::{number, t};
use crate::presence::Course;
use crate::ride::RideSession;
use crate::route::Found;
use crate::tr;

/// How long the rider is carried beside who they join, seconds.
pub const ASSIST_S: f32 = 15.0;
/// How long who is joined is waited for on the road before the ride goes
/// on alone, seconds.
pub const WAIT_S: f32 = 45.0;
/// How far beside them, metres.
const BESIDE_M: f32 = 1.0;

/// Where someone rides, as this computer knows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place<'a> {
    Velodrome,
    /// A route this computer has too.
    Route(&'a Found),
    /// A route it does not have: nowhere to join them.
    Elsewhere,
}

/// Where `riding` rides: the track, or the route of this computer whose
/// room is theirs.
pub fn place_of<'a>(riding: &RidingNow, found: &'a [Found]) -> Place<'a> {
    match &riding.room {
        None => Place::Velodrome,
        Some(room) => found
            .iter()
            .find(|route| route_room(&route.name, route.length_m) == *room)
            .map_or(Place::Elsewhere, Place::Route),
    }
}

/// What the home page says of someone who rides now: where, how far
/// along, how fast.
pub fn brief(riding: &RidingNow, place: Place) -> String {
    let km = number(riding.distance_m / 1000.0, 1);
    let kmh = number(f64::from(riding.speed_mps) * 3.6, 0);
    match place {
        Place::Velodrome => tr!(
            "home.riding_on",
            place = t("routes.velodrome"),
            km = km,
            kmh = kmh
        ),
        Place::Route(route) => {
            tr!("home.riding_on", place = route.name, km = km, kmh = kmh)
        }
        Place::Elsewhere => tr!("home.riding_elsewhere", km = km, kmh = kmh),
    }
}

/// A ride begun beside someone.
#[derive(Debug, Clone, PartialEq)]
pub struct Join {
    pub username: String,
    /// Their name, as others see it.
    pub name: String,
    /// Where they were along their road when the server last said.
    at_m: f64,
    /// Seconds still carried, once they are heard on the road.
    left_s: Option<f32>,
    waited_s: f32,
}

impl Join {
    pub fn new(riding: &RidingNow) -> Self {
        Self {
            username: riding.rider.username.clone(),
            name: riding.rider.display_name.clone(),
            at_m: riding.distance_m,
            left_s: None,
            waited_s: 0.0,
        }
    }

    /// Where the ride starts on `route`, kilometres along it: where they
    /// were (on a loop, on the lap they are in).
    pub fn start_km(&self, route: &Route) -> f64 {
        let length = f64::from(route.length);
        let at = if route.closed && length > 0.0 {
            self.at_m.rem_euclid(length)
        } else {
            self.at_m.clamp(0.0, (length - 50.0).max(0.0))
        };
        at / 1000.0
    }

    /// A frame of `dt` seconds later: who is joined is where `friend`
    /// says (how far along their course, their line, their speed; none
    /// while riding together has not heard them). While it lasts, the
    /// rider is carried beside them. Whether it goes on: over once the
    /// time is up, or they are gone, or they never came.
    pub fn step(
        &mut self,
        session: &mut RideSession,
        friend: Option<(f64, f32, f32)>,
        route: Option<&Route>,
        dt: f32,
    ) -> bool {
        match (friend, self.left_s) {
            (Some((at_m, lateral_m, speed_mps)), left) => {
                let left = left.unwrap_or(ASSIST_S) - dt;
                if left <= 0.0 {
                    return false;
                }
                self.left_s = Some(left);
                let course = Course::of(route);
                let gap_m = course.gap_m(at_m, course.mine(session));
                // On their left where the road has room, else their right.
                let low = match route {
                    Some(route) => crate::route::lines(route, session.road_m()).0,
                    None => 0.3,
                };
                let beside = if lateral_m - BESIDE_M >= low {
                    lateral_m - BESIDE_M
                } else {
                    lateral_m + BESIDE_M
                };
                session.carried(route, f64::from(gap_m), beside, speed_mps);
                true
            }
            // Gone while the rider was carried: the ride is their own.
            (None, Some(_)) => false,
            (None, None) => {
                self.waited_s += dt;
                self.waited_s < WAIT_S
            }
        }
    }

    /// Whether the rider is carried now.
    pub fn carries(&self) -> bool {
        self.left_s.is_some()
    }

    /// What the HUD says of it: who is waited for, or how long the rider
    /// is carried still.
    pub fn words(&self) -> String {
        match self.left_s {
            Some(left) => tr!(
                "join.carried",
                name = self.name,
                s = left.ceil().max(1.0) as u32
            ),
            None => tr!("join.waiting", name = self.name),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use rustine_net::social::Rider;

    use super::*;

    fn riding(room: Option<String>, distance_m: f64) -> RidingNow {
        RidingNow {
            rider: Rider {
                username: "lea".to_string(),
                display_name: "Léa M.".to_string(),
                country: Some("FR".to_string()),
            },
            room,
            distance_m,
            speed_mps: 8.0,
        }
    }

    fn found(name: &str, length_m: f32) -> Found {
        Found {
            path: PathBuf::from(format!("{name}.route.json")),
            name: name.to_string(),
            length_m,
            climb_m: 0.0,
            country: None,
            unpaved: None,
            author: None,
        }
    }

    #[test]
    fn someone_is_joined_where_this_computer_has_their_road() {
        let routes = [found("Tour du lac", 10_480.0), found("Col", 25_000.0)];
        let lake = riding(Some(route_room("Tour du lac", 10_480.0)), 4_300.0);
        assert_eq!(place_of(&lake, &routes), Place::Route(&routes[0]));
        assert_eq!(
            brief(&lake, place_of(&lake, &routes)),
            "Tour du lac · km 4,3 · 29 km/h"
        );
        // The track, which every game has.
        let track = riding(None, 12_250.0);
        assert_eq!(place_of(&track, &routes), Place::Velodrome);
        // A route this computer does not have: said, and nowhere to go.
        let away = riding(Some(route_room("Ailleurs", 5_000.0)), 900.0);
        assert_eq!(place_of(&away, &routes), Place::Elsewhere);
        assert!(brief(&away, Place::Elsewhere).contains("km 0,9"));
    }

    #[test]
    fn the_rider_is_carried_beside_them_for_a_while_then_rides_alone() {
        let mut join = Join::new(&riding(None, 120.0));
        let mut session = RideSession::start(Default::default(), Some(70.0), None, 0.0);
        // Not heard yet: nothing moves, and the HUD says who is awaited.
        assert!(join.step(&mut session, None, None, 0.1));
        assert!(!join.carries());
        assert_eq!(session.motion.speed_mps, 0.0);
        assert!(join.words().contains("Léa M."));
        // Heard, 80 m ahead on the track at 9 m/s: level with them at
        // once, a metre beside, at their speed, legs still or not.
        let course = Course::Track;
        let theirs = course.mine(&session) + 80.0;
        assert!(join.step(&mut session, Some((theirs, 2.0, 9.0)), None, 0.1));
        assert!(join.carries());
        assert!(course.gap_m(theirs, course.mine(&session)).abs() < 0.01);
        assert_eq!(session.motion.speed_mps, 9.0);
        assert!((session.lateral_m - 1.0).abs() < 1e-3);
        assert_eq!(
            join.words(),
            "Avec Léa M. : encore 15 s d'aide pour te lancer"
        );
        // Against the inner edge, the rider goes on their other side.
        assert!(join.step(&mut session, Some((theirs, 0.6, 9.0)), None, 0.1));
        assert!((session.lateral_m - 1.6).abs() < 1e-3);
        // A quarter of a minute later it is over.
        let mut frames = 0;
        while join.step(&mut session, Some((theirs, 2.0, 9.0)), None, 0.1) {
            frames += 1;
            assert!(frames < 200);
        }
        assert!((145..=150).contains(&frames), "{frames}");
        // Someone who never comes is not waited for for ever.
        let mut alone = Join::new(&riding(None, 0.0));
        let mut waited = 0.0;
        while alone.step(&mut session, None, None, 1.0) {
            waited += 1.0;
        }
        assert!(waited < WAIT_S + 1.0);
        // Gone while the rider was carried: over at once.
        let mut left = Join::new(&riding(None, 0.0));
        assert!(left.step(&mut session, Some((0.0, 2.0, 5.0)), None, 0.1));
        assert!(!left.step(&mut session, None, None, 0.1));
    }

    #[test]
    fn the_ride_starts_where_they_were_on_their_lap() {
        let join = Join::new(&riding(Some("x".to_string()), 23_500.0));
        let mut route = Route::parse(&rustine_world::listenbourg::col_du_lurenberg()).unwrap();
        let length = f64::from(route.length);
        // A road with ends: no further than its end.
        route.closed = false;
        assert!(join.start_km(&route) * 1000.0 <= length);
        route.closed = true;
        let at = join.start_km(&route) * 1000.0;
        assert!((at - 23_500.0f64.rem_euclid(length)).abs() < 1e-6);
    }
}
