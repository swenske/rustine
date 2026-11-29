//! What lives around the road or the track and moves: people out for a
//! walk or a run (under an umbrella when it rains, with a torch out in
//! the country at night), their dogs, the country's cyclists, tractors, flights
//! of birds and a bird of prey, rabbits and squirrels that cross, and
//! what flies across the sky. Where each is is `rustine_game::life`'s to
//! say, how it moves `rustine_game::motion`'s; here they are drawn from a
//! handful of shared meshes, and moved every frame.

use std::sync::Arc;

use glam::{Affine3A, Quat, Vec3};
use godot::builtin::Color;
use godot::classes::base_material_3d::Transparency;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::label_3d::DrawFlags;
use godot::classes::{ArrayMesh, Label3D, MeshInstance3D, Node3D, StandardMaterial3D, ThemeDb};
use godot::obj::{Gd, NewAlloc, Singleton};
use rustine_game::daylight::EVENING;
use rustine_game::geometry::{FlatMesh, rgb};
use rustine_game::life::{
    Craft, DOG_AHEAD, Dasher, HEADLAMP, Holds, Mover, PARAGLIDER_LOOKS, Pen, TORCH_LENS, TRACTORS,
    WALKER_HALF_M, Watcher, airliner, bird_body, burrow, dog_body, dog_legs, eye, eyes_shine,
    holding, leg, light_aircraft, paraglider, pen, rabbit, rider_colors, squirrel, strobe, tractor,
    trail, wing,
};
use rustine_game::motion::{
    self, Bird, Crossing, DOG_LOOKS, Flap, Swing, Traveller, WALKER_LOOKS, Walker,
};
use rustine_game::poi::Lettering;
use rustine_game::vehicles::{self, Vehicle};

use crate::convert::{quaternion, vector};
use crate::mesh::{array_mesh, glowing, painted};
use crate::rider::{Body, Rig};

/// The meshes living things are drawn from, made once.
pub struct Models {
    /// Each look's body, holding each of what it may hold
    /// ([`Holds::ALL`]), and its leg.
    walkers: Vec<([Gd<ArrayMesh>; 3], Gd<ArrayMesh>)>,
    dogs: Vec<(Gd<ArrayMesh>, Gd<ArrayMesh>)>,
    /// Each vehicle's looks (`Vehicle::ALL`, `Vehicle::looks`), as it
    /// drives (a two-wheeler with its rider), and its lamps that shine,
    /// in front and behind.
    pub vehicles: Vec<Vec<Gd<ArrayMesh>>>,
    pub vehicle_lamps: Vec<[Gd<ArrayMesh>; 2]>,
    /// Each vehicle's indicators, its left ones and its right ones.
    pub vehicle_indicators: Vec<[Gd<ArrayMesh>; 2]>,
    tractors: Vec<Gd<ArrayMesh>>,
    /// A body and a wing, dark birds then white ones.
    birds: [(Gd<ArrayMesh>, Gd<ArrayMesh>); 2],
    /// A paraglider of each look (`PARAGLIDER_LOOKS`).
    paragliders: Vec<Gd<ArrayMesh>>,
    squirrel: Gd<ArrayMesh>,
    burrow: Gd<ArrayMesh>,
    /// An eye in the woods at night, and what each kind's shine with
    /// ([`Watcher`]).
    eye: Gd<ArrayMesh>,
    eyes: Vec<(Gd<StandardMaterial3D>, f32)>,
    rabbit: Gd<ArrayMesh>,
    /// What crosses the sky ([`Craft`]), and its trail.
    aircraft: [(Gd<ArrayMesh>, Gd<ArrayMesh>); 2],
    strobe: Gd<ArrayMesh>,
    /// What the world is drawn with.
    pub material: Gd<StandardMaterial3D>,
    /// What is too far up for the haze and the shadows, and the trails,
    /// which thin out to nothing.
    sky: Gd<StandardMaterial3D>,
    trail: Gd<StandardMaterial3D>,
    /// What shines by itself: a car's lamps, white then red, and how
    /// strongly in the Bevy game.
    pub lamp: (Gd<StandardMaterial3D>, f32),
    pub rear_lamp: (Gd<StandardMaterial3D>, f32),
    /// An indicator's amber.
    pub indicator: (Gd<StandardMaterial3D>, f32),
    /// What lives on the water.
    lake: crate::lake::Models,
}

