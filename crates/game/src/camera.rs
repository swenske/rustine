//! Where the camera stands in a ride, as the player chose it from the
//! icons' menu (▲): behind the rider as ever, close behind, low and very
//! close for speed (a wider picture the faster the ride, `rush`, whose
//! edges the game shell blurs as they stream past), beside, in front
//! looking back, from a drone above, or turning round the rider.
//! On a road it stands over the road itself as the camera behind does
//! (`ride::road_point`), never in a house; beside the rider it stands on
//! the side of the road's middle; anywhere it keeps above the ground, but
//! in a tunnel, where the ground is the hill over it: there the camera
//! stays in the bore, over the road, and one that would stand beside, high
//! above or round the rider gives way to the one behind from a little
//! before the tunnel to a little after it. On the track, beside is on the
//! infield's side, and all keep over the boards (`velodrome::camera_floor`).
//!
//! Wherever it stands, a camera never goes into what is built nor under
//! the ground (`Keeper`): where something stands between it and its
//! rider (a house, a wall, a bridge, the boards…, `solids.rs`), it rises
//! over it if it is low, else comes nearer the rider, at once, and goes
//! back slowly once it is past; what is coming it sees a little before.

use glam::Vec3;
use rustine_world::Route;
use serde::{Deserialize, Serialize};

use crate::ride::{RiderPose, road_point};
use crate::solids::Solids;

/// A camera of the icons' menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", from = "String")]
pub enum View {
    /// Over the road behind the rider: the game's own.
    #[default]
    Behind,
    /// Close behind, lower.
    Close,
    /// Low and very close behind, the picture widening and its edges
    /// streaming past as the ride goes faster: speed felt.
    Speed,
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
    pub const ALL: [View; 7] = [
        View::Behind,
        View::Close,
        View::Speed,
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
            View::Speed => "camera.speed",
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
            View::Speed => "speed",
            View::Side => "side",
            View::Front => "front",
            View::Drone => "drone",
            View::Orbit => "orbit",
        }
    }
}

/// How high above the ground the camera keeps at least, metres.
const ABOVE_GROUND_M: f32 = 0.8;
/// How far behind its rider the speed camera stands, and how high,
/// metres: as near as a motorbike's camera rides; it looks down the road
/// enough for the wheels to show over the HUD's foot.
const SPEED_BEHIND_M: f64 = 3.2;
const SPEED_UP_M: f32 = 1.8;
/// How fast the ride has to go for speed to be felt, and to be felt
/// most, m/s: 15 and 60 km/h.
const RUSH_FROM_MPS: f32 = 15.0 / 3.6;
const RUSH_FULL_MPS: f32 = 60.0 / 3.6;
/// How wide the speed camera sees, top to bottom, standing still and at
/// full speed, degrees: the others see 45.
const RUSH_FOV_DEG: (f32, f32) = (58.0, 74.0);

