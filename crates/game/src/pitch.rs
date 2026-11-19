//! Tennis courts and football pitches (`Route::pitches`): in the frame of
//! their outline's longest side, a court of clay or of a hard colour with
//! its lines and its net, behind its fence's posts; a pitch of grass with
//! its lines, its centre circle and its two goals. Each follows the ground,
//! a few centimetres over it.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};
use rustine_world::{Grid, Pitch, PitchKind, Route};

use crate::geometry::{FlatMesh, rgb};
use crate::life::pick;

/// How far apart the points a surface follows the ground by are, metres.
const TILE_M: f32 = 4.0;
const WHITE: u32 = 0xf2f1ec;

pub fn pitches(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    for (n, pitch) in route.pitches.iter().enumerate() {
        let Some(frame) = Frame::of(pitch) else {
            continue;
        };
        let k = n as u32 * 31 + 7;
        match pitch.kind {
            PitchKind::Tennis => tennis(&mut m, &route.grid, &frame, k),
            PitchKind::Football => football(&mut m, &route.grid, &frame),
            PitchKind::Other => {}
        }
    }
    m
}

/// A pitch's own frame: its middle, its long way and across, and half its
/// length and width.
struct Frame {
    middle: Vec2,
    along: Vec2,
    across: Vec2,
    half: Vec2,
}

impl Frame {
    fn of(pitch: &Pitch) -> Option<Self> {
        let ring: Vec<Vec2> = pitch.points.iter().map(|p| Vec2::from(*p)).collect();
        let n = ring.len();
        let (mut along, mut longest) = (Vec2::X, 0.0f32);
        for k in 0..n {
            let edge = ring[(k + 1) % n] - ring[k];
            if edge.length() > longest {
                longest = edge.length();
                along = edge / longest.max(1e-3);
            }
        }
        let mut across = along.perp();
        let (mut u, mut v) = ([f32::MAX, f32::MIN], [f32::MAX, f32::MIN]);
        for p in &ring {
            u = [u[0].min(p.dot(along)), u[1].max(p.dot(along))];
            v = [v[0].min(p.dot(across)), v[1].max(p.dot(across))];
        }
        let mut half = Vec2::new((u[1] - u[0]) / 2.0, (v[1] - v[0]) / 2.0);
        let middle = along * (u[0] + u[1]) / 2.0 + across * (v[0] + v[1]) / 2.0;
        if half.y > half.x {
            (along, across, half) = (across, -along, Vec2::new(half.y, half.x));
        }
        (half.y >= 4.0).then_some(Self {
            middle,
            along,
            across,
            half,
        })
    }

    fn at(&self, u: f32, v: f32) -> Vec2 {
        self.middle + self.along * u + self.across * v
    }
}

/// A flat stretch on the ground from (u0, v0) to (u1, v1), `up` over it,
/// cut in tiles that follow it.
fn patch(
    m: &mut FlatMesh,
    g: &Grid,
    f: &Frame,
    [u0, v0, u1, v1]: [f32; 4],
    up: f32,
    color: [f32; 4],
) {
    let (nu, nv) = (
        ((u1 - u0) / TILE_M).ceil().max(1.0) as usize,
        ((v1 - v0) / TILE_M).ceil().max(1.0) as usize,
    );
    let at = |i: usize, j: usize| {
        let p = f.at(
            u0 + (u1 - u0) * i as f32 / nu as f32,
            v0 + (v1 - v0) * j as f32 / nv as f32,
        );
        Vec3::new(p.x, g.height(p.x, p.y) + up, p.y)
    };
    for i in 0..nu {
        for j in 0..nv {
            m.quad_facing(
                at(i, j),
                at(i + 1, j),
                at(i + 1, j + 1),
                at(i, j + 1),
                Vec3::Y,
                color,
            );
        }
    }
}

/// A white line from (u0, v0) to (u1, v1), `wide` across.
fn line(
    m: &mut FlatMesh,
    g: &Grid,
    f: &Frame,
    (u0, v0): (f32, f32),
    (u1, v1): (f32, f32),
    wide: f32,
) {
    let white = rgb(WHITE);
    if (u1 - u0).abs() >= (v1 - v0).abs() {
        patch(
            m,
            g,
            f,
            [u0.min(u1), v0 - wide / 2.0, u0.max(u1), v0 + wide / 2.0],
            0.06,
            white,
        );
    } else {
        patch(
            m,
            g,
            f,
            [u0 - wide / 2.0, v0.min(v1), u0 + wide / 2.0, v0.max(v1)],
            0.06,
            white,
        );
    }
}

fn ground(g: &Grid, f: &Frame, u: f32, v: f32, up: f32) -> Vec3 {
    let p = f.at(u, v);
    Vec3::new(p.x, g.height(p.x, p.y) + up, p.y)
}

