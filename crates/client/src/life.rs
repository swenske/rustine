//! Life around the road and the track: people out for a walk, some with
//! their dog, some for a run, cyclists on the tracks, cars on the other
//! roads and parked by the houses, tractors at work, cows, sheep and
//! horses in the meadows, roe deer by the woods, birds overhead and a bird
//! of prey higher, a squirrel or a rabbit across the road now and then,
//! an airliner across the sky ahead.
//!
//! None of it is in a route's file: it is placed from what the file says
//! of the land (meadows, fields, woods, houses, the other roads), the same
//! at every ride. Nothing ever stands or moves where a rider can ride:
//! what is parked or walks keeps to the verge, and cars keep to the other
//! roads. Beside the road each has a strip of its own (`Route::beside`):
//! people walk next to the road, cars are parked beyond them, and neither
//! is ever on the other's ground.
//!
//! What does not move (cows, parked cars, the people in the stand) goes
//! into the world's own meshes and costs nothing more to draw. What moves
//! is a few hundred small things at most, drawn from a handful of meshes.
//!
//! Model frame, as for a rider: forward is -Z, up is +Y, the origin is on
//!
//! The shapes, the places and the moves are the game's own
//! (`rustine_game::life`): here they are spawned and moved in Bevy.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;

pub use rustine_game::life::*;

use crate::Screen;
use crate::geometry::{BevyMesh, FlatMesh, rgb};
use crate::ride::RiderPose;
use crate::route::{Course, VelodromeWorld};
use crate::scene::{MainCamera, RiderMaterial};
use crate::velodrome;

/// Something that goes along a line, to its end and back, keeping to its
/// right of it.
#[derive(Component)]
struct Traveller {
    path: Arc<Path>,
    /// Metres along the line.
    s: f32,
    /// Metres a second; negative on the way back.
    speed: f32,
    /// How far to its right of the line it keeps.
    right: f32,
}

/// A leg, or a pair of them: swings from where it hangs.
#[derive(Component)]
struct Swing {
    /// Radians a second.
    rate: f32,
    reach: f32,
    phase: f32,
}

/// A wing: beats around the body's long axis.
#[derive(Component)]
struct Flap {
    side: f32,
    rate: f32,
    phase: f32,
}

/// A bird that turns around a place in the sky.
#[derive(Component)]
struct Circling {
    centre: Vec3,
    radius: f32,
    /// Radians a second.
    turn: f32,
    phase: f32,
}

/// A squirrel or a rabbit that crosses the road ([`Dasher`]).
#[derive(Component, Deref, DerefMut)]
struct Dashing(Dasher);

/// Which craft a mesh of the sky is.
#[derive(Component)]
struct Shows(Craft);

/// A light that flashes: lit for `lit` seconds every `every`.
#[derive(Component)]
struct Blink {
    every: f32,
    lit: f32,
}

/// What flies across the sky the camera looks at, again and again.
#[derive(Component)]
struct Airliner {
    /// Which crossing this is: each comes from another side.
    crossing: u32,
    /// What flies this time, chosen when it starts.
    craft: Craft,
    /// Seconds since it came over the horizon.
    since: f32,
    /// Where this crossing passes its middle, from the camera, and which
    /// way it flies: chosen when it starts, from where the camera looks.
    /// It goes along with the camera, as the sky does.
    middle: Vec3,
    along: Vec3,
}

/// What a ride on a route brought to life: goes when the ride ends.
#[derive(Component, Clone, Copy)]
pub(crate) struct RouteLife;

