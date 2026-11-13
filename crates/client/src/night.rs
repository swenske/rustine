//! What lights the night, where the picture is made without rays: the
//! street lamps on the ground under them, the lit windows on what is in
//! front of them, the cars' headlights on the road, and the rider's own
//! lamps, a white one in front and a red one behind that brightens under
//! the brakes.
//!
//! A route has hundreds of lamps and lit windows: only the nearest have a
//! light, from a handful made once and moved from one to the next as the
//! rider goes (`nearest`). None casts a shadow. Rays take no light but the
//! sun's and what glows (`raytracing.rs`): where they are traced these
//! lights do nothing, and the lamps glow as they always did.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::daylight::{Clock, Daylight, EVENING, Lamp};
use crate::geometry::{BevyMesh, FlatMesh, rgb};
use crate::ride::{LocalRider, RideSession};
use crate::rider::{RiderRoot, Rig};
use crate::weather::Weather;

pub struct NightPlugin;

impl Plugin for NightPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, make_lights).add_systems(
            Update,
            (
                fit_bike_lamps,
                brake_lamps,
                light_the_night.after(crate::ride::place_rider),
            ),
        );
    }
}

/// Where a route's lights are: the heads of its street lamps, and in front
/// of its lit windows (with the darkness they are lit from,
/// `daylight::Lamp`). Made with the route's world, gone with it.
#[derive(Resource, Default)]
pub struct Nightscape {
    pub lamps: Vec<Vec3>,
    pub windows: Vec<(Vec3, f32)>,
}

/// How many of each have a light at once.
const LAMPS: usize = 14;
const WINDOWS: usize = 10;
const CARS: usize = 6;

/// What a light made once is for.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Shines {
    StreetLamp(usize),
    Window(usize),
    Headlights(usize),
    BikeFront,
    BikeRear,
}

/// The lamps of a bike: shown at night (`daylight::Lamp`), the brake lamp
/// while its rider brakes.
#[derive(Component)]
struct BikeLamps;

#[derive(Component)]
struct BrakeLamp;

/// Marks the headlamps of a car that drives (`life::spawn_car`): where its
/// light comes from.
#[derive(Component)]
pub struct Headlamps;

/// Light that is part of the night, a lamp's, from warm white to red.
fn spot(color: Color, outer: f32) -> SpotLight {
    SpotLight {
        color,
        intensity: 0.0,
        range: 40.0,
        radius: 0.1,
        shadow_maps_enabled: false,
        inner_angle: outer * 0.55,
        outer_angle: outer,
        ..default()
    }
}

fn point(color: Color, range: f32) -> PointLight {
    PointLight {
        color,
        intensity: 0.0,
        range,
        radius: 0.1,
        shadow_maps_enabled: false,
        ..default()
    }
}

fn make_lights(mut commands: Commands) {
    let sodium = Color::srgb(1.0, 0.78, 0.5);
    let indoors = Color::srgb(1.0, 0.72, 0.42);
    let halogen = Color::srgb(1.0, 0.93, 0.8);
    let hidden = (Transform::default(), Visibility::Hidden);
    for n in 0..LAMPS {
        commands.spawn((Shines::StreetLamp(n), spot(sodium, 1.05), hidden));
    }
    for n in 0..WINDOWS {
        commands.spawn((Shines::Window(n), point(indoors, 9.0), hidden));
    }
    for n in 0..CARS {
        commands.spawn((Shines::Headlights(n), spot(halogen, 0.5), hidden));
    }
    commands.spawn((
        Shines::BikeFront,
        spot(Color::srgb(0.95, 0.97, 1.0), 0.42),
        hidden,
    ));
    commands.spawn((
        Shines::BikeRear,
        point(Color::srgb(1.0, 0.05, 0.03), 4.0),
        hidden,
    ));
}

