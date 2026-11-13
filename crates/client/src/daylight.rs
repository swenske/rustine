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

use bevy::camera::Exposure;
use bevy::light::NotShadowCaster;
use bevy::light::NotShadowReceiver;
use bevy::pbr::DistanceFog;
use bevy::prelude::*;

use crate::config::Config;
use crate::geometry::{BevyMesh, FlatMesh, mix, rgb};
use crate::raytracing::RayTracing;
use crate::route::Course;
use crate::scene::MainCamera;
use crate::weather::{Conditions, FAR_M, Weather};
use crate::{Args, Screen};

/// Hours of the day that go by in an hour of riding: a day in two.
pub const SPEED: f32 = 12.0;

/// The hour of the day, 0 to 24.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct Clock {
    pub hour: f32,
}

impl Default for Clock {
    fn default() -> Self {
        Self { hour: 17.0 }
    }
}

/// A summer's day in France: how high the pole star is, how far north
/// the sun is that day, and the hour it is highest (summer time).
const LATITUDE: f32 = 46.0;
const DECLINATION: f32 = 18.0;
const NOON: f32 = 13.0;

/// Where something of `declination` is at `hours` from its highest, as a
/// unit vector towards it: up is +Y, east +X, south +Z.
fn towards(hours: f32, declination: f32) -> Vec3 {
    let (lat, dec) = (LATITUDE.to_radians(), declination.to_radians());
    let h = (hours * 15.0).to_radians();
    let up = lat.sin() * dec.sin() + lat.cos() * dec.cos() * h.cos();
    // West of south, and south: from the hour angle.
    let west = dec.cos() * h.sin();
    let south = lat.sin() * dec.cos() * h.cos() - lat.cos() * dec.sin();
    Vec3::new(-west, up, south).normalize()
}

/// Towards the sun at `hour`.
pub fn sun(hour: f32) -> Vec3 {
    towards(hour - NOON, DECLINATION)
}

/// Towards the moon at `hour`: full, so across the sky from the sun.
pub fn moon(hour: f32) -> Vec3 {
    towards(hour - NOON - 12.0, -DECLINATION)
}

/// How high above the horizon a direction is, degrees.
fn elevation(towards: Vec3) -> f32 {
    towards.y.clamp(-1.0, 1.0).asin().to_degrees()
}

/// What a value is at `x`, from a table of keys in order: in between two,
/// the mix of both; beyond the ends, the nearest.
fn along<const N: usize>(keys: [(f32, [f32; 4]); N], x: f32) -> [f32; 4] {
    if x <= keys[0].0 {
        return keys[0].1;
    }
    for pair in keys.windows(2) {
        let ((a, va), (b, vb)) = (pair[0], pair[1]);
        if x <= b {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            return mix(va, vb, t * t * (3.0 - 2.0 * t));
        }
    }
    keys[N - 1].1
}

/// The same, for a number.
fn amount<const N: usize>(keys: [(f32, f32); N], x: f32) -> f32 {
    along(keys.map(|(k, v)| (k, [v; 4])), x)[0]
}

fn brighter(color: [f32; 4], by: f32) -> [f32; 4] {
    [color[0] * by, color[1] * by, color[2] * by, color[3]]
}

/// Everything the hour decides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Daylight {
    /// Towards the light there is: the sun, or the moon at night.
    pub light: Vec3,
    pub light_color: [f32; 4],
    pub illuminance: f32,
    pub sun: Vec3,
    pub moon: Vec3,
    /// The light around, where the sky's own light is not worked out
    /// with rays.
    pub ambient_color: [f32; 4],
    pub ambient: f32,
    /// The sky overhead and at the horizon, and the glow towards the sun
    /// low in it, with how strong it is.
    pub zenith: [f32; 4],
    pub horizon: [f32; 4],
    pub glow: [f32; 4],
    pub glow_strength: f32,
    /// How much the stars and the moon show, 0 to 1.
    pub stars: f32,
    pub moon_shown: f32,
    /// How dark it is, 0 by day, 1 at night: what the camera opens for,
    /// and what lights up.
    pub night: f32,
}

