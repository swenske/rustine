//! Where the camera stands in a ride, as the player chose it from the
//! icons' menu (▲): behind the rider as ever, close behind, beside, in
//! front looking back, from a drone above, or turning round the rider.
//! On a road it stands over the road itself as the camera behind does
//! (`ride::road_point`), never in a house; beside the rider it stands on
//! the side of the road's middle; anywhere it keeps above the ground, but
//! in a tunnel, where the ground is the hill over it: there the camera
//! stays in the bore, over the road, and one that would stand beside, high
//! above or round the rider gives way to the one behind from a little
//! before the tunnel to a little after it.

use glam::Vec3;
use rustine_world::Route;
use serde::{Deserialize, Serialize};

use crate::ride::{RiderPose, road_point};

/// A camera of the icons' menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", from = "String")]
pub enum View {
    /// Over the road behind the rider: the game's own.
    #[default]
    Behind,
    /// Close behind, lower.
    Close,
    /// Beside, on the side of the road's middle.
    Side,
    /// In front, looking back at the rider.
    Front,
    /// High above and behind.
    Drone,
    /// Turning round the rider, slowly.
    Orbit,
}

/// What a file says, the camera behind when it says one this game does
/// not know.
impl From<String> for View {
    fn from(name: String) -> Self {
        View::ALL
            .into_iter()
            .find(|view| view.key() == name)
            .unwrap_or_default()
    }
}

impl View {
    pub const ALL: [View; 6] = [
        View::Behind,
        View::Close,
        View::Side,
        View::Front,
        View::Drone,
        View::Orbit,
    ];

    /// Its name's text.
    pub fn name_key(self) -> &'static str {
        match self {
            View::Behind => "camera.behind",
            View::Close => "camera.close",
            View::Side => "camera.side",
            View::Front => "camera.front",
            View::Drone => "camera.drone",
            View::Orbit => "camera.orbit",
        }
    }

    /// Its key, as a file says it.
    pub fn key(self) -> &'static str {
        match self {
            View::Behind => "behind",
            View::Close => "close",
            View::Side => "side",
            View::Front => "front",
            View::Drone => "drone",
            View::Orbit => "orbit",
        }
    }
}

/// How high above the ground the camera keeps at least, metres.
const ABOVE_GROUND_M: f32 = 0.8;
/// How many seconds the orbit takes to go round.
const ORBIT_S: f32 = 40.0;
/// How far before a tunnel's mouth, and after its other, the camera
/// behind stands in for one that would leave the bore, metres: far enough
/// for it to glide down to the road before the mouth, and up again once
/// it is out.
const TUNNEL_REACH_M: f64 = 40.0;
/// How far out of a tunnel a camera over the road keeps the road's height
/// rather than the ground's: in front of a mouth the ground climbs to the
/// hill over the bore.
const MOUTH_REACH_M: f64 = 15.0;

impl View {
    /// The camera taken near a tunnel: one that stays over the road in the
    /// bore, else the one behind.
    fn by_a_tunnel(self) -> View {
        match self {
            View::Close | View::Front => self,
            View::Behind | View::Side | View::Drone | View::Orbit => View::Behind,
        }
    }
}

/// Whether some of the road from `from` to `to` metres along it is in a
/// tunnel.
fn tunnel_between(route: &Route, from: f64, to: f64) -> bool {
    if route.tunnels.is_empty() {
        return false;
    }
    let length = f64::from(route.length);
    let step = f64::from(route.step()).max(0.5);
    let count = route.line.len();
    let mut d = from;
    while d <= to + step {
        let at = if route.closed {
            d.rem_euclid(length)
        } else {
            d.clamp(0.0, length)
        };
        let index = (at / step).round() as usize;
        if route.in_tunnel(if route.closed { index % count } else { index }) {
            return true;
        }
        d += step;
    }
    false
}