/// The meshes living things are drawn from, made once.
#[derive(Resource)]
pub(crate) struct Models {
    walkers: Vec<(Handle<Mesh>, Handle<Mesh>)>,
    dogs: Vec<(Handle<Mesh>, Handle<Mesh>)>,
    cars: Vec<Handle<Mesh>>,
    headlamps: Handle<Mesh>,
    rear_lamps: Handle<Mesh>,
    tractors: Vec<Handle<Mesh>>,
    /// A body and a wing, dark birds then white ones.
    birds: [(Handle<Mesh>, Handle<Mesh>); 2],
    squirrel: Handle<Mesh>,
    rabbit: Handle<Mesh>,
    /// What crosses the sky ([`Craft`]), and its trail.
    aircraft: [(Handle<Mesh>, Handle<Mesh>); 2],
    strobe: Handle<Mesh>,
    /// Trails, which thin out to nothing.
    trail: Handle<StandardMaterial>,
    /// What shines by itself: lamps, white then red.
    lamp: Handle<StandardMaterial>,
    rear_lamp: Handle<StandardMaterial>,
    /// What is too far up for the haze and the shadows.
    sky: Handle<StandardMaterial>,
}

fn build_models(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut one = |draw: &dyn Fn(&mut Pen)| {
        let mut m = FlatMesh::new();
        draw(&mut pen(&mut m, Vec3::ZERO, 0.0));
        meshes.add(m.build())
    };
    let walkers = (0..6)
        .map(|k| (one(&|p| torso(p, k)), one(&|p| leg(p, k))))
        .collect();
    // The hand that holds the lead, from where the dog trots.
    let hand = Vec3::new(WALKER_HALF_M - 0.055, 0.85, 0.0) - DOG_AHEAD;
    let dogs = (0..4)
        .map(|k| {
            (
                one(&|p| dog_body(p, k, Some(hand))),
                one(&|p| dog_legs(p, k)),
            )
        })
        .collect();
    let mut solid = |draw: &dyn Fn(&mut FlatMesh)| {
        let mut m = FlatMesh::new();
        draw(&mut m);
        meshes.add(m.build())
    };
    let cars = (0..PAINT.len() as u32 * 2)
        .map(|k| solid(&|m| car(m, Vec3::ZERO, 0.0, k, false)))
        .collect();
    let tractors = (0..TRACTORS.len() as u32)
        .map(|k| solid(&|m| tractor(m, k * 7)))
        .collect();
    let dark = rgb(0x2f2c2a);
    let white = rgb(0xf4f2ec);
    let shining = |color: LinearRgba| StandardMaterial {
        base_color: Color::WHITE,
        emissive: color,
        ..default()
    };
    let models = Models {
        walkers,
        dogs,
        cars,
        headlamps: meshes.add(headlamps().build()),
        rear_lamps: meshes.add(rear_lamps().build()),
        tractors,
        birds: [
            (
                meshes.add(bird_body(dark).build()),
                meshes.add(wing(dark).build()),
            ),
            (
                meshes.add(bird_body(white).build()),
                meshes.add(wing(white).build()),
            ),
        ],
        squirrel: meshes.add(squirrel().build()),
        rabbit: meshes.add(rabbit().build()),
        aircraft: [
            (
                meshes.add(light_aircraft().build_painted()),
                // A short one, by day.
                meshes.add(
                    trail(&[Vec3::new(0.0, 0.2, 4.3)], 60.0, 0.3, 2.5, 0xffffff, 0.45)
                        .build_painted(),
                ),
            ),
            (
                meshes.add(airliner().build_painted()),
                // Shorter than a real one, and faint: it is night.
                meshes.add(
                    trail(
                        &[Vec3::new(-5.0, 0.0, 22.0), Vec3::new(5.0, 0.0, 22.0)],
                        450.0,
                        2.4,
                        10.0,
                        0xd6d9df,
                        0.55,
                    )
                    .build_painted(),
                ),
            ),
        ],
        strobe: meshes.add(strobe().build_painted()),
        trail: materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            fog_enabled: false,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
        // Bright enough to glow in the haze of the evening.
        lamp: materials.add(shining(LinearRgba::new(60.0, 52.0, 34.0, 1.0))),
        rear_lamp: materials.add(shining(LinearRgba::new(22.0, 1.2, 0.8, 1.0))),
        sky: materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            fog_enabled: false,
            opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
            ..default()
        }),
    };
    commands.insert_resource(models);
}

