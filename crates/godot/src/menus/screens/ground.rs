//! What a route is ridden on, as a little picture: a road going away,
//! grey with its middle line dashed (asphalt), or sand-coloured and
//! strewn with stones (gravel).

use godot::builtin::{PackedVector2Array, Vector2};
use godot::classes::control::{MouseFilter, SizeFlags};
use godot::classes::{Control, Line2D, Panel, Polygon2D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::i18n::t;
use rustine_game::overview::Ground;

use super::super::ui::{PAPER, rgb, style};
use super::map::dot;

/// The picture's size, for a row to keep room for it.
pub const SIZE: Vector2 = Vector2::new(34.0, 24.0);

const GRASS: u32 = 0x6f9a5e;
const ASPHALT: u32 = 0x4a4d5e;
const SAND: u32 = 0xdcb46c;
const STONES: u32 = 0x7a4f1e;

/// The picture of `ground`, on a patch of grass; its room alone while it
/// is not known.
pub fn picto(ground: Option<Ground>) -> Gd<Control> {
    let mut area = Control::new_alloc();
    area.set_custom_minimum_size(SIZE);
    area.set_mouse_filter(MouseFilter::IGNORE);
    area.set_v_size_flags(SizeFlags::SHRINK_CENTER);
    let Some(ground) = ground else {
        return area;
    };
    let mut patch = Panel::new_alloc();
    patch.add_theme_stylebox_override("panel", &style(rgb(GRASS), 6, 0.0));
    patch.set_size(SIZE);
    patch.set_mouse_filter(MouseFilter::IGNORE);
    area.add_child(&patch);
    let (w, h) = (SIZE.x, SIZE.y);
    // The road, going away to the top.
    let mut road = PackedVector2Array::new();
    for (x, y) in [(0.16, 1.0), (0.84, 1.0), (0.57, 0.0), (0.43, 0.0)] {
        road.push(Vector2::new(x * w, y * h));
    }
    let mut surface = Polygon2D::new_alloc();
    surface.set_polygon(&road);
    surface.set_antialiased(true);
    match ground {
        Ground::Road => {
            surface.set_color(rgb(ASPHALT));
            area.add_child(&surface);
            // The middle line, its dashes shorter and thinner further away.
            for (from, to, width) in [(0.98, 0.72, 2.4), (0.56, 0.38, 1.8), (0.24, 0.12, 1.3)] {
                let mut dash = Line2D::new_alloc();
                dash.set_width(width);
                dash.set_default_color(rgb(PAPER));
                let mut points = PackedVector2Array::new();
                points.push(Vector2::new(w / 2.0, from * h));
                points.push(Vector2::new(w / 2.0, to * h));
                dash.set_points(&points);
                area.add_child(&dash);
            }
        }
        Ground::Gravel => {
            surface.set_color(rgb(SAND));
            area.add_child(&surface);
            for (x, y, r) in [
                (0.30, 0.86, 1.5),
                (0.52, 0.92, 1.3),
                (0.68, 0.78, 1.4),
                (0.42, 0.68, 1.2),
                (0.58, 0.55, 1.1),
                (0.46, 0.40, 0.9),
                (0.54, 0.24, 0.8),
                (0.36, 0.95, 1.0),
            ] {
                area.add_child(&dot(Vector2::new(x * w, y * h), r, rgb(STONES)));
            }
        }
    }
    area
}

/// What the picture means, in a word.
pub fn word(ground: Ground) -> &'static str {
    match ground {
        Ground::Road => t("routes.road"),
        Ground::Gravel => t("routes.gravel"),
    }
}
