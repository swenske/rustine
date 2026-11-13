//! The world, its light and the camera.
//!
//! Art direction: low-poly and flat-shaded, a warm late-afternoon sun with
//! soft shadows, a warm haze in the distance, and a high three-quarter
//! camera with a shallow depth of field that makes the scene look like a
//! model.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::anti_alias::fxaa::Fxaa;
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::camera::CameraMainTextureUsages;
use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::{
    AmbientLight, CascadeShadowConfigBuilder, DirectionalLightShadowMap, FogVolume,
    ShadowFilteringMethod, SunDisk, VolumetricFog, VolumetricLight,
};
use bevy::pbr::{DistanceFog, FogFalloff, ScreenSpaceAmbientOcclusion};
use bevy::post_process::bloom::Bloom;
use bevy::post_process::dof::{DepthOfField, DepthOfFieldMode};
use bevy::prelude::*;
use bevy::render::camera::{MipBias, TemporalJitter};
use bevy::render::render_resource::TextureUsages;
use bevy::render::view::Msaa;
use bevy::solari::prelude::SolariLighting;

use crate::config::{AntiAliasing, Config, DlssMode, Video};
use crate::dlss::DlssSupport;
use crate::geometry::BevyMesh;
use crate::raytracing::{Palette, RayTracing, SkyLight};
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
/// How wide the sun is to the rays that are traced, radians: a fifth of
/// the real one (see where the sun is made).
const SUN_RAD: f32 = 0.002;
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
            .init_resource::<Cut>()
            .add_systems(Startup, (spawn_world, spawn_camera))
            .add_systems(Update, (apply_quality, dress_rider))
            .add_systems(
                PostUpdate,
                (follow, carry_haze)
                    .chain()
                    .before(TransformSystems::Propagate),
            );
    }
}

pub fn spawn_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    config: Res<Config>,
    palette: Res<Palette>,
    ray_tracing: Res<RayTracing>,
) {
    // One material for everything: the colour lives in the vertices, or,
    // when rays are traced, in the palette each face has its place in.
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: palette.0.clone(),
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
    let mut sun = commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.9, 0.76),
            illuminance: 11_000.0,
            // Rays find what is in the shade by themselves: whether the
            // sun still has shadow maps is `apply_quality`'s to say.
            shadow_maps_enabled: !ray_tracing.on(),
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
        // Its light shows in the haze, for a camera that looks for it.
        VolumetricLight,
    ));
    if ray_tracing.on() {
        // Rays know how wide the sun is, and draw the half-light around
        // every shadow that its real width makes. This world is made of
        // flat faces, and its shadows are shapes with edges, which is
        // what the shadow maps draw; and what cleans the rays' grain
        // spreads a wide half-light wider still, until no shadow has an
        // edge left. A sun a fifth as wide gives the edges back.
        sun.insert(SunDisk {
            angular_size: SUN_RAD,
            ..SunDisk::EARTH
        });
    }
    // The haze the sun draws its shafts in: thin, warm, and only around
    // the camera, which it follows: in open country, a whole horizon of
    // lit haze would wash the distance out.
    commands.spawn((
        Haze,
        FogVolume {
            fog_color: Color::srgb(1.0, 0.93, 0.8),
            // None until there are trees around: see `carry_haze`.
            density_factor: 0.0,
            absorption: 0.0,
            scattering: 1.0,
            scattering_asymmetry: 0.35,
            light_intensity: 9.0,
            ..default()
        },
        Transform::from_scale(HAZE_BOX),
    ));
}

/// The air the sun's shafts show in.
#[derive(Component)]
struct Haze;

/// How much of it there is around the camera: its sides, metres.
const HAZE_BOX: Vec3 = Vec3::new(260.0, 70.0, 260.0);

/// How thick the haze is under the trees. Thin enough to hide nothing;
/// what the sun lights of it is made much brighter than it would be, or
/// its shafts would not show.
const HAZE_DENSITY: f32 = 0.002;