/// Somebody who walks along a line, alone or with a dog.
fn spawn_walker(
    commands: &mut Commands,
    models: &Models,
    material: &Handle<StandardMaterial>,
    tag: impl Bundle,
    path: &Arc<Path>,
    k: u32,
) {
    let mat = MeshMaterial3d(material.clone());
    let (body, leg) = &models.walkers[k as usize % models.walkers.len()];
    // Some go for a run, without a dog.
    let runs = dice(k, 16) < 0.25;
    let pace = if runs {
        2.5 + 0.8 * dice(k, 11)
    } else {
        1.1 + 0.4 * dice(k, 11)
    };
    let (stride, reach) = if runs { (3.1, 0.85) } else { (4.6, 0.5) };
    let traveller = Traveller {
        path: path.clone(),
        s: dice(k, 12) * path.length(),
        speed: if dice(k, 13) < 0.5 { pace } else { -pace },
        right: 0.0,
    };
    let with_dog = dice(k, 14) < 0.4;
    commands
        .spawn((tag, traveller, Transform::default(), Visibility::default()))
        .with_children(|p| {
            p.spawn((Mesh3d(body.clone()), mat.clone()));
            for (side, phase) in [(-0.09, 0.0), (0.09, PI)] {
                p.spawn((
                    Swing {
                        rate: pace * stride,
                        reach,
                        phase,
                    },
                    Mesh3d(leg.clone()),
                    mat.clone(),
                    Transform::from_xyz(side, HIP, 0.0),
                ));
            }
            if !with_dog || runs {
                return;
            }
            let (dog, legs) = &models.dogs[(dice(k, 15) * 4.0) as usize % models.dogs.len()];
            p.spawn((
                Mesh3d(dog.clone()),
                mat.clone(),
                Transform::from_translation(DOG_AHEAD),
            ))
            .with_children(|d| {
                for (z, phase) in [(-0.2, 0.0), (0.2, PI)] {
                    d.spawn((
                        Swing {
                            rate: pace * 9.0,
                            reach: 0.45,
                            phase,
                        },
                        Mesh3d(legs.clone()),
                        mat.clone(),
                        Transform::from_xyz(0.0, 0.3, z),
                    ));
                }
            });
        });
}

