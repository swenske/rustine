//! The corners of the ways: the data give a road, a track, a path or a
//! stream as a line of points, and it turns at each, sharply where they
//! are far apart. A road is built round a bend: reading a route rounds
//! each corner of its ways (but a bridge's, whose heights go point by
//! point) into an arc that leaves and meets the line's pieces along
//! them, as wide as the way's kind is built round (a motorway widely, a
//! street or a path tightly), and never so wide that the way leaves its
//! line by more than a couple of metres, where houses may stand. Its ends
//! stay where they are: that is where it meets the route's road or
//! another way.

use crate::{Route, Way};

/// How wide a way of each kind turns at most, metres: the radius of its
/// middle line round a bend.
fn radius_of(way: &Way) -> f32 {
    match way.kind {
        Way::MOTORWAY => 150.0,
        Way::ROAD if way.street => 8.0,
        Way::ROAD => 30.0,
        Way::TRACK => 12.0,
        Way::PATH => 5.0,
        _ => 8.0,
    }
}

/// How far a rounded corner may leave the line the data give, metres.
fn shift_of(way: &Way) -> f32 {
    if way.street || way.kind == Way::PATH {
        1.0
    } else {
        2.5
    }
}

/// Every way's corners rounded.
pub(crate) fn round(route: &mut Route) {
    for way in &mut route.ways {
        if way.heights.is_some() {
            continue;
        }
        way.points = rounded(&way.points, radius_of(way), shift_of(way));
    }
}

/// A line of points with its corners rounded: each turned through an arc
/// of `radius` at most, leaving the corner by `shift` at most.
pub(crate) fn rounded(points: &[[f32; 2]], radius: f32, shift: f32) -> Vec<[f32; 2]> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut out = vec![points[0]];
    for k in 1..points.len() - 1 {
        let (a, b, c) = (points[k - 1], points[k], points[k + 1]);
        let (la, lb) = (distance(a, b), distance(b, c));
        let u = [(b[0] - a[0]) / la.max(1e-6), (b[1] - a[1]) / la.max(1e-6)];
        let v = [(c[0] - b[0]) / lb.max(1e-6), (c[1] - b[1]) / lb.max(1e-6)];
        let turn = (u[0] * v[0] + u[1] * v[1]).clamp(-1.0, 1.0).acos();
        // Nearly straight on, or back on itself (that is the data's, and
        // stays as it is).
        if turn < 2f32.to_radians() || turn > 150f32.to_radians() || la < 0.1 || lb < 0.1 {
            out.push(points[k]);
            continue;
        }
        // How far back along each piece the arc starts: as its radius
        // asks, within half of each piece (the next corner takes the
        // other half), and no further than leaves the line by `shift`
        // (the curve's middle is `t * sin(turn / 2) / 2` from the corner).
        let half = turn / 2.0;
        let t = (radius * half.tan())
            .min(0.45 * la.min(lb))
            .min(2.0 * shift / half.sin().max(1e-3));
        if t < 0.05 {
            out.push(points[k]);
            continue;
        }
        let from = [b[0] - u[0] * t, b[1] - u[1] * t];
        let to = [b[0] + v[0] * t, b[1] + v[1] * t];
        let pieces = (turn / 10f32.to_radians()).ceil().max(2.0) as usize;
        for piece in 0..=pieces {
            let s = piece as f32 / pieces as f32;
            let (p, q, r) = ((1.0 - s) * (1.0 - s), 2.0 * (1.0 - s) * s, s * s);
            out.push([
                from[0] * p + b[0] * q + to[0] * r,
                from[1] * p + b[1] * q + to[1] * r,
            ]);
        }
    }
    out.push(points[points.len() - 1]);
    out
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corner_is_rounded_and_the_ends_stay() {
        let line = [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]];
        let round = rounded(&line, 30.0, 2.5);
        assert_eq!(round.first(), Some(&[0.0, 0.0]));
        assert_eq!(round.last(), Some(&[100.0, 100.0]));
        assert!(round.len() > 5);
        // The corner is cut: nothing goes as far as it, and nothing leaves
        // the line by more than allowed.
        let nearest = round
            .iter()
            .map(|p| distance(*p, [100.0, 0.0]))
            .fold(f32::MAX, f32::min);
        assert!(nearest > 1.0 && nearest <= 2.5 + 1e-3, "{nearest}");
        // No sharp turn is left: every turn is a few degrees.
        for w in round.windows(3) {
            let heading = |a: [f32; 2], b: [f32; 2]| (b[1] - a[1]).atan2(b[0] - a[0]);
            let turn = (heading(w[1], w[2]) - heading(w[0], w[1])).abs();
            assert!(turn < 16f32.to_radians(), "{turn}");
        }
    }

    #[test]
    fn a_line_nearly_straight_or_turning_back_is_left_as_it_is() {
        let straight = [[0.0, 0.0], [50.0, 0.5], [100.0, 0.0]];
        assert_eq!(rounded(&straight, 30.0, 2.5), straight.to_vec());
        let back = [[0.0, 0.0], [50.0, 0.0], [0.0, 1.0]];
        assert_eq!(rounded(&back, 30.0, 2.5), back.to_vec());
        let two = [[0.0, 0.0], [50.0, 0.0]];
        assert_eq!(rounded(&two, 30.0, 2.5), two.to_vec());
    }

    #[test]
    fn a_street_corner_is_rounded_tightly() {
        // Between houses: a metre off the corner at most.
        let line = [[0.0, 0.0], [40.0, 0.0], [40.0, 40.0]];
        let round = rounded(&line, 8.0, 1.0);
        let nearest = round
            .iter()
            .map(|p| distance(*p, [40.0, 0.0]))
            .fold(f32::MAX, f32::min);
        assert!(nearest <= 1.0 + 1e-3, "{nearest}");
    }
}