/// The bike's lamps, on every rider that has none yet.
fn fit_bike_lamps(
    mut commands: Commands,
    riders: Query<Entity, Added<RiderRoot>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut made: Local<Option<[(Handle<Mesh>, Handle<StandardMaterial>); 3]>>,
) {
    if riders.is_empty() {
        return;
    }
    let lamps = made.get_or_insert_with(|| {
        let shining = |emissive: LinearRgba| StandardMaterial {
            base_color: Color::WHITE,
            emissive,
            ..default()
        };
        let block = |at: Vec3, half: Vec3| {
            let mut m = FlatMesh::new();
            m.cuboid(at, half, Quat::IDENTITY, rgb(0xffffff));
            m.build()
        };
        [
            // Under the bars, and on the seat post under the saddle.
            (
                meshes.add(block(
                    Vec3::new(0.0, 0.86, -0.53),
                    Vec3::new(0.03, 0.022, 0.03),
                )),
                materials.add(shining(LinearRgba::new(7.0, 7.0, 6.5, 1.0))),
            ),
            (
                meshes.add(block(
                    Vec3::new(0.0, 0.86, 0.2),
                    Vec3::new(0.022, 0.03, 0.012),
                )),
                materials.add(shining(LinearRgba::new(5.0, 0.3, 0.2, 1.0))),
            ),
            (
                meshes.add(block(
                    Vec3::new(0.0, 0.86, 0.205),
                    Vec3::new(0.026, 0.034, 0.012),
                )),
                materials.add(shining(LinearRgba::new(18.0, 0.8, 0.5, 1.0))),
            ),
        ]
    });
    for rider in &riders {
        let [(front, white), (rear, red), (brake, bright)] = lamps.clone();
        commands.entity(rider).with_children(|bike| {
            for (mesh, material) in [(front, white), (rear, red)] {
                bike.spawn((
                    BikeLamps,
                    Lamp(EVENING),
                    Mesh3d(mesh),
                    MeshMaterial3d(material),
                    NotShadowCaster,
                    Visibility::Hidden,
                ));
            }
            bike.spawn((
                BrakeLamp,
                Mesh3d(brake),
                MeshMaterial3d(bright),
                NotShadowCaster,
                Visibility::Hidden,
            ));
        });
    }
}

