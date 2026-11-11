//! The world, its light and the camera.
//!
//! Art direction: low-poly and flat-shaded, a warm late-afternoon sun with
//! soft shadows, a warm haze in the distance, and a high three-quarter
//! camera with a shallow depth of field that makes the scene look like a
//! model.

use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::{
    AmbientLight, CascadeShadowConfigBuilder, DirectionalLightShadowMap, ShadowFilteringMethod,
};
use bevy::pbr::{DistanceFog, FogFalloff, ScreenSpaceAmbientOcclusion};
use bevy::post_process::bloom::Bloom;
use bevy::post_process::dof::{DepthOfField, DepthOfFieldMode};
use bevy::prelude::*;
use bevy::render::camera::{MipBias, TemporalJitter};
use bevy::render::view::Msaa;

use crate::config::Config;
use crate::ride::{LocalRider, RiderPose};
use crate::rider::{Colors, RiderMeshes};
use crate::route::{Course, VelodromeWorld};
use crate::{Args, Screen, environment, rider, velodrome};

/// Sky and haze colour.
const SKY: u32 = 0xf2dcb3;
/// Further than this from where it should be, the camera jumps there
/// instead of gliding (metres).
const CUT: f32 = 400.0;
/// The same on a road, where the camera is never far behind its rider.
const ROAD_CUT: f32 = 40.0;
/// The haze around the velodrome.
pub const HAZE: FogFalloff = FogFalloff::Linear {
    start: 140.0,
    end: 900.0,
};

#[derive(Component)]
pub struct MainCamera;

/// The one material everything is drawn with, for the riders that come
/// later.
#[derive(Resource)]
pub struct RiderMaterial(pub Handle<StandardMaterial>);

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        let [_, r, g, b] = SKY.to_be_bytes();
        app.insert_resource(ClearColor(Color::srgb_u8(r, g, b)))
            // Sharper shadows than the engine's own: they are a good part
            // of what a low sun draws.
            .insert_resource(DirectionalLightShadowMap { size: 4096 })
            .add_systems(Startup, (spawn_world, spawn_camera))
            .add_systems(Update, (apply_quality, dress_rider))
            .add_systems(PostUpdate, follow.before(TransformSystems::Propagate));
    }
}

pub fn spawn_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    config: Res<Config>,
) {
    // One material for everything: the colour lives in the vertices.
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.92,
        reflectance: 0.2,
        ..default()
    });
    let mat = MeshMaterial3d(material.clone());
    commands.insert_resource(RiderMaterial(material.clone()));

    for mesh in [
        velodrome::track_mesh(&velodrome::Palette::default()),
        velodrome::stand_mesh(),
        environment::ground_mesh(),
        environment::trees_mesh(),
        crate::life::velodrome_still(),
    ] {
        commands.spawn((
            VelodromeWorld,
            Mesh3d(meshes.add(mesh.build())),
            mat.clone(),
            Visibility::default(),
        ));
    }
    let look = config.appearance.unwrap_or_default();
    let own = rider::spawn(&mut commands, &mut meshes, &material, &Colors::from(&look));
    commands.entity(own).insert(LocalRider);

    // Low, warm sun from the south-west.
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.9, 0.76),
            illuminance: 11_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(-120.0, 90.0, 100.0).looking_at(Vec3::ZERO, Vec3::Y),
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            first_cascade_far_bound: 30.0,
            maximum_distance: 260.0,
            ..default()
        }
        .build(),
    ));
}

