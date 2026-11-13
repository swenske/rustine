//! Riding a route: a real road, with its relief and its landscape
//! (`rustine_world`), drawn the way the rest of the game is: flat faces,
//! one colour each, a handful of meshes.
//!
//! Routes are files in the `routes` directory next to the game's
//! configuration; `--route FILE` rides one straight away.

use std::path::PathBuf;
use std::sync::Arc;

use bevy::light::NotShadowCaster;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use rustine_world::Route;

pub use rustine_game::route::*;

use crate::geometry::{BevyMesh, FlatMesh, rgb};
use crate::scene::RiderMaterial;
use crate::{Args, Screen};

/// The haze over a route (`ROAD_HAZE_M`), as Bevy's fog has it.
pub(crate) const ROAD_HAZE: FogFalloff = FogFalloff::Linear {
    start: ROAD_HAZE_M.0,
    end: ROAD_HAZE_M.1,
};

/// The routes there are to ride, and the one being ridden.
#[derive(Resource, Default)]
pub struct Course {
    pub found: Vec<Found>,
    /// The file to ride next: set by the menu, read when the ride starts.
    pub chosen: Option<PathBuf>,
    /// The route under the wheels; none on the velodrome.
    pub route: Option<Arc<Route>>,
    /// The place just entered, and for how many seconds more it is
    /// announced.
    pub entered: Option<(String, f32)>,
    /// The server's routes being fetched: how many are done, of how many.
    pub fetching: Option<(usize, usize)>,
}

/// What a route's world is made of, to take it away after the ride.
#[derive(Component)]
struct RouteWorld;

/// The sky over a route: it stays around the rider.
#[derive(Component)]
struct Sky;

/// The velodrome and its surroundings: hidden while a route is ridden.
#[derive(Component, Clone, Copy)]
pub struct VelodromeWorld;

pub struct RoutePlugin;

impl Plugin for RoutePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Course>()
            .add_systems(Startup, find_routes)
            .add_systems(OnEnter(Screen::Ride), enter)
            .add_systems(OnExit(Screen::Ride), leave)
            .add_systems(Update, (announce, carry_sky).after(crate::ride::advance));
    }
}

/// Shows the directory route files go in, making it first if need be.
pub fn show_routes_dir() {
    if let Some(dir) = routes_dir() {
        let _ = std::fs::create_dir_all(&dir);
        crate::logfile::show(&dir);
    }
}

/// Lists the routes of the routes directory, and takes the one the
/// command line names.
pub fn find_routes(args: Res<Args>, mut course: ResMut<Course>) {
    if let Some(dir) = routes_dir() {
        course.found.extend(find(&dir));
    }
    course.chosen = args
        .route
        .as_deref()
        .map(|asked| named(asked, &course.found));
}

