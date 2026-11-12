//! Light worked out by tracing rays, with the engine's Solari:
//! experimental, asked for in the video settings, decided at start.
//!
//! In a game started with it, on a graphics card that can:
//!
//! - the renderer is deferred, and the light of the picture comes from
//!   rays (`SolariLighting` on the camera, set by `scene::apply_quality`)
//!   in place of shadow maps, ambient light and darkened creases: the sun
//!   and the sky (a light of its colours around the world) reach a place
//!   or not, and what they light sends some of it on;
//! - meshes are built for it (`geometry`: the colour of a face is a place
//!   in a palette), and each one that takes and stops light is given to
//!   the rays ([`trace`]). What is painted (the sky), casts no shadow
//!   (clouds, birds) or glows (windows, lamps) is not: the sun is the one
//!   light the rays look for.
//!
//! What the rays find is noisy, and the engine has one way of cleaning
//! it, DLSS Ray Reconstruction, which only a build made with NVIDIA's
//! SDK has (`dlss.rs`, `docs/ray-tracing.md`): elsewhere the picture is
//! smoothed over the frames and keeps some grain.
//!
//! In any other game nothing here runs and nothing is built differently.
//!
//! An experiment must not be able to lock a player out of the game: a
//! game that starts with rays, or with DLSS (`dlss.rs`), leaves a mark, a
//! file it holds locked and takes away when it ends as games end. One that finds the mark with
//! nobody holding it knows the last try went wrong (a driver that gave
//! up, a card out of memory), turns the setting off and says so
//! ([`decide`]). A mark that is held is another game still running: no
//! news.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use bevy::app::{AppExit, OnAppExitSystems};
use bevy::light::NotShadowCaster;
use bevy::pbr::DefaultOpaqueRendererMethod;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::mesh::allocator::MeshAllocatorSettings;
use bevy::render::renderer::RenderDevice;
use bevy::solari::prelude::{RaytracingMesh3d, SolariPlugins};

use crate::config::{Config, DlssMode};
use crate::geometry;

/// Whether rays are traced in this game.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RayTracing {
    /// The graphics card, or its driver, cannot.
    #[default]
    Unsupported,
    /// It could; this game was started without.
    Off,
    On,
}

impl RayTracing {
    pub fn on(self) -> bool {
        self == Self::On
    }
}

/// The palette the faces take their colours from when rays are traced;
/// none otherwise, when colours are in the vertices.
#[derive(Resource, Default)]
pub struct Palette(pub Option<Handle<Image>>);

/// A light around the world, of the colours of the sky: what reaches a
/// place the sun does not, in a game that traces rays.
#[derive(Resource)]
pub struct SkyLight(pub EnvironmentMapLight);

/// What a game that starts does about rays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    /// Rays are asked for.
    pub asked: bool,
    /// DLSS is asked for: NVIDIA's code is started with the game.
    pub dlss: bool,
    /// One or the other was, the last time, and that game did not end
    /// as games end: both settings have been turned off.
    pub gave_up: bool,
}

/// The mark a game that traces rays leaves while it runs.
fn mark() -> Option<PathBuf> {
    crate::logfile::dir().map(|logs| logs.join("ray-tracing.trying"))
}

/// What to do, from what the settings ask of rays and of DLSS, whether
/// the light mode is on (it is everything they are not) and whether the
/// last try left its mark.
pub fn decided(rays: bool, dlss: bool, light_mode: bool, marked: bool) -> Decision {
    Decision {
        asked: rays && !light_mode && !marked,
        dlss: dlss && !light_mode && !marked,
        gave_up: (rays || dlss) && marked,
    }
}

/// This game's mark, held for as long as it runs.
static MARK: Mutex<Option<File>> = Mutex::new(None);

/// What a mark found at start says.
#[derive(Debug, PartialEq, Eq)]
enum Found {
    Nothing,
    /// A game that traces rays is running: it holds its mark.
    Held,
    /// A game that traced rays is gone, and did not take its mark away.
    Abandoned,
}

// File locks are newer than the Rust the workspace names; the game's
// engine asks for a newer one still (as in `recorder.rs`).
#[allow(clippy::incompatible_msrv)]
fn look(mark: &Path) -> Found {
    let Ok(file) = File::options().write(true).open(mark) else {
        return Found::Nothing;
    };
    match file.try_lock() {
        Err(TryLockError::WouldBlock) => Found::Held,
        _ => Found::Abandoned,
    }
}