fn drawn(draw: &dyn Fn(&mut Pen)) -> Gd<ArrayMesh> {
    let mut m = FlatMesh::new();
    draw(&mut pen(&mut m, Vec3::ZERO, 0.0));
    array_mesh(&m)
}

fn solid(draw: &dyn Fn(&mut FlatMesh)) -> Gd<ArrayMesh> {
    let mut m = FlatMesh::new();
    draw(&mut m);
    array_mesh(&m)
}

impl Models {
    pub fn new(material: &Gd<StandardMaterial3D>) -> Self {
        let walkers = (0..WALKER_LOOKS)
            .map(|k| {
                (
                    Holds::ALL.map(|holds| drawn(&|p| holding(p, k, holds))),
                    drawn(&|p| leg(p, k)),
                )
            })
            .collect();
        // The hand that holds the lead, from where the dog trots.
        let hand = Vec3::new(WALKER_HALF_M - 0.055, 0.85, 0.0) - DOG_AHEAD;
        let dogs = (0..DOG_LOOKS)
            .map(|k| {
                (
                    drawn(&|p| dog_body(p, k, Some(hand))),
                    drawn(&|p| dog_legs(p, k)),
                )
            })
            .collect();
        let vehicles = Vehicle::ALL
            .iter()
            .map(|vehicle| {
                (0..vehicle.looks())
                    .map(|k| {
                        solid(&|m| {
                            vehicles::draw(
                                m,
                                Vec3::ZERO,
                                Quat::IDENTITY,
                                *vehicle,
                                k,
                                false,
                                vehicle.two_wheels(),
                            )
                        })
                    })
                    .collect()
            })
            .collect();
        let vehicle_lamps = Vehicle::ALL
            .iter()
            .map(|vehicle| vehicles::lamps_of(*vehicle).map(|lamps| array_mesh(&lamps)))
            .collect();
        let vehicle_indicators = Vehicle::ALL
            .iter()
            .map(|vehicle| vehicles::indicators_of(*vehicle).map(|lamps| array_mesh(&lamps)))
            .collect();
        let tractors = (0..TRACTORS.len() as u32)
            .map(|k| solid(&|m| tractor(m, k * 7)))
            .collect();
        let (dark, white) = (rgb(0x2f2c2a), rgb(0xf4f2ec));
        let mut trail_material = painted();
        trail_material.set_transparency(Transparency::ALPHA);
        Self {
            walkers,
            dogs,
            vehicles,
            vehicle_lamps,
            vehicle_indicators,
            tractors,
            birds: [
                (array_mesh(&bird_body(dark)), array_mesh(&wing(dark))),
                (array_mesh(&bird_body(white)), array_mesh(&wing(white))),
            ],
            paragliders: PARAGLIDER_LOOKS
                .iter()
                .enumerate()
                .map(|(k, colors)| array_mesh(&paraglider(*colors, k as u32)))
                .collect(),
            squirrel: array_mesh(&squirrel()),
            burrow: array_mesh(&burrow()),
            eye: array_mesh(&eye()),
            eyes: Watcher::ALL
                .iter()
                .map(|watcher| {
                    let [r, g, b] = watcher.shine();
                    let top = r.max(g).max(b);
                    glowing([r / top, g / top, b / top, 1.0], watcher.shine())
                })
                .collect(),
            rabbit: array_mesh(&rabbit()),
            aircraft: [
                (
                    array_mesh(&light_aircraft()),
                    // A short one, by day.
                    array_mesh(&trail(
                        &[Vec3::new(0.0, 0.2, 4.3)],
                        60.0,
                        0.3,
                        2.5,
                        0xffffff,
                        0.45,
                    )),
                ),
                (
                    array_mesh(&airliner()),
                    // Shorter than a real one, and faint: it is night.
                    array_mesh(&trail(
                        &[Vec3::new(-5.0, 0.0, 22.0), Vec3::new(5.0, 0.0, 22.0)],
                        450.0,
                        2.4,
                        10.0,
                        0xd6d9df,
                        0.55,
                    )),
                ),
            ],
            strobe: array_mesh(&strobe()),
            material: material.clone(),
            sky: painted(),
            trail: trail_material,
            // Bright enough to glow in the haze of the evening.
            lamp: glowing([1.0, 1.0, 1.0, 1.0], [60.0, 52.0, 34.0]),
            // Red in the sun too: a white lamp lit by day showed white.
            rear_lamp: glowing([0.78, 0.06, 0.07, 1.0], [22.0, 1.2, 0.8]),
            // Amber, seen in the sun as at night.
            indicator: glowing([1.0, 0.62, 0.08, 1.0], [46.0, 22.0, 1.5]),
            lake: crate::lake::Models::new(),
        }
    }
}

