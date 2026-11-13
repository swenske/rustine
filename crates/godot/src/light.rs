//! The light of the hour and the weather, as the Bevy game has it
//! (`rustine_game::daylight`), in Godot's units: the sun (or the moon),
//! the light around, the sky, the haze, and how far the camera opens.
//! Until the video settings say otherwise, it is the Bevy game's picture:
//! no light bounced from what the screen shows (SSIL).
//!
//! The Bevy game's camera takes light at EV100 9.7 by day, and opens by
//! 1.6 stops at night. Here every light is brought down by what that
//! camera makes of it by day ([`DAY`]), and the night's opening is the
//! exposure's multiplier: a light of so many lux shows as it did. What
//! the Bevy game paints rather than lights (the sky, the haze's colour)
//! is not opened up at night: it is brought back down by as much.

use std::f32::consts::PI;

use glam::Vec3;
use godot::classes::directional_light_3d::ShadowMode;
use godot::classes::environment::{AmbientSource, BgMode, FogMode, ToneMapper};
use godot::classes::light_3d::Param;
use godot::classes::{
    CameraAttributesPractical, DirectionalLight3D, Environment, WorldEnvironment,
};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::daylight::{Daylight, EV100_BLENDER};

use crate::convert::{quaternion, srgb};

/// What the Bevy game's camera makes of light by day: a lux of light on
/// a white face that looks at it is this much of white.
pub fn day() -> f32 {
    1.0 / (1.2 * 2f32.powf(EV100_BLENDER))
}

/// What Godot's camera takes besides, for its picture to be the Bevy
/// game's (AgX instead of TonyMcMapface, which keeps more of the
/// colours): measured on the village by day, grass, road and verge.
const MATCHED: f32 = 0.65;
const SATURATION: f32 = 1.2;

/// How far the camera opens: more as it gets dark.
pub fn opens(daylight: &Daylight) -> f32 {
    2f32.powf(EV100_BLENDER - daylight.exposure()) * MATCHED
}

/// What a painted colour is brought down by for the camera to show it as
/// the Bevy game does: not opened at night, and taken as Godot's camera
/// takes the rest ([`MATCHED`]).
pub fn painted_dim(daylight: &Daylight) -> f32 {
    MATCHED / opens(daylight)
}

pub struct Light {
    pub sun: Gd<DirectionalLight3D>,
    pub node: Gd<WorldEnvironment>,
    environment: Gd<Environment>,
    exposure: Gd<CameraAttributesPractical>,
}

impl Light {
    /// `low`: the light mode, the picture with nothing added.
    pub fn new(low: bool) -> Self {
        let mut sun = DirectionalLight3D::new_alloc();
        sun.set_shadow(true);
        sun.set_shadow_mode(ShadowMode::PARALLEL_4_SPLITS);
        sun.set_param(Param::SHADOW_MAX_DISTANCE, 260.0);

        // Behind everything, the colour of the horizon; on a route, the
        // sky's dome (`sky.rs`) is in front of it.
        let mut environment = Environment::new_gd();
        environment.set_background(BgMode::COLOR);
        environment.set_ambient_source(AmbientSource::COLOR);
        environment.set_tonemapper(ToneMapper::AGX);
        environment.set_glow_enabled(true);
        environment.set_adjustment_enabled(true);
        environment.set_adjustment_saturation(SATURATION);
        environment.set_fog_enabled(true);
        environment.set_fog_mode(FogMode::DEPTH);
        environment.set_fog_density(1.0);
        environment.set_fog_sky_affect(0.0);
        if !low {
            environment.set_ssao_enabled(true);
        }
        let mut exposure = CameraAttributesPractical::new_gd();
        exposure.set_auto_exposure_enabled(false);
        let mut node = WorldEnvironment::new_alloc();
        node.set_environment(&environment);
        node.set_camera_attributes(&exposure);
        Self {
            sun,
            node,
            environment,
            exposure,
        }
    }

    /// The light of `daylight` (weathered), with the haze from `haze.0`
    /// metres to all at `haze.1`.
    pub fn set(&mut self, daylight: &Daylight, haze: (f32, f32)) {
        self.sun
            .set_quaternion(quaternion(rustine_game::ride::looking_to(
                -daylight.light,
                Vec3::Y,
            )));
        self.sun.set_color(srgb(daylight.light_color));
        // Godot's energy is the share of white a face that looks at the
        // light gets; the Bevy game's light falls on a face as lux over pi.
        self.sun
            .set_param(Param::ENERGY, daylight.illuminance * day() / PI);
        self.environment
            .set_ambient_light_color(srgb(daylight.ambient_color));
        self.environment
            .set_ambient_light_energy(daylight.ambient * day());
        self.exposure.set_exposure_multiplier(opens(daylight));
        // Painted, not lit: as bright whatever the camera does.
        let dim = painted_dim(daylight);
        self.environment.set_bg_color(srgb(daylight.horizon));
        self.environment.set_bg_energy_multiplier(dim);
        self.environment.set_fog_depth_begin(haze.0);
        self.environment.set_fog_depth_end(haze.1);
        self.environment.set_fog_light_color(srgb(daylight.horizon));
        self.environment.set_fog_light_energy(dim);
        // The haze glows towards the sun, by day.
        self.environment
            .set_fog_sun_scatter(0.35 * (1.0 - daylight.night));
    }
}
