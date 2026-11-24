//! Steeples (the route's landmarks of kind [`KIND`], the BD TOPO's
//! clochers, `height` that of their tip): a tower of stone, risen above
//! the nave it stands on, a clock on each of its four faces, a spire of
//! slate and its iron cross on top ([`steeple`], into the world's
//! meshes). The clocks' hands tell the world's hour ([`hands`]: the game
//! shell draws them again every tenth of the world's minute, [`tick_of`],
//! so that they go round smoothly), and their faces are
//! lit at night (their colour, [`DIAL`], is what the lit faces are told
//! by).

use std::f32::consts::{FRAC_PI_4, TAU};

use glam::{Quat, Vec3};
use rustine_world::Route;

use crate::geometry::{FlatMesh, rgb};

/// A landmark's kind for a steeple.
pub const KIND: &str = "steeple";
/// The colour of a clock's face: what a lit face is told by.
pub const DIAL: u32 = 0xf1ead6;
/// The colour a face glows in at night, lit from behind: the warm white
/// of a lamp through opal glass, not too bright.
pub const DIAL_LIT: u32 = 0xf6dcb0;
/// How wide a steeple's tower is, half of it, metres.
const HALF_M: f32 = 2.6;
/// How high a tower rises at least: above the eaves and the roof of most
/// naves, for its clocks to be seen.
const TOWER_M: f32 = 13.5;
/// How tall a spire is at least, metres.
const SPIRE_M: f32 = 4.5;

/// A clock's face: its middle, the way it faces (level), its radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clock {
    pub centre: Vec3,
    pub out: Vec3,
    pub radius: f32,
}

impl Clock {
    /// Which way a hand points `turned` of a whole turn past twelve, as
    /// someone in front of the clock sees it: up at twelve, to their right
    /// at three.
    fn hand(&self, turned: f32) -> Vec3 {
        let right = Vec3::Y.cross(self.out);
        let angle = turned * TAU;
        Vec3::Y * angle.cos() + right * angle.sin()
    }
}

/// How high the tower of a steeple whose tip is `height` up rises.
fn tower_of(height: f32) -> f32 {
    (height * 0.55)
        .max(TOWER_M)
        .min(height - SPIRE_M)
        .max(height * 0.4)
}

/// The four clocks of a steeple whose foot is `foot`, its tip `height`
/// above it.
fn faces(foot: Vec3, height: f32) -> [Clock; 4] {
    let tower = tower_of(height);
    let radius = 0.9;
    let up = Vec3::Y * (tower - radius - 0.6);
    [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z].map(|out| Clock {
        centre: foot + up + out * HALF_M,
        out,
        radius,
    })
}

/// Where a landmark's foot is: on the ground, a little into it (as
/// `route::landmarks` has it).
fn foot_of(route: &Route, x: f32, z: f32) -> Vec3 {
    Vec3::new(x, route.grid.height(x, z) - 0.2, z)
}

/// The clocks of `route`'s steeples.
pub fn clocks(route: &Route) -> Vec<Clock> {
    route
        .landmarks
        .iter()
        .filter(|mark| mark.kind == KIND)
        .flat_map(|mark| faces(foot_of(route, mark.x, mark.z), mark.height.max(2.0)))
        .collect()
}

/// A disc of `radius` round `centre`, facing `out`, `lift` in front of it.
fn disc(m: &mut FlatMesh, centre: Vec3, out: Vec3, radius: f32, color: [f32; 4]) {
    let right = Vec3::Y.cross(out);
    let at = |k: u32| {
        let a = k as f32 / 20.0 * TAU;
        centre + (Vec3::Y * a.cos() + right * a.sin()) * radius
    };
    for k in 0..20 {
        m.tri_facing(centre, at(k), at(k + 1), out, color);
    }
}

/// A steeple whose foot is `foot`, its tip `height` above it, of `stone`
/// under a spire of `slate`.
pub fn steeple(m: &mut FlatMesh, foot: Vec3, height: f32, stone: [f32; 4], slate: [f32; 4]) {
    let tower = tower_of(height);
    m.cuboid(
        foot + Vec3::Y * tower / 2.0,
        Vec3::new(HALF_M, tower / 2.0, HALF_M),
        Quat::IDENTITY,
        stone,
    );
    // A cornice round its top.
    m.cuboid(
        foot + Vec3::Y * (tower - 0.15),
        Vec3::new(HALF_M + 0.2, 0.15, HALF_M + 0.2),
        Quat::IDENTITY,
        crate::geometry::mix(stone, rgb(0x8a8170), 0.25),
    );
    // Its clocks: a face in a dark ring, a mark at every hour.
    let (ring, mark) = (rgb(0x2b2a28), rgb(0x34322f));
    for clock in faces(foot, height) {
        disc(
            m,
            clock.centre + clock.out * 0.01,
            clock.out,
            clock.radius * 1.12,
            ring,
        );
        disc(
            m,
            clock.centre + clock.out * 0.025,
            clock.out,
            clock.radius,
            rgb(DIAL),
        );
        for hour in 0..12 {
            let along = clock.hand(hour as f32 / 12.0);
            let side = clock.out.cross(along) * if hour % 3 == 0 { 0.05 } else { 0.025 };
            let (a, b) = (
                clock.centre + along * clock.radius * 0.8 + clock.out * 0.035,
                clock.centre + along * clock.radius * 0.95 + clock.out * 0.035,
            );
            m.quad_facing(a - side, b - side, b + side, a + side, clock.out, mark);
        }
    }
    // The spire, and its cross.
    m.cone(
        foot + Vec3::Y * tower,
        HALF_M * 1.3,
        height - tower,
        4,
        FRAC_PI_4,
        slate,
    );
    let iron = rgb(0x2f2d2a);
    let tip = foot + Vec3::Y * height;
    m.cuboid(tip, Vec3::splat(0.18), Quat::IDENTITY, iron);
    m.beam(tip, tip + Vec3::Y * 2.2, 0.12, iron);
    m.beam(
        tip + Vec3::new(-0.6, 1.5, 0.0),
        tip + Vec3::new(0.6, 1.5, 0.0),
        0.1,
        iron,
    );
}