/// A part of something, drawn with a mesh: a node under `parent`.
pub fn part(
    parent: &mut Gd<Node3D>,
    mesh: &Gd<ArrayMesh>,
    material: &Gd<StandardMaterial3D>,
    shadow: bool,
) -> Gd<MeshInstance3D> {
    let mut node = MeshInstance3D::new_alloc();
    node.set_mesh(mesh);
    node.set_material_override(material);
    if !shadow {
        node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
    }
    parent.add_child(&node);
    node
}

/// A name on a board over a shop front or on a sign, written on it in its
/// colour: lit as the world is, seen up to some way off; smaller than said
/// where the font makes it wider than its board.
fn written(lettering: &Lettering) -> Gd<Label3D> {
    const FONT_PX: i32 = 64;
    let mut label = Label3D::new_alloc();
    label.set_text(&lettering.text);
    label.set_font_size(FONT_PX);
    // A capital is some seven tenths of the font's size.
    let mut pixel_m = lettering.letter_m / (FONT_PX as f32 * 0.72);
    if let Some(font) = ThemeDb::singleton().get_fallback_font() {
        label.set_font(&font);
        let wide_px = font
            .get_string_size_ex(&lettering.text)
            .font_size(FONT_PX)
            .done()
            .x
            + label.get_outline_size() as f32;
        if wide_px * pixel_m > lettering.wide_m {
            pixel_m = lettering.wide_m / wide_px.max(1.0);
        }
    }
    label.set_pixel_size(pixel_m);
    let [_, r, g, b] = lettering.ink.to_be_bytes();
    label.set_modulate(Color::from_rgba8(r, g, b, 255));
    label.set_draw_flag(DrawFlags::DOUBLE_SIDED, false);
    label.set_draw_flag(DrawFlags::SHADED, true);
    label.set_visibility_range_end(120.0);
    label.set_position(vector(lettering.at));
    label.set_rotation(godot::builtin::Vector3::new(0.0, lettering.turn, 0.0));
    label
}

/// Something alive, and what moves of it.
enum Living {
    /// A paraglider in its thermal, and whether it is out.
    Glider {
        root: Gd<Node3D>,
        circling: motion::Circling,
        shown: bool,
    },
    Walker {
        root: Gd<Node3D>,
        traveller: Traveller,
        legs: Vec<(Gd<MeshInstance3D>, Swing)>,
        /// Its body, which of its bodies it is, and all of them.
        body: Gd<MeshInstance3D>,
        holds: Holds,
        bodies: [Gd<ArrayMesh>; 3],
        afield: bool,
        runs: bool,
        /// Its torch's light (a runner's on the forehead), and where it
        /// shines from while it is lit.
        lens: Gd<MeshInstance3D>,
        lit: Option<Affine3A>,
    },
    Cyclist {
        body: Box<Body>,
        traveller: Traveller,
        rig: Rig,
        /// How far to its right it keeps, and on the shoulder (one going
        /// the rider's way, who pulls over for it).
        keeps: f32,
        aside: Option<f32>,
    },
    Tractor {
        root: Gd<Node3D>,
        traveller: Traveller,
    },
    Bird {
        root: Gd<Node3D>,
        bird: Bird,
        wings: Vec<(Gd<MeshInstance3D>, Flap)>,
    },
    Dasher {
        root: Gd<Node3D>,
        dasher: Dasher,
    },
    Eyes {
        root: Gd<Node3D>,
        at: Vec3,
        seed: u32,
    },
    /// On and by the water.
    Lake(crate::lake::Living),
    /// What is out by day in fair weather: a terrace's people.
    ByDay {
        node: Gd<MeshInstance3D>,
        shown: bool,
    },
    Aloft {
        root: Gd<Node3D>,
        crossing: Crossing,
        /// Each craft, and the airliner's strobe.
        crafts: Vec<(Craft, Gd<Node3D>)>,
        strobe: Gd<MeshInstance3D>,
    },
}

