//! Names painted on the road before the top of a route's climbs
//! (`rustine_game::painted`): white capitals lying across the asphalt,
//! reading for the rider coming up, as wide as the road leaves room for.

use std::f32::consts::FRAC_PI_2;

use glam::{Quat, Vec3};
use godot::builtin::Color;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::label_3d::DrawFlags;
use godot::classes::{Label3D, Node3D, ThemeDb};
use godot::obj::{NewAlloc, Singleton};
use rustine_game::painted::Paint;
use rustine_game::ride;
use rustine_world::{ROAD_HALF_WIDTH, Route};

use crate::convert::{quaternion, vector};

/// How large the letters are drawn, before they are brought to the road's
/// width, and how large a metre of them is at most.
const FONT_SIZE: i32 = 96;
const PIXEL_M: f32 = 0.011;
/// How much of the road's width a name takes at most.
const ACROSS: f32 = 0.85;
/// How far above where a bike's wheels touch the road the paint lies,
/// metres (`ride::on_road`): over the asphalt, under the tyres.
const ABOVE_M: f32 = 0.01;
/// How much longer than wide the letters are, along the road: as road
/// markings are, so that a rider sees them from afar.
const STRETCH: f32 = 4.5;

/// The names of `paints` on `route`'s road, under one node.
pub fn draw(paints: &[Paint], route: &Route) -> godot::obj::Gd<Node3D> {
    let mut root = Node3D::new_alloc();
    let font = ThemeDb::singleton().get_fallback_font();
    for paint in paints {
        let (position, rotation, _, _) = ride::on_road(route, paint.d, ROAD_HALF_WIDTH, 0.0);
        let up = rotation * Vec3::Y;
        let mut label = Label3D::new_alloc();
        label.set_text(&paint.text);
        if let Some(font) = &font {
            label.set_font(font);
        }
        label.set_font_size(FONT_SIZE);
        label.set_outline_size(0);
        // As wide as the road leaves room for.
        let wide_px = font
            .as_ref()
            .map_or(FONT_SIZE as f32 * paint.text.len() as f32 * 0.6, |f| {
                f.get_string_size_ex(&paint.text)
                    .font_size(FONT_SIZE)
                    .done()
                    .x
            });
        let road_m = 2.0 * route.half_width(paint.d);
        label.set_pixel_size(PIXEL_M.min(ACROSS * road_m / wide_px.max(1.0)));
        label.set_draw_flag(DrawFlags::SHADED, true);
        label.set_draw_flag(DrawFlags::DOUBLE_SIDED, false);
        label.set_modulate(Color::from_rgba(0.93, 0.93, 0.9, 0.9));
        label.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        // Lying on the road: the letters' top away from the rider coming
        // up, their face to the sky.
        label.set_quaternion(quaternion(rotation * Quat::from_rotation_x(-FRAC_PI_2)));
        label.set_position(vector(position + up * ABOVE_M));
        label.set_scale(godot::builtin::Vector3::new(1.0, STRETCH, 1.0));
        root.add_child(&label);
    }
    root
}