/// How many tenths of a minute into the day `hour` is: the hands are
/// drawn again at each (half a second of a ride: the minute hand moves
/// 0.6°, which the eye takes for going round).
pub fn tick_of(hour: f32) -> u32 {
    (hour.rem_euclid(24.0) * 600.0).floor() as u32
}

/// The hands of `clocks` at `hour` (of the day), as it is.
pub fn hands(clocks: &[Clock], hour: f32) -> FlatMesh {
    let minute = hour.rem_euclid(24.0) * 60.0;
    let black = rgb(0x1c1b1a);
    let mut m = FlatMesh::new();
    for clock in clocks {
        for (turned, long, wide, lift) in [
            (minute / 720.0 % 1.0, 0.55, 0.11, 0.05),
            (minute / 60.0 % 1.0, 0.88, 0.07, 0.065),
        ] {
            let along = clock.hand(turned);
            let side = clock.out.cross(along) * (wide / 2.0);
            let from = clock.centre - along * clock.radius * 0.12 + clock.out * lift;
            let to = clock.centre + along * clock.radius * long + clock.out * lift;
            m.quad_facing(
                from - side,
                to - side,
                to + side,
                from + side,
                clock.out,
                black,
            );
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_a_steeple(height: f32) -> Route {
        let mut route = crate::route::tests::village();
        route.landmarks.push(rustine_world::Landmark {
            kind: KIND.to_string(),
            x: 5.0,
            z: -35.0,
            height,
        });
        route
    }

    #[test]
    fn a_steeple_has_a_clock_on_each_face_above_its_nave() {
        let route = with_a_steeple(18.0);
        let clocks = clocks(&route);
        assert_eq!(clocks.len(), 4);
        let ground = route.grid.height(5.0, -35.0);
        for clock in &clocks {
            // Above the eaves of a nave (10.5 m at most), under the spire.
            assert!(clock.centre.y - clock.radius > ground + 10.5, "{clock:?}");
            assert!(clock.centre.y + clock.radius < ground + 18.0 - SPIRE_M);
            // On its face of the tower, facing out.
            let off = (clock.centre - Vec3::new(5.0, clock.centre.y, -35.0)).dot(clock.out);
            assert!((off - HALF_M).abs() < 1e-4);
        }
        // Its tower, its clocks and its spire, and the cross on its tip.
        let marks = crate::route::landmarks(&route);
        let dial = rgb(DIAL);
        let dials = marks.colors().iter().filter(|c| **c == dial).count() / 3;
        assert_eq!(dials, 4 * 20);
        let top = marks
            .positions()
            .iter()
            .map(|p| p[1])
            .fold(f32::MIN, f32::max);
        assert!(top > ground + 18.0 + 1.5, "the cross on its tip: {top}");
    }

    #[test]
    fn the_hands_tell_the_hour() {
        let clock = Clock {
            centre: Vec3::ZERO,
            out: Vec3::Z,
            radius: 1.0,
        };
        // Seen from the front (from +z), three is on the right (+x) and
        // six down.
        assert!(clock.hand(0.25).distance(Vec3::X) < 1e-5);
        assert!(clock.hand(0.5).distance(Vec3::NEG_Y) < 1e-5);
        // At a quarter past three, both hands point at three: the far
        // ends of both quads lie to the right.
        let m = hands(&[clock], 3.25);
        assert_eq!(m.triangle_count(), 4);
        let right = m.positions().iter().filter(|p| p[0] > 0.5).count();
        assert_eq!(right, 6, "{:?}", m.positions());
        // Drawn again every tenth of a minute, the hands where the hour
        // is between.
        assert_eq!(tick_of(3.25), 1950);
        assert_eq!(tick_of(3.2502), 1950);
        assert_eq!(tick_of(3.252), 1951);
        assert_eq!(tick_of(27.0), 1800);
        let half_past = hands(&[clock], 3.5 + 0.5 / 60.0);
        let below = half_past.positions().iter().filter(|p| p[1] < -0.5).count();
        assert_eq!(below, 3, "the minute hand at half past, pointing down");
    }
}
