//! NVIDIA DLSS: the two things the engine does with it, a sharp picture
//! made from a smaller one (Super Resolution), and what rays find cleaned
//! of its grain (Ray Reconstruction, the cleaning Solari is made for).
//!
//! All of it is behind this crate's `dlss` feature: a game built with it
//! contains NVIDIA's own code, under NVIDIA's licence, which the project
//! allows by an additional permission to its own (`LICENSE-DLSS.md`,
//! `docs/ray-tracing.md`). Without the feature this module answers "no"
//! and does nothing.
//!
//! With it, NVIDIA's code still only runs in a game whose player asked
//! for DLSS: it is started with the renderer, before anybody knows what
//! the graphics card is, and nobody who did not ask is to depend on how
//! it behaves on a card that is not NVIDIA's. So the choice, like that of
//! tracing rays, is made when the game starts (`raytracing::decide`,
//! which also turns it off after a game that ended badly), and a game
//! started with it says what the card and its driver can do.
//!
//! The settings follow NVIDIA's guidelines for them: Super Resolution has
//! its modes, in their order; while it is on, it is what smooths the
//! edges; Ray Reconstruction takes Super Resolution and ray tracing.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

use crate::config::DlssMode;

/// Whether this build has DLSS in it.
pub const BUILT_IN: bool = cfg!(feature = "dlss");

/// The engine's plugins, with or without the one that starts NVIDIA's
/// code.
pub fn engine(plugins: PluginGroupBuilder, asked: bool) -> PluginGroupBuilder {
    #[cfg(feature = "dlss")]
    if !asked {
        return plugins.disable::<bevy::anti_alias::dlss::DlssInitPlugin>();
    }
    let _ = asked;
    plugins
}

/// What DLSS can do on this machine, in this build.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DlssSupport {
    /// The build has DLSS in it.
    pub built_in: bool,
    /// This game was started with it: what follows is known.
    pub started: bool,
    /// A sharp picture from a smaller one.
    pub upscaling: bool,
    /// What rays find, cleaned.
    pub rays: bool,
}

/// To add before the engine's own plugins, which look for the project's
/// identifier when they are built.
pub struct DlssSupportPlugin {
    /// The player asked for DLSS (`raytracing::decide`).
    pub asked: bool,
}

impl Plugin for DlssSupportPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DlssSupport {
            built_in: BUILT_IN,
            started: BUILT_IN && self.asked,
            ..default()
        });
        #[cfg(feature = "dlss")]
        if self.asked {
            use bevy::anti_alias::dlss::DlssProjectId;
            use bevy::asset::uuid::Uuid;
            // Rustine's own, drawn once: it names the game to the driver.
            app.insert_resource(DlssProjectId(Uuid::from_u128(
                0xe309e508_fd77_4b79_9701_793beb89daa2,
            )))
            .add_systems(PreStartup, supported)
            .add_systems(Last, forget);
        }
    }
}

/// After a cut of the camera, DLSS forgets the frames before: they show
/// somewhere else, and would be dragged across the new picture.
#[cfg(feature = "dlss")]
fn forget(
    cut: Res<crate::scene::Cut>,
    mut upscaling: Query<&mut bevy::anti_alias::dlss::Dlss>,
    mut rays: Query<
        &mut bevy::anti_alias::dlss::Dlss<bevy::anti_alias::dlss::DlssRayReconstructionFeature>,
    >,
) {
    if !cut.0 {
        return;
    }
    for mut dlss in &mut upscaling {
        dlss.reset = true;
    }
    for mut dlss in &mut rays {
        dlss.reset = true;
    }
}

#[cfg(feature = "dlss")]
fn supported(
    upscaling: Option<Res<bevy::anti_alias::dlss::DlssSuperResolutionSupported>>,
    rays: Option<Res<bevy::anti_alias::dlss::DlssRayReconstructionSupported>>,
    mut support: ResMut<DlssSupport>,
) {
    support.upscaling = upscaling.is_some();
    support.rays = rays.is_some();
    info!(
        "DLSS: super resolution {}, ray reconstruction {}",
        if support.upscaling { "yes" } else { "no" },
        if support.rays { "yes" } else { "no" }
    );
}

/// Puts on a camera what DLSS does for its picture, or takes it off: the
/// picture made from a smaller one (`upscaling`), or that and the rays'
/// grain cleaned (`rays`); never both, the second does the first.
pub fn apply(camera: &mut EntityCommands, upscaling: Option<DlssMode>, rays: Option<DlssMode>) {
    #[cfg(feature = "dlss")]
    {
        use bevy::anti_alias::dlss::{
            Dlss, DlssPerfQualityMode, DlssRayReconstructionFeature, DlssSuperResolutionFeature,
        };
        let engine = |mode: DlssMode| match mode {
            DlssMode::Off | DlssMode::Auto => DlssPerfQualityMode::Auto,
            DlssMode::Quality => DlssPerfQualityMode::Quality,
            DlssMode::Balanced => DlssPerfQualityMode::Balanced,
            DlssMode::Performance => DlssPerfQualityMode::Performance,
            DlssMode::UltraPerformance => DlssPerfQualityMode::UltraPerformance,
            DlssMode::Dlaa => DlssPerfQualityMode::Dlaa,
        };
        match upscaling.filter(|_| rays.is_none()) {
            Some(mode) => {
                camera.insert(Dlss::<DlssSuperResolutionFeature> {
                    perf_quality_mode: engine(mode),
                    ..default()
                });
            }
            None => {
                camera.remove::<Dlss<DlssSuperResolutionFeature>>();
            }
        }
        match rays {
            Some(mode) => {
                camera.insert(Dlss::<DlssRayReconstructionFeature> {
                    perf_quality_mode: engine(mode),
                    ..default()
                });
            }
            None => {
                camera.remove::<Dlss<DlssRayReconstructionFeature>>();
            }
        }
    }
    #[cfg(not(feature = "dlss"))]
    let _ = (camera, upscaling, rays);
}
