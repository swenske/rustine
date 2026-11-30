//! The speed camera's blur (`rustine_game::camera::rush`): the picture's
//! edges stream out from where the ride is heading, the more the faster
//! it goes (`shaders/rush.gdshader`), over the world and under the HUD and
//! the menus. Hidden, and costing nothing, in every other camera.

use godot::classes::control::{LayoutPreset, MouseFilter};
use godot::classes::{CanvasLayer, ColorRect, Shader, ShaderMaterial};
use godot::meta::ToGodot;
use godot::obj::{Gd, NewAlloc, NewGd};

/// Over the world, under the menus (0) and the HUD (1).
const LAYER: i32 = -1;

pub struct RushView {
    pub layer: Gd<CanvasLayer>,
    veil: Gd<ColorRect>,
    material: Gd<ShaderMaterial>,
    /// How much of it is shown, as last told.
    shown: f32,
}

impl RushView {
    pub fn new() -> Self {
        let mut layer = CanvasLayer::new_alloc();
        layer.set_layer(LAYER);
        let mut shader = Shader::new_gd();
        shader.set_code(include_str!("shaders/rush.gdshader"));
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        let mut veil = ColorRect::new_alloc();
        veil.set_anchors_preset(LayoutPreset::FULL_RECT);
        veil.set_mouse_filter(MouseFilter::IGNORE);
        veil.set_material(&material);
        veil.set_visible(false);
        layer.add_child(&veil);
        Self {
            layer,
            veil,
            material,
            shown: 0.0,
        }
    }

    /// Shows `rush` of it, 0 (none) to 1.
    pub fn show(&mut self, rush: f32) {
        // A hundredth at a time: told only when it shows.
        let rush = (rush.clamp(0.0, 1.0) * 100.0).round() / 100.0;
        if rush == self.shown {
            return;
        }
        self.shown = rush;
        self.veil.set_visible(rush > 0.0);
        self.material
            .set_shader_parameter("rush", &rush.to_variant());
    }
}
