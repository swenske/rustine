//! The rider's company on a route (`rustine_game::company`): the pacers
//! drawn as riders, the ghosts pale and seen through, each with its name
//! above it as the others riding together have theirs (`together.rs`).

use std::collections::HashMap;

use std::f32::consts::{PI, TAU};

use glam::Vec3;
use godot::classes::{Font, Node3D, StandardMaterial3D, ThemeDb};
use godot::obj::{Gd, NewAlloc, Singleton};
use rustine_game::company::Company;
use rustine_game::presence::name_look;
use rustine_game::ride::RideSession;
use rustine_world::Route;

use crate::together::Other;

pub struct Companions {
    pub root: Gd<Node3D>,
    material: Gd<StandardMaterial3D>,
    ghostly: Gd<StandardMaterial3D>,
    drawn: HashMap<u64, Other>,
    font: Option<Gd<Font>>,
}

/// Names closer than this across, as seen from the camera, radians, may
/// cover each other.
const ACROSS: f32 = 0.18;
/// Where a name is, above the rider's position, metres.
const NAME_UP_M: f32 = 1.95;

/// How many rows of names up each of `placed` has its name, for a camera
/// at `eye`: the nearest lowest, each as low as no nearer one covers it.
/// A name is smaller further (`name_look`), its rows as much lower and
/// itself as much narrower, seen from the camera; one too far for its
/// name covers none.
fn lifts(placed: &[rustine_game::presence::Placed], eye: Vec3) -> Vec<u32> {
    let row = crate::together::ROW_RADIANS;
    let seen: Vec<(f32, f32, Option<f32>)> = placed
        .iter()
        .map(|p| {
            let to = p.position + Vec3::Y * NAME_UP_M - eye;
            let size = name_look(to.length()).map(|(size, _)| size);
            (to.z.atan2(to.x), to.y.atan2(to.x.hypot(to.z)), size)
        })
        .collect();
    let mut order: Vec<usize> = (0..placed.len()).collect();
    order.sort_by(|a, b| {
        let near = |k: &usize| placed[*k].position.distance_squared(eye);
        near(a).total_cmp(&near(b))
    });
    let mut rows = vec![0u32; placed.len()];
    for (n, &k) in order.iter().enumerate() {
        let Some(size) = seen[k].2 else {
            continue;
        };
        let up = |j: usize, r: u32, size: f32| seen[j].1 + r as f32 * row * size;
        let covered = |r: u32| {
            order[..n].iter().any(|&j| {
                let Some(theirs) = seen[j].2 else {
                    return false;
                };
                let across = (seen[j].0 - seen[k].0 + PI).rem_euclid(TAU) - PI;
                let apart = (up(j, rows[j], theirs) - up(k, r, size)).abs();
                across.abs() < ACROSS * (size + theirs) / 2.0 && apart < row * (size + theirs) / 2.0
            })
        };
        let mut r = 0;
        while covered(r) && r < 12 {
            r += 1;
        }
        rows[k] = r;
    }
    rows
}

impl Companions {
    pub fn new(material: &Gd<StandardMaterial3D>) -> Self {
        Self {
            root: Node3D::new_alloc(),
            material: material.clone(),
            ghostly: crate::mesh::ghost(),
            drawn: HashMap::new(),
            font: ThemeDb::singleton().get_fallback_font(),
        }
    }

    /// The company as it is now, on `route` ridden as `session` says, for
    /// a camera at `eye`, `dt` seconds after the last frame, their lamps
    /// `lit` at night; none, nobody.
    pub fn step(
        &mut self,
        company: Option<&Company>,
        session: &RideSession,
        route: Option<&Route>,
        dt: f32,
        eye: Vec3,
        lit: Option<f32>,
    ) {
        let (Some(company), Some(route)) = (company, route) else {
            self.clear();
            return;
        };
        let members = company.members();
        // Those who came: a body each.
        for member in &members {
            if !self.drawn.contains_key(&member.id) {
                let material = if member.ghost {
                    &self.ghostly
                } else {
                    &self.material
                };
                let mut other =
                    Other::new(&mut self.root, &member.colors, material, self.font.as_ref());
                if member.ghost {
                    other.body.ghostly();
                }
                self.drawn.insert(member.id, other);
            }
        }
        let placed = company.place(session, route);
        let lifts = lifts(&placed, eye);
        let dt = dt.min(0.1);
        for (id, other) in &mut self.drawn {
            match placed.iter().position(|p| p.id == *id) {
                Some(k) => other.place(
                    &placed[k],
                    dt,
                    eye,
                    lifts[k],
                    self.font.as_ref(),
                    lit,
                    || {
                        let member = members.iter().find(|m| m.id == *id)?;
                        Some((member.name.clone(), member.country.clone()))
                    },
                ),
                // A ghost done with its lap.
                None => other.hide(),
            }
        }
    }

    /// Nobody any more.
    pub fn clear(&mut self) {
        for (_, mut other) in self.drawn.drain() {
            other.free();
        }
    }
}