/// The side of the squares trees are counted in, metres.
const CANOPY_SQUARE_M: f32 = 16.0;

/// Where the trees of a route are: how many in each square of the ground.
#[derive(Default)]
struct Canopy {
    /// Which route this is the canopy of.
    of: usize,
    squares: HashMap<(i32, i32), u16>,
}

impl Canopy {
    fn of(route: &Arc<rustine_world::Route>) -> Self {
        let mut squares: HashMap<(i32, i32), u16> = HashMap::new();
        for tree in &route.trees {
            // A hedge is no wood.
            if tree.3 != rustine_world::Tree::HEDGE {
                *squares.entry(Self::square(tree.0, tree.1)).or_default() += 1;
            }
        }
        Self {
            of: Arc::as_ptr(route) as usize,
            squares,
        }
    }

    fn square(x: f32, z: f32) -> (i32, i32) {
        (
            (x / CANOPY_SQUARE_M).floor() as i32,
            (z / CANOPY_SQUARE_M).floor() as i32,
        )
    }

    /// The trees within some fifty metres of a place, to the left and to
    /// the right of somebody who looks `forward` there.
    fn sides(&self, at: Vec3, forward: Vec3) -> (u32, u32) {
        let (mut left, mut right) = (0u32, 0u32);
        let (i0, j0) = Self::square(at.x, at.z);
        for i in -3..=3 {
            for j in -3..=3 {
                let Some(trees) = self.squares.get(&(i0 + i, j0 + j)) else {
                    continue;
                };
                // The middle of the square, from where one stands.
                let x = (i0 + i) as f32 * CANOPY_SQUARE_M + CANOPY_SQUARE_M / 2.0 - at.x;
                let z = (j0 + j) as f32 * CANOPY_SQUARE_M + CANOPY_SQUARE_M / 2.0 - at.z;
                if forward.x * z - forward.z * x > 0.0 {
                    right += u32::from(*trees);
                } else {
                    left += u32::from(*trees);
                }
            }
        }
        (left, right)
    }

    /// How much of a wood a place is, from 0 to 1: a wood has trees on
    /// both sides; its edge, and a road along a row of them, on one.
    fn wooded(&self, at: Vec3, forward: Vec3) -> f32 {
        let (left, right) = self.sides(at, forward);
        ((left.min(right) as f32 - EDGE_TREES) / (WOOD_TREES - EDGE_TREES)).clamp(0.0, 1.0)
    }
}

/// The trees on the side that has the fewer, within reach: as many as
/// the first make the edge of a wood (measured: 9 along one, 3 in a
/// village), as many as the second a wood (20 on a forest road).
const EDGE_TREES: f32 = 12.0;
const WOOD_TREES: f32 = 20.0;

/// Keeps the haze around the camera, and only in the woods, where there
/// are trees for the sun to shine through: in open country a horizon of
/// lit haze would wash the distance out.
fn carry_haze(
    time: Res<Time>,
    course: Res<Course>,
    pose: Res<RiderPose>,
    camera: Query<&Transform, (With<MainCamera>, Without<Haze>)>,
    mut haze: Query<(&mut Transform, &mut FogVolume), With<Haze>>,
    mut canopy: Local<Canopy>,
) {
    let (Ok(camera), Ok((mut around, mut fog))) = (camera.single(), haze.single_mut()) else {
        return;
    };
    // From under the ground the camera is over to over the trees.
    around.translation = camera.translation + Vec3::Y * (HAZE_BOX.y / 2.0 - 15.0);
    let trees = course.route.as_ref().map_or(0.0, |route| {
        if canopy.of != Arc::as_ptr(route) as usize {
            *canopy = Canopy::of(route);
        }
        canopy.wooded(pose.position, pose.forward)
    });
    let wanted = HAZE_DENSITY * trees;
    // The air thickens and clears over a few seconds, not at a tree.
    let k = 1.0 - (-0.6 * time.delta_secs().min(0.1)).exp();
    let density = fog.density_factor + (wanted - fog.density_factor) * k;
    if (density - fog.density_factor).abs() > 1e-6 {
        fog.density_factor = density;
    }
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

/// What the picture is made with, once the lighter mode (`--low`, or the
/// setting) has had its say: it is the picture with nothing added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    /// The light comes from rays (`raytracing.rs`).
    pub traced: bool,
    /// DLSS Super Resolution makes the picture, in this mode: it is then
    /// what smooths the edges.
    pub dlss: Option<DlssMode>,
    /// And DLSS Ray Reconstruction cleans what the rays find.
    pub dlss_rays: bool,
    pub anti_aliasing: AntiAliasing,
    pub bloom: bool,
    pub sharpening: bool,
    pub bokeh: bool,
    pub ambient_occlusion: bool,
    pub light_shafts: bool,
    pub fine_shadows: bool,
}

