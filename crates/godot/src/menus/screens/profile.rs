//! A route's profile, drawn: the ground under it a shade of ink, the line
//! pale where the road is paved and the colour of sand where it is not.

use godot::builtin::{Color, PackedVector2Array, Vector2};
use godot::classes::control::MouseFilter;
use godot::classes::line_2d::LineJointMode;
use godot::classes::{Control, Line2D, Polygon2D};
use godot::obj::{Gd, NewAlloc};
use rustine_world::{Overview, Surface};

use super::super::ui::rgb;

/// The line where the road is paved, and where it is not.
const PAVED: u32 = 0xf4efe6;
const UNPAVED: u32 = 0xe9b85c;

/// The profile of `overview` in a box `size` big; `flat` is how few
/// metres of climb still fill the height (a flat road is drawn flat).
pub fn profile(overview: &Overview, size: Vector2, flat: f32) -> Gd<Control> {
    let mut area = Control::new_alloc();
    area.set_custom_minimum_size(size);
    area.set_mouse_filter(MouseFilter::IGNORE);
    let points = &overview.points;
    if points.len() < 2 {
        return area;
    }
    let (low, high) = points.iter().fold((f32::MAX, f32::MIN), |(low, high), p| {
        (low.min(p.1), high.max(p.1))
    });
    let span = (high - low).max(flat);
    let length = points.last().map_or(1.0, |p| p.0).max(1.0);
    let at = |(d, h): (f32, f32)| {
        Vector2::new(
            size.x * d / length,
            size.y - 3.0 - (h - low) / span * (size.y - 8.0),
        )
    };
    // The ground under the line.
    let mut ground = PackedVector2Array::new();
    ground.push(Vector2::new(0.0, size.y));
    for p in points {
        ground.push(at((p.0, p.1)));
    }
    ground.push(Vector2::new(size.x, size.y));
    let mut fill = Polygon2D::new_alloc();
    fill.set_polygon(&ground);
    fill.set_color(Color::from_rgba8(0x55, 0x58, 0x7a, 150));
    // Smooth edges: drawn small, a slope is otherwise a staircase.
    fill.set_antialiased(true);
    area.add_child(&fill);
    // The line, a piece for each stretch of one kind of surface.
    let mut from = 0;
    while from + 1 < points.len() {
        let paved = points[from].2 == Surface::Paved;
        let mut to = from + 1;
        while to + 1 < points.len() && (points[to].2 == Surface::Paved) == paved {
            to += 1;
        }
        let mut line = Line2D::new_alloc();
        line.set_width(2.0);
        line.set_antialiased(true);
        line.set_joint_mode(LineJointMode::ROUND);
        line.set_default_color(rgb(if paved { PAVED } else { UNPAVED }));
        let mut drawn = PackedVector2Array::new();
        for p in &points[from..=to] {
            drawn.push(at((p.0, p.1)));
        }
        line.set_points(&drawn);
        area.add_child(&line);
        from = to;
    }
    area
}
