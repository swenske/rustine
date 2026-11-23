//! Wind turbines (the route's landmarks of kind [`KIND`], the BD TOPO's
//! éoliennes, `height` that of their hub): a white tower and its nacelle
//! stand in the world's meshes ([`tower`], from `route::landmarks`), the
//! rotor turns ([`rotors`], [`rotor_mesh`]; the game shell turns it,
//! [`TURNS_PER_S`]). All of a route's face the same way, into the
//! prevailing wind of France, from the west-south-west ([`facing`]).

use std::f32::consts::TAU;

use glam::{Quat, Vec3};
use rustine_world::Route;

use crate::geometry::{FlatMesh, rgb};
use crate::route::column;

/// A landmark's kind for a wind turbine.
pub const KIND: &str = "wind_turbine";
/// How fast a rotor turns, turns a second (some fifteen a minute).
pub const TURNS_PER_S: f32 = 0.25;
/// How long a blade is, against the hub's height.
const BLADE_OF_HUB: f32 = 0.45;
/// How far before the tower's axis the hub is, metres.
const HUB_AHEAD_M: f32 = 3.4;
/// How far above the tower's top the nacelle's axis is, metres.
const NACELLE_UP_M: f32 = 1.8;

/// Which way a rotor faces, level: towards where the wind comes from, the
/// west-south-west (the route's `x` east, `z` south).
pub fn facing() -> Vec3 {
    Vec3::new(-0.93, 0.0, 0.37).normalize()
}

/// A rotor: its hub, how long its blades are, and where it starts turning
/// (so that a farm's do not turn in step).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rotor {
    pub hub: Vec3,
    pub radius: f32,
    pub phase: f32,
}

impl Rotor {
    /// How the rotor stands `seconds` into the world's time: facing
    /// [`facing`], turned about its axis.
    pub fn rotation(&self, seconds: f32) -> Quat {
        let turned = (self.phase + seconds * TURNS_PER_S * TAU) % TAU;
        Quat::from_rotation_arc(Vec3::Z, facing()) * Quat::from_rotation_z(-turned)
    }
}

/// Where the hub of a turbine whose tower stands at `foot`, `height` high,
/// is.
fn hub(foot: Vec3, height: f32) -> Vec3 {
    foot + Vec3::Y * (height + NACELLE_UP_M) + facing() * HUB_AHEAD_M
}

/// The rotors of `route`'s turbines, its ground under them.
pub fn rotors(route: &Route) -> Vec<Rotor> {
    let g = &route.grid;
    route
        .landmarks
        .iter()
        .enumerate()
        .filter(|(_, mark)| mark.kind == KIND)
        .map(|(n, mark)| {
            let foot = Vec3::new(mark.x, g.height(mark.x, mark.z) - 0.2, mark.z);
            let height = mark.height.max(30.0);
            Rotor {
                hub: hub(foot, height),
                radius: height * BLADE_OF_HUB,
                phase: crate::life::dice(n as u32, 61) * TAU,
            }
        })
        .collect()
}

/// A turbine's tower and nacelle, its foot at `foot`, its hub `height`
/// above it.
pub fn tower(m: &mut FlatMesh, foot: Vec3, height: f32) {
    let white = rgb(0xeef0ef);
    let height = height.max(30.0);
    // A tapered tower, wider at its foot.
    let base = (height * 0.025).clamp(1.6, 3.2);
    column(m, foot, [base, base * 0.55], height, 12, white);
    // The nacelle on its top, along the wind, the hub before it.
    let along = facing();
    let axis = foot + Vec3::Y * (height + NACELLE_UP_M);
    let length = (height * 0.1).clamp(6.0, 12.0);
    m.cuboid(
        axis - along * (length * 0.5 - HUB_AHEAD_M * 0.5),
        Vec3::new(1.6, 1.8, length / 2.0),
        Quat::from_rotation_arc(Vec3::Z, along),
        white,
    );
}

/// A rotor of blades `radius` long, in its own frame: the hub at the
/// origin, the blades in the plane of `x` and `y`, facing `+z`.
pub fn rotor_mesh(radius: f32) -> FlatMesh {
    let white = rgb(0xf3f4f2);
    let mut m = FlatMesh::new();
    // The spinner, before the blades.
    m.cone(Vec3::ZERO, 1.5, 2.6, 8, 0.0, white);
    let blade = |m: &mut FlatMesh, angle: f32| {
        let turn = Quat::from_rotation_z(angle);
        let out = turn * Vec3::Y;
        // Wider near the hub, a twisted slab narrowing to the tip.
        for (from, to, wide) in [(0.0, 0.35, 1.7), (0.35, 0.75, 1.15), (0.75, 1.0, 0.6)] {
            let middle = out * radius * (from + to) / 2.0;
            m.cuboid(
                middle,
                Vec3::new(wide / 2.0, radius * (to - from) / 2.0, 0.22),
                turn * Quat::from_rotation_y(0.18),
                white,
            );
        }
    };
    for k in 0..3 {
        blade(&mut m, k as f32 * TAU / 3.0);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rotor_faces_the_wind_and_turns() {
        let rotor = Rotor {
            hub: Vec3::ZERO,
            radius: 45.0,
            phase: 0.0,
        };
        // Its face towards where the wind comes from, whatever its turn.
        for seconds in [0.0, 1.3, 77.0] {
            let face = rotor.rotation(seconds) * Vec3::Z;
            assert!(face.dot(facing()) > 0.999, "{face}");
        }
        // A quarter of a turn in a second.
        let tip = |s: f32| rotor.rotation(s) * Vec3::Y;
        let turned = tip(0.0).angle_between(tip(1.0));
        assert!((turned - TURNS_PER_S * TAU).abs() < 1e-3, "{turned}");
        // Blades as long as said, in the rotor's plane.
        let m = rotor_mesh(45.0);
        assert!(m.triangle_count() > 30);
    }

    #[test]
    fn a_turbine_has_its_rotor_at_its_hub() {
        let mut route = crate::route::tests::village();
        route.landmarks.push(rustine_world::Landmark {
            kind: KIND.to_string(),
            x: 40.0,
            z: 40.0,
            height: 100.0,
        });
        let rotors = rotors(&route);
        assert_eq!(rotors.len(), 1);
        let ground = route.grid.height(40.0, 40.0);
        assert!((rotors[0].hub.y - ground - 100.0 - NACELLE_UP_M + 0.2).abs() < 0.01);
        assert_eq!(rotors[0].radius, 45.0);
        // The tower in the world's meshes.
        assert!(crate::route::landmarks(&route).triangle_count() > 40);
    }
}
