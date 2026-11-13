//! The time of day: where the sun and the moon are, what colour the sky
//! is, and the light, the haze and the dark that follow.
//!
//! The hour is the start's in the menus (late afternoon, unless the
//! settings say otherwise) and, during a ride, goes by twelve times as
//! fast as the ride: a whole day in two hours of riding.
//!
//! One light is the sun by day and the moon by night: where rays are
//! traced it stays the only light there is (`raytracing.rs`). The night
//! is a stylised one: a dark blue sky with its stars and its moon, and a
//! road that still reads.
//!
//! The sky is a dome painted from inside, the colours of its faces worked
//! out again twice a second; the haze, the clear colour behind it, the
//! light around (or, where rays are traced, the sky's own light) and the
//! camera's exposure follow the same hour.
//!
//! The hour's own reckoning is the game's (`rustine_game::daylight`); here
//! it goes onto Bevy's light, sky, haze and camera.

use bevy::camera::Exposure;
use bevy::light::NotShadowCaster;
use bevy::light::NotShadowReceiver;
use bevy::pbr::DistanceFog;
use bevy::prelude::*;

pub use rustine_game::daylight::*;

use crate::config::Config;
use crate::geometry::{BevyMesh, mix, rgb};
use crate::raytracing::RayTracing;
use crate::route::Course;
use crate::scene::MainCamera;
use crate::weather::{Conditions, FAR_M, Weather};
use crate::{Args, Screen};

/// The hour of the day, as a resource.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default, Deref, DerefMut)]
pub struct Clock(pub rustine_game::daylight::Clock);

/// What lights up as it gets dark: shown from this darkness on
/// ([`Daylight::night`], 0 by day to 1 at night). Lit windows and street
/// lamps are shown or hidden, never given another material: where rays
/// are traced, that would have their world made again.
#[derive(Component)]
pub struct Lamp(pub f32);

/// The sky's dome ([`Dome`]), on the entity that draws it.
#[derive(Component, Deref)]
pub struct SkyDome(Dome);

/// The moon, a disc inside the dome.
#[derive(Component)]
pub struct MoonDisc;

/// Clouds painted rather than lit, where rays are traced: lit, their
/// undersides took the green the hills send back to the rays, and showed
/// as olive slabs over the mountains. Their colours are in their corners,
/// worked out from the hour as the dome's are: what each corner is, and
/// which way it faces.
#[derive(Component)]
pub struct PaintedClouds {
    colors: Vec<[f32; 4]>,
    normals: Vec<Vec3>,
}

impl PaintedClouds {
    /// What a painted mesh says of its corners.
    pub fn of(mesh: &Mesh) -> Self {
        use bevy::mesh::VertexAttributeValues as Values;
        let colors = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(Values::Float32x4(colors)) => colors.clone(),
            _ => Vec::new(),
        };
        let normals = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(Values::Float32x3(normals)) => {
                normals.iter().map(|n| Vec3::from_array(*n)).collect()
            }
            _ => Vec::new(),
        };
        Self { colors, normals }
    }
}

/// The sky, seen from inside, with its stars, coloured for `daylight`.
pub fn sky_dome(daylight: &Daylight) -> (Mesh, SkyDome) {
    let (m, dome) = dome();
    let mut mesh = m.build_painted();
    paint(&mut mesh, &dome, daylight);
    (mesh, SkyDome(dome))
}

/// Gives the dome the colours of `daylight`.
fn paint(mesh: &mut Mesh, dome: &Dome, daylight: &Daylight) {
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, dome.colors(daylight));
}

pub struct DaylightPlugin;

impl Plugin for DaylightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Clock>()
            .add_systems(Update, (tick, light, paint_sky, light_up).chain());
    }
}

/// The hour a ride starts at: the settings', or the command line's.
fn start(args: &Args, config: &Config) -> f32 {
    args.hour
        .unwrap_or(config.ambiance.start_hour)
        .rem_euclid(24.0)
}

/// Moves the hour on during a ride, if the settings say time passes;
/// elsewhere the hour is the start's.
fn tick(
    time: Res<Time>,
    args: Res<Args>,
    config: Res<Config>,
    screen: Res<State<Screen>>,
    mut clock: ResMut<Clock>,
    mut riding: Local<bool>,
) {
    let ride = *screen.get() == Screen::Ride;
    if !ride || !*riding {
        clock.hour = start(&args, &config);
    } else if config.ambiance.time_passes && !args.hold_hour {
        clock.hour = (clock.hour + time.delta_secs() * SPEED / 3600.0).rem_euclid(24.0);
    }
    *riding = ride;
}

