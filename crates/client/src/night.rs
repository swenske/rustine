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
//!
//! Which light goes where is `rustine_game::night`'s; the lights are here.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use rustine_game::night::{CARS, LAMPS, Lighting, Shines, WINDOWS};

use crate::daylight::{Clock, EVENING, Lamp};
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

/// Where a route's lights are (`rustine_game::night::Nightscape`).
#[derive(Resource, Default, Deref)]
pub struct Nightscape(pub rustine_game::night::Nightscape);

/// What a light made once is for.
#[derive(Component)]
struct Light(Shines);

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
        commands.spawn((Light(Shines::StreetLamp(n)), spot(sodium, 1.05), hidden));
    }
    for n in 0..WINDOWS {
        commands.spawn((Light(Shines::Window(n)), point(indoors, 9.0), hidden));
    }
    for n in 0..CARS {
        commands.spawn((Light(Shines::Headlights(n)), spot(halogen, 0.5), hidden));
    }
    commands.spawn((
        Light(Shines::BikeFront),
        spot(Color::srgb(0.95, 0.97, 1.0), 0.42),
        hidden,
    ));
    commands.spawn((
        Light(Shines::BikeRear),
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
        &Light,
        &mut Transform,
        &mut Visibility,
        Option<&mut SpotLight>,
        Option<&mut PointLight>,
    )>,
) {
    let Ok((bike, rig)) = rider.single() else {
        return;
    };
    let cars: Vec<_> = cars
        .iter()
        .map(|(at, seen)| (at.affine(), seen.get()))
        .collect();
    let lighting = Lighting::now(
        clock.hour,
        weather.conditions.grey,
        nightscape.as_deref().map(|scape| &scape.0),
        bike.affine(),
        rig.braking || session.brake > 0.05,
        &cars,
    );
    for (light, mut transform, mut visibility, spot, point) in &mut lights {
        let Some((at, look, intensity)) = lighting.wanted(light.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Visible);
        *transform = Transform::from_translation(at).looking_to(look, Vec3::Y);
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
