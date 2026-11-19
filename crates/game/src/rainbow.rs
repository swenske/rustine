//! A rainbow: when a shower gives way to the sun ([`Weather::rainbow`]),
//! a bow around the point of the sky opposite the sun, 42° from it, red
//! outside and violet inside; and outside it a second one, fainter, its
//! colours the other way. Only the sun low enough (under 42° up) leaves
//! some of it above the horizon, the most at sunrise and sunset.
//!
//! Here: how much of it the sun allows, and its corners in the sky with
//! their colours, which the game shell adds to the sky behind them (what
//! stands in front hides it).
//!
//! [`Weather::rainbow`]: crate::weather::Weather::rainbow

use glam::Vec3;

use crate::geometry::FlatMesh;

/// From the point opposite the sun, degrees: where each bow starts
/// inside and ends outside.
pub const PRIMARY_DEG: (f32, f32) = (40.4, 42.6);
pub const SECONDARY_DEG: (f32, f32) = (50.2, 53.8);
/// How bright each is at most: light added to the sky's.
const PRIMARY_BRIGHT: f32 = 0.42;
const SECONDARY_BRIGHT: f32 = 0.14;
/// Strips across a bow, and pieces around the whole circle.
const STRIPS: usize = 12;
const AROUND: usize = 120;

/// How much of a rainbow the sun allows, 0 to 1, from where it is (a unit
/// vector towards it): none under the horizon nor too high for the bow
/// to clear it.
pub fn seen(sun: Vec3) -> f32 {
    let up = sun.y.clamp(-1.0, 1.0).asin().to_degrees();
    let rise = ((up - 1.0) / 3.0).clamp(0.0, 1.0);
    let set = ((PRIMARY_DEG.1 - 1.5 - up) / 4.0).clamp(0.0, 1.0);
    rise.min(set)
}

/// The colour of the light across a bow, from its violet edge (0) to its
/// red one (1), linear, at full brightness; dark at both edges.
fn spectrum(u: f32) -> [f32; 3] {
    const HUES: [[f32; 3]; 6] = [
        [0.36, 0.08, 0.62],
        [0.08, 0.22, 0.95],
        [0.06, 0.78, 0.22],
        [0.95, 0.88, 0.08],
        [1.0, 0.42, 0.04],
        [0.92, 0.06, 0.04],
    ];
    let at = u.clamp(0.0, 1.0) * (HUES.len() - 1) as f32;
    let (k, t) = ((at as usize).min(HUES.len() - 2), at.fract());
    let t = if at as usize >= HUES.len() - 1 {
        1.0
    } else {
        t
    };
    let edge = (u.clamp(0.0, 1.0) * std::f32::consts::PI).sin().powf(0.8);
    std::array::from_fn(|c| (HUES[k][c] * (1.0 - t) + HUES[k + 1][c] * t) * edge)
}

/// The two bows for the sun towards `sun`, `far` metres from the camera
/// (whose dome is at the ground's level), what lies under the horizon
/// left out: the corners, and each corner's colour (linear, alpha 1), in
/// the order of the corners.
pub fn bows(sun: Vec3, far: f32) -> (FlatMesh, Vec<[f32; 4]>) {
    let mut m = FlatMesh::new();
    let mut colors = Vec::new();
    let away = -sun.normalize_or(Vec3::Y);
    // Two ways across `away`.
    let p = away.cross(Vec3::Y).normalize_or(Vec3::X);
    let q = p.cross(away).normalize();
    let towards = |deg: f32, around: f32| {
        let (radius, turn) = (deg.to_radians(), around * std::f32::consts::TAU);
        (away * radius.cos() + (p * turn.cos() + q * turn.sin()) * radius.sin()) * far
    };
    for (span, bright, outward_red) in [
        (PRIMARY_DEG, PRIMARY_BRIGHT, true),
        (SECONDARY_DEG, SECONDARY_BRIGHT, false),
    ] {
        for strip in 0..STRIPS {
            let (u0, u1) = (
                strip as f32 / STRIPS as f32,
                (strip + 1) as f32 / STRIPS as f32,
            );
            let deg = |u: f32| span.0 + (span.1 - span.0) * u;
            let color = |u: f32| {
                let c = spectrum(if outward_red { u } else { 1.0 - u });
                [c[0] * bright, c[1] * bright, c[2] * bright, 1.0]
            };
            for piece in 0..AROUND {
                let (a0, a1) = (
                    piece as f32 / AROUND as f32,
                    (piece + 1) as f32 / AROUND as f32,
                );
                let corners = [
                    towards(deg(u0), a0),
                    towards(deg(u0), a1),
                    towards(deg(u1), a1),
                    towards(deg(u1), a0),
                ];
                if corners.iter().any(|c| c.y < 0.0) {
                    continue;
                }
                let shades = [color(u0), color(u0), color(u1), color(u1)];
                for [i, j, k] in [[0, 1, 2], [0, 2, 3]] {
                    m.tri(corners[i], corners[j], corners[k], [1.0; 4]);
                    colors.extend([shades[i], shades[j], shades[k]]);
                }
            }
        }
    }
    (m, colors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_must_be_up_and_low() {
        let up = |deg: f32| {
            let r = deg.to_radians();
            Vec3::new(r.cos(), r.sin(), 0.0)
        };
        assert_eq!(seen(up(-5.0)), 0.0);
        assert_eq!(seen(up(20.0)), 1.0);
        assert_eq!(seen(up(45.0)), 0.0);
        assert!(seen(up(2.0)) > 0.0 && seen(up(2.0)) < 1.0);
    }

    #[test]
    fn a_bow_opposite_the_sun_above_the_horizon() {
        let sun = Vec3::new(1.0, 0.25, 0.3).normalize();
        let (m, colors) = bows(sun, 1000.0);
        assert_eq!(m.positions().len(), colors.len());
        assert!(m.triangle_count() > 1000);
        for c in m.corners() {
            let towards = c.normalize();
            assert!(c.y >= 0.0);
            let from = towards.angle_between(-sun).to_degrees();
            assert!(
                (PRIMARY_DEG.0 - 0.1..=PRIMARY_DEG.1 + 0.1).contains(&from)
                    || (SECONDARY_DEG.0 - 0.1..=SECONDARY_DEG.1 + 0.1).contains(&from),
                "a corner {from:.1}° from the point opposite the sun"
            );
            assert!((c.length() - 1000.0).abs() < 1.0);
        }
        // Red outside, violet inside: the outer strip of the first bow is
        // redder than its inner one.
        let (inner, outer) = (spectrum(0.25), spectrum(0.75));
        assert!(outer[0] > inner[0] && inner[2] > outer[2]);
        // Dark at its edges, bright in its middle.
        assert!(spectrum(0.0).iter().all(|c| *c < 0.01));
        assert!(spectrum(0.5).iter().copied().fold(0.0, f32::max) > 0.5);
    }
}
