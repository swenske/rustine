//! The game crate's values (glam, linear colours) as Godot's.

use godot::builtin::{Color, Quaternion, Vector3};

pub fn vector(v: glam::Vec3) -> Vector3 {
    Vector3::new(v.x, v.y, v.z)
}

pub fn quaternion(q: glam::Quat) -> Quaternion {
    Quaternion::new(q.x, q.y, q.z, q.w)
}

/// A linear colour, as a mesh's corners take it (its material reads them
/// as linear).
pub fn linear(c: [f32; 4]) -> Color {
    Color::from_rgba(c[0], c[1], c[2], c[3])
}

/// A linear colour as Godot's properties take one: in sRGB.
pub fn srgb(c: [f32; 4]) -> Color {
    let encode = |v: f32| {
        let v = v.max(0.0);
        if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    Color::from_rgba(encode(c[0]), encode(c[1]), encode(c[2]), c[3])
}

#[cfg(test)]
mod tests {
    use super::*;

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