/// How much speed the camera `view` makes felt at `speed_mps`, from 0 to
/// 1: none but the speed camera's.
pub fn rush(view: View, speed_mps: f32) -> f32 {
    if view != View::Speed {
        return 0.0;
    }
    let t = ((speed_mps - RUSH_FROM_MPS) / (RUSH_FULL_MPS - RUSH_FROM_MPS)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How wide the camera `view` sees, top to bottom, degrees, with `rush`
/// of speed felt; `usual`, what the others see.
pub fn fov_deg(view: View, rush: f32, usual: f32) -> f32 {
    match view {
        View::Speed => RUSH_FOV_DEG.0 + (RUSH_FOV_DEG.1 - RUSH_FOV_DEG.0) * rush,
        _ => usual,
    }
}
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
            View::Close | View::Speed | View::Front => self,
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
        (View::Speed, Some((route, at, across))) => {
            over = Some(at - SPEED_BEHIND_M);
            (
                road_point(route, at + 16.0, across, -0.6),
                road_point(
                    route,
                    at - SPEED_BEHIND_M,
                    across.clamp(-1.0, 1.0),
                    SPEED_UP_M,
                ),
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
        (View::Speed, None) => (
            rider + pose.forward * 16.0 - Vec3::Y * 1.6,
            rider - pose.forward * SPEED_BEHIND_M as f32 + Vec3::Y * (SPEED_UP_M - 1.0),
        ),
        (View::Front, None) => (rider, rider + pose.forward * 7.5 + Vec3::Y * 0.7),
        // On the track, from the infield's side: out there are the boards
        // going up to the wall.
        (View::Side, None) => (rider, rider - pose.outward * 5.5 + Vec3::Y * 0.5),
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

/// What the camera taken looks at and where it stands, for a rider at
/// `pose`: the camera behind over the road on a route (`RiderPose::chase`),
/// above and outside the track at the velodrome; the others as `place`
/// has them.
pub fn aim(
    view: View,
    pose: &RiderPose,
    road: Option<(&Route, f64, f32)>,
    seconds: f32,
    ground: impl Fn(f32, f32) -> f32,
) -> (Vec3, Vec3) {
    if let Some(placed) = place(view, pose, road, seconds, ground) {
        return placed;
    }
    if road.is_some() {
        // Over the road behind the rider, looking up the road and at the
        // country ahead.
        let behind = pose.position - pose.forward * 8.5 + Vec3::Y * 4.4;
        let (eye, look) = pose
            .chase
            .unwrap_or((behind, pose.position + pose.forward * 7.0));
        (look, eye)
    } else {
        // Behind the rider, above and outside the track.
        let target = pose.position + Vec3::Y;
        (
            target,
            target - pose.forward * 9.5 + Vec3::Y * 6.5 + pose.outward * 4.0,
        )
    }
}

/// Whether a camera at `at` metres along the road is near enough a
/// tunnel to stay in its bore, where the ground over it is the hill's.
pub fn near_a_tunnel(route: &Route, at: f64) -> bool {
    tunnel_between(route, at - TUNNEL_REACH_M, at + TUNNEL_REACH_M)
}

/// How far apart the ground is looked at along a line, metres.
const GROUND_STEP_M: f32 = 0.75;
/// How far above the ground a line keeps clear of it, metres.
const GROUND_CLEAR_M: f32 = 0.2;

/// Where the line from `from` to `to` first meets what stands (`solids`)
/// or goes into the ground (`ground`: its height under x, z), from 0 (at
/// `from`) to 1; none when it is clear. The ground is let be near a tunnel
/// (`bored`), where it is the hill over the bore, and as long as the line
/// starts under it.
pub fn blocked(
    solids: &Solids,
    ground: impl Fn(f32, f32) -> f32,
    bored: bool,
    from: Vec3,
    to: Vec3,
) -> Option<f32> {
    let first = solids.first_hit(from, to);
    if bored {
        return first;
    }
    let along = to - from;
    let steps = (along.length() / GROUND_STEP_M).ceil().max(1.0) as u32;
    let mut above = None;
    for k in 0..=steps {
        let t = k as f32 / steps as f32;
        if first.is_some_and(|first| first <= t) {
            break;
        }
        let p = from + along * t;
        if p.y - ground(p.x, p.z) > GROUND_CLEAR_M {
            above = Some(t);
        } else if let Some(last) = above {
            return Some(last);
        }
    }
    first
}

/// How much higher a camera may rise over what is low, metres, by steps.
const LIFTS: [f32; 7] = [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0];
/// How far short of what it would go into a camera stops, metres.
const SHORT_M: f32 = 0.4;
/// How quickly it rises over what is coming, comes nearer for it, and
/// goes back once it is past, by second.
const RISE_RATE: f32 = 4.0;
const NEAR_RATE: f32 = 6.0;
const BACK_RATE: f32 = 1.0;
/// How high over the rider's feet the point a camera keeps in sight of
/// is, metres: their head, where nothing else stands.
pub const PIVOT_UP_M: f32 = 1.4;
/// How far ahead a camera looks for what is coming, seconds of the ride.
pub const AHEAD_S: f32 = 0.6;

/// Keeps a camera out of what stands and the ground, as one on a crane
/// would be: risen over what is low, else nearer its rider.
#[derive(Debug, Clone, Copy)]
pub struct Keeper {
    /// How much higher than wanted it stands, metres.
    lift: f32,
    /// How far from its rider it stands, from 0 (at them) to 1 (where
    /// wanted).
    reach: f32,
}

impl Default for Keeper {
    fn default() -> Self {
        Self {
            lift: 0.0,
            reach: 1.0,
        }
    }
}

impl Keeper {
    /// Where the camera stands, wanted at `eye`, looking at its rider's
    /// head, `pivot`; `soon`, the same a little later (`AHEAD_S`), where
    /// the ride is going; `dt` seconds after the last time; `blocked` says
    /// where a line first meets something (`blocked`, above). Something
    /// between the camera and its rider now moves it at once; something
    /// coming, smoothly.
    pub fn keep(
        &mut self,
        pivot: Vec3,
        eye: Vec3,
        soon: Option<(Vec3, Vec3)>,
        dt: f32,
        blocked: impl Fn(Vec3, Vec3) -> Option<f32>,
    ) -> Vec3 {
        let ease = |from: f32, to: f32, rate: f32| from + (to - from) * (1.0 - (-rate * dt).exp());
        // How much higher it has to stand for nothing to be in the way, if
        // that is enough.
        let rise = |(pivot, eye): (Vec3, Vec3)| {
            LIFTS
                .into_iter()
                .find(|lift| blocked(pivot, eye + Vec3::Y * *lift).is_none())
        };
        let now = rise((pivot, eye));
        let coming = soon.map_or(now, rise);
        let wanted = now.unwrap_or(0.0).max(coming.unwrap_or(0.0));
        let rate = if wanted > self.lift {
            RISE_RATE
        } else {
            BACK_RATE
        };
        self.lift = ease(self.lift, wanted, rate);
        if let Some(now) = now {
            self.lift = self.lift.max(now);
        }
        // Then as near its rider as the way to them is clear.
        let lift = Vec3::Y * self.lift;
        let clear = |(pivot, eye): (Vec3, Vec3)| {
            let length = (eye - pivot).length().max(1e-3);
            blocked(pivot, eye).map_or(1.0, |t| ((t * length - SHORT_M) / length).max(0.0))
        };
        let now = clear((pivot, eye + lift));
        let coming = soon.map_or(now, |(pivot, eye)| clear((pivot, eye + lift)));
        let wanted = now.min(coming);
        let rate = if wanted < self.reach {
            NEAR_RATE
        } else {
            BACK_RATE
        };
        self.reach = ease(self.reach, wanted, rate).min(now);
        pivot + (eye + lift - pivot) * self.reach
    }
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
            for (view, behind) in [(View::Close, -4.2), (View::Speed, -3.2), (View::Front, 7.5)] {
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

    /// A house from x = 5 to 9, six metres high, and a wall a metre and a
    /// half high from x = 2 to 2.3, further north.
    fn a_house_and_a_low_wall() -> Solids {
        use glam::Quat;
        let mut mesh = crate::geometry::FlatMesh::new();
        mesh.cuboid(
            Vec3::new(7.0, 3.0, 0.0),
            Vec3::new(2.0, 3.0, 6.0),
            Quat::IDENTITY,
            [1.0; 4],
        );
        mesh.cuboid(
            Vec3::new(2.15, 0.75, -30.0),
            Vec3::new(0.15, 0.75, 6.0),
            Quat::IDENTITY,
            [1.0; 4],
        );
        let mut solids = Solids::new();
        solids.add_all(&mesh);
        solids
    }

    #[test]
    fn a_camera_comes_nearer_than_a_house_and_rises_over_a_low_wall() {
        let solids = a_house_and_a_low_wall();
        let blocked = |a: Vec3, b: Vec3| super::blocked(&solids, |_, _| 0.0, false, a, b);
        let pivot = Vec3::new(0.0, PIVOT_UP_M, 0.0);
        // Wanted in the house: at once short of its wall, on the way to it.
        let mut keeper = Keeper::default();
        let eye = keeper.keep(pivot, Vec3::new(8.0, 1.5, 0.0), None, 0.016, blocked);
        assert!(eye.x < 5.0 - 0.3 && eye.x > 4.0, "{eye}");
        assert_eq!(blocked(pivot, eye), None);
        // Wanted where it was again, the house gone by: back slowly.
        let far = Vec3::new(8.0, 1.5, 20.0);
        let pivot = Vec3::new(0.0, PIVOT_UP_M, 20.0);
        let eye = keeper.keep(pivot, far, None, 0.1, blocked);
        assert!(eye.distance(far) > 3.0, "{eye}");
        for _ in 0..100 {
            keeper.keep(pivot, far, None, 0.1, blocked);
        }
        assert!(keeper.keep(pivot, far, None, 0.1, blocked).distance(far) < 0.05);
        // Behind the low wall: risen over it, as far as wanted.
        let pivot = Vec3::new(0.0, PIVOT_UP_M, -30.0);
        let mut keeper = Keeper::default();
        let wanted = Vec3::new(4.0, 1.0, -30.0);
        assert!(blocked(pivot, wanted).is_some());
        let eye = keeper.keep(pivot, wanted, None, 0.016, blocked);
        assert!(
            (eye.x - 4.0).abs() < 1e-4 && eye.y > 1.5 && eye.y <= 4.0,
            "{eye}"
        );
        assert_eq!(blocked(pivot, eye), None);
    }

    #[test]
    fn a_camera_sees_what_is_coming_and_moves_before_it() {
        let solids = a_house_and_a_low_wall();
        let blocked = |a: Vec3, b: Vec3| super::blocked(&solids, |_, _| 0.0, false, a, b);
        // Riding north along x = 0 towards the house's side, the camera
        // wanted east of the rider, in the house a little later: it comes
        // nearer already, not all the way.
        let mut keeper = Keeper::default();
        let (pivot, wanted) = (Vec3::new(0.0, PIVOT_UP_M, 8.0), Vec3::new(8.0, 1.5, 8.0));
        let soon = Some((pivot - Vec3::Z * 4.0, wanted - Vec3::Z * 4.0));
        let eye = keeper.keep(pivot, wanted, soon, 0.1, blocked);
        assert!(eye.x < 7.9 && eye.x > 4.5, "{eye}");
    }

    #[test]
    fn a_camera_keeps_out_of_the_ground() {
        // A hill between the rider and the camera, four metres high.
        let hill = |x: f32, _: f32| 4.0 * (1.0 - ((x - 5.0) / 2.0).powi(2)).max(0.0);
        let solids = Solids::new();
        let pivot = Vec3::new(0.0, PIVOT_UP_M, 0.0);
        let line = |a: Vec3, b: Vec3| blocked(&solids, hill, false, a, b);
        let t = line(pivot, Vec3::new(10.0, 1.5, 0.0)).expect("the hill");
        assert!(t > 0.2 && t < 0.5, "{t}");
        // Near a tunnel, the ground over it is let be.
        assert_eq!(
            blocked(&solids, hill, true, pivot, Vec3::new(10.0, 1.5, 0.0)),
            None
        );
        // A line that starts under it, in a bore, is let be until it is out.
        let start = Vec3::new(5.0, 1.0, 0.0);
        assert_eq!(line(start, Vec3::new(5.0, 10.0, 0.0)), None);
    }

    #[test]
    fn on_the_track_every_camera_keeps_over_the_boards_and_off_the_rider() {
        use crate::velodrome;
        let solids = velodrome::solids();
        let ground = velodrome::camera_floor;
        let line = |a: Vec3, b: Vec3| blocked(solids, ground, false, a, b);
        for view in View::ALL {
            for line_m in [0.2, velodrome::RIDING_LINE_M, 2.5, 5.5] {
                let mut keeper = Keeper::default();
                // At 12 m/s, a frame every tenth of a second.
                let arm = |distance: f64| {
                    let (position, _, station) = crate::ride::on_track(distance, line_m, 0.0);
                    let pose = RiderPose {
                        position,
                        forward: station.forward,
                        outward: station.outward,
                        chase: None,
                    };
                    let (_, eye) = aim(view, &pose, None, distance as f32 / 12.0, ground);
                    (position + Vec3::Y * PIVOT_UP_M, eye)
                };
                let mut distance = 0.0;
                while distance < 2.0 * f64::from(velodrome::LAP_M) {
                    let (pivot, wanted) = arm(distance);
                    let soon = arm(distance + 12.0 * f64::from(AHEAD_S));
                    let eye = keeper.keep(pivot, wanted, Some(soon), 0.1, line);
                    let at = format!("{view:?} on {line_m} at {distance}: {eye}");
                    assert!(eye.y >= ground(eye.x, eye.z), "{at} under the boards");
                    assert_eq!(line(pivot, eye), None, "{at}");
                    // Never on top of the rider: the boards are not in the
                    // way of any.
                    assert!(eye.distance(pivot) > 2.5, "{at}");
                    distance += 1.2;
                }
            }
        }
    }

    #[test]
    fn in_a_village_every_camera_keeps_out_of_the_houses() {
        let route = crate::route::tests::village();
        let world = crate::route::World::build(&route, true);
        assert!(world.solids.len() > 1000, "{}", world.solids.len());
        let ground = |x: f32, z: f32| route.grid.height(x, z);
        let (mut kept, mut met) = (0, 0);
        for view in View::ALL {
            let mut keeper = Keeper::default();
            // At 8 m/s, a frame every quarter of a second.
            let arm = |at: f64| {
                let (position, _, forward, outward) = crate::ride::on_road(&route, at, 4.5, 0.0);
                // The ride's camera behind, as `RideSession::pose` has it.
                use crate::ride::{CAMERA_AHEAD_M, CAMERA_BEHIND_M, CAMERA_UP_M};
                let behind = road_point(&route, at - CAMERA_BEHIND_M, 1.2, CAMERA_UP_M);
                let pose = RiderPose {
                    position,
                    forward,
                    outward,
                    chase: Some((behind, road_point(&route, at + CAMERA_AHEAD_M, 1.75, 1.6))),
                };
                let road = Some((&route, at, 1.75));
                let (_, eye) = aim(view, &pose, road, at as f32 / 8.0, ground);
                (position + Vec3::Y * PIVOT_UP_M, eye)
            };
            let mut at = 0.0;
            while at < f64::from(route.length) {
                let (pivot, wanted) = arm(at);
                let soon = arm(at + 8.0 * f64::from(AHEAD_S));
                let bored = near_a_tunnel(&route, at);
                let line = |a: Vec3, b: Vec3| blocked(&world.solids, ground, bored, a, b);
                if line(pivot, wanted).is_some() {
                    met += 1;
                }
                let eye = keeper.keep(pivot, wanted, Some(soon), 0.25, line);
                assert_eq!(line(pivot, eye), None, "{view:?} at {at}: {eye}");
                kept += 1;
                at += 2.0;
            }
        }
        // The houses were in the way of some.
        assert!(met > 0, "{met} of {kept}");
    }

    #[test]
    fn speed_is_felt_in_the_speed_camera_only_and_more_as_it_goes() {
        assert_eq!(rush(View::Behind, 20.0), 0.0);
        assert_eq!(rush(View::Speed, 3.0), 0.0);
        assert_eq!(rush(View::Speed, 20.0), 1.0);
        let (slow, fast) = (rush(View::Speed, 7.0), rush(View::Speed, 12.0));
        assert!(0.0 < slow && slow < fast && fast < 1.0);
        assert_eq!(fov_deg(View::Drone, 1.0, 45.0), 45.0);
        assert!(fov_deg(View::Speed, 0.0, 45.0) < fov_deg(View::Speed, 1.0, 45.0));
        // Low and near, behind.
        let (target, eye) = place(View::Speed, &pose(), None, 0.0, |_, _| 0.0).unwrap();
        assert!(eye.z > pose().position.z && eye.z - pose().position.z < 3.5);
        assert!(eye.y < pose().position.y + 2.0 && target.z < pose().position.z - 10.0);
    }

    #[test]
    fn a_newer_game_s_camera_is_the_one_behind() {
        let read: View = serde_json::from_str(r#""helicopter""#).unwrap();
        assert_eq!(read, View::Behind);
        assert_eq!(serde_json::to_string(&View::Drone).unwrap(), r#""drone""#);
    }
}