#[allow(clippy::too_many_arguments)]
pub fn enter(
    mut commands: Commands,
    clock: Res<crate::daylight::Clock>,
    mut course: ResMut<Course>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    material: Res<RiderMaterial>,
    ray_tracing: Res<crate::raytracing::RayTracing>,
    mut velodrome: Query<&mut Visibility, With<VelodromeWorld>>,
    mut haze: Query<&mut DistanceFog>,
) {
    let Some(path) = course.chosen.take() else {
        return;
    };
    let route = match read(&path) {
        Ok(route) => Arc::new(route),
        Err(e) => {
            // The velodrome is still there to ride.
            warn!("route {}: {e}", path.display());
            return;
        }
    };
    let started = std::time::Instant::now();
    let mat = MeshMaterial3d(material.0.clone());
    let houses = buildings(&route);
    // Behind a window in five a lamp is lit from the evening, behind one
    // more in three at night: which, by where it is.
    let behind = |corner: Vec3| {
        chance(
            (corner.x * 7.0) as i32 as u32,
            (corner.z * 7.0 + corner.y * 31.0) as i32 as u32,
        )
    };
    let lit = houses.faces_of(rgb(GLASS), |corner| behind(corner) < 0.2);
    let late = houses.faces_of(rgb(GLASS), |corner| (0.2..0.55).contains(&behind(corner)));
    let (lamp_posts, lamp_heads, lamp_lights) = street_lamps(&route);
    // Where their light falls, at night (`night.rs`).
    let mut window_lights = Vec::new();
    for (windows, from) in [
        (&lit, crate::daylight::EVENING),
        (&late, crate::daylight::LATE),
    ] {
        window_lights.extend(lights_of(windows).into_iter().map(|at| (at, from)));
    }
    commands.insert_resource(crate::night::Nightscape(rustine_game::night::Nightscape {
        lamps: lamp_lights,
        windows: window_lights,
    }));
    let parts = [
        // Rays want the whole country in small triangles.
        ("ground", terrain(&route, !ray_tracing.on())),
        ("road", road(&route)),
        ("ways", ways(&route)),
        ("buildings", houses),
        ("trees", trees(&route)),
        ("landmarks", landmarks(&route)),
        ("lamps", lamp_posts),
        ("life", crate::life::still(&route)),
    ];
    // All of it in one mesh for each square of ground: one thing to draw,
    // or to leave out, for each square.
    let (mut whole, mut shares) = (FlatMesh::new(), Vec::new());
    for (name, part) in parts {
        shares.push(format!("{name} {}", part.triangle_count()));
        whole.append(part);
    }
    let (triangles, mut pieces) = (whole.triangle_count(), 0);
    for tile in whole.tiles(TILE_M) {
        pieces += 1;
        let (mesh, around) = tile.build_still();
        commands.spawn((RouteWorld, Mesh3d(meshes.add(mesh)), mat.clone(), around));
    }
    // The lit windows and the street lamps glow by themselves, warm, and
    // cast nothing; they light up as it gets dark (`daylight.rs`).
    let lamp = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.78, 0.45),
        emissive: LinearRgba::new(1.7, 1.0, 0.38, 1.0),
        ..default()
    });
    for (lights, from) in [
        (lit, crate::daylight::EVENING),
        (late, crate::daylight::LATE),
        (lamp_heads, crate::daylight::EVENING),
    ] {
        for tile in lights.tiles(TILE_M) {
            let (mesh, around) = tile.build_still();
            commands.spawn((
                RouteWorld,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(lamp.clone()),
                around,
                NotShadowCaster,
                crate::daylight::Lamp(from),
                Visibility::Hidden,
            ));
        }
    }
    // The sky has its own colours, the hour's (`daylight.rs`), whatever
    // the sun and the haze do; the clouds are of this world, and fade with
    // distance like the rest.
    crate::daylight::spawn_sky(
        &mut commands,
        &mut meshes,
        &mut materials,
        clock.hour,
        (RouteWorld, Sky),
    );
    // Brighter than a palette goes, and no shadow of theirs falls: their
    // colours are in their corners, never in the palette the world's
    // faces point at, which a painted mesh has no place in. Lit as the
    // world is, without rays; where rays are traced, painted from the
    // hour as the sky is (`daylight::PaintedClouds`), and still fading
    // into the haze.
    let rays = ray_tracing.on();
    let cloud = MeshMaterial3d(materials.add(if rays {
        StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
            ..default()
        }
    } else {
        StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.92,
            reflectance: 0.2,
            ..default()
        }
    }));
    let painted = |mesh: &Mesh| rays.then(|| crate::daylight::PaintedClouds::of(mesh));
    let mesh = clouds(&route).build_painted();
    let paint = painted(&mesh);
    let mut sky_clouds = commands.spawn((
        RouteWorld,
        Mesh3d(meshes.add(mesh)),
        cloud.clone(),
        NotShadowCaster,
    ));
    if let Some(paint) = paint {
        sky_clouds.insert(paint);
    }
    // More of them as the weather turns, and a grey sheet when overcast.
    for (layer, from) in [(Layer::More, 0.3), (Layer::Sheet, 0.7)] {
        let mesh = more_clouds(&route, layer).build_painted();
        let paint = painted(&mesh);
        let mut more = commands.spawn((
            RouteWorld,
            Mesh3d(meshes.add(mesh)),
            cloud.clone(),
            NotShadowCaster,
            crate::weather::CloudLayer(from),
            Visibility::Hidden,
        ));
        if let Some(paint) = paint {
            more.insert(paint);
        }
    }
    info!(
        "route {}: {:.1} km, {} triangles ({}) in {} pieces, built in {} ms",
        route.name,
        route.length / 1000.0,
        triangles,
        shares.join(", "),
        pieces,
        started.elapsed().as_millis()
    );
    for mut visibility in &mut velodrome {
        *visibility = Visibility::Hidden;
    }
    for mut fog in &mut haze {
        fog.falloff = ROAD_HAZE;
    }
    course.route = Some(route);
}

fn leave(
    mut commands: Commands,
    mut course: ResMut<Course>,
    world: Query<Entity, With<RouteWorld>>,
    mut velodrome: Query<&mut Visibility, With<VelodromeWorld>>,
    mut haze: Query<&mut DistanceFog>,
) {
    commands.remove_resource::<crate::night::Nightscape>();
    for entity in &world {
        commands.entity(entity).despawn();
    }
    for mut visibility in &mut velodrome {
        *visibility = Visibility::Inherited;
    }
    for mut fog in &mut haze {
        fog.falloff = crate::scene::HAZE;
    }
    course.route = None;
    course.entered = None;
}

/// Keeps the sky around the rider: its horizon is always as far.
fn carry_sky(pose: Res<crate::ride::RiderPose>, mut sky: Query<&mut Transform, With<Sky>>) {
    for mut transform in &mut sky {
        transform.translation = pose.position.with_y(0.0);
    }
}

/// Says the name of a place as the rider passes its sign.
fn announce(
    time: Res<Time>,
    session: Res<crate::ride::RideSession>,
    mut course: ResMut<Course>,
    mut before: Local<f64>,
) {
    let now = session.road_m();
    let from = std::mem::replace(&mut *before, now);
    let Some(route) = course.route.clone() else {
        return;
    };
    if let Some(name) = route.sign_between(from, now).filter(|_| now > from) {
        course.entered = Some((name.to_string(), 7.0));
    } else if let Some((_, left)) = &mut course.entered {
        *left -= time.delta_secs();
        if *left <= 0.0 {
            course.entered = None;
        }
    }
}
