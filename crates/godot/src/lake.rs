//! Life on and by the water (`rustine_game::lake`): what floats goes round
//! its ring and bobs, a fish jumps now and then, swimmers swim where they
//! are, a fire's flames waver; each is shown or hidden as the hour and the
//! weather have it.

use std::f32::consts::PI;
use std::sync::Arc;

use glam::{Quat, Vec3};
use godot::classes::{ArrayMesh, MeshInstance3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::lake::{self, Afloat, LOOKS, Lake, Still};
use rustine_game::life::Path;
use rustine_game::ride::looking_to;

use crate::convert::{quaternion, vector};
use crate::life::part;
use crate::mesh::{array_mesh, glow_at, glowing, instance};

const AFLOAT: [Afloat; 11] = [
    Afloat::Ducks,
    Afloat::Swans,
    Afloat::Rowboat,
    Afloat::Pedalo,
    Afloat::Windsurf,
    Afloat::Barge,
    Afloat::Motorboat,
    Afloat::JetSki,
    Afloat::Sailboat,
    Afloat::Yacht,
    Afloat::Fishing,
];

/// The meshes of what lives on the water, made once.
pub struct Models {
    afloat: Vec<Vec<Gd<ArrayMesh>>>,
    fish: Gd<ArrayMesh>,
    swimmers: Vec<(Gd<ArrayMesh>, Gd<ArrayMesh>)>,
    flame: Gd<ArrayMesh>,
    /// What a fire's flames glow with, and how strongly.
    pub fire: (Gd<StandardMaterial3D>, f32),
}

impl Models {
    pub fn new() -> Self {
        Self {
            afloat: AFLOAT
                .iter()
                .map(|what| {
                    (0..LOOKS)
                        .map(|k| array_mesh(&lake::afloat_model(*what, k)))
                        .collect()
                })
                .collect(),
            fish: array_mesh(&lake::fish()),
            swimmers: (0..LOOKS)
                .map(|k| {
                    let (head, arm) = lake::swimmer(k);
                    (array_mesh(&head), array_mesh(&arm))
                })
                .collect(),
            flame: array_mesh(&lake::flame()),
            fire: glowing([1.0, 0.55, 0.15, 1.0], [14.0, 5.0, 1.0]),
        }
    }
}

/// How it moves.
enum Motion {
    Afloat {
        what: Afloat,
        path: Arc<Path>,
        s: f32,
        speed: f32,
        right: f32,
        /// Each of the company, and how far behind the first.
        members: Vec<(Gd<Node3D>, f32)>,
        seed: u32,
    },
    Fish {
        node: Gd<Node3D>,
        at: Vec3,
        seed: u32,
    },
    Swimmers(Vec<Swimmer>),
    Fire {
        flame: Gd<MeshInstance3D>,
    },
    Still,
}

struct Swimmer {
    root: Gd<Node3D>,
    arms: [Gd<MeshInstance3D>; 2],
    at: Vec3,
    seed: u32,
}

/// Something on or by the water, drawn.
pub struct Living {
    root: Gd<Node3D>,
    /// What says when it is out: the life it was made from, without its
    /// meshes.
    rule: Lake,
    motion: Motion,
    shown: bool,
}

impl Living {
    pub fn new(
        life: Lake,
        models: &Models,
        material: &Gd<StandardMaterial3D>,
        parent: &mut Gd<Node3D>,
    ) -> Self {
        let mut root = Node3D::new_alloc();
        let (rule, motion) = match life {
            Lake::Afloat {
                what,
                path,
                s,
                speed,
                right,
                seed,
            } => {
                let meshes = &models.afloat[what as usize];
                let (many, gap) = what.company(seed);
                let members = (0..many)
                    .map(|n| {
                        let mut node = Node3D::new_alloc();
                        let mesh = &meshes[(seed + n) as usize % meshes.len()];
                        part(&mut node, mesh, material, true);
                        root.add_child(&node);
                        (node, n as f32 * gap)
                    })
                    .collect();
                let rule = Lake::Afloat {
                    what,
                    path: path.clone(),
                    s,
                    speed,
                    right,
                    seed,
                };
                let motion = Motion::Afloat {
                    what,
                    path: Arc::new(path),
                    s,
                    speed,
                    right,
                    members,
                    seed,
                };
                (rule, motion)
            }
            Lake::Fish { at, seed } => {
                let mut node = Node3D::new_alloc();
                part(&mut node, &models.fish, material, false);
                root.add_child(&node);
                (Lake::Fish { at, seed }, Motion::Fish { node, at, seed })
            }
            Lake::Angler(still) => {
                root.add_child(&instance(&still.0, material));
                (Lake::Angler(Still::default()), Motion::Still)
            }
            Lake::Moored(still) => {
                root.add_child(&instance(&still.0, material));
                (Lake::Moored(Still::default()), Motion::Still)
            }
            Lake::Anchored(still) => {
                root.add_child(&instance(&still.0, material));
                (Lake::Anchored(Still::default()), Motion::Still)
            }
            Lake::Beach { people, swimmers } => {
                root.add_child(&instance(&people.0, material));
                let swimmers = swimmers
                    .into_iter()
                    .map(|(at, turn, seed)| {
                        let (head, arm) = &models.swimmers[seed as usize % models.swimmers.len()];
                        let mut body = Node3D::new_alloc();
                        body.set_position(vector(at));
                        body.set_quaternion(quaternion(Quat::from_rotation_y(turn)));
                        part(&mut body, head, material, false);
                        let arms = [-0.2f32, 0.2].map(|side| {
                            let mut node = part(&mut body, arm, material, false);
                            node.set_position(vector(Vec3::new(side, 0.0, 0.08)));
                            node
                        });
                        root.add_child(&body);
                        Swimmer {
                            root: body,
                            arms,
                            at,
                            seed,
                        }
                    })
                    .collect();
                let rule = Lake::Beach {
                    people: Still::default(),
                    swimmers: Vec::new(),
                };
                (rule, Motion::Swimmers(swimmers))
            }
            Lake::Fire { around, at } => {
                root.add_child(&instance(&around.0, material));
                let mut flame = MeshInstance3D::new_alloc();
                flame.set_mesh(&models.flame);
                flame.set_material_override(&models.fire.0);
                flame.set_position(vector(at + Vec3::Y * 0.05));
                root.add_child(&flame);
                let rule = Lake::Fire {
                    around: Still::default(),
                    at,
                };
                (rule, Motion::Fire { flame })
            }
        };
        root.set_visible(false);
        parent.add_child(&root);
        Self {
            root,
            rule,
            motion,
            shown: false,
        }
    }

    /// `dt` seconds later, `t` into the ride, as dark as `night` (0 to 1)
    /// and as wet as `rain`.
    pub fn step(&mut self, t: f32, dt: f32, night: f32, rain: f32) {
        let shown = self.rule.shown(night, rain);
        if shown != self.shown {
            self.shown = shown;
            self.root.set_visible(shown);
        }
        if !shown {
            return;
        }
        match &mut self.motion {
            Motion::Afloat {
                what,
                path,
                s,
                speed,
                right,
                members,
                seed,
            } => {
                let length = path.length();
                if path.closed() {
                    *s = (*s + *speed * dt).rem_euclid(length);
                } else {
                    // Up a river and down again: about turn at its ends.
                    let next = *s + *speed * dt;
                    if !(0.0..=length).contains(&next) {
                        *speed = -*speed;
                    }
                    *s = next.clamp(0.0, length);
                }
                let way = speed.signum();
                for (n, (node, behind)) in members.iter_mut().enumerate() {
                    let (at, along) = path.sample((*s - *behind * way).rem_euclid(length));
                    let phase = *seed as f32 * 0.37 + n as f32 * 1.3;
                    let bob = 0.025 * (t * 1.7 + phase).sin();
                    let forward = along * way;
                    // Its own right of the line; a jet ski weaves about it.
                    let weave = if *what == Afloat::JetSki {
                        6.0 * (t * 0.55 + phase).sin()
                    } else {
                        0.0
                    };
                    let aside = Vec3::new(-forward.z, 0.0, forward.x).normalize_or(Vec3::X);
                    node.set_position(vector(at + aside * (*right + weave) + Vec3::Y * bob));
                    let roll = Quat::from_rotation_z(0.03 * (t * 1.3 + phase).sin());
                    node.set_quaternion(quaternion(looking_to(forward, Vec3::Y) * roll));
                }
            }
            Motion::Fish { node, at, seed } => match lake::fish_jump(*seed, t) {
                Some((offset, yaw, pitch)) => {
                    node.set_visible(true);
                    node.set_position(vector(*at + offset));
                    let turn = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
                    node.set_quaternion(quaternion(turn));
                }
                None => node.set_visible(false),
            },
            Motion::Swimmers(swimmers) => {
                for swimmer in swimmers {
                    let phase = swimmer.seed as f32 * 0.61;
                    let bob = 0.04 * (t * 2.0 + phase).sin();
                    swimmer
                        .root
                        .set_position(vector(swimmer.at + Vec3::Y * bob));
                    let stroke = t * 2.4 + phase;
                    for (n, arm) in swimmer.arms.iter_mut().enumerate() {
                        let angle = stroke + n as f32 * PI;
                        arm.set_quaternion(quaternion(Quat::from_rotation_x(angle)));
                    }
                }
            }
            Motion::Fire { flame } => {
                let flicker = 0.85 + 0.12 * (t * 9.0).sin() + 0.08 * (t * 13.7 + 1.0).sin();
                let sway = 0.94 + 0.06 * (t * 7.3).sin();
                flame.set_scale(godot::builtin::Vector3::new(sway, flicker, sway));
            }
            Motion::Still => {}
        }
    }
}

/// What the fire glows with, brought down as the camera opens.
pub fn glow(models_fire: &mut (Gd<StandardMaterial3D>, f32), dim: f32) {
    glow_at(&mut models_fire.0, models_fire.1, dim);
}