/// Up to how far from the camera eyes are drawn as large as they are;
/// further, larger, to stay a few pixels across.
const EYES_TRUE_M: f32 = 12.0;

/// How large a torch's light is drawn, as a share of the eye's mesh (an
/// icosahedron 1.9 across its points).
const LENS: f32 = 0.018;
/// How dark it is when walkers out in the country light their torches,
/// and how hard it rains when they put up their umbrellas.
const TORCHES_FROM_NIGHT: f32 = 0.55;
const UMBRELLAS_FROM_RAIN: f32 = 0.3;

/// What a ride brought to life.
pub struct Life {
    pub root: Gd<Node3D>,
    living: Vec<Living>,
    sky: Gd<StandardMaterial3D>,
    trail: Gd<StandardMaterial3D>,
    /// What eyes shine with, kind by kind, and how strongly.
    eyes: Vec<(Gd<StandardMaterial3D>, f32)>,
    /// What a fire's flames glow with.
    fire: (Gd<StandardMaterial3D>, f32),
}

/// Where the camera is and looks, for what crosses the sky.
pub struct Eye {
    pub at: Vec3,
    pub forward: Vec3,
    /// Half its field of view, up and down, radians.
    pub half_fov: f32,
}

impl Life {
    /// Where the torches lit shine from, each turned its walker's way.
    pub fn torches(&self) -> Vec<Affine3A> {
        self.living
            .iter()
            .filter_map(|living| match living {
                Living::Walker { lit, .. } => *lit,
                _ => None,
            })
            .collect()
    }

    /// What lives along a route (`movers` placed it), and what crosses
    /// its sky (`seed`: the route's own).
    pub fn of(movers: Vec<Mover>, seed: u32, models: &Models) -> Self {
        let mut life = Self::empty(models);
        for mover in movers {
            life.add(mover, models);
        }
        life.aloft(models, seed);
        life
    }

    /// Who strolls around the velodrome, and the birds over it.
    pub fn velodrome(models: &Models) -> Self {
        let mut life = Self::empty(models);
        for mover in motion::around_the_velodrome() {
            life.add(mover, models);
        }
        life.aloft(models, 7);
        life
    }

    fn empty(models: &Models) -> Self {
        Self {
            root: Node3D::new_alloc(),
            living: Vec::new(),
            sky: models.sky.clone(),
            trail: models.trail.clone(),
            eyes: models.eyes.clone(),
            fire: models.lake.fire.clone(),
        }
    }

