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
use godot::builtin::Vector3;
use godot::classes::directional_light_3d::ShadowMode;
use godot::classes::environment::{AmbientSource, BgMode, FogMode, ToneMapper};
use godot::classes::light_3d::Param;
use godot::classes::rendering_server::{DofBlurQuality, DofBokehShape};
use godot::classes::sky::{ProcessMode, RadianceSize};
use godot::classes::{
    CameraAttributesPractical, DirectionalLight3D, Environment, ProjectSettings, RenderingServer,
    Shader, ShaderMaterial, Sky, WorldEnvironment,
};
use godot::meta::ToGodot;
use godot::obj::{EngineEnum, Gd, NewAlloc, NewGd, Singleton};
use rustine_game::daylight::{Daylight, EV100_BLENDER, MOON_RADIUS, SkyPaint};
use rustine_game::photo::Depth;
use rustine_game::picture::Picture;

use crate::convert::{quaternion, srgb, vector};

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

/// How wide the sun is, degrees, and how much its shadows are blurred
/// besides.
const SUN_DEG: f32 = 0.55;
const SHADOW_BLUR: f32 = 1.6;
/// How far beyond the rider the lens keeps things sharp, metres, over
/// how far they blur, and how much: softly, the far country a little
/// out of focus.
const FOCUS_AHEAD_M: f32 = 35.0;
const FOCUS_FADE_M: f32 = 400.0;
const BLUR: f32 = 0.04;

pub struct Light {
    pub sun: Gd<DirectionalLight3D>,
    pub node: Gd<WorldEnvironment>,
    environment: Gd<Environment>,
    /// The sky: every pixel of it painted by `shaders/sky.gdshader`, from
    /// what it was last told (`painted`: the paint and what it is
    /// brought down by).
    backdrop: Gd<ShaderMaterial>,
    painted: Option<(SkyPaint, f32)>,
    exposure: Gd<CameraAttributesPractical>,
    /// The sun draws shafts through the haze (the video settings).
    shafts: bool,
    /// What is out of focus blurs as through a lens.
    bokeh: bool,
    /// So much more light than the hour's: the photo mode's exposure.
    more_light: f32,
    /// The sky's light that fills the shadows and the haze's, as the hour
    /// has them; and how far into a tunnel the camera is, which shuts
    /// them out (`shade`).
    ambient: f32,
    haze_light: f32,
    dark: f32,
    /// A flash of lightning, 0 to 1: the light around for a moment.
    flash: f32,
    /// The colours of the light around and of the haze, as the hour has
    /// them: a flash whitens them.
    ambient_color: [f32; 4],
    horizon: [f32; 4],
}

/// The colour of a flash of lightning.
const FLASH_COLOR: [f32; 4] = [0.82, 0.86, 1.0, 1.0];

/// How much a flash of lightning lights everything, as a share of a fine
/// day's light around.
const FLASH: f32 = 2.5;
/// And the haze, as a share of its own light.
const HAZE_FLASH: f32 = 1.6;

/// How many samples a pixel takes of the sun's soft shadows: as many as
/// Godot knows to take, or as `project.godot` says
/// (`rustine_game::picture::Picture::even_shadows`).
pub fn sample_shadows(even: bool) {
    use godot::classes::rendering_server::ShadowQuality;
    let quality = if even {
        ShadowQuality::SOFT_ULTRA
    } else {
        ShadowQuality::SOFT_MEDIUM
    };
    RenderingServer::singleton().directional_soft_shadow_filter_set_quality(quality);
}

/// How much of the sky's light a tunnel shuts out, well inside it.
const TUNNEL_SHUTS: f32 = 0.92;