/// What the camera looks at and where it stands, for `view`; none for
/// the camera behind, which the ride says (`RiderPose::chase`). On a road
/// `road_m` is where the rider is along it and `across` how far from its
/// middle; `ground` is the ground's height under a point (x, z).
pub fn place(
    view: View,
    pose: &RiderPose,
    road: Option<(&Route, f64, f32)>,
    seconds: f32,
    ground: impl Fn(f32, f32) -> f32,
) -> Option<(Vec3, Vec3)> {
    let rider = pose.position + Vec3::Y * 1.0;
    let view = match road {
        Some((route, at, _)) if tunnel_between(route, at - TUNNEL_REACH_M, at + TUNNEL_REACH_M) => {
            view.by_a_tunnel()
        }
        _ => view,
    };
    // Where along the road a camera over it stands, for those that do.
    let mut over = None;
    let (target, eye) = match (view, road) {
        (View::Behind, _) => return None,
        (View::Close, Some((route, at, across))) => {
            over = Some(at - 4.2);
            (
                road_point(route, at + 6.0, across, 1.2),
                road_point(route, at - 4.2, across.clamp(-1.0, 1.0), 2.1),
            )
        }
        (View::Front, Some((route, at, across))) => {
            over = Some(at + 7.5);
            (rider, road_point(route, at + 7.5, across * 0.5, 1.7))
        }
        (View::Side, Some((route, at, across))) => {
            // Over the road, on the side of its middle.
            let side = if across > 0.0 { -5.0 } else { 5.0 };
            (rider, road_point(route, at + 1.0, across + side, 1.5))
        }
        (View::Drone, Some((route, at, across))) => (
            road_point(route, at + 6.0, across, 0.0),
            road_point(route, at - 14.0, across, 22.0),
        ),
        (View::Close, None) => (
            rider + pose.forward * 5.0,
            rider - pose.forward * 4.0 + Vec3::Y * 1.0,
        ),
        (View::Front, None) => (rider, rider + pose.forward * 7.5 + Vec3::Y * 0.7),
        (View::Side, None) => (rider, rider + pose.outward * 5.5 + Vec3::Y * 0.5),
        (View::Drone, None) => (
            rider + pose.forward * 5.0,
            rider - pose.forward * 14.0 + Vec3::Y * 21.0,
        ),
        (View::Orbit, _) => {
            let a = seconds / ORBIT_S * std::f32::consts::TAU;
            let around = pose.forward * a.cos() + pose.outward * a.sin();
            (rider, rider - around * 7.0 + Vec3::Y * 1.8)
        }
    };
    // In a tunnel and in front of its mouths, the ground under the camera
    // is the hill over the bore: it keeps the road's height there.
    if let (Some((route, ..)), Some(at)) = (road, over)
        && tunnel_between(route, at - MOUTH_REACH_M, at + MOUTH_REACH_M)
    {
        return Some((target, eye));
    }
    let floor = ground(eye.x, eye.z) + ABOVE_GROUND_M;
    Some((target, eye.with_y(eye.y.max(floor))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose() -> RiderPose {
        RiderPose {
            position: Vec3::new(10.0, 2.0, -5.0),
            forward: Vec3::NEG_Z,
            outward: Vec3::X,
            chase: None,
        }
    }

    #[test]
    fn behind_is_the_ride_s_own_and_the_others_keep_above_the_ground() {
        assert_eq!(place(View::Behind, &pose(), None, 0.0, |_, _| 0.0), None);
        for view in View::ALL.into_iter().skip(1) {
            for seconds in [0.0, 7.0, 21.0] {
                // A hill higher than the rider wherever the camera stands.
                let (target, eye) =
                    place(view, &pose(), None, seconds, |_, _| 3.5).expect("a camera");
                assert!(eye.y >= 3.5 + ABOVE_GROUND_M, "{view:?} {eye}");
                assert!(eye.distance(target) > 2.0, "{view:?}");
            }
        }
        // In front, it looks back at the rider.
        let (target, eye) = place(View::Front, &pose(), None, 0.0, |_, _| 0.0).unwrap();
        assert!(eye.z < target.z);
        // The drone is high.
        let (_, eye) = place(View::Drone, &pose(), None, 0.0, |_, _| 0.0).unwrap();
        assert!(eye.y > 20.0);
    }

    #[test]
    fn on_a_road_the_camera_stands_over_it() {
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let (position, ..) = crate::ride::on_road(&route, 300.0, 4.5, 0.0);
        let pose = RiderPose {
            position,
            forward: Vec3::NEG_Z,
            outward: Vec3::X,
            chase: None,
        };
        let ground = |x: f32, z: f32| route.grid.height(x, z);
        for view in [View::Close, View::Side, View::Front, View::Drone] {
            let (_, eye) =
                place(view, &pose, Some((&route, 300.0, 1.0)), 0.0, ground).expect("a camera");
            // Within some metres of the road's line.
            let near = (0..=40)
                .map(|k| road_point(&route, 280.0 + f64::from(k), 0.0, 0.0))
                .map(|p| (p - eye).with_y(0.0).length())
                .fold(f32::MAX, f32::min);
            assert!(near < 8.0, "{view:?} {near}");
            assert!(eye.y > ground(eye.x, eye.z), "{view:?}");
        }
    }

    #[test]
    fn through_a_tunnel_the_camera_stays_in_its_bore() {
        let route = crate::route::tests::through_a_ridge();
        let points: Vec<usize> = route.tunnels[0].points(route.line.len()).collect();
        let step = f64::from(route.step());
        let first = points[0] as f64 * step;
        let last = points[points.len() - 1] as f64 * step;
        let bores = crate::tunnel::Bores::of(&route);
        let ground = |x: f32, z: f32| route.grid.height(x, z);
        let camera = |view: View, at: f64| {
            let (position, _, forward, outward) = crate::ride::on_road(&route, at, 4.5, 0.0);
            let pose = RiderPose {
                position,
                forward,
                outward,
                chase: None,
            };
            place(view, &pose, Some((&route, at, 1.0)), 9.0, ground)
        };
        // From a little before the tunnel to a little after it.
        let mut at = first - 30.0;
        while at < last + 30.0 {
            for view in [View::Behind, View::Side, View::Drone, View::Orbit] {
                assert_eq!(camera(view, at), None, "{view:?} at {at}");
            }
            // The camera behind, the ride's own (`RiderPose::chase`).
            let behind = at - crate::ride::CAMERA_BEHIND_M;
            if (first + 1.0..=last - 1.0).contains(&behind) {
                let eye = road_point(&route, behind, 1.0, crate::ride::CAMERA_UP_M);
                assert!(bores.hold(eye), "behind at {at}: {eye} out of the bore");
            }
            for (view, behind) in [(View::Close, -4.2), (View::Front, 7.5)] {
                let (_, eye) = camera(view, at).expect("a camera");
                // In the bore wherever it stands in the tunnel.
                if (first + 1.0..=last - 1.0).contains(&(at + behind)) {
                    assert!(bores.hold(eye), "{view:?} at {at}: {eye} out of the bore");
                }
            }
            at += 1.0;
        }
        // Far from it, the camera taken.
        assert!(camera(View::Drone, first - 200.0).is_some());
    }

    #[test]
    fn a_newer_game_s_camera_is_the_one_behind() {
        let read: View = serde_json::from_str(r#""helicopter""#).unwrap();
        assert_eq!(read, View::Behind);
        assert_eq!(serde_json::to_string(&View::Drone).unwrap(), r#""drone""#);
    }
}