fn tennis(m: &mut FlatMesh, g: &Grid, f: &Frame, k: u32) {
    let surface = pick(&[0xb5603a, 0xb5603a, 0x4a7a9c, 0x3f7a4a], k, 1);
    patch(
        m,
        g,
        f,
        [-f.half.x, -f.half.y, f.half.x, f.half.y],
        0.04,
        surface,
    );
    // The court: as long and as wide as a court, where the outline has room.
    let (hl, hw) = ((f.half.x - 2.0).min(11.885), (f.half.y - 1.0).min(5.485));
    if hl < 6.0 || hw < 3.0 {
        return;
    }
    let single = hw * 4.115 / 5.485;
    let service = hl * 6.4 / 11.885;
    for v in [-hw, hw, -single, single] {
        line(m, g, f, (-hl, v), (hl, v), 0.05);
    }
    for u in [-hl, hl] {
        line(m, g, f, (u, -hw), (u, hw), 0.08);
    }
    for u in [-service, service] {
        line(m, g, f, (u, -single), (u, single), 0.05);
    }
    line(m, g, f, (-service, 0.0), (service, 0.0), 0.05);
    // The net, between its posts.
    let net = rgb(0x26292c);
    let (a, b) = (
        ground(g, f, 0.0, -hw - 0.9, 0.0),
        ground(g, f, 0.0, hw + 0.9, 0.0),
    );
    m.beam(a, a + Vec3::Y * 1.07, 0.08, net);
    m.beam(b, b + Vec3::Y * 1.07, 0.08, net);
    m.quad_both(
        a + Vec3::Y * 0.15,
        b + Vec3::Y * 0.15,
        b + Vec3::Y * 0.95,
        a + Vec3::Y * 0.95,
        Vec3::new(f.along.x, 0.0, f.along.y),
        net,
    );
    m.quad_both(
        a + Vec3::Y * 0.95,
        b + Vec3::Y * 0.95,
        b + Vec3::Y * 1.0,
        a + Vec3::Y * 1.0,
        Vec3::new(f.along.x, 0.0, f.along.y),
        rgb(WHITE),
    );
    // The fence's posts and its top bar, all round.
    let green = rgb(0x2f4a38);
    let corners = [
        (-f.half.x, -f.half.y),
        (f.half.x, -f.half.y),
        (f.half.x, f.half.y),
        (-f.half.x, f.half.y),
    ];
    for c in 0..4 {
        let (p, q) = (corners[c], corners[(c + 1) % 4]);
        let length = Vec2::new(q.0 - p.0, q.1 - p.1).length();
        let posts = (length / 3.0).ceil().max(1.0) as usize;
        for s in 0..posts {
            let t = s as f32 / posts as f32;
            let foot = ground(g, f, p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t, -0.1);
            m.beam(foot, foot + Vec3::Y * 3.1, 0.06, green);
        }
        let (a, b) = (ground(g, f, p.0, p.1, 3.0), ground(g, f, q.0, q.1, 3.0));
        m.beam(a, b, 0.05, green);
    }
}

fn football(m: &mut FlatMesh, g: &Grid, f: &Frame) {
    patch(
        m,
        g,
        f,
        [-f.half.x, -f.half.y, f.half.x, f.half.y],
        0.04,
        rgb(0x5a9440),
    );
    let (hl, hw) = (f.half.x - 1.5, f.half.y - 1.5);
    if hl < 15.0 || hw < 10.0 {
        return;
    }
    for v in [-hw, hw] {
        line(m, g, f, (-hl, v), (hl, v), 0.12);
    }
    for u in [-hl, 0.0, hl] {
        line(m, g, f, (u, -hw), (u, hw), 0.12);
    }
    // The penalty areas, and the centre circle in sixteen pieces.
    let (box_l, box_w) = ((hl * 0.3).min(16.5), (hw * 0.6).min(20.15));
    for end in [-1.0f32, 1.0] {
        let inner = end * (hl - box_l);
        line(m, g, f, (inner, -box_w), (inner, box_w), 0.12);
        line(m, g, f, (end * hl, -box_w), (inner, -box_w), 0.12);
        line(m, g, f, (end * hl, box_w), (inner, box_w), 0.12);
    }
    let radius = (hw * 0.25).min(9.15);
    let white = rgb(WHITE);
    for s in 0..16 {
        let (a, b) = (s as f32 / 16.0 * TAU, (s + 1) as f32 / 16.0 * TAU);
        let (p, q) = (
            ground(g, f, radius * a.cos(), radius * a.sin(), 0.07),
            ground(g, f, radius * b.cos(), radius * b.sin(), 0.07),
        );
        m.beam(p, q, 0.1, white);
    }
    // The goals, on the goal lines.
    let goal = (hw * 0.18).min(3.66);
    for end in [-1.0f32, 1.0] {
        let (a, b) = (
            ground(g, f, end * hl, -goal, 0.0),
            ground(g, f, end * hl, goal, 0.0),
        );
        m.beam(a, a + Vec3::Y * 2.44, 0.12, white);
        m.beam(b, b + Vec3::Y * 2.44, 0.12, white);
        m.beam(a + Vec3::Y * 2.44, b + Vec3::Y * 2.44, 0.12, white);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pitch_has_its_frame_the_long_way() {
        let pitch = Pitch {
            kind: PitchKind::Tennis,
            points: vec![[0.0, 0.0], [18.0, 0.0], [18.0, 36.0], [0.0, 36.0]],
        };
        let f = Frame::of(&pitch).unwrap();
        assert!((f.half - Vec2::new(18.0, 9.0)).length() < 1e-3);
        assert!(f.along.x.abs() < 1e-3 && f.along.y.abs() > 0.999);
        assert!((f.middle - Vec2::new(9.0, 18.0)).length() < 1e-3);
    }
}