fn spawn_camera(mut commands: Commands) {
    let [_, r, g, b] = SKY.to_be_bytes();
    let haze = Color::srgb_u8(r, g, b);
    commands.spawn((
        MainCamera,
        Camera3d::default(),
        // A route shows kilometres of country.
        Projection::Perspective(PerspectiveProjection {
            far: 6000.0,
            ..default()
        }),
        Tonemapping::TonyMcMapface,
        Bloom::NATURAL,
        AmbientLight {
            color: Color::srgb(0.75, 0.82, 1.0),
            brightness: 900.0,
            ..default()
        },
        DistanceFog {
            color: haze,
            directional_light_color: Color::srgba(1.0, 0.85, 0.6, 0.35),
            directional_light_exponent: 20.0,
            falloff: HAZE,
        },
        Transform::from_xyz(80.0, 40.0, 80.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// Full graphics add temporal anti-aliasing, ambient occlusion and depth
/// of field; the lighter mode (`--low`, or the setting in the menus) does
/// without them. Applied at start and whenever the setting changes.
fn apply_quality(
    mut commands: Commands,
    args: Res<Args>,
    config: Res<Config>,
    camera: Query<Entity, With<MainCamera>>,
    mut applied: Local<Option<bool>>,
) {
    let low = args.low || config.low_graphics;
    if *applied == Some(low) {
        return;
    }
    let Ok(camera) = camera.single() else {
        return;
    };
    *applied = Some(low);
    let mut camera = commands.entity(camera);
    if low {
        // The effects and what they brought along (jitter, prepasses),
        // named one by one: removing "with requires" would also take the
        // camera's link to the render world.
        camera
            .remove::<(
                TemporalAntiAliasing,
                TemporalJitter,
                MipBias,
                ScreenSpaceAmbientOcclusion,
                DepthOfField,
                DepthPrepass,
                NormalPrepass,
                MotionVectorPrepass,
            )>()
            .insert((Msaa::Sample4, ShadowFilteringMethod::Gaussian));
    } else {
        camera.insert((
            Msaa::Off,
            TemporalAntiAliasing::default(),
            ScreenSpaceAmbientOcclusion::default(),
            // Shadows softened over the frames the anti-aliasing blends.
            ShadowFilteringMethod::Temporal,
            // What is out of focus spreads into discs, as through a lens:
            // lamps and bright spots far away become points of light.
            DepthOfField {
                mode: DepthOfFieldMode::Bokeh,
                focal_distance: 14.0,
                aperture_f_stops: 1.0 / 2.0,
                ..default()
            },
        ));
    }
}

/// Gives the player's rider the colours of the configuration, whenever
/// they change: at login, and at each choice in the Vestiaire.
fn dress_rider(
    config: Res<Config>,
    mut meshes: ResMut<Assets<Mesh>>,
    rider: Query<&RiderMeshes, With<LocalRider>>,
    mut dressed: Local<Option<rustine_net::appearance::Appearance>>,
) {
    let look = config.appearance.unwrap_or_default();
    if *dressed == Some(look) {
        return;
    }
    if let Ok(own) = rider.single() {
        rider::recolor(&mut meshes, own, &Colors::from(&look));
        *dressed = Some(look);
    }
}

/// Chase camera during a ride, a turn around the rider in the Vestiaire,
/// slow orbit over the menus.
fn follow(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    pose: Res<RiderPose>,
    course: Res<Course>,
    args: Res<Args>,
    mut camera: Query<(&mut Transform, Option<&mut DepthOfField>), With<MainCamera>>,
) {
    let Ok((mut t, dof)) = camera.single_mut() else {
        return;
    };
    let dt = time.delta_secs().min(0.1);
    if *screen.get() == Screen::Locker {
        // Close, level with the rider and turning around it. The card
        // covers the left of the screen: the camera looks a little to the
        // rider's left, so that the rider stands on the right. No gliding:
        // the rider is moving, and must stay in frame.
        let a = time.elapsed_secs() * 0.35;
        let target = pose.position + Vec3::Y * 0.9;
        let around = pose.forward * a.cos() + pose.outward * a.sin();
        let eye = target + around * 3.6 + Vec3::Y * 0.5;
        let right = (target - eye).cross(Vec3::Y).normalize_or(Vec3::X);
        t.translation = eye;
        t.look_at(target - right * 0.9, Vec3::Y);
        if let Some(mut dof) = dof {
            dof.focal_distance = eye.distance(target);
            dof.aperture_f_stops = 2.0;
        }
        return;
    }
    let on_road = *screen.get() == Screen::Ride && course.route.is_some();
    let (target, wanted) = if on_road && args.high {
        // From high above and behind: the country the road crosses.
        let target = pose.position + pose.forward * 260.0;
        let wanted = pose.position - pose.forward * 260.0 + Vec3::Y * 210.0 + pose.outward * 60.0;
        (target, wanted)
    } else if on_road {
        // On a road: over it, behind the rider, looking up the road and at
        // the country ahead (see `RiderPose::chase`).
        let behind = pose.position - pose.forward * 8.5 + Vec3::Y * 4.4;
        let (eye, look) = pose
            .chase
            .unwrap_or((behind, pose.position + pose.forward * 7.0));
        (look, eye)
    } else if *screen.get() == Screen::Ride {
        let target = pose.position + Vec3::Y * 1.0;
        let wanted = target - pose.forward * 9.5 + Vec3::Y * 6.5 + pose.outward * 4.0;
        (target, wanted)
    } else {
        let a = time.elapsed_secs() * 0.04;
        let target = Vec3::new(0.0, 2.0, 0.0);
        (target, Vec3::new(a.cos() * 95.0, 42.0, a.sin() * 70.0))
    };
    // Glide towards the wanted spot rather than snapping to it; but a ride
    // that starts kilometres from where the menus looked is a cut, not a
    // flight through the houses, and on a road there is always something
    // to fly through.
    let cut = if on_road && !args.high { ROAD_CUT } else { CUT };
    let k = if t.translation.distance(wanted) > cut {
        1.0
    } else {
        1.0 - (-3.0 * dt).exp()
    };
    t.translation = t.translation.lerp(wanted, k);
    t.look_at(target, Vec3::Y);
    if let Some(mut dof) = dof {
        dof.focal_distance = t.translation.distance(target);
        // A road is looked at far ahead: the country stays readable, and
        // only softens a little with distance; what passes close to the
        // camera is blurred.
        dof.aperture_f_stops = if on_road {
            1.1
        } else if *screen.get() == Screen::Ride {
            0.6
        } else {
            1.2
        };
    }
}