impl Light {
    pub fn new() -> Self {
        let mut sun = DirectionalLight3D::new_alloc();
        sun.set_shadow(true);
        sun.set_shadow_mode(ShadowMode::PARALLEL_4_SPLITS);
        sun.set_param(Param::SHADOW_MAX_DISTANCE, 260.0);
        // The sun is half a degree across: a shadow softens the further
        // it falls from what casts it, as a tree's on the road.
        sun.set_param(Param::SIZE, SUN_DEG);
        sun.set_param(Param::SHADOW_BLUR, SHADOW_BLUR);

        // Behind everything, the sky, painted for every pixel; what
        // reflects it (the water) takes it from the picture Godot keeps
        // of it all around, made again a piece a frame when it is told
        // new colours (`set`).
        let mut shader = Shader::new_gd();
        shader.set_code(include_str!("shaders/sky.gdshader"));
        let mut backdrop = ShaderMaterial::new_gd();
        backdrop.set_shader(&shader);
        backdrop.set_shader_parameter("moon_radius", &MOON_RADIUS.to_variant());
        let mut sky = Sky::new_gd();
        sky.set_material(&backdrop);
        sky.set_process_mode(ProcessMode::INCREMENTAL);
        sky.set_radiance_size(RadianceSize::SIZE_256);
        let mut environment = Environment::new_gd();
        environment.set_background(BgMode::SKY);
        environment.set_sky(&sky);
        environment.set_ambient_source(AmbientSource::COLOR);
        environment.set_tonemapper(ToneMapper::AGX);
        environment.set_glow_enabled(true);
        environment.set_adjustment_enabled(true);
        environment.set_adjustment_saturation(SATURATION);
        environment.set_fog_enabled(true);
        environment.set_fog_mode(FogMode::DEPTH);
        environment.set_fog_density(1.0);
        environment.set_fog_sky_affect(0.0);
        let mut exposure = CameraAttributesPractical::new_gd();
        exposure.set_auto_exposure_enabled(false);
        let mut node = WorldEnvironment::new_alloc();
        node.set_environment(&environment);
        node.set_camera_attributes(&exposure);
        Self {
            sun,
            node,
            environment,
            backdrop,
            painted: None,
            exposure,
            shafts: false,
            bokeh: false,
            more_light: 1.0,
            ambient: 0.0,
            haze_light: 0.0,
            dark: 0.0,
            flash: 0.0,
            ambient_color: [1.0; 4],
            horizon: [1.0; 4],
        }
    }

    /// A flash of lightning, `shine` of a full one (0 none).
    pub fn flash(&mut self, shine: f32) {
        if (shine - self.flash).abs() < 0.01 {
            return;
        }
        self.flash = shine;
        self.shaded();
    }

    /// In a tunnel, `dark` of the way in (0 outside, 1 well inside): the
    /// sky's light no longer fills its shadows, nor lights its haze; the
    /// sun still lights the world outside, seen through its mouths.
    pub fn shade(&mut self, dark: f32) {
        if (dark - self.dark).abs() < 0.002 {
            return;
        }
        self.dark = dark;
        self.shaded();
    }

    fn shaded(&mut self) {
        let flash = FLASH * day() * self.flash * (1.0 - self.dark);
        // As bright by night as by day, and as white.
        let whiter = |c: [f32; 4]| -> [f32; 4] {
            std::array::from_fn(|k| c[k] + (FLASH_COLOR[k] - c[k]) * self.flash)
        };
        self.environment
            .set_ambient_light_color(srgb(whiter(self.ambient_color)));
        self.environment
            .set_fog_light_color(srgb(whiter(self.horizon)));
        self.environment
            .set_ambient_light_energy(self.ambient * (1.0 - TUNNEL_SHUTS * self.dark) + flash);
        // The haze, which a rain thickens, lights up whole.
        self.environment.set_fog_light_energy(
            self.haze_light * (1.0 - self.dark) * (1.0 + HAZE_FLASH * self.flash),
        );
    }

    /// Nothing casts a shadow any more (the hidden `--no-shadows`: what
    /// shadows cost a frame, against a run with them).
    pub fn shadowless(&mut self) {
        self.sun.set_shadow(false);
    }