/// A rider's brake lamp, lit while braking.
fn brake_lamps(rigs: Query<&Rig>, mut lamps: Query<(&ChildOf, &mut Visibility), With<BrakeLamp>>) {
    for (parent, mut visibility) in &mut lamps {
        let braking = rigs.get(parent.parent()).is_ok_and(|rig| rig.braking);
        visibility.set_if_neq(if braking {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// The `count` of `spots` nearest to `from` and no further than `within`,
/// nearest first.
fn nearest(spots: impl Iterator<Item = Vec3>, from: Vec3, within: f32, count: usize) -> Vec<Vec3> {
    let mut near: Vec<(f32, Vec3)> = spots
        .map(|at| (at.distance_squared(from), at))
        .filter(|(d, _)| *d <= within * within)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter().take(count).map(|(_, at)| at).collect()
}

/// How strong each light is at full night, lumens: under the night's
/// moon (some 1500 lux, `Daylight::at`) and exposure, a pool of light
/// under a lamp, on the road in front of a car or a bike, and on the
/// pavement in front of a window, each brighter than the moonlit ground.
const STREET_LAMP_LM: f32 = 900_000.0;
const WINDOW_LM: f32 = 30_000.0;
const HEADLIGHTS_LM: f32 = 2_000_000.0;
const BIKE_FRONT_LM: f32 = 600_000.0;
const BIKE_REAR_LM: f32 = 1_500.0;
const BRAKING_LM: f32 = 6_000.0;

/// Puts the handful of lights where they are wanted now, as strong as the
/// darkness asks; hides them all by day.
#[allow(clippy::too_many_arguments)]
fn light_the_night(
    clock: Res<Clock>,
    weather: Res<Weather>,
    nightscape: Option<Res<Nightscape>>,
    session: Res<RideSession>,
    rider: Query<(&GlobalTransform, &Rig), With<LocalRider>>,
    cars: Query<(&GlobalTransform, &InheritedVisibility), With<Headlamps>>,
    mut lights: Query<(
        &Shines,
        &mut Transform,
        &mut Visibility,
        Option<&mut SpotLight>,
        Option<&mut PointLight>,
    )>,
) {
    // As the lamps come on (`daylight::light_up`), and growing stronger
    // as it gets dark.
    let night = (Daylight::at(clock.hour).night + 0.3 * weather.conditions.grey).min(1.0);
    let strength = ((night - EVENING) / 0.35).clamp(0.0, 1.0);
    let Ok((bike, rig)) = rider.single() else {
        return;
    };
    let ahead = bike.transform_point(Vec3::new(0.0, 0.0, -20.0));
    let (lamps, windows) = match &nightscape {
        Some(scape) if strength > 0.0 => (
            nearest(scape.lamps.iter().copied(), ahead, 140.0, LAMPS),
            nearest(
                scape
                    .windows
                    .iter()
                    .filter(|(_, from)| night >= *from)
                    .map(|(at, _)| *at),
                ahead,
                90.0,
                WINDOWS,
            ),
        ),
        _ => (Vec::new(), Vec::new()),
    };
    // Where the cars are, and which way they look.
    let cars: Vec<(Vec3, Vec3)> = if strength > 0.0 {
        let near = nearest(
            cars.iter()
                .filter(|(_, seen)| seen.get())
                .map(|(at, _)| at.translation()),
            ahead,
            160.0,
            CARS,
        );
        cars.iter()
            .filter(|(at, _)| near.contains(&at.translation()))
            .map(|(at, _)| {
                (
                    at.transform_point(Vec3::new(0.0, 0.66, -2.2)),
                    at.forward().as_vec3(),
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    let down = |look: Vec3, by: f32| (look.normalize_or(Vec3::NEG_Z) - Vec3::Y * by).normalize();
    let braking = rig.braking || session.brake > 0.05;
    for (shines, mut transform, mut visibility, spot, point) in &mut lights {
        // Where, which way, and how strong.
        let wanted = match *shines {
            Shines::StreetLamp(n) => lamps.get(n).map(|at| (*at, Vec3::NEG_Y, STREET_LAMP_LM)),
            Shines::Window(n) => windows.get(n).map(|at| (*at, Vec3::NEG_Y, WINDOW_LM)),
            Shines::Headlights(n) => cars
                .get(n)
                .map(|(at, look)| (*at, down(*look, 0.1), HEADLIGHTS_LM)),
            Shines::BikeFront => Some((
                bike.transform_point(Vec3::new(0.0, 0.86, -0.56)),
                down(bike.forward().as_vec3(), 0.12),
                BIKE_FRONT_LM,
            )),
            Shines::BikeRear => Some((
                bike.transform_point(Vec3::new(0.0, 0.86, 0.32)),
                bike.back().as_vec3(),
                if braking { BRAKING_LM } else { BIKE_REAR_LM },
            )),
        }
        .filter(|_| strength > 0.0);
        let Some((at, look, lumens)) = wanted else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Visible);
        *transform = Transform::from_translation(at).looking_to(look, Vec3::Y);
        let intensity = lumens * strength;
        if let Some(mut spot) = spot
            && spot.intensity != intensity
        {
            spot.intensity = intensity;
        }
        if let Some(mut point) = point
            && point.intensity != intensity
        {
            point.intensity = intensity;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_lamps_have_the_lights() {
        let spots = [
            Vec3::new(50.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(500.0, 0.0, 0.0),
            Vec3::new(-20.0, 0.0, 0.0),
        ];
        assert_eq!(
            nearest(spots.into_iter(), Vec3::ZERO, 100.0, 2),
            [Vec3::new(5.0, 0.0, 0.0), Vec3::new(-20.0, 0.0, 0.0)]
        );
        // None too far, however few there are.
        assert_eq!(nearest(spots.into_iter(), Vec3::ZERO, 100.0, 9).len(), 3);
    }
}
