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

use std::sync::Arc;

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;

pub use rustine_game::life::*;
use rustine_game::motion;

use crate::Screen;
use crate::geometry::{BevyMesh, FlatMesh, rgb};
use crate::ride::RiderPose;
use crate::route::{Course, VelodromeWorld};
use crate::scene::{MainCamera, RiderMaterial};

/// Something that goes along a line (`motion::Traveller`).
#[derive(Component, Deref, DerefMut)]
struct Traveller(motion::Traveller);

/// A leg, or a pair of them, that swings (`motion::Swing`).
#[derive(Component, Deref)]
struct Swing(motion::Swing);

/// A wing that beats (`motion::Flap`).
#[derive(Component, Deref)]
struct Flap(motion::Flap);

/// A bird that turns around a place in the sky (`motion::Circling`).
#[derive(Component, Deref)]
struct Circling(motion::Circling);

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

/// What flies across the sky the camera looks at, again and again
/// (`motion::Crossing`).
#[derive(Component, Deref, DerefMut)]
struct Airliner(motion::Crossing);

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
    let walker = motion::Walker::new(k, path.clone());
    let (body, leg) = &models.walkers[walker.look as usize % models.walkers.len()];
    commands
        .spawn((
            tag,
            Traveller(walker.traveller),
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|p| {
            p.spawn((Mesh3d(body.clone()), mat.clone()));
            for (at, swing) in walker.legs {
                p.spawn((
                    Swing(swing),
                    Mesh3d(leg.clone()),
                    mat.clone(),
                    Transform::from_translation(at),
                ));
            }
            let Some(dog) = walker.dog else {
                return;
            };
            let (body, legs) = &models.dogs[dog.look as usize % models.dogs.len()];
            p.spawn((
                Mesh3d(body.clone()),
                mat.clone(),
                Transform::from_translation(dog.at),
            ))
            .with_children(|d| {
                for (at, swing) in dog.legs {
                    d.spawn((
                        Swing(swing),
                        Mesh3d(legs.clone()),
                        mat.clone(),
                        Transform::from_translation(at),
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
    for bird in motion::flock(k, centre) {
        spawn_bird(commands, body, wing, &mat, tag.clone(), bird);
    }
}

/// A bird, its two wings beating.
fn spawn_bird(
    commands: &mut Commands,
    body: &Handle<Mesh>,
    wing: &Handle<Mesh>,
    mat: &MeshMaterial3d<StandardMaterial>,
    tag: impl Bundle,
    bird: motion::Bird,
) {
    commands
        .spawn((
            tag,
            Circling(bird.circling),
            Mesh3d(body.clone()),
            mat.clone(),
            Transform::from_scale(Vec3::splat(bird.scale)),
            Visibility::default(),
            NotShadowCaster,
        ))
        .with_children(|p| {
            for flap in bird.wings {
                p.spawn((
                    Flap(flap),
                    Mesh3d(wing.clone()),
                    mat.clone(),
                    Transform::from_scale(Vec3::new(flap.side, 1.0, 1.0)),
                    NotShadowCaster,
                ));
            }
        });
}

fn spawn_airliner(commands: &mut Commands, models: &Models, tag: impl Bundle, k: u32) {
    commands
        .spawn((
            tag,
            Airliner(motion::Crossing::new(k)),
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
        (rig.crank_angle, rig.wheel_angle) =
            motion::pedal(rig.crank_angle, rig.wheel_angle, traveller.speed, dt);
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
    spawn_bird(commands, body, wing, &mat, tag, motion::raptor(k, centre));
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
                    Traveller(motion::Traveller {
                        s,
                        path: Arc::new(path),
                        speed,
                        right: 0.5,
                    }),
                    Pedalling,
                ));
            }
            Mover::Tractor { n, path, s, speed } => {
                let model = models.tractors[n % models.tractors.len()].clone();
                commands.spawn((
                    RouteLife,
                    Traveller(motion::Traveller {
                        s,
                        path: Arc::new(path),
                        speed,
                        right: 0.0,
                    }),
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
    for mover in motion::around_the_velodrome() {
        match mover {
            Mover::Walker { seed, path } => spawn_walker(
                &mut commands,
                &models,
                material,
                VelodromeWorld,
                &Arc::new(path),
                seed,
            ),
            Mover::Birds {
                centre,
                white,
                seed,
            } => spawn_birds(
                &mut commands,
                &models,
                material,
                VelodromeWorld,
                centre,
                white,
                seed,
            ),
            _ => {}
        }
    }
    spawn_airliner(&mut commands, &models, VelodromeWorld, 7);
    info!("life at the velodrome: 7 people out for a walk, 3 flights of birds");
}

fn travel(time: Res<Time>, mut travellers: Query<(&mut Traveller, &mut Transform)>) {
    let dt = time.delta_secs().min(0.1);
    for (mut traveller, mut transform) in &mut travellers {
        (transform.translation, transform.rotation) = traveller.step(dt);
    }
}

fn swing(time: Res<Time>, mut limbs: Query<(&Swing, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (swing, mut transform) in &mut limbs {
        transform.rotation = swing.at(t);
    }
}

fn fly(
    time: Res<Time>,
    mut birds: Query<(&Circling, &mut Transform), Without<Flap>>,
    mut wings: Query<(&Flap, &mut Transform), Without<Circling>>,
) {
    let t = time.elapsed_secs();
    for (circling, mut transform) in &mut birds {
        (transform.translation, transform.rotation) = circling.at(t);
    }
    for (flap, mut transform) in &mut wings {
        transform.rotation = flap.at(t);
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

fn cross_the_sky(
    time: Res<Time>,
    clock: Res<crate::daylight::Clock>,
    camera: Query<(&Transform, &Projection), (With<MainCamera>, Without<Airliner>)>,
    mut airliners: Query<(&mut Airliner, &mut Transform)>,
) {
    let Ok((camera, projection)) = camera.single() else {
        return;
    };
    let half_fov = match projection {
        Projection::Perspective(p) => p.fov / 2.0,
        _ => 0.4,
    };
    let night = crate::daylight::Daylight::at(clock.hour).night;
    for (mut airliner, mut transform) in &mut airliners {
        let (at, rotation, scale) = airliner.step(
            time.delta_secs(),
            night,
            camera.translation,
            camera.forward().as_vec3(),
            half_fov,
        );
        transform.translation = at;
        transform.rotation = rotation;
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
        let wanted = if motion::blinks(t, light.every, light.lit) {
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