impl Daylight {
    pub fn at(hour: f32) -> Self {
        let (sun, moon) = (sun(hour), moon(hour));
        let (high, moon_high) = (elevation(sun), elevation(moon));
        // The sun, warm low down; nothing of it once it is well set.
        let sun_color = along(
            [
                (0.0, rgb(0xff8a4c)),
                (12.0, rgb(0xffcf96)),
                (30.0, rgb(0xffe6c2)),
                (50.0, rgb(0xfff1e0)),
            ],
            high,
        );
        let sun_lux = amount(
            [
                (-3.0, 0.0),
                (8.0, 6500.0),
                (30.0, 11_000.0),
                (60.0, 12_000.0),
            ],
            high,
        );
        // The moon, blue and much dimmer, but enough to read a road by.
        let moon_lux = amount([(-2.0, 0.0), (15.0, 1700.0)], moon_high)
            * amount([(-8.0, 1.0), (-2.0, 0.0)], high);
        let (light, light_color, illuminance) = if high > -3.0 || moon_lux <= 0.0 {
            (sun, sun_color, sun_lux)
        } else {
            (moon, rgb(0x9fb4ff), moon_lux)
        };
        let night = amount([(-12.0, 1.0), (-2.0, 0.0)], high);
        let zenith = along(
            [
                (-14.0, rgb(0x070d22)),
                (-6.0, rgb(0x1c2c5c)),
                (0.0, rgb(0x34558f)),
                (6.0, rgb(0x4b82cc)),
                (20.0, brighter(rgb(0x3f93ea), 1.4)),
            ],
            high,
        );
        let horizon = along(
            [
                (-14.0, rgb(0x16213e)),
                (-6.0, rgb(0x5e4b6b)),
                (0.0, rgb(0xeb9a64)),
                (6.0, rgb(0xf3c590)),
                (20.0, rgb(0xf2dcb3)),
            ],
            high,
        );
        let glow = along(
            [
                (-6.0, rgb(0xb8586a)),
                (0.0, rgb(0xff7e3d)),
                (8.0, rgb(0xffb26e)),
            ],
            high,
        );
        let glow_strength = amount([(-10.0, 0.0), (-3.0, 0.7), (2.0, 1.0), (16.0, 0.0)], high);
        let ambient_color = along(
            [
                (-12.0, rgb(0x6f82c8)),
                (0.0, rgb(0xd8b8b0)),
                (15.0, rgb(0xbfd0ff)),
            ],
            high,
        );
        let ambient = amount([(-12.0, 300.0), (0.0, 550.0), (15.0, 900.0)], high);
        Self {
            light,
            light_color,
            illuminance,
            sun,
            moon,
            ambient_color,
            ambient,
            zenith,
            horizon,
            glow,
            glow_strength,
            stars: amount([(-14.0, 1.0), (-6.0, 0.0)], high),
            moon_shown: amount([(-8.0, 1.0), (-1.0, 0.0)], high)
                * amount([(-2.0, 0.0), (2.0, 1.0)], moon_high),
            night,
        }
    }

    /// The colour of the sky looking `towards`.
    pub fn sky(&self, towards: Vec3) -> [f32; 4] {
        // From a little below the horizon up to the zenith: haze for a
        // hand's width above the horizon, then quickly the sky's colour.
        let up = towards.y.clamp(-1.0, 1.0).asin();
        let height = (up + 0.12) / (std::f32::consts::FRAC_PI_2 + 0.12);
        let t = ((height - 0.07) / 0.3).clamp(0.0, 1.0);
        let mut color = mix(self.horizon, self.zenith, t * t * (3.0 - 2.0 * t));
        // Towards the sun, low down, the sky glows.
        let flat = Vec2::new(towards.x, towards.z).normalize_or_zero();
        let sun_flat = Vec2::new(self.sun.x, self.sun.z).normalize_or_zero();
        let facing = flat.dot(sun_flat).max(0.0).powi(3);
        let low = (1.0 - t).powi(2);
        color = mix(color, self.glow, facing * low * self.glow_strength);
        color
    }