/// A car, its lamps on, with what drives it.
pub(crate) fn spawn_car(
    commands: &mut Commands,
    models: &Models,
    material: &Handle<StandardMaterial>,
    driver: impl Bundle,
    k: u32,
) {
    let body = models.cars[k as usize % models.cars.len()].clone();
    commands
        .spawn((
            driver,
            Mesh3d(body),
            MeshMaterial3d(material.clone()),
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|p| {
            p.spawn((
                crate::night::Headlamps,
                Mesh3d(models.headlamps.clone()),
                MeshMaterial3d(models.lamp.clone()),
                NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(models.rear_lamps.clone()),
                MeshMaterial3d(models.rear_lamp.clone()),
                NotShadowCaster,
            ));
        });
}

/// A flight of birds that turns over a place.
fn spawn_birds(
    commands: &mut Commands,
    models: &Models,
    material: &Handle<StandardMaterial>,
    tag: impl Bundle + Clone,
    centre: Vec3,
    white: bool,
    k: u32,
) {
    let (body, wing) = &models.birds[usize::from(white)];
    let mat = MeshMaterial3d(material.clone());
    let count = 4 + (dice(k, 31) * 6.0) as u32;
    let turn = if dice(k, 32) < 0.5 { 1.0 } else { -1.0 } * (0.25 + 0.2 * dice(k, 33));
    for bird in 0..count {
        let seed = k.wrapping_mul(97).wrapping_add(bird);
        let circling = Circling {
            centre: centre + Vec3::Y * (dice(seed, 34) * 9.0 - 4.0),
            radius: 9.0 + dice(seed, 35) * 22.0,
            turn: turn * (0.85 + 0.3 * dice(seed, 36)),
            phase: dice(seed, 37) * TAU,
        };
        let rate = 7.0 + 5.0 * dice(seed, 38);
        commands
            .spawn((
                tag.clone(),
                circling,
                Mesh3d(body.clone()),
                mat.clone(),
                Transform::from_scale(Vec3::splat(1.25)),
                Visibility::default(),
                NotShadowCaster,
            ))
            .with_children(|p| {
                for side in [1.0, -1.0] {
                    p.spawn((
                        Flap {
                            side,
                            rate,
                            phase: dice(seed, 39) * TAU,
                        },
                        Mesh3d(wing.clone()),
                        mat.clone(),
                        Transform::from_scale(Vec3::new(side, 1.0, 1.0)),
                        NotShadowCaster,
                    ));
                }
            });
    }
}

fn spawn_airliner(commands: &mut Commands, models: &Models, tag: impl Bundle, k: u32) {
    let craft = Craft::Light;
    commands
        .spawn((
            tag,
            Airliner {
                crossing: k,
                craft,
                // Not all rides start with it in the same corner of the
                // sky, none waits long for the first one, and the camera
                // is where the ride is by then.
                since: craft.flight().2 + EMPTY_S * 0.9 * dice(k, 42),
                middle: Vec3::ZERO,
                along: Vec3::X,
            },
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|sky| {
            for craft in Craft::ALL {
                let (plane, trail) = models.aircraft[craft as usize].clone();
                sky.spawn((
                    Shows(craft),
                    Mesh3d(plane),
                    MeshMaterial3d(models.sky.clone()),
                    Transform::default(),
                    Visibility::Hidden,
                    NotShadowCaster,
                    NotShadowReceiver,
                ))
                .with_children(|plane| {
                    plane.spawn((
                        Mesh3d(trail),
                        MeshMaterial3d(models.trail.clone()),
                        Transform::default(),
                        Visibility::Inherited,
                        NotShadowCaster,
                        NotShadowReceiver,
                    ));
                    if craft == Craft::Airliner {
                        plane.spawn((
                            Blink {
                                every: 1.2,
                                lit: 0.09,
                            },
                            Mesh3d(models.strobe.clone()),
                            MeshMaterial3d(models.sky.clone()),
                            Transform::default(),
                            Visibility::Hidden,
                            NotShadowCaster,
                            NotShadowReceiver,
                        ));
                    }
                });
            }
        });
}

/// A cyclist of the country, whose cranks and wheels turn as it goes.
#[derive(Component)]
struct Pedalling;

fn pedal(
    time: Res<Time>,
    mut riders: Query<(&Traveller, &mut crate::rider::Rig), With<Pedalling>>,
) {
    let dt = time.delta_secs().min(0.1);
    for (traveller, mut rig) in &mut riders {
        let speed = traveller.speed.abs();
        rig.crank_angle = (rig.crank_angle + 85.0 / 60.0 * TAU * dt) % TAU;
        rig.wheel_angle = (rig.wheel_angle - speed / crate::rider::WHEEL_RADIUS * dt) % TAU;
    }
}

/// A bird of prey, alone, gliding round high up.
fn spawn_raptor(
    commands: &mut Commands,
    models: &Models,
    material: &Handle<StandardMaterial>,
    tag: impl Bundle + Clone,
    centre: Vec3,
    k: u32,
) {
    let (body, wing) = &models.birds[0];
    let mat = MeshMaterial3d(material.clone());
    let circling = Circling {
        centre,
        radius: 35.0 + dice(k, 141) * 35.0,
        turn: if dice(k, 142) < 0.5 { 0.12 } else { -0.12 },
        phase: dice(k, 143) * TAU,
    };
    commands
        .spawn((
            tag,
            circling,
            Mesh3d(body.clone()),
            mat.clone(),
            Transform::from_scale(Vec3::splat(3.2)),
            Visibility::default(),
            NotShadowCaster,
        ))
        .with_children(|p| {
            for side in [1.0, -1.0] {
                p.spawn((
                    // It glides, and only now and then beats its wings.
                    Flap {
                        side,
                        rate: 1.4,
                        phase: dice(k, 144) * TAU,
                    },
                    Mesh3d(wing.clone()),
                    mat.clone(),
                    Transform::from_scale(Vec3::new(side, 1.0, 1.0)),
                    NotShadowCaster,
                ));
            }
        });
}

/// Brings a route to life, when a ride on it starts.
fn enter_route(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    course: Res<Course>,
    models: Res<Models>,
    material: Res<RiderMaterial>,
) {
    let Some(route) = course.route.as_deref() else {
        return;
    };
    let material = &material.0;
    for mover in movers(route) {
        match mover {
            Mover::Walker { seed, path } => spawn_walker(
                &mut commands,
                &models,
                material,
                RouteLife,
                &Arc::new(path),
                seed,
            ),
            Mover::Cyclist {
                seed,
                path,
                s,
                speed,
            } => {
                let colors = rider_colors(seed);
                let rider = crate::rider::spawn(&mut commands, &mut meshes, material, &colors);
                commands.entity(rider).insert((
                    RouteLife,
                    Traveller {
                        s,
                        path: Arc::new(path),
                        speed,
                        right: 0.5,
                    },
                    Pedalling,
                ));
            }
            Mover::Tractor { n, path, s, speed } => {
                let model = models.tractors[n % models.tractors.len()].clone();
                commands.spawn((
                    RouteLife,
                    Traveller {
                        s,
                        path: Arc::new(path),
                        speed,
                        right: 0.0,
                    },
                    Mesh3d(model),
                    MeshMaterial3d(material.clone()),
                    Transform::default(),
                    Visibility::default(),
                ));
            }
            Mover::Birds {
                centre,
                white,
                seed,
            } => spawn_birds(
                &mut commands,
                &models,
                material,
                RouteLife,
                centre,
                white,
                seed,
            ),
            Mover::Raptor { centre, seed } => {
                spawn_raptor(&mut commands, &models, material, RouteLife, centre, seed);
            }
            Mover::Rabbit { from, to, facing } => {
                spawn_dasher(&mut commands, &models.rabbit, material, from, to, facing);
            }
            Mover::Squirrel { from, to, facing } => {
                spawn_dasher(&mut commands, &models.squirrel, material, from, to, facing);
            }
        }
    }
    spawn_airliner(&mut commands, &models, RouteLife, route.line.len() as u32);
}

/// A rabbit or a squirrel, waiting by the road to cross it.
fn spawn_dasher(
    commands: &mut Commands,
    mesh: &Handle<Mesh>,
    material: &Handle<StandardMaterial>,
    from: Vec3,
    to: Vec3,
    facing: f32,
) {
    commands.spawn((
        RouteLife,
        Dashing(Dasher::new(from, to)),
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        Transform::from_translation(from).with_rotation(Quat::from_rotation_y(facing)),
        Visibility::default(),
    ));
}

fn leave_route(mut commands: Commands, life: Query<Entity, With<RouteLife>>) {
    for entity in &life {
        commands.entity(entity).despawn();
    }
}

/// Life around the velodrome: people who stroll around it, birds, the
/// airliner. There from the start, and hidden with the velodrome.
fn enter_velodrome(mut commands: Commands, models: Res<Models>, material: Res<RiderMaterial>) {
    let material = &material.0;
    // The way around the track, on the flat ground outside it.
    let around: Vec<Vec3> = (0..=250)
        .map(|n| {
            let (at, _) = velodrome::surface(n as f32, velodrome::WIDTH_M);
            let station = velodrome::station(n as f32);
            let out = at + station.outward * PROMENADE_M;
            Vec3::new(
                out.x,
                crate::environment::height(out.x, out.z) + 0.03,
                out.z,
            )
        })
        .collect();
    if let Some(path) = Path::new(around).map(Arc::new) {
        for walker in 0..7 {
            spawn_walker(
                &mut commands,
                &models,
                material,
                VelodromeWorld,
                &path,
                walker + 300,
            );
        }
    }
    for (flight, (x, z)) in [(70.0, -60.0), (-90.0, 40.0), (20.0, 110.0)]
        .into_iter()
        .enumerate()
    {
        let centre = Vec3::new(x, 26.0 + flight as f32 * 7.0, z);
        spawn_birds(
            &mut commands,
            &models,
            material,
            VelodromeWorld,
            centre,
            false,
            flight as u32 + 500,
        );
    }
    spawn_airliner(&mut commands, &models, VelodromeWorld, 7);
    info!("life at the velodrome: 7 people out for a walk, 3 flights of birds");
}

fn travel(time: Res<Time>, mut travellers: Query<(&mut Traveller, &mut Transform)>) {
    let dt = time.delta_secs().min(0.1);
    for (mut traveller, mut transform) in &mut travellers {
        let length = traveller.path.length();
        let mut s = traveller.s + traveller.speed * dt;
        if traveller.path.closed() {
            s = s.rem_euclid(length);
        } else if s < 0.0 || s > length {
            // At an end of the line: about turn.
            s = s.clamp(0.0, length);
            traveller.speed = -traveller.speed;
        }
        traveller.s = s;
        let (position, along) = traveller.path.sample(s);
        let forward = if traveller.speed < 0.0 { -along } else { along };
        let right = Vec3::new(-forward.z, 0.0, forward.x).normalize_or(Vec3::X);
        transform.translation = position + right * traveller.right;
        transform.look_to(forward, Vec3::Y);
    }
}

fn swing(time: Res<Time>, mut limbs: Query<(&Swing, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (swing, mut transform) in &mut limbs {
        let angle = swing.reach * (t * swing.rate + swing.phase).sin();
        transform.rotation = Quat::from_rotation_x(angle);
    }
}

fn fly(
    time: Res<Time>,
    mut birds: Query<(&Circling, &mut Transform), Without<Flap>>,
    mut wings: Query<(&Flap, &mut Transform), Without<Circling>>,
) {
    let t = time.elapsed_secs();
    for (circling, mut transform) in &mut birds {
        let a = circling.phase + t * circling.turn;
        let offset = Vec3::new(a.cos(), 0.0, a.sin()) * circling.radius;
        let lift = Vec3::Y * (1.5 * (a * 2.3).sin());
        // Along the circle, the way it turns, leaning into it.
        let tangent = Vec3::new(-a.sin(), 0.0, a.cos()) * circling.turn.signum();
        transform.translation = circling.centre + offset + lift;
        transform.look_to(tangent, Vec3::Y);
        transform.rotate_local_z(-0.3 * circling.turn.signum());
    }
    for (flap, mut transform) in &mut wings {
        // A few beats, then a glide.
        let beat = (t * flap.rate + flap.phase).sin();
        let glide = (t * 0.7 + flap.phase).sin().max(0.0);
        transform.rotation = Quat::from_rotation_z(flap.side * (0.15 + 0.6 * beat * (1.0 - glide)));
    }
}

fn dash(
    time: Res<Time>,
    pose: Res<RiderPose>,
    mut squirrels: Query<(&mut Dashing, &mut Transform)>,
) {
    let dt = time.delta_secs().min(0.1);
    for (mut dasher, mut transform) in &mut squirrels {
        if dasher.run.is_none() && !dasher.resting {
            // Waiting: nothing moves until somebody comes.
            let away = pose.position.distance(dasher.from);
            if !(14.0..34.0).contains(&away) {
                continue;
            }
        }
        let (at, across) = dasher.step(pose.position, dt);
        transform.translation = at;
        if across {
            // Facing the road it came over.
            let back = (dasher.to - dasher.from).normalize_or(Vec3::X);
            transform.look_to(back, Vec3::Y);
        }
    }
}

/// The height over the camera at which the sky's craft passes
/// ([`in_the_sky`]).
fn sky_height(camera: &Transform, projection: &Projection, ahead: f32) -> f32 {
    let half_fov = match projection {
        Projection::Perspective(p) => p.fov / 2.0,
        _ => 0.4,
    };
    in_the_sky(camera.forward().y.asin(), half_fov, ahead)
}

fn cross_the_sky(
    time: Res<Time>,
    clock: Res<crate::daylight::Clock>,
    camera: Query<(&Transform, &Projection), (With<MainCamera>, Without<Airliner>)>,
    mut airliners: Query<(&mut Airliner, &mut Transform)>,
) {
    let Ok((camera, projection)) = camera.single() else {
        return;
    };
    for (mut airliner, mut transform) in &mut airliners {
        airliner.since += time.delta_secs();
        if airliner.since > airliner.craft.flight().2 + EMPTY_S {
            // The next one, across what the camera looks at now, from
            // one side or the other and a little askew: what flies at
            // this hour.
            airliner.craft = Craft::at(crate::daylight::Daylight::at(clock.hour).night);
            airliner.since = 0.0;
            airliner.crossing += 1;
            let k = airliner.crossing;
            let looks = camera.forward().with_y(0.0).normalize_or(Vec3::NEG_Z);
            let across = Vec3::new(-looks.z, 0.0, looks.x);
            let side = if dice(k, 43) < 0.5 { -1.0 } else { 1.0 };
            let askew = (dice(k, 44) - 0.5) * 0.7;
            airliner.along = (across * side + looks * askew).normalize();
            let ahead = airliner.craft.flight().0;
            airliner.middle = looks * ahead + Vec3::Y * sky_height(camera, projection, ahead);
        }
        // Between two crossings it waits further than anything is drawn.
        let (_, flight_m, crossing_s, scale) = airliner.craft.flight();
        let shown = airliner.since <= crossing_s;
        let travelled = (airliner.since / crossing_s - 0.5) * flight_m;
        let far = if shown {
            Vec3::ZERO
        } else {
            Vec3::Y * 50_000.0
        };
        transform.translation =
            camera.translation + airliner.middle + airliner.along * travelled + far;
        transform.look_to(airliner.along, Vec3::Y);
        transform.scale = Vec3::splat(scale);
    }
}

/// Shows the craft that flies, and hides the other.
fn show_craft(flights: Query<&Airliner>, mut crafts: Query<(&Shows, &ChildOf, &mut Visibility)>) {
    for (shows, parent, mut visibility) in &mut crafts {
        let Ok(flight) = flights.get(parent.parent()) else {
            continue;
        };
        let wanted = if flight.craft == shows.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(wanted);
    }
}

/// Lights that flash.
fn blink(time: Res<Time>, mut lights: Query<(&Blink, &mut Visibility)>) {
    let t = time.elapsed_secs();
    for (light, mut visibility) in &mut lights {
        let wanted = if t % light.every < light.lit {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(wanted);
    }
}

pub struct LifePlugin;

impl Plugin for LifePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Startup,
            (build_models, enter_velodrome)
                .chain()
                .after(crate::scene::spawn_world),
        )
        .add_systems(
            OnEnter(Screen::Ride),
            enter_route.after(crate::route::enter),
        )
        .add_systems(OnExit(Screen::Ride), leave_route)
        .add_systems(
            Update,
            (
                travel,
                swing,
                fly,
                dash,
                (cross_the_sky, show_craft).chain(),
                blink,
                pedal,
            ),
        );
    }
}
