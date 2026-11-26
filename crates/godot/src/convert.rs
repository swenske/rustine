//! The game crate's values (glam, linear colours) as Godot's.

use godot::builtin::{Color, Quaternion, Vector3};

pub fn vector(v: glam::Vec3) -> Vector3 {
    Vector3::new(v.x, v.y, v.z)
}

pub fn quaternion(q: glam::Quat) -> Quaternion {
    Quaternion::new(q.x, q.y, q.z, q.w)
}

/// A linear value in sRGB.
fn encode(v: f32) -> f32 {
    let v = v.max(0.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// A linear colour as Godot's properties take one: in sRGB.
pub fn srgb(c: [f32; 4]) -> Color {
    Color::from_rgba(encode(c[0]), encode(c[1]), encode(c[2]), c[3])
}

/// How finely [`corner`] knows the way to sRGB: finer than the 8 bits it
/// goes into, the darkest included.
const STEPS: usize = 4096;
static TABLE: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();

/// A linear colour as a mesh's corners take it: in sRGB, which Godot
/// keeps in 8 bits a channel and its materials read back as linear
/// (`SRGB_VERTEX_COLOR`). Kept linear, the dark colours had a few steps
/// only: bands at night, at dusk, in the woods. Looked up in a table:
/// a large world has tens of millions of corners.
pub fn corner(c: [f32; 4]) -> Color {
    let table = TABLE.get_or_init(|| {
        (0..=STEPS)
            .map(|k| encode(k as f32 / STEPS as f32))
            .collect()
    });
    let at = |v: f32| table[(v.clamp(0.0, 1.0) * STEPS as f32).round() as usize];
    Color::from_rgba(at(c[0]), at(c[1]), at(c[2]), c[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corner_is_as_dark_as_its_colour_to_the_eighth_bit() {
        for v in (0..=1000).map(|k| k as f32 / 1000.0) {
            let exact = srgb([v, v, v, 1.0]).r;
            let looked_up = corner([v, v, v, 0.5]);
            assert!((looked_up.r - exact).abs() * 255.0 < 0.5, "{v}");
            assert_eq!(looked_up.a, 0.5);
        }
        // What goes beyond what a corner keeps is kept as bright as it
        // goes.
        let beyond = corner([3.0, -1.0, 1.0, 1.0]);
        assert!(
            (beyond.r * 255.0).round() == 255.0 && beyond.g == 0.0,
            "{beyond:?}"
        );
    }

    #[test]
    fn a_colour_goes_back_to_what_rgb_made_it_from() {
        for byte in [0u8, 1, 30, 128, 200, 255] {
            let hex = u32::from(byte) * 0x010101;
            let back = srgb(rustine_game::geometry::rgb(hex));
            assert!(
                (back.r * 255.0 - f32::from(byte)).abs() < 0.01,
                "{byte}: {back:?}"
            );
        }
    }
}
