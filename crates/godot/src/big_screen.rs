//! The velodrome's big screens (`rustine_game::big_screen`, behind the
//! back straight and both bends): each its frame, its banner (a sign lit
//! from inside once it is dark, `lap_board::Lightbox`) and its lights, all
//! of them one picture of `WIDE` by `HIGH` pixels drawn as round lights
//! (`shaders/led.gdshader`). The picture is the page's,
//! made again only when it changes, the riders' flags laid in. On the
//! live page, under its words, what a camera of the screen's own sees of
//! the rider: a viewport of the world as small as the lights, drawn every
//! other frame while that page shows and never otherwise, the same on
//! every screen. The lights are on a layer that camera does not see, or it
//! would film itself.

use std::collections::HashMap;

use glam::Vec3;
use godot::builtin::{PackedByteArray, Vector2, Vector2i, Vector3};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::image::Format;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::viewport::{Msaa, ScreenSpaceAa};
use godot::classes::{
    Camera3D, Image, ImageTexture, MeshInstance3D, Node3D, QuadMesh, Shader, ShaderMaterial,
    StandardMaterial3D, SubViewport,
};
use godot::meta::ToGodot;
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::big_screen::{FLAG_HIGH, FLAG_WIDE, Frame, HIGH, HIGH_M, WIDE, WIDE_M, screens};
use rustine_game::ride::looking_to;

use crate::convert::{quaternion, vector};
use crate::lap_board::Lightbox;
use crate::mesh::instance;

/// The layer the lights are on, which the screen's own camera leaves out.
const LIGHTS_LAYER: i32 = 20;
/// How much brighter than its colours the screen shines, before the
/// painted colours' dimming: as what is lit from behind
/// (`mesh::backlit_at`).
const BRIGHT: f32 = 2.6;
/// The screen's camera's field, degrees.
const FOV_DEG: f32 = 50.0;

pub struct ScreenView {
    pub root: Gd<Node3D>,
    material: Gd<ShaderMaterial>,
    /// Each screen's banner.
    banners: Vec<Lightbox>,
    texture: Option<Gd<ImageTexture>>,
    /// What the lights show now.
    shown: Option<Frame>,
    /// The flags brought down to lights, by country.
    flags: HashMap<String, Option<Gd<Image>>>,
    viewport: Gd<SubViewport>,
    camera: Gd<Camera3D>,
    /// Frames drawn live, to draw every other one.
    live_frames: u32,
    world_set: bool,
}

impl ScreenView {
    pub fn new(material: &Gd<StandardMaterial3D>) -> Self {
        let mut root = Node3D::new_alloc();
        // The lights, one picture for all.
        let mut shader = Shader::new_gd();
        shader.set_code(include_str!("shaders/led.gdshader"));
        let mut lit = ShaderMaterial::new_gd();
        lit.set_shader(&shader);
        lit.set_shader_parameter(
            "lights",
            &Vector2::new(WIDE as f32, HIGH as f32).to_variant(),
        );
        let mut quad = QuadMesh::new_gd();
        quad.set_size(Vector2::new(WIDE_M, HIGH_M));
        let mut banners = Vec::new();
        for placed in screens() {
            let mut screen = Node3D::new_alloc();
            screen.set_position(vector(placed.foot));
            screen.set_rotation(Vector3::new(0.0, placed.turn, 0.0));
            screen.add_child(&instance(&placed.mesh(), material));
            // The banner over it, as the lap counter's.
            let (at, letter_m) = placed.banner_at();
            banners.push(Lightbox::new(
                &mut screen,
                &placed.banner_box(),
                at,
                letter_m,
            ));
            let mut lights = MeshInstance3D::new_alloc();
            lights.set_mesh(&quad);
            lights.set_material_override(&lit);
            lights.set_position(vector(placed.lights_at()));
            lights.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            lights.set_layer_mask(1 << (LIGHTS_LAYER - 1));
            screen.add_child(&lights);
            root.add_child(&screen);
        }
        // Its camera, and what it sees, a pixel a light.
        let mut viewport = SubViewport::new_alloc();
        viewport.set_size(Vector2i::new(WIDE as i32, HIGH as i32));
        viewport.set_msaa_3d(Msaa::DISABLED);
        viewport.set_screen_space_aa(ScreenSpaceAa::DISABLED);
        viewport.set_use_taa(false);
        viewport.set_positional_shadow_atlas_size(0);
        // So small a picture needs none of the finer meshes.
        viewport.set_mesh_lod_threshold(8.0);
        viewport.set_update_mode(UpdateMode::DISABLED);
        let mut camera = Camera3D::new_alloc();
        camera.set_fov(FOV_DEG);
        camera.set_near(0.1);
        camera.set_far(3000.0);
        camera.set_cull_mask_value(LIGHTS_LAYER, false);
        viewport.add_child(&camera);
        root.add_child(&viewport);
        camera.make_current();
        if let Some(picture) = viewport.get_texture() {
            lit.set_shader_parameter("live", &picture.to_variant());
        }
        Self {
            root,
            material: lit,
            banners,
            texture: None,
            shown: None,
            flags: HashMap::new(),
            viewport,
            camera,
            live_frames: 0,
            world_set: false,
        }
    }