    /// What of the picture is the light's: the glow, the darkened
    /// corners, the shafts, the lens, and how fine the sun's shadows are.
    pub fn picture(&mut self, picture: &Picture) {
        self.environment.set_glow_enabled(picture.bloom);
        self.environment.set_ssao_enabled(picture.ambient_occlusion);
        // What shines (the water) mirrors what the screen shows around
        // it, where its look meets it; elsewhere the sky, as without.
        self.environment.set_ssr_enabled(picture.reflections);
        self.shafts = picture.light_shafts;
        self.bokeh = picture.bokeh;
        self.exposure.set_dof_blur_far_enabled(picture.bokeh);
        self.exposure.set_dof_blur_near_enabled(picture.bokeh);
        let size = if picture.fine_shadows { 4096 } else { 2048 };
        RenderingServer::singleton().directional_shadow_atlas_set_size(size, true);
        sample_shadows(picture.even_shadows);
    }

    /// Where the lens focuses: on the rider, `distance` metres away. The
    /// country beyond the road ahead softens gently, further away the
    /// more, what passes between the camera and the rider more.
    pub fn focus(&mut self, distance: f32) {
        if !self.bokeh {
            return;
        }
        self.exposure
            .set_dof_blur_far_distance(distance + FOCUS_AHEAD_M);
        self.exposure.set_dof_blur_far_transition(FOCUS_FADE_M);
        self.exposure
            .set_dof_blur_near_distance((distance - 2.5).max(0.5));
        self.exposure.set_dof_blur_near_transition(2.0);
        self.exposure.set_dof_blur_amount(BLUR);
    }

    /// The photo mode's lens (`rustine_game::photo`): sharp from so near
    /// to so far, blurring as its aperture does (none: all sharp), at
    /// its finest; and so much more light (the light is set again by
    /// `set`).
    pub fn photo(&mut self, depth: Option<Depth>, more_light: f32) {
        self.more_light = more_light;
        let near = depth.is_some();
        let far = depth.is_some_and(|depth| depth.far.is_some());
        self.exposure.set_dof_blur_near_enabled(near);
        self.exposure.set_dof_blur_far_enabled(far);
        if let Some(depth) = depth {
            self.exposure.set_dof_blur_near_distance(depth.near);
            self.exposure.set_dof_blur_near_transition(depth.near_fade);
            if let Some(far) = depth.far {
                self.exposure.set_dof_blur_far_distance(far);
                self.exposure.set_dof_blur_far_transition(depth.far_fade);
            }
            self.exposure.set_dof_blur_amount(depth.amount);
        }
        RenderingServer::singleton()
            .camera_attributes_set_dof_blur_quality(DofBlurQuality::HIGH, false);
        RenderingServer::singleton()
            .camera_attributes_set_dof_blur_bokeh_shape(DofBokehShape::CIRCLE);
    }

    /// The lens as it is now (the photo mode's copies it for a picture
    /// rendered apart).
    pub fn lens(&self) -> Gd<CameraAttributesPractical> {
        self.exposure.clone()
    }

    /// Out of the photo mode: the game's lens and light again.
    pub fn unphoto(&mut self) {
        self.more_light = 1.0;
        self.exposure.set_dof_blur_near_enabled(self.bokeh);
        self.exposure.set_dof_blur_far_enabled(self.bokeh);
        let settings = ProjectSettings::singleton();
        let quality = settings
            .get_setting("rendering/camera/depth_of_field/depth_of_field_bokeh_quality")
            .try_to::<i64>()
            .unwrap_or(1);
        let shape = settings
            .get_setting("rendering/camera/depth_of_field/depth_of_field_bokeh_shape")
            .try_to::<i64>()
            .unwrap_or(1);
        let use_jitter = settings
            .get_setting("rendering/camera/depth_of_field/depth_of_field_use_jitter")
            .try_to::<bool>()
            .unwrap_or(false);
        let mut server = RenderingServer::singleton();
        server.camera_attributes_set_dof_blur_quality(
            DofBlurQuality::from_ord(quality as i32),
            use_jitter,
        );
        server.camera_attributes_set_dof_blur_bokeh_shape(DofBokehShape::from_ord(shape as i32));
    }