    fn add(&mut self, mover: Mover, models: &Models) {
        let material = &models.material;
        match mover {
            Mover::Lake(lake) => {
                let living = crate::lake::Living::new(lake, &models.lake, material, &mut self.root);
                self.living.push(Living::Lake(living));
            }
            Mover::Lettering(lettering) => {
                self.root.add_child(&written(&lettering));
            }
            Mover::Terrace(people) => {
                let node = crate::mesh::instance(&people.0, material);
                self.root.add_child(&node);
                self.living.push(Living::ByDay { node, shown: true });
            }
            Mover::Walker { seed, path, afield } => {
                let walker = Walker::new(seed, Arc::new(path));
                let mut root = Node3D::new_alloc();
                let (bodies, leg) = &models.walkers[walker.look as usize % models.walkers.len()];
                let body = part(&mut root, &bodies[0], material, true);
                let mut lens = part(&mut root, &models.eye, &models.lamp.0, false);
                lens.set_visible(false);
                let mut legs = Vec::new();
                for (at, swing) in walker.legs {
                    let mut node = part(&mut root, leg, material, true);
                    node.set_position(vector(at));
                    legs.push((node, swing));
                }
                if let Some(dog) = walker.dog {
                    let (body, dog_leg) = &models.dogs[dog.look as usize % models.dogs.len()];
                    let mut node = Node3D::new_alloc();
                    node.set_position(vector(dog.at));
                    part(&mut node, body, material, true);
                    for (at, swing) in dog.legs {
                        let mut leg = part(&mut node, dog_leg, material, true);
                        leg.set_position(vector(at));
                        legs.push((leg, swing));
                    }
                    root.add_child(&node);
                }
                self.root.add_child(&root);
                self.living.push(Living::Walker {
                    root,
                    traveller: walker.traveller,
                    legs,
                    body,
                    holds: Holds::Nothing,
                    bodies: bodies.clone(),
                    afield,
                    runs: walker.runs,
                    lens,
                    lit: None,
                });
            }
            Mover::Cyclist {
                seed,
                path,
                s,
                speed,
                right,
                scale,
                aside,
            } => {
                let mut body = Body::new(&rider_colors(seed), material);
                body.root.set_scale(vector(Vec3::splat(scale)));
                self.root.add_child(&body.root);
                self.living.push(Living::Cyclist {
                    body: Box::new(body),
                    traveller: Traveller {
                        path: Arc::new(path),
                        s,
                        speed,
                        right,
                    },
                    rig: Rig::default(),
                    keeps: right,
                    aside,
                });
            }
            Mover::Tractor { n, path, s, speed } => {
                let mut root = Node3D::new_alloc();
                part(
                    &mut root,
                    &models.tractors[n % models.tractors.len()],
                    material,
                    true,
                );
                self.root.add_child(&root);
                self.living.push(Living::Tractor {
                    root,
                    traveller: Traveller {
                        path: Arc::new(path),
                        s,
                        speed,
                        right: 0.0,
                    },
                });
            }
            Mover::Birds {
                centre,
                white,
                seed,
            } => {
                for bird in motion::flock(seed, centre) {
                    self.bird(models, usize::from(white), bird);
                }
            }
            Mover::Raptor { centre, seed } => self.bird(models, 0, motion::raptor(seed, centre)),
            Mover::Paraglider { centre, seed } => {
                let mut root = Node3D::new_alloc();
                let look = seed as usize % models.paragliders.len();
                part(
                    &mut root,
                    &models.paragliders[look],
                    &models.material,
                    false,
                );
                root.set_visible(false);
                self.root.add_child(&root);
                self.living.push(Living::Glider {
                    root,
                    circling: motion::paraglider(seed, centre),
                    shown: false,
                });
            }
            Mover::Rabbit {
                from,
                to,
                facing,
                over,
            } => {
                // Its burrow, where it goes.
                let mut hole = self.node(&models.burrow, material, to, facing);
                hole.set_name("burrow");
                let mut root = self.node(&models.rabbit, material, from, facing);
                root.set_name("rabbit");
                self.living.push(Living::Dasher {
                    root,
                    dasher: Dasher::to_burrow(from, to).over(over),
                });
            }
            Mover::Eyes { at, watcher, seed } => {
                let mut root = Node3D::new_alloc();
                root.set_name("eyes");
                let (apart, size) = watcher.eyes();
                let shine = &models.eyes[watcher as usize].0;
                for side in [-0.5, 0.5] {
                    let mut node = part(&mut root, &models.eye, shine, false);
                    node.set_position(vector(Vec3::X * apart * side));
                    node.set_scale(vector(Vec3::splat(size)));
                }
                root.set_position(vector(at));
                root.set_visible(false);
                self.root.add_child(&root);
                self.living.push(Living::Eyes { root, at, seed });
            }
            Mover::Squirrel {
                from,
                to,
                facing,
                leaves,
                over,
            } => {
                let mut root = self.node(&models.squirrel, material, from, facing);
                root.set_name("squirrel");
                self.living.push(Living::Dasher {
                    root,
                    dasher: Dasher::to_tree(from, to, leaves).over(over),
                });
            }
        }
    }

    fn bird(&mut self, models: &Models, kind: usize, bird: Bird) {
        let (body, wing) = &models.birds[kind];
        let mut root = Node3D::new_alloc();
        root.set_scale(vector(Vec3::splat(bird.scale)));
        part(&mut root, body, &models.material, false);
        let mut wings = Vec::new();
        for flap in bird.wings {
            let mut node = part(&mut root, wing, &models.material, false);
            node.set_scale(vector(Vec3::new(flap.side, 1.0, 1.0)));
            wings.push((node, flap));
        }
        self.root.add_child(&root);
        self.living.push(Living::Bird { root, bird, wings });
    }

    /// A node that draws `mesh` at `at`, turned to `facing`.
    fn node(
        &mut self,
        mesh: &Gd<ArrayMesh>,
        material: &Gd<StandardMaterial3D>,
        at: Vec3,
        facing: f32,
    ) -> Gd<Node3D> {
        let mut root = Node3D::new_alloc();
        part(&mut root, mesh, material, true);
        root.set_position(vector(at));
        root.set_quaternion(quaternion(Quat::from_rotation_y(facing)));
        self.root.add_child(&root);
        root
    }