    /// A frame of the game: `frame` lit, as bright as the painted colours'
    /// dimming `dim` says, the banners as dark as `night` (0 by day, 1 at
    /// night); live, the screens' camera at `eye` looking at `target`.
    pub fn show(&mut self, frame: Frame, live: Option<(Vec3, Vec3)>, night: f32, dim: f32) {
        self.material
            .set_shader_parameter("strength", &(BRIGHT * dim).to_variant());
        for banner in &mut self.banners {
            banner.show(night, dim);
        }
        if self.shown.as_ref() != Some(&frame) {
            self.light(&frame);
            self.shown = Some(frame);
        }
        match live {
            Some((eye, target)) => {
                // The world it films, the one the screen is in.
                if !self.world_set
                    && let Some(world) = self
                        .root
                        .get_viewport()
                        .and_then(|viewport| viewport.find_world_3d())
                {
                    self.viewport.set_world_3d(&world);
                    self.world_set = true;
                }
                // Under a viewport, the camera's place is the world's.
                self.camera.set_position(vector(eye));
                self.camera
                    .set_quaternion(quaternion(looking_to(target - eye, Vec3::Y)));
                if self.live_frames.is_multiple_of(2) {
                    self.viewport.set_update_mode(UpdateMode::ONCE);
                }
                self.live_frames = self.live_frames.wrapping_add(1);
                self.material
                    .set_shader_parameter("live_on", &true.to_variant());
            }
            None => {
                self.viewport.set_update_mode(UpdateMode::DISABLED);
                self.material
                    .set_shader_parameter("live_on", &false.to_variant());
                self.live_frames = 0;
            }
        }
    }

    /// The page's picture, its flags laid in.
    fn light(&mut self, frame: &Frame) {
        let bytes: Vec<u8> = frame.lights.iter().flatten().copied().collect();
        let Some(mut image) = Image::create_from_data(
            WIDE as i32,
            HIGH as i32,
            false,
            Format::RGB8,
            &PackedByteArray::from(bytes),
        ) else {
            return;
        };
        for (code, x, y) in &frame.flags {
            let flag = self.flags.entry(code.clone()).or_insert_with(|| {
                crate::flags::flag_image(code, FLAG_WIDE as i32, FLAG_HIGH as i32)
            });
            if let Some(flag) = flag {
                image.blit_rect(
                    &*flag,
                    godot::builtin::Rect2i::new(
                        Vector2i::ZERO,
                        Vector2i::new(FLAG_WIDE as i32, FLAG_HIGH as i32),
                    ),
                    Vector2i::new(*x as i32, *y as i32),
                );
            }
        }
        image.generate_mipmaps();
        match &mut self.texture {
            Some(texture) => texture.update(&image),
            None => {
                if let Some(texture) = ImageTexture::create_from_image(&image) {
                    self.material
                        .set_shader_parameter("page", &texture.to_variant());
                    self.texture = Some(texture);
                }
            }
        }
    }
}