impl Picture {
    pub fn of(low: bool, video: &Video, traced: bool, support: DlssSupport) -> Self {
        // DLSS where a build and a card have it, and it is asked for.
        let dlss = Some(video.dlss).filter(|mode| support.upscaling && *mode != DlssMode::Off);
        // With it, nothing else is to smooth the edges.
        let smoothing = match dlss {
            Some(_) => AntiAliasing::None,
            None => video.anti_aliasing,
        };
        if traced {
            // Rays take the place of the shadow maps and of what fakes
            // what rays find (the darkened creases). The shafts stay:
            // the haze they are drawn in is no surface for rays, and the
            // sun keeps a shadow map for them alone. The renderer rays
            // need knows one sample a pixel, which leaves out MSAA and
            // the light mode.
            return Self {
                traced,
                dlss,
                dlss_rays: dlss.is_some() && support.rays && video.dlss_ray_reconstruction,
                anti_aliasing: match smoothing {
                    AntiAliasing::Multisample => AntiAliasing::Temporal,
                    other => other,
                },
                bloom: video.bloom,
                sharpening: video.sharpening,
                bokeh: video.bokeh,
                ambient_occlusion: false,
                light_shafts: video.light_shafts,
                fine_shadows: false,
            };
        }
        if low {
            return Self {
                traced,
                dlss: None,
                dlss_rays: false,
                anti_aliasing: AntiAliasing::Multisample,
                bloom: video.bloom,
                sharpening: false,
                bokeh: false,
                ambient_occlusion: false,
                light_shafts: false,
                fine_shadows: false,
            };
        }
        Self {
            traced,
            dlss,
            dlss_rays: false,
            anti_aliasing: smoothing,
            bloom: video.bloom,
            sharpening: video.sharpening,
            bokeh: video.bokeh,
            // The darkened corners are worked out from a depth that has
            // one sample a pixel.
            ambient_occlusion: video.ambient_occlusion && smoothing != AntiAliasing::Multisample,
            light_shafts: video.light_shafts,
            fine_shadows: video.fine_shadows,
        }
    }
}