    /// What crosses the sky the camera looks at, again and again.
    fn aloft(&mut self, models: &Models, k: u32) {
        let mut root = Node3D::new_alloc();
        let mut crafts = Vec::new();
        let mut strobe = None;
        for craft in Craft::ALL {
            let (plane, trail) = &models.aircraft[craft as usize];
            let mut node = Node3D::new_alloc();
            part(&mut node, plane, &self.sky, false);
            part(&mut node, trail, &self.trail, false);
            if craft == Craft::Airliner {
                let mut light = part(&mut node, &models.strobe, &self.sky, false);
                light.set_visible(false);
                strobe = Some(light);
            }
            node.set_visible(false);
            root.add_child(&node);
            crafts.push((craft, node));
        }
        self.root.add_child(&root);
        if let Some(strobe) = strobe {
            self.living.push(Living::Aloft {
                root,
                crossing: Crossing::new(k),
                crafts,
                strobe,
            });
        }
    }

    /// A frame later: `t` the game's clock, `dt` the frame, `rider` where
    /// the rider is (rabbits and squirrels cross as it comes), `eye` the
    /// camera, `night` the darkness (what flies), `dim` what painted
    /// colours are brought down by (`light::painted_dim`).
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        t: f32,
        dt: f32,
        rider: Vec3,
        eye: &Eye,
        night: f32,
        dim: f32,
        rain: f32,
    ) {
        let grey = Color::from_rgb(dim, dim, dim);
        self.sky.set_albedo(grey);
        self.trail.set_albedo(grey);
        for (shine, strongest) in &mut self.eyes {
            crate::mesh::glow_at(shine, *strongest, dim);
        }
        crate::lake::glow(&mut self.fire, dim);
        for living in &mut self.living {
            match living {
                Living::Lake(lake) => lake.step(t, dt, night, rain),
                Living::ByDay { node, shown } => {
                    let now = night < 0.7 && rain < 0.15;
                    if now != *shown {
                        *shown = now;
                        node.set_visible(now);
                    }
                }
                Living::Walker {
                    root,
                    traveller,
                    legs,
                    body,
                    holds,
                    bodies,
                    afield,
                    runs,
                    lens,
                    lit,
                } => {
                    let (at, turn) = traveller.step(dt);
                    root.set_position(vector(at));
                    root.set_quaternion(quaternion(turn));
                    for (leg, swing) in legs.iter_mut() {
                        leg.set_quaternion(quaternion(swing.at(t)));
                    }
                    // An umbrella when it rains; out in the country at
                    // night, a torch, and a runner's lamp on its forehead.
                    let dark = *afield && night >= TORCHES_FROM_NIGHT;
                    let wanted = if *runs {
                        Holds::Nothing
                    } else if rain >= UMBRELLAS_FROM_RAIN {
                        Holds::Umbrella
                    } else if dark {
                        Holds::Torch
                    } else {
                        Holds::Nothing
                    };
                    if wanted != *holds {
                        *holds = wanted;
                        body.set_mesh(&bodies[wanted as usize]);
                    }
                    let from = match (dark, *runs, wanted) {
                        (true, true, _) => Some(HEADLAMP),
                        (true, false, Holds::Torch) => Some(TORCH_LENS),
                        _ => None,
                    };
                    *lit = from
                        .map(|from| Affine3A::from_rotation_translation(turn, at + turn * from));
                    if let Some(from) = from {
                        // A few pixels across however far, as eyes are.
                        let far = (eye.at.distance(at) / EYES_TRUE_M).max(1.0);
                        lens.set_position(vector(from));
                        lens.set_scale(vector(Vec3::splat(LENS * far)));
                    }
                    if lens.is_visible() != from.is_some() {
                        lens.set_visible(from.is_some());
                    }
                }
                Living::Cyclist {
                    body,
                    traveller,
                    rig,
                    keeps,
                    aside,
                } => {
                    // Going the rider's way: onto the shoulder while the
                    // rider comes up behind and goes by, then back.
                    if let Some(aside) = aside {
                        let (here, along) = traveller.path.sample(traveller.s);
                        let ahead = (here - rider).dot(along.normalize_or(Vec3::X));
                        let wanted = if (-4.0..25.0).contains(&ahead) && here.distance(rider) < 26.0
                        {
                            *aside
                        } else {
                            *keeps
                        };
                        let step = 1.2 * dt;
                        traveller.right += (wanted - traveller.right).clamp(-step, step);
                    }
                    let (at, turn) = traveller.step(dt);
                    (rig.crank_angle, rig.wheel_angle) =
                        motion::pedal(rig.crank_angle, rig.wheel_angle, traveller.speed, dt);
                    body.place(at, turn, *rig);
                    // Their lamps at night, as the rider's.
                    body.lamps(night >= EVENING, false, dim);
                }
                Living::Tractor { root, traveller } => {
                    let (at, turn) = traveller.step(dt);
                    root.set_position(vector(at));
                    root.set_quaternion(quaternion(turn));
                }
                Living::Glider {
                    root,
                    circling,
                    shown,
                } => {
                    // By day, in fair weather.
                    let now = night < 0.25 && rain < 0.05;
                    if now != *shown {
                        *shown = now;
                        root.set_visible(now);
                    }
                    if now {
                        let (at, turn) = circling.at(t);
                        let rise = 12.0 * (t * 0.045 + circling.phase).sin();
                        root.set_position(vector(at + Vec3::Y * rise));
                        root.set_quaternion(quaternion(turn));
                    }
                }
                Living::Bird { root, bird, wings } => {
                    let (at, turn) = bird.circling.at(t);
                    root.set_position(vector(at));
                    root.set_quaternion(quaternion(turn));
                    for (wing, flap) in wings {
                        wing.set_quaternion(quaternion(flap.at(t)));
                    }
                }
                Living::Dasher { root, dasher } => {
                    if dasher.gone {
                        // Out of its burrow again, by the road, once
                        // nobody is near.
                        if dasher.comes_out(rider) {
                            root.set_position(vector(dasher.from));
                            root.set_visible(true);
                        }
                        continue;
                    }
                    if dasher.run.is_none() && !dasher.resting {
                        // Waiting: nothing moves until somebody comes.
                        let away = rider.distance(dasher.from);
                        if !(14.0..34.0).contains(&away) {
                            continue;
                        }
                    }
                    let (at, across) = dasher.step(rider, dt);
                    root.set_position(vector(at));
                    if dasher.gone {
                        // In the leaves.
                        root.set_visible(false);
                    } else if across && dasher.climbing() {
                        // Up the trunk, its back to the road.
                        let away = (dasher.from - dasher.to) * Vec3::new(1.0, 0.0, 1.0);
                        root.set_quaternion(quaternion(rustine_game::ride::looking_to(
                            Vec3::Y,
                            away.normalize_or(Vec3::X),
                        )));
                    } else if across {
                        // Facing the road it came over.
                        let back = (dasher.to - dasher.from).normalize_or(Vec3::X);
                        root.set_quaternion(quaternion(rustine_game::ride::looking_to(
                            back,
                            Vec3::Y,
                        )));
                    }
                }
                Living::Eyes { root, at, seed } => {
                    let shines = eyes_shine(*seed, t, rider.distance(*at), night);
                    if shines {
                        // Looking at the camera, and a few pixels across
                        // however far: what catches the light is seen
                        // further than its size would say.
                        let to = (eye.at - *at) * Vec3::new(1.0, 0.0, 1.0);
                        root.set_quaternion(quaternion(Quat::from_rotation_y(to.x.atan2(to.z))));
                        let far = (eye.at.distance(*at) / EYES_TRUE_M).max(1.0);
                        root.set_scale(vector(Vec3::splat(far)));
                    }
                    if root.is_visible() != shines {
                        root.set_visible(shines);
                    }
                }
                Living::Aloft {
                    root,
                    crossing,
                    crafts,
                    strobe,
                } => {
                    let (at, turn, scale) =
                        crossing.step(dt, night, eye.at, eye.forward, eye.half_fov);
                    root.set_position(vector(at));
                    root.set_quaternion(quaternion(turn));
                    root.set_scale(vector(Vec3::splat(scale)));
                    for (craft, node) in crafts.iter_mut() {
                        let shown = *craft == crossing.craft;
                        if node.is_visible() != shown {
                            node.set_visible(shown);
                        }
                    }
                    let lit = motion::blinks(t, 1.2, 0.09);
                    if strobe.is_visible() != lit {
                        strobe.set_visible(lit);
                    }
                }
            }
        }
    }
}