    /// The same hour in this weather: less sun, a greyer sky, fewer stars,
    /// more light around under the clouds.
    pub fn weathered(mut self, c: &Conditions) -> Self {
        self.illuminance *= c.sun;
        self.ambient *= c.around;
        let lum = |x: [f32; 4]| 0.2126 * x[0] + 0.7152 * x[1] + 0.0722 * x[2];
        let level = (lum(self.zenith) + lum(self.horizon)) / 2.0;
        let grey = [level * 0.95, level * 0.98, level * 1.04, 1.0];
        self.zenith = mix(self.zenith, grey, c.grey);
        self.horizon = mix(self.horizon, grey, c.grey);
        self.glow_strength *= 1.0 - c.grey;
        self.stars *= 1.0 - c.cover;
        self.moon_shown *= 1.0 - 0.9 * c.cover;
        self
    }

    /// How much of the day's light the sky sends, 0 to 1.
    pub fn sky_light(&self) -> f32 {
        let high = elevation(self.sun);
        amount([(-12.0, 0.06), (-4.0, 0.2), (6.0, 0.75), (20.0, 1.0)], high)
    }

    /// The camera opens up in the dark, as eyes do.
    pub fn exposure(&self) -> f32 {
        Exposure::EV100_BLENDER - 1.6 * self.night
    }
}

/// What lights up as it gets dark: shown from this darkness on
/// ([`Daylight::night`], 0 by day to 1 at night). Lit windows and street
/// lamps are shown or hidden, never given another material: where rays
/// are traced, that would have their world made again.
#[derive(Component)]
pub struct Lamp(pub f32);

/// From when the evening's lamps are lit, and the night's.
pub const EVENING: f32 = 0.04;
pub const LATE: f32 = 0.6;

/// The dome of the sky, and which of its corners are stars: what its
/// colours are worked out from.
#[derive(Component)]
pub struct Dome {
    towards: Vec<Vec3>,
    star: Vec<bool>,
}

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

/// The colour of a cloud's corner facing `normal` at this hour: lit from
/// above by the sun or the moon, from all around by the sky, and dim at
/// night, as the light worked out without rays has it.
fn cloud_color(base: [f32; 4], normal: Vec3, daylight: &Daylight) -> [f32; 4] {
    let towards = daylight.light.dot(normal).max(0.0);
    let day = 1.0 - daylight.night;
    let around = mix(daylight.horizon, rgb(0xffffff), 0.5);
    let strength = 0.2 + 0.8 * day;
    std::array::from_fn(|i| {
        if i == 3 {
            return base[3];
        }
        let light = daylight.light_color[i] * 0.55 * towards + around[i] * 0.55;
        base[i] * light * strength
    })
}

/// How far the sky is: past everything drawn of a route, inside what the
/// camera sees.
pub const SKY_M: f32 = 5200.0;
/// How many stars, and how wide the moon is drawn, radians: four times
/// what it is, or nobody would see it.
const STARS: u32 = 900;
const MOON_RADIUS: f32 = 0.018;

/// A number from two others, 0 to 1, always the same.
fn chance(a: u32, b: u32) -> f32 {
    crate::life::dice(a, b ^ 0x5717)
}