/// Makes the picture with what the video settings ask for. Applied at
/// start and whenever a setting changes.
fn apply_quality(
    mut commands: Commands,
    args: Res<Args>,
    config: Res<Config>,
    camera: Query<Entity, With<MainCamera>>,
    mut shadows: ResMut<DirectionalLightShadowMap>,
    mut sun: Query<&mut DirectionalLight>,
    ray_tracing: Res<RayTracing>,
    sky_light: Option<Res<SkyLight>>,
    dlss: Res<DlssSupport>,
    mut applied: Local<Option<Picture>>,
) {
    let picture = Picture::of(
        args.low || config.low_graphics,
        &args.video(&config.video),
        ray_tracing.on(),
        *dlss,
    );
    if *applied == Some(picture) {
        return;
    }
    let Ok(camera) = camera.single() else {
        return;
    };
    *applied = Some(picture);
    // Shadows are a good part of what a low sun draws.
    let size = if picture.fine_shadows { 4096 } else { 2048 };
    if shadows.size != size {
        shadows.size = size;
    }
    // Where rays are traced, the sun's shadow maps are for the shafts
    // alone: nothing else reads them.
    let maps = !picture.traced || picture.light_shafts;
    for mut sun in &mut sun {
        if sun.shadow_maps_enabled != maps {
            sun.shadow_maps_enabled = maps;
        }
    }
    let mut camera = commands.entity(camera);
    let temporal = picture.anti_aliasing == AntiAliasing::Temporal;
    // DLSS works over the frames too, with the same jitter and prepasses.
    let dlss = picture.dlss.is_some();
    let over_frames = temporal || dlss;
    // First what goes, with what it had brought along (jitter,
    // prepasses), named one by one: removing "with requires" would also
    // take the camera's link to the render world. What stays, or comes,
    // brings its own back.
    // (Rays need the prepasses whatever else does.)
    if !temporal {
        camera.remove::<TemporalAntiAliasing>();
    }
    if !over_frames {
        camera.remove::<(TemporalJitter, MipBias)>();
    }
    if !over_frames && !picture.traced {
        camera.remove::<MotionVectorPrepass>();
    }
    if picture.anti_aliasing != AntiAliasing::Fxaa {
        camera.remove::<Fxaa>();
    }
    if !picture.ambient_occlusion {
        camera.remove::<(ScreenSpaceAmbientOcclusion, NormalPrepass)>();
    }
    if !over_frames && !picture.ambient_occlusion && !picture.traced {
        camera.remove::<DepthPrepass>();
    }
    if !picture.bokeh {
        camera.remove::<DepthOfField>();
    }
    if !picture.light_shafts {
        camera.remove::<VolumetricFog>();
    }
    if !picture.bloom {
        camera.remove::<Bloom>();
    }
    if !picture.sharpening {
        camera.remove::<ContrastAdaptiveSharpening>();
    }
    // Then what the picture is made with.
    match picture.anti_aliasing {
        AntiAliasing::Temporal => {
            camera.insert((
                Msaa::Off,
                TemporalAntiAliasing::default(),
                // Shadows softened over the frames the anti-aliasing
                // blends.
                ShadowFilteringMethod::Temporal,
            ));
        }
        AntiAliasing::Fxaa => {
            camera.insert((Msaa::Off, Fxaa::default(), ShadowFilteringMethod::Gaussian));
        }
        AntiAliasing::Multisample => {
            camera.insert((Msaa::Sample4, ShadowFilteringMethod::Gaussian));
        }
        AntiAliasing::None => {
            // Shadows softened over the frames where DLSS blends them.
            let shadows = if dlss {
                ShadowFilteringMethod::Temporal
            } else {
                ShadowFilteringMethod::Gaussian
            };
            camera.insert((Msaa::Off, shadows));
        }
    }
    crate::dlss::apply(
        &mut camera,
        picture.dlss.filter(|_| !picture.dlss_rays),
        picture.dlss.filter(|_| picture.dlss_rays),
    );
    if picture.ambient_occlusion {
        camera.insert(ScreenSpaceAmbientOcclusion::default());
    }
    if picture.bokeh {
        // What is out of focus softens, as through a lens: the rider is
        // sharp, the country beyond a little soft, what passes close to
        // the camera blurred (`follow`). A plain blur: the engine's discs
        // left hard edges around the rider, and smudges. Never wider than
        // a hundredth of the picture.
        camera.insert(DepthOfField {
            mode: DepthOfFieldMode::Gaussian,
            focal_distance: 14.0,
            aperture_f_stops: 1.4,
            max_circle_of_confusion_diameter: 12.0,
            ..default()
        });
    }
    if picture.light_shafts {
        // The sun's light shows in the haze: shafts between the trees.
        // Fewer steps than the engine's own, spread over the frames.
        camera.insert(VolumetricFog {
            ambient_intensity: 0.0,
            step_count: 40,
            jitter: 0.6,
            ..default()
        });
    }
    if picture.bloom {
        camera.insert(Bloom::NATURAL);
    }
    if picture.sharpening {
        camera.insert(ContrastAdaptiveSharpening::default());
    }
    if picture.traced {
        // The light of the picture, from rays; they write it themselves,
        // which the picture has to allow.
        camera.insert((
            SolariLighting {
                // What a ray found is used again by the pixels around
                // and by the next frames: much less grain, for a few
                // more rays. Not where DLSS cleans it, which copes with
                // the grain as it comes.
                restir: !picture.dlss_rays,
                ..default()
            },
            CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
        ));
        if let Some(sky) = sky_light {
            camera.insert(sky.0.clone());
        }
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

/// Whether the camera jumped in this frame instead of gliding: the
/// frames before show somewhere else, and what makes a picture over
/// several frames (rays, DLSS) has to forget them.
#[derive(Resource, Default)]
pub struct Cut(pub bool);

/// Chase camera during a ride, a turn around the rider in the Vestiaire,
/// slow orbit over the menus.
fn follow(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    pose: Res<RiderPose>,
    course: Res<Course>,
    args: Res<Args>,
    mut jumped: ResMut<Cut>,
    mut camera: Query<
        (
            &mut Transform,
            Option<&mut DepthOfField>,
            Option<&mut SolariLighting>,
        ),
        With<MainCamera>,
    >,
) {
    jumped.0 = false;
    let Ok((mut t, dof, rays)) = camera.single_mut() else {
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
        // What the rays gathered over the last frames was gathered
        // elsewhere (`dlss::forget` tells DLSS the same).
        jumped.0 = true;
        if let Some(mut rays) = rays {
            rays.reset = true;
        }
        1.0
    } else {
        1.0 - (-3.0 * dt).exp()
    };
    t.translation = t.translation.lerp(wanted, k);
    t.look_at(target, Vec3::Y);
    if let Some(mut dof) = dof {
        // In a ride, on the rider: the country beyond softens a little
        // (two or three pixels at most of a picture 1080 high), what
        // passes between the camera and the rider more. In the menus, on
        // what the camera looks at.
        let rider = pose.position + Vec3::Y * 0.9;
        let (focus, f_stops) = if *screen.get() == Screen::Ride && !args.high {
            (t.translation.distance(rider), 1.4)
        } else {
            (t.translation.distance(target), 1.2)
        };
        dof.focal_distance = focus;
        dof.aperture_f_stops = f_stops;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_mode_and_the_rays_have_their_say_on_the_picture() {
        let video = Video {
            sharpening: true,
            ..Video::default()
        };
        let none = DlssSupport::default();
        // As the settings have it.
        let full = Picture::of(false, &video, false, none);
        assert!(!full.traced && full.ambient_occlusion && full.light_shafts);
        assert!(full.bokeh && full.sharpening && full.fine_shadows);
        assert_eq!(full.anti_aliasing, AntiAliasing::Temporal);
        // The light mode: the picture with nothing added but the glow.
        let low = Picture::of(true, &video, false, none);
        assert_eq!(low.anti_aliasing, AntiAliasing::Multisample);
        assert!(!low.ambient_occlusion && !low.light_shafts && !low.bokeh);
        assert!(!low.sharpening && !low.fine_shadows && low.bloom);
        // No darkened creases with several samples a pixel.
        let msaa = Video {
            anti_aliasing: AntiAliasing::Multisample,
            ..video
        };
        assert!(!Picture::of(false, &msaa, false, none).ambient_occlusion);
        // Rays: no shadows from maps, nothing that fakes what rays find,
        // one sample a pixel, and no light mode; the shafts in the haze
        // as the settings have them.
        for low in [false, true] {
            let traced = Picture::of(low, &msaa, true, none);
            assert!(traced.traced && traced.bokeh && traced.sharpening);
            assert!(!traced.ambient_occlusion && !traced.fine_shadows);
            assert!(traced.light_shafts);
            assert_eq!(traced.anti_aliasing, AntiAliasing::Temporal);
        }
        let no_shafts = Video {
            light_shafts: false,
            ..video
        };
        assert!(!Picture::of(false, &no_shafts, true, none).light_shafts);
        let fxaa = Video {
            anti_aliasing: AntiAliasing::Fxaa,
            ..video
        };
        assert_eq!(
            Picture::of(false, &fxaa, true, none).anti_aliasing,
            AntiAliasing::Fxaa
        );
    }

    #[test]
    fn dlss_is_used_where_it_is_to_be_had_and_asked_for() {
        let none = DlssSupport::default();
        let both = DlssSupport {
            built_in: true,
            started: true,
            upscaling: true,
            rays: true,
        };
        let asked = Video {
            dlss: DlssMode::Quality,
            ..Video::default()
        };
        // Asked for in a build or on a card without it: as if it were
        // not, TAA and all that goes with it.
        let without = Picture::of(false, &asked, false, none);
        assert_eq!((without.dlss, without.dlss_rays), (None, false));
        assert_eq!(without.anti_aliasing, AntiAliasing::Temporal);
        assert_eq!(Picture::of(false, &asked, true, none).dlss, None);
        // Not asked for (it is off until somebody turns it on): nothing,
        // rays or not.
        for traced in [false, true] {
            let plain = Picture::of(false, &Video::default(), traced, both);
            assert_eq!((plain.dlss, plain.dlss_rays), (None, false));
            assert_eq!(plain.anti_aliasing, AntiAliasing::Temporal);
        }
        // Where it is: in the mode asked for, and nothing else smooths
        // the edges, whatever the other setting says.
        let with = Picture::of(false, &asked, false, both);
        assert_eq!(with.dlss, Some(DlssMode::Quality));
        assert_eq!(with.anti_aliasing, AntiAliasing::None);
        assert!(with.ambient_occlusion && !with.dlss_rays);
        // With rays, it cleans their grain too, unless told not to, and
        // only on a card that does that.
        assert!(Picture::of(false, &asked, true, both).dlss_rays);
        let no_cleaning = Video {
            dlss_ray_reconstruction: false,
            ..asked
        };
        let traced = Picture::of(false, &no_cleaning, true, both);
        assert_eq!(
            (traced.dlss, traced.dlss_rays),
            (Some(DlssMode::Quality), false)
        );
        let upscaling_only = DlssSupport {
            rays: false,
            ..both
        };
        assert!(!Picture::of(false, &asked, true, upscaling_only).dlss_rays);
        // The light mode knows nothing of it.
        let low = Picture::of(true, &asked, false, both);
        assert_eq!(
            (low.dlss, low.anti_aliasing),
            (None, AntiAliasing::Multisample)
        );
    }

    #[test]
    fn a_wood_has_trees_on_both_sides() {
        // Looking down the road, towards -z: the right is towards +x.
        let (at, forward) = (Vec3::ZERO, Vec3::NEG_Z);
        let mut canopy = Canopy::default();
        // Nothing around: open country.
        assert_eq!(canopy.wooded(at, forward), 0.0);
        // A wood on the right only is an edge, however thick.
        canopy.squares.insert(Canopy::square(24.0, -8.0), 80);
        assert_eq!(canopy.sides(at, forward), (0, 80));
        assert_eq!(canopy.wooded(at, forward), 0.0);
        // A few trees on the left: a hedge row, not a wood yet.
        canopy.squares.insert(Canopy::square(-24.0, 8.0), 10);
        assert_eq!(canopy.sides(at, forward), (10, 80));
        assert_eq!(canopy.wooded(at, forward), 0.0);
        // As many as a forest road has on its thinner side: a wood.
        canopy.squares.insert(Canopy::square(-24.0, -8.0), 12);
        assert_eq!(canopy.wooded(at, forward), 1.0);
        // Trees further than the reach do not count.
        let far = Canopy {
            squares: HashMap::from([(Canopy::square(200.0, 0.0), 500)]),
            ..Canopy::default()
        };
        assert_eq!(far.sides(at, forward), (0, 0));
    }
}