/// Decides, before the game is built, whether it traces rays and whether
/// it starts DLSS; turns both settings off after a try that went wrong,
/// and leaves the mark of this one.
#[allow(clippy::incompatible_msrv)]
pub fn decide(config: &mut Config, light_mode: bool) -> Decision {
    let mark = mark();
    let found = mark.as_deref().map_or(Found::Nothing, look);
    if found == Found::Abandoned
        && let Some(mark) = &mark
    {
        let _ = std::fs::remove_file(mark);
    }
    let decision = decided(
        config.video.ray_tracing,
        crate::dlss::BUILT_IN && config.video.dlss != DlssMode::Off,
        light_mode,
        found == Found::Abandoned,
    );
    if decision.gave_up {
        config.video.ray_tracing = false;
        config.video.dlss = DlssMode::Off;
        let _ = config.save();
    }
    // Another game's mark is not this one's to hold.
    if (decision.asked || decision.dlss)
        && found != Found::Held
        && let Some(mark) = mark
        && let Ok(file) = File::create(mark)
        && file.try_lock().is_ok()
        && let Ok(mut held) = MARK.lock()
    {
        *held = Some(file);
    }
    decision
}

/// The game ends as games end: the try went well.
fn went_well(mut exits: MessageReader<AppExit>) {
    if exits.read().next().is_none() {
        return;
    }
    let held = MARK.lock().ok().and_then(|mut held| held.take());
    if let (Some(file), Some(mark)) = (held, mark()) {
        // Let go of it first: a file that is held is not always one that
        // can be deleted.
        drop(file);
        let _ = std::fs::remove_file(mark);
    }
}

/// Whether the last try at tracing rays, or at DLSS, went wrong, for the
/// settings to say so.
#[derive(Resource, Default, Clone, Copy)]
pub struct GaveUp(pub bool);

pub struct RayTracingPlugin(pub Decision);

impl Plugin for RayTracingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RayTracing>()
            .init_resource::<Palette>()
            .insert_resource(GaveUp(self.0.gave_up))
            // After whatever ends the game in the last part of a frame
            // (its window closed): otherwise it may look before the game
            // is told to end, and there is no next frame to look again.
            .add_systems(Last, went_well.in_set(OnAppExitSystems));
        if self.0.gave_up {
            warn!("ray tracing, DLSS: the last game with one did not end well, both are off");
        }
        if self.0.asked {
            app.add_plugins(SolariPlugins);
        }
    }

    fn finish(&self, app: &mut App) {
        let device = app
            .get_sub_app(RenderApp)
            .and_then(|render| render.world().get_resource::<RenderDevice>());
        let supported = device.is_some_and(|device| {
            device
                .features()
                .contains(SolariPlugins::required_wgpu_features())
        });
        // The most of a buffer a shader may be given at once.
        let reach = device.map_or(0, |device| device.limits().max_storage_buffer_binding_size);
        let state = match (supported, self.0.asked) {
            (false, _) => RayTracing::Unsupported,
            (true, false) => RayTracing::Off,
            (true, true) => RayTracing::On,
        };
        if self.0.asked && !supported {
            // Solari chose the deferred renderer before it knew, and did
            // nothing else: back to the one the game is made for.
            app.insert_resource(DefaultOpaqueRendererMethod::forward());
            warn!("ray tracing asked for, but this graphics card cannot: the usual light");
        }
        if state.on() {
            geometry::build_for_rays();
            // The rays read the meshes where the engine keeps them, many
            // to a buffer: a whole country of them must not make one
            // larger than a shader can be given.
            if let Some(render) = app.get_sub_app_mut(RenderApp) {
                let mut settings = render.world_mut().resource_mut::<MeshAllocatorSettings>();
                let most = (reach / 2).clamp(1 << 24, settings.max_slab_size);
                settings.max_slab_size = most;
                settings.large_threshold = settings.large_threshold.min(most);
            }
            let mut images = app.world_mut().resource_mut::<Assets<Image>>();
            let palette = images.add(geometry::palette());
            // Blue overhead, the haze's own colour at the horizon, and
            // what the ground sends back from below.
            let sky = EnvironmentMapLight {
                intensity: 1500.0,
                ..EnvironmentMapLight::hemispherical_gradient(
                    &mut images,
                    Color::srgb(0.45, 0.62, 1.0),
                    Color::srgb(0.95, 0.86, 0.70),
                    Color::srgb(0.42, 0.45, 0.30),
                )
            };
            app.insert_resource(Palette(Some(palette)))
                .insert_resource(SkyLight(sky))
                .add_systems(PostUpdate, trace);
            info!("ray tracing: on (experimental)");
        }
        app.insert_resource(state);
    }
}