/// The sky, seen from inside, with its stars, coloured for `daylight`.
pub fn dome(daylight: &Daylight) -> (Mesh, Dome) {
    const RINGS: usize = 54;
    const AROUND: usize = 28;
    let (mut m, mut dome) = (
        FlatMesh::new(),
        Dome {
            towards: Vec::new(),
            star: Vec::new(),
        },
    );
    let at = |ring: usize, k: usize| {
        let up = -0.12 + (ring as f32 / RINGS as f32) * (std::f32::consts::FRAC_PI_2 + 0.12);
        let turn = k as f32 / AROUND as f32 * std::f32::consts::TAU;
        Vec3::new(up.cos() * turn.cos(), up.sin(), up.cos() * turn.sin()) * SKY_M
    };
    let mut tri = |m: &mut FlatMesh, a: Vec3, b: Vec3, c: Vec3, star: bool| {
        let towards = ((a + b + c) / 3.0).normalize();
        // Seen from inside: faces turn away from a point beyond them.
        m.tri_outward(a, b, c, towards * SKY_M * 4.0, [1.0; 4]);
        for _ in 0..3 {
            dome.towards.push(towards);
            dome.star.push(star);
        }
    };
    for ring in 0..RINGS {
        for k in 0..AROUND {
            let (a, b, c, d) = (
                at(ring, k),
                at(ring, k + 1),
                at(ring + 1, k + 1),
                at(ring + 1, k),
            );
            tri(&mut m, a, b, c, false);
            tri(&mut m, a, c, d, false);
        }
    }
    // The stars, a hair inside the dome: more of them low down, where a
    // camera behind a rider sees the sky.
    for n in 0..STARS {
        let turn = chance(n, 1) * std::f32::consts::TAU;
        let up = 0.03 + chance(n, 2).powf(1.6) * 1.4;
        let towards = Vec3::new(up.cos() * turn.cos(), up.sin(), up.cos() * turn.sin());
        let (side, over) = (
            towards.any_orthonormal_vector(),
            towards.cross(towards.any_orthonormal_vector()),
        );
        let size = SKY_M * (0.0011 + chance(n, 3).powi(4) * 0.0018);
        let centre = towards * SKY_M * 0.99;
        tri(
            &mut m,
            centre + side * size,
            centre + over * size,
            centre - side * size - over * size,
            true,
        );
    }
    let mut mesh = m.build_painted();
    paint(&mut mesh, &dome, daylight);
    (mesh, dome)
}