/// Puts the hour's light on the world: the sun or the moon, the light
/// around, the haze, the clear colour, the exposure; and, where rays are
/// traced, how strong the sky's light is.
#[allow(clippy::too_many_arguments)]
fn light(
    mut commands: Commands,
    clock: Res<Clock>,
    weather: Res<Weather>,
    course: Res<Course>,
    rays: Res<RayTracing>,
    mut clear: ResMut<ClearColor>,
    mut sun: Query<(&mut DirectionalLight, &mut Transform), Without<MainCamera>>,
    mut camera: Query<
        (
            Entity,
            &mut AmbientLight,
            &mut DistanceFog,
            Option<&Exposure>,
            Option<&mut EnvironmentMapLight>,
        ),
        With<MainCamera>,
    >,
) {
    let daylight = Daylight::at(clock.hour).weathered(&weather.conditions);
    let color = |c: [f32; 4]| Color::linear_rgba(c[0], c[1], c[2], 1.0);
    for (mut light, mut transform) in &mut sun {
        light.color = color(daylight.light_color);
        light.illuminance = daylight.illuminance;
        *transform = Transform::IDENTITY.looking_to(-daylight.light, Vec3::Y);
    }
    let horizon = color(daylight.horizon);
    if clear.0 != horizon {
        clear.0 = horizon;
    }
    let Ok((entity, mut ambient, mut fog, exposure, sky)) = camera.single_mut() else {
        return;
    };
    ambient.color = color(daylight.ambient_color);
    ambient.brightness = daylight.ambient;
    fog.color = horizon;
    // As far as the haze of the place lets one see, or the weather.
    let base = if course.route.is_some() {
        crate::route::ROAD_HAZE
    } else {
        crate::scene::HAZE
    };
    if let bevy::pbr::FogFalloff::Linear { start, end } = base {
        let seeing = weather.conditions.seeing_m;
        let end = end.min(seeing);
        let start = if seeing < FAR_M {
            start.min(end * 0.08)
        } else {
            start
        };
        fog.falloff = bevy::pbr::FogFalloff::Linear { start, end };
    }
    let glow = daylight.light_color;
    fog.directional_light_color =
        Color::linear_rgba(glow[0], glow[1], glow[2], 0.35 * (1.0 - daylight.night));
    let ev100 = daylight.exposure();
    if exposure.is_none_or(|e| (e.ev100 - ev100).abs() > 0.01) {
        commands.entity(entity).insert(Exposure { ev100 });
    }
    // The sky's own light, where rays are traced: the same colours, as
    // strong as the hour makes it. Made anew, its picture would reach the
    // rays a frame too late, every time, and they would take a white sky
    // instead.
    if let Some(mut sky) = sky.filter(|_| rays.on()) {
        let wanted = SKY_LIGHT * daylight.sky_light();
        if (sky.intensity - wanted).abs() > wanted.max(1.0) * 0.01 {
            sky.intensity = wanted;
        }
    }
}

/// How strong the sky's light is to the rays at its brightest
/// (`raytracing.rs`).
const SKY_LIGHT: f32 = 1500.0;

/// Lights what is to be lit at this hour, and puts out the rest.
fn light_up(clock: Res<Clock>, weather: Res<Weather>, mut lamps: Query<(&Lamp, &mut Visibility)>) {
    // Lamps come on earlier under a grey sky.
    let night = (Daylight::at(clock.hour).night + 0.3 * weather.conditions.grey).min(1.0);
    for (lamp, mut visibility) in &mut lamps {
        let wanted = if night >= lamp.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != wanted {
            *visibility = wanted;
        }
    }
}

/// How often the sky is painted again, seconds.
const PAINT_EVERY_S: f32 = 0.5;

/// Paints the dome again with the hour's colours, and puts the moon where
/// it is, now and then. Their colours are in their corners, never in a
/// material: where rays are traced, a material that changes has the
/// engine make the rays' whole world again.
#[allow(clippy::too_many_arguments)]
fn paint_sky(
    time: Res<Time<Real>>,
    clock: Res<Clock>,
    weather: Res<Weather>,
    mut meshes: ResMut<Assets<Mesh>>,
    domes: Query<(&SkyDome, &Mesh3d)>,
    clouds: Query<(&PaintedClouds, &Mesh3d)>,
    mut moons: Query<(&mut Transform, &mut Visibility, &Mesh3d), With<MoonDisc>>,
    mut since: Local<f32>,
    mut painted: Local<Option<(f32, Conditions)>>,
) {
    *since += time.delta_secs();
    let fresh = domes.iter().count() > 0 && painted.is_none();
    if *since < PAINT_EVERY_S && !fresh {
        return;
    }
    *since = 0.0;
    if domes.is_empty() {
        *painted = None;
        return;
    }
    if *painted == Some((clock.hour, weather.conditions)) {
        return;
    }
    *painted = Some((clock.hour, weather.conditions));
    let daylight = Daylight::at(clock.hour).weathered(&weather.conditions);
    for (dome, mesh) in &domes {
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            paint(&mut mesh, dome, &daylight);
        }
    }
    for (clouds, mesh) in &clouds {
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            let colors: Vec<[f32; 4]> = clouds
                .colors
                .iter()
                .zip(&clouds.normals)
                .map(|(base, normal)| cloud_color(*base, *normal, &daylight))
                .collect();
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        }
    }
    for (mut transform, mut visibility, mesh) in &mut moons {
        let shown = daylight.moon_shown > 0.02;
        let wanted = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != wanted {
            *visibility = wanted;
        }
        if !shown {
            continue;
        }
        *transform = Transform::from_translation(daylight.moon * SKY_M * 0.97)
            .looking_to(daylight.moon, Vec3::Y);
        // In its corners, as the dome's colours are: a material that
        // changes all the time would have the rays' world made again
        // every time.
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            let lit = mix(
                daylight.sky(daylight.moon),
                rgb(0xf4f1e6),
                daylight.moon_shown,
            );
            let corners = mesh.count_vertices();
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![lit; corners]);
        }
    }
}

/// What a route spawns of the sky: the dome, carried around the rider by
/// the route (`with` says how it is known), and the moon in it, which
/// goes with it.
pub fn spawn_sky(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    hour: f32,
    with: impl Bundle,
) {
    let painted = || StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        fog_enabled: false,
        // Drawn as it is, whatever works the light out.
        opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
        ..default()
    };
    let (mesh, dome) = sky_dome(&Daylight::at(hour));
    commands
        .spawn((
            with,
            dome,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(painted())),
            NotShadowCaster,
            NotShadowReceiver,
        ))
        .with_children(|sky| {
            sky.spawn((
                MoonDisc,
                Mesh3d(meshes.add(moon_disc().build_painted())),
                MeshMaterial3d(materials.add(painted())),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                NotShadowReceiver,
            ));
        });
}