/// Gives the rays every new mesh that takes and stops light.
fn trace(
    mut commands: Commands,
    materials: Res<Assets<StandardMaterial>>,
    meshes: Query<
        (
            Entity,
            &Mesh3d,
            &MeshMaterial3d<StandardMaterial>,
            Has<NotShadowCaster>,
        ),
        Changed<Mesh3d>,
    >,
) {
    for (entity, mesh, material, casts_nothing) in &meshes {
        let Some(material) = materials.get(&material.0) else {
            continue;
        };
        if traced(material.unlit, casts_nothing, material.emissive) {
            commands
                .entity(entity)
                .insert(RaytracingMesh3d(mesh.0.clone()));
        }
    }
}

/// Whether rays are to meet a mesh: not one that is painted rather than
/// lit, nor one that casts no shadow, nor one that glows.
///
/// What glows would be a light to the rays, and the engine shares the
/// rays it sends towards lights out evenly among all of them, the sun
/// being one: with the 370 lit windows and lamps of a route of thirty
/// kilometres it had one in 371, and the shadows came and went from
/// frame to frame. They glow where they are seen all the same; what
/// they would light around them, in daylight, nobody would see.
fn traced(unlit: bool, casts_nothing: bool, emissive: LinearRgba) -> bool {
    let glows = emissive.red > 0.0 || emissive.green > 0.0 || emissive.blue > 0.0;
    !unlit && !casts_nothing && !glows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_try_that_went_wrong_is_not_tried_again() {
        let quiet = Decision {
            asked: false,
            dlss: false,
            gave_up: false,
        };
        let rays = Decision {
            asked: true,
            ..quiet
        };
        // Asked for, nothing in the way.
        assert_eq!(decided(true, false, false, false), rays);
        assert_eq!(
            decided(true, true, false, false),
            Decision { dlss: true, ..rays }
        );
        assert_eq!(
            decided(false, true, false, false),
            Decision {
                dlss: true,
                ..quiet
            }
        );
        // Not asked for: nothing, mark or not.
        assert_eq!(decided(false, false, false, false), quiet);
        assert_eq!(decided(false, false, false, true), quiet);
        // The light mode is everything they are not: it wins, and the
        // settings stay for the day it is turned off.
        assert_eq!(decided(true, true, true, false), quiet);
        // The last game with rays, or with DLSS, did not end as games
        // end: neither again, and the player is told.
        let gave_up = Decision {
            gave_up: true,
            ..quiet
        };
        assert_eq!(decided(true, false, false, true), gave_up);
        assert_eq!(decided(false, true, false, true), gave_up);
        assert_eq!(decided(true, true, false, true), gave_up);
    }

    #[test]
    fn a_mark_somebody_holds_is_a_game_that_runs() {
        let dir = std::env::temp_dir().join(format!("rustine-rays-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mark = dir.join("ray-tracing.trying");
        assert_eq!(look(&mark), Found::Nothing);
        // A game that traces rays, here or in another window.
        let running = File::create(&mark).unwrap();
        running.try_lock().unwrap();
        assert_eq!(look(&mark), Found::Held);
        // It is gone, and its mark is still there: it did not end well.
        drop(running);
        assert_eq!(look(&mark), Found::Abandoned);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rays_meet_what_takes_light_and_nothing_else() {
        let (dark, warm) = (LinearRgba::BLACK, LinearRgba::new(1.7, 1.0, 0.38, 1.0));
        // The ground, a house, a rider.
        assert!(traced(false, false, dark));
        // A lit window, a lamp: the sun is to stay the one light, and
        // what glows stops no ray either, shadow or not.
        assert!(!traced(false, true, warm));
        assert!(!traced(false, false, warm));
        // A cloud, a bird: lit, but nothing of theirs is to fall on the
        // ground.
        assert!(!traced(false, true, dark));
        // The sky is painted.
        assert!(!traced(true, true, dark));
        assert!(!traced(true, false, dark));
    }
}