/// Gives the dome the colours of `daylight`.
fn paint(mesh: &mut Mesh, dome: &Dome, daylight: &Daylight) {
    let white = rgb(0xfdfbf4);
    let colors: Vec<[f32; 4]> = dome
        .towards
        .iter()
        .zip(&dome.star)
        .map(|(towards, star)| {
            let sky = daylight.sky(*towards);
            if *star {
                mix(sky, white, daylight.stars)
            } else {
                sky
            }
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
}

/// The moon's disc, around the origin and facing +Z.
pub fn moon_disc() -> Mesh {
    let mut m = FlatMesh::new();
    let radius = SKY_M * MOON_RADIUS;
    let points: Vec<Vec3> = (0..14)
        .map(|k| {
            let a = k as f32 / 14.0 * std::f32::consts::TAU;
            Vec3::new(a.cos() * radius, a.sin() * radius, 0.0)
        })
        .collect();
    for k in 0..points.len() {
        m.tri_facing(
            Vec3::ZERO,
            points[k],
            points[(k + 1) % points.len()],
            Vec3::Z,
            [1.0; 4],
        );
    }
    m.build_painted()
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
    domes: Query<(&Dome, &Mesh3d)>,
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
    let (mesh, dome) = dome(&Daylight::at(hour));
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
                Mesh3d(meshes.add(moon_disc())),
                MeshMaterial3d(materials.add(painted())),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                NotShadowReceiver,
            ));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn painted_clouds_are_lit_from_above_and_dim_at_night() {
        let white = rgb(0xf4f2ee);
        let noon = Daylight::at(13.0);
        let (top, under) = (
            cloud_color(white, Vec3::Y, &noon),
            cloud_color(white, Vec3::NEG_Y, &noon),
        );
        assert!(top[1] > under[1] && under[1] > 0.2, "{top:?} {under:?}");
        // Grey, not green, underneath.
        assert!((under[0] - under[1]).abs() < 0.1 && (under[1] - under[2]).abs() < 0.15);
        let night = cloud_color(white, Vec3::Y, &Daylight::at(1.0));
        assert!(night[1] < top[1] * 0.5, "{night:?}");
    }

    #[test]
    fn the_sun_rises_in_the_east_and_sets_in_the_west() {
        // Below the horizon at night, above it by day, highest at noon.
        assert!(sun(3.0).y < 0.0 && sun(23.5).y < 0.0);
        assert!(sun(7.0).y > 0.0 && sun(19.5).y > 0.0);
        assert!(elevation(sun(13.0)) > 60.0 && elevation(sun(13.0)) < 63.0);
        assert!(sun(13.0).y > sun(10.0).y && sun(13.0).y > sun(16.0).y);
        // East in the morning, south at noon, west in the evening.
        assert!(sun(8.0).x > 0.5 && sun(18.5).x < -0.5);
        assert!(sun(13.0).z > 0.4 && sun(13.0).x.abs() < 1e-3);
        // At five in the afternoon, as the game always had it: from the
        // west, some thirty degrees up.
        let five = sun(17.0);
        assert!(
            (25.0..40.0).contains(&elevation(five)),
            "{}",
            elevation(five)
        );
        assert!(five.x < 0.0);
        // Rising and setting near six and eight.
        assert!(sun(5.5).y < 0.0 && sun(6.2).y > 0.0);
        assert!(sun(20.0).y > 0.0 && sun(20.6).y < 0.0);
    }

    #[test]
    fn the_full_moon_is_up_when_the_sun_is_down() {
        for hour in [22.0, 0.0, 1.0, 3.0] {
            assert!(moon(hour).y > 0.0, "{hour}");
            assert!(sun(hour).y < 0.0, "{hour}");
        }
        assert!(moon(13.0).y < 0.0);
    }

    #[test]
    fn the_light_is_the_sun_by_day_and_the_moon_by_night() {
        let noon = Daylight::at(13.0);
        assert_eq!(noon.light, sun(13.0));
        assert!(noon.illuminance > 11_500.0 && noon.night == 0.0);
        assert!(noon.stars == 0.0 && noon.moon_shown == 0.0);
        // The game's late afternoon: the light it always had, or nearly.
        let five = Daylight::at(17.0);
        assert!((9_500.0..12_500.0).contains(&five.illuminance));
        let midnight = Daylight::at(0.5);
        assert_eq!(midnight.light, moon(0.5));
        assert!((1000.0..2000.0).contains(&midnight.illuminance));
        assert!(midnight.night == 1.0 && midnight.stars == 1.0);
        assert!(midnight.moon_shown > 0.9);
        // The camera opens in the dark.
        assert!(midnight.exposure() < noon.exposure());
    }

    #[test]
    fn the_sky_is_blue_by_day_glows_at_sunset_and_is_dark_at_night() {
        let up = Vec3::Y;
        let blue = Daylight::at(13.0).sky(up);
        assert!(blue[2] > blue[0] && blue[2] > 0.5);
        // At sunset, towards the sun low down: orange; the other way: not.
        let dusk = Daylight::at(20.2);
        let towards_sun = Vec3::new(dusk.sun.x, 0.05, dusk.sun.z).normalize();
        let away = Vec3::new(-dusk.sun.x, 0.05, -dusk.sun.z).normalize();
        let (glow, other) = (dusk.sky(towards_sun), dusk.sky(away));
        assert!(glow[0] > glow[2] && glow[0] > other[0]);
        // Night: dark, and darker overhead than at the horizon.
        let night = Daylight::at(1.0);
        let (over, low) = (night.sky(up), night.sky(Vec3::new(1.0, 0.02, 0.0)));
        assert!(over.iter().take(3).all(|c| *c < 0.05));
        assert!(over[2] <= low[2] + 1e-6);
    }

    #[test]
    fn the_dome_has_its_stars_and_its_colours() {
        let (mesh, dome) = dome(&Daylight::at(17.0));
        let corners = mesh.count_vertices();
        assert_eq!(dome.towards.len(), corners);
        assert_eq!(dome.star.iter().filter(|s| **s).count(), 3 * STARS as usize);
        assert!(corners > 3 * 2 * 54 * 28);
    }

    #[test]
    fn tables_mix_between_their_keys() {
        let keys = [(0.0, 10.0), (10.0, 20.0)];
        assert_eq!(amount(keys, -5.0), 10.0);
        assert_eq!(amount(keys, 15.0), 20.0);
        assert!((amount(keys, 5.0) - 15.0).abs() < 1e-4);
    }
}
