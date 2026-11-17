//! A route seen from above (`rustine_game::map::Plan`), drawn: its line
//! pale where the road is paved and the colour of sand where it is not,
//! a green dot where it starts and a chequered flag where it ends (on a
//! loop, the dot alone). The HUD draws the riders on top.

use godot::builtin::{Color, PackedVector2Array, Vector2};
use godot::classes::control::MouseFilter;
use godot::classes::line_2d::{LineCapMode, LineJointMode};
use godot::classes::{Control, Line2D, Panel, Polygon2D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::map::Plan;

use super::super::ui::{DEEP, FOUND, INK, rgb, rgba, style};

/// The line where the road is paved, and where it is not (as on the
/// profile).
const PAVED: u32 = 0xf4efe6;
const UNPAVED: u32 = 0xe9b85c;

/// Where a point of the plan's box is in an area `size` big, `pad`
/// inside its edges: the box as large as the area's shorter side, in its
/// middle.
pub fn place(size: Vector2, pad: f32) -> impl Fn((f32, f32)) -> Vector2 {
    let side = (size.x.min(size.y) - 2.0 * pad).max(1.0);
    let corner = Vector2::new((size.x - side) / 2.0, (size.y - side) / 2.0);
    move |(x, y)| corner + Vector2::new(x * side, y * side)
}

/// A dot: a line of no length, round at its ends.
pub fn dot(at: Vector2, radius: f32, color: Color) -> Gd<Line2D> {
    let mut dot = Line2D::new_alloc();
    dot.set_width(radius * 2.0);
    dot.set_default_color(color);
    dot.set_begin_cap_mode(LineCapMode::ROUND);
    dot.set_end_cap_mode(LineCapMode::ROUND);
    let mut points = PackedVector2Array::new();
    points.push(at);
    points.push(at + Vector2::new(0.01, 0.0));
    dot.set_points(&points);
    dot
}

/// A small chequered flag, its middle at `at`.
fn flag(at: Vector2, side: f32) -> Gd<Control> {
    let mut flag = Control::new_alloc();
    flag.set_mouse_filter(MouseFilter::IGNORE);
    let half = side / 2.0;
    let square = side / 3.0;
    for row in 0..3 {
        for column in 0..3 {
            let corner =
                at + Vector2::new(-half + column as f32 * square, -half + row as f32 * square);
            let mut cell = PackedVector2Array::new();
            cell.push(corner);
            cell.push(corner + Vector2::new(square, 0.0));
            cell.push(corner + Vector2::new(square, square));
            cell.push(corner + Vector2::new(0.0, square));
            let mut polygon = Polygon2D::new_alloc();
            polygon.set_polygon(&cell);
            polygon.set_color(if (row + column) % 2 == 0 {
                Color::WHITE
            } else {
                rgb(INK)
            });
            flag.add_child(&polygon);
        }
    }
    flag
}

/// The plan in an area `size` big, its line `width` wide; `backed`, on a
/// darker ground of its own.
pub fn plan(plan: &Plan, size: Vector2, width: f32, backed: bool) -> Gd<Control> {
    let mut area = Control::new_alloc();
    area.set_custom_minimum_size(size);
    area.set_mouse_filter(MouseFilter::IGNORE);
    let at = place(size, width + 6.0);
    if backed {
        // Darker ground under it, rounded.
        let mut ground = Panel::new_alloc();
        ground.add_theme_stylebox_override("panel", &style(rgba(DEEP, 170), 12, 0.0));
        ground.set_size(size);
        ground.set_mouse_filter(MouseFilter::IGNORE);
        area.add_child(&ground);
    }
    // A dark edge under the line, for it to read on any ground.
    for (under, outline) in [(true, rgb(INK)), (false, Color::WHITE)] {
        for (points, paved) in &plan.pieces {
            let mut line = Line2D::new_alloc();
            line.set_width(if under { width + 3.0 } else { width });
            line.set_default_color(if under {
                outline
            } else {
                rgb(if *paved { PAVED } else { UNPAVED })
            });
            line.set_joint_mode(LineJointMode::ROUND);
            line.set_begin_cap_mode(LineCapMode::ROUND);
            line.set_end_cap_mode(LineCapMode::ROUND);
            line.set_antialiased(true);
            let mut drawn = PackedVector2Array::new();
            for p in points {
                drawn.push(at(*p));
            }
            line.set_points(&drawn);
            area.add_child(&line);
        }
    }
    if !plan.closed {
        area.add_child(&flag(at(plan.finish), width * 3.5));
    }
    area.add_child(&dot(at(plan.start), width * 1.8, rgb(INK)));
    area.add_child(&dot(at(plan.start), width * 1.3, rgb(FOUND)));
    area
}