    /// Paints the sky with `paint`, brought down by `dim`
    /// ([`painted_dim`]) and by `unopened` besides (Godot opens the
    /// sky's own light with the camera, which what is painted on a mesh
    /// is not: taken out, the sky is as bright as its dome was): told
    /// only when it shows another picture than the last, as Godot makes
    /// what reflects the sky again each time.
    fn paint(&mut self, paint: SkyPaint, dim: f32, unopened: f32) {
        let by = dim * unopened;
        let same = self
            .painted
            .is_some_and(|(before, was)| !paint.changed(&before) && (by - was).abs() <= 0.002 * by);
        if same {
            return;
        }
        self.painted = Some((paint, by));
        let colour = |c: [f32; 3]| Vector3::new(c[0], c[1], c[2]).to_variant();
        let sky = &mut self.backdrop;
        sky.set_shader_parameter("zenith", &colour(paint.zenith));
        sky.set_shader_parameter("horizon", &colour(paint.horizon));
        sky.set_shader_parameter("glow", &colour(paint.glow));
        sky.set_shader_parameter("glow_strength", &paint.glow_strength.to_variant());
        sky.set_shader_parameter("sun", &vector(paint.sun).to_variant());
        sky.set_shader_parameter("moon", &vector(paint.moon).to_variant());
        sky.set_shader_parameter("stars", &paint.stars.to_variant());
        sky.set_shader_parameter("moon_shown", &paint.moon_shown.to_variant());
        sky.set_shader_parameter("moon_color", &colour(paint.moon_color));
        sky.set_shader_parameter("sun_disc", &paint.sun_shown.to_variant());
        sky.set_shader_parameter("sun_color", &colour(paint.sun_color));
        sky.set_shader_parameter("above", &paint.above.to_variant());
        sky.set_shader_parameter("dim", &dim.to_variant());
        sky.set_shader_parameter("unopened", &unopened.to_variant());
    }

    /// The light of `daylight` (weathered), with the haze from `haze.0`
    /// metres to all at `haze.1`, and the sky as seen from `above_m` the
    /// sea.
    pub fn set(&mut self, daylight: &Daylight, haze: (f32, f32), above_m: f32) {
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
        self.ambient_color = daylight.ambient_color;
        self.ambient = daylight.ambient * day();
        self.exposure
            .set_exposure_multiplier(opens(daylight) * self.more_light);
        // Painted, not lit: as bright whatever the camera does.
        let dim = painted_dim(daylight);
        let unopened = 1.0 / (opens(daylight) * self.more_light);
        self.paint(daylight.painted(above_m), dim, unopened);
        self.environment.set_fog_depth_begin(haze.0);
        self.environment.set_fog_depth_end(haze.1);
        self.horizon = daylight.horizon;
        self.haze_light = dim;
        self.shaded();
        // The haze glows towards the sun, by day.
        self.environment
            .set_fog_sun_scatter(0.35 * (1.0 - daylight.night));
        // The sun's shafts through a light haze, while it is well up.
        let up = daylight.light.normalize_or(Vec3::Y).y;
        let density = 0.0004 * ((up - 0.05) / 0.15).clamp(0.0, 1.0);
        let shafts = self.shafts && density > 0.0;
        self.environment.set_volumetric_fog_enabled(shafts);
        if shafts {
            self.environment.set_volumetric_fog_density(density);
            self.environment.set_volumetric_fog_anisotropy(0.7);
            self.environment.set_volumetric_fog_length(160.0);
            self.environment.set_volumetric_fog_sky_affect(0.0);
        }
    }
}
