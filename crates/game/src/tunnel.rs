//! The tunnels a route goes through (`Route::tunnels`): the bore along its
//! road from mouth to mouth (walls of stone up to a vault, the kerbs and
//! the walkways beside the road being the road's own, `route::road_in`),
//! lamps along its crown, lit day and night, and at each mouth a portal of
//! stone in the hillside.
//!
//! The ground is one sheet of heights: it cannot go over the bore and down
//! to the road at the same place. The importer keeps it over the bore
//! (`TUNNEL_OVER_M` above the road at least), and down to the road in the
//! cutting before each mouth; between the two, the few triangles that
//! would climb from one to the other across the mouth are left out
//! (`Mouth::opens`), and the portal's block of stone, with an apron at the
//! road's level in front of it, stands where they were.

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Route, TUNNEL_CROWN_M, TUNNEL_LINING_M};

use crate::geometry::{FlatMesh, rgb};
use crate::route::{brighten, chance, grass_of, heading};

/// The stone of the walls and the vault, the portals', their arch and
/// coping, and the soot of the old trains along the crown.
const LINING: u32 = 0x6c675f;
const PORTAL: u32 = 0x8a7863;
const ARCH: u32 = 0xab977b;
const COPING: u32 = 0x6d604f;
const SOOT: u32 = 0x45423d;
/// What the lamps glow with (the world's glowing material tints it).
const LAMP: u32 = 0xfff1d6;
/// How far apart the lamps are, metres.
const LAMPS_EVERY_M: f32 = 14.0;
/// How many pieces the vault is drawn in, from one wall to the other.
const VAULT_PIECES: usize = 10;
/// How far the portal's face goes beyond the hole in the ground on each
/// side, and up over the highest ground it hides.
const PORTAL_BEYOND_M: f32 = 0.2;
const PORTAL_OVER_M: f32 = 0.3;

/// A tunnel's mouth, where its portal stands: across the road at the
/// tunnel's first point (or its last), facing out.
#[derive(Debug, Clone, Copy)]
pub struct Mouth {
    /// The middle of the road there.
    pub at: Vec3,
    /// Level unit vectors: along the road into the tunnel, and across it.
    pub into: Vec2,
    pub across: Vec2,
    /// Half the width of the bore there, to the face of its walls.
    pub half: f32,
    /// The side of a square of the ground there, metres.
    pub square: f32,
}

impl Mouth {
    /// How far a point is along the road into the tunnel from the mouth
    /// (negative out in front of it), and across.
    fn local(&self, x: f32, z: f32) -> (f32, f32) {
        let d = Vec2::new(x - self.at.x, z - self.at.z);
        (d.dot(self.into), d.dot(self.across))
    }

    /// How far from the middle of a triangle of the ground its corners
    /// may be, at most.
    fn spread(&self) -> f32 {
        0.75 * self.square + 0.05
    }

    /// How far along the road, either way, and across it the ground is
    /// opened: what a triangle's middle has to be within.
    fn hole(&self) -> (f32, f32) {
        (self.spread() + 0.5, self.half + TUNNEL_LINING_M + 1.0)
    }

    /// Whether the ground's triangle with this middle is left out: it
    /// would climb across the mouth, from the road's level in front of it
    /// to over the vault behind it.
    pub fn opens(&self, middle: Vec3) -> bool {
        let (along, across) = self.local(middle.x, middle.z);
        let (reach, side) = self.hole();
        along.abs() <= reach && across.abs() <= side
    }

    /// How far the portal's block (behind the face) and its apron (in
    /// front of it) reach along the road, and half its width: all the
    /// ground left out, whose corners are at most `spread` beyond the
    /// middles `hole` bounds.
    fn block(&self) -> (f32, f32) {
        let (reach, side) = self.hole();
        (
            reach + self.spread() + PORTAL_BEYOND_M,
            side + self.spread() + PORTAL_BEYOND_M,
        )
    }

    /// A point of the portal: so far across, so high over the road and so
    /// far into the tunnel.
    fn point(&self, across: f32, up: f32, into: f32) -> Vec3 {
        let flat = self.across * across + self.into * into;
        Vec3::new(self.at.x + flat.x, self.at.y + up, self.at.z + flat.y)
    }
}

/// Every tunnel's two mouths.
pub fn mouths(route: &Route) -> Vec<Mouth> {
    let count = route.line.len();
    let mut out = Vec::new();
    for tunnel in &route.tunnels {
        let points: Vec<usize> = tunnel.points(count).collect();
        if points.len() < 2 {
            continue;
        }
        for (end, next) in [
            (points[0], points[1]),
            (points[points.len() - 1], points[points.len() - 2]),
        ] {
            let (p, q) = (route.line[end], route.line[next]);
            let into = Vec2::new(q[0] - p[0], q[1] - p[1]).normalize_or(Vec2::X);
            let g = &route.grid;
            let square = g
                .cell_at(p[0], p[1])
                .map(|(i, j)| g.cell / g.steps(i, j).max(1) as f32)
                .unwrap_or(g.cell);
            out.push(Mouth {
                at: Vec3::new(p[0], p[2], p[1]),
                into,
                across: Vec2::new(-into.y, into.x),
                half: route.bore_half_width_at(end),
                square,
            });
        }
    }
    out
}

/// The ground of a route, with what is left out at its tunnels' mouths.
pub fn open_the_ground(route: &Route, ground: &mut FlatMesh) {
    let mouths = mouths(route);
    if mouths.is_empty() {
        return;
    }
    ground.retain(|[a, b, c]| {
        let middle = (a + b + c) / 3.0;
        !mouths.iter().any(|mouth| mouth.opens(middle))
    });
}

/// What the tunnels are drawn with: their stone, lit as the world is, and
/// their lamps, which glow; and where the lamps' light comes from at night
/// (`night.rs`, as street lamps').
pub struct Tunnels {
    pub stone: FlatMesh,
    pub lamps: FlatMesh,
    pub lights: Vec<Vec3>,
}

/// The bore's cross-section at a point: across and up from the middle of
/// the road, from the foot of one wall over the vault to the foot of the
/// other; the vault a half-ellipse from where the walls stop.
fn section(half: f32) -> Vec<Vec2> {
    let springs = (TUNNEL_CROWN_M - half).max(1.5);
    let rise = TUNNEL_CROWN_M - springs;
    let mut out = vec![Vec2::new(-half, 0.0)];
    for n in 0..=VAULT_PIECES {
        let a = std::f32::consts::PI * (1.0 - n as f32 / VAULT_PIECES as f32);
        out.push(Vec2::new(half * a.cos(), springs + rise * a.sin()));
    }
    out.push(Vec2::new(half, 0.0));
    out
}

/// The tunnels of a route.
pub fn tunnels(route: &Route) -> Tunnels {
    let mut tunnels = Tunnels {
        stone: FlatMesh::new(),
        lamps: FlatMesh::new(),
        lights: Vec::new(),
    };
    let count = route.line.len();
    let (lining, soot, lamp) = (rgb(LINING), rgb(SOOT), rgb(LAMP));
    for tunnel in &route.tunnels {
        let points: Vec<usize> = tunnel.points(count).collect();
        // Each point's middle of the road, the way across, and the
        // section there.
        let rings: Vec<(Vec3, Vec3, Vec<Vec2>)> = points
            .iter()
            .map(|&k| {
                let p = route.line[k];
                let h = heading(route, k);
                (
                    Vec3::new(p[0], p[2], p[1]),
                    Vec3::new(-h.y, 0.0, h.x),
                    section(route.bore_half_width_at(k)),
                )
            })
            .collect();
        let at = |ring: &(Vec3, Vec3, Vec<Vec2>), n: usize| {
            let (middle, across, section) = ring;
            *middle + *across * section[n].x + Vec3::Y * section[n].y
        };
        let mut walked = 0.0f32;
        for (n, pair) in rings.windows(2).enumerate() {
            let (a, b) = (&pair[0], &pair[1]);
            let pieces = a.2.len() - 1;
            for piece in 0..pieces {
                let (p, q) = (at(a, piece), at(a, piece + 1));
                let (r, s) = (at(b, piece + 1), at(b, piece));
                // Facing in, to the middle of the vault.
                let axis = (a.0 + b.0) / 2.0 + Vec3::Y * TUNNEL_CROWN_M * 0.55;
                let face = (p + q + r + s) / 4.0;
                // The crown darker with soot, the stones a little unlike.
                let up = (a.2[piece].y + a.2[piece + 1].y) / 2.0 / TUNNEL_CROWN_M;
                let shade = 0.94 + chance(points[n] as u32, piece as u32) * 0.1;
                let color = crate::geometry::mix(lining, soot, (up - 0.55).max(0.0) * 1.6);
                tunnels
                    .stone
                    .quad_facing(p, q, r, s, axis - face, brighten(color, shade));
            }
            // A lamp now and then, under the crown.
            let length = a.0.distance(b.0);
            let before = walked;
            walked += length;
            if (before / LAMPS_EVERY_M).floor() != (walked / LAMPS_EVERY_M).floor() {
                let ahead = (b.0 - a.0).normalize_or(Vec3::X);
                let turn = Quat::from_rotation_arc(Vec3::X, ahead);
                tunnels.lamps.cuboid(
                    b.0 + Vec3::Y * (TUNNEL_CROWN_M - 0.1),
                    Vec3::new(0.35, 0.05, 0.12),
                    turn,
                    lamp,
                );
                tunnels.lights.push(b.0 + Vec3::Y * (TUNNEL_CROWN_M - 0.4));
            }
        }
    }
    for mouth in mouths(route) {
        portal(route, &mouth, &mut tunnels.stone);
    }
    tunnels
}

/// A tunnel's portal: a face of stone across the road with the bore's
/// arch in it, a ring of lighter stones round the arch and a coping along
/// its top; behind it, a block as high as the ground it stands in for,
/// column by column, so that it sits in the hillside, grown over on top;
/// in front, an apron at the road's level.
fn portal(route: &Route, mouth: &Mouth, m: &mut FlatMesh) {
    let (deep, side) = mouth.block();
    let spread = mouth.spread();
    let least = TUNNEL_CROWN_M + TUNNEL_LINING_M + 0.8;
    // How high it stands at so far across, over the road: over the
    // highest ground it stands in for there, a square's width either side.
    let top_at = |across: f32| {
        let mut top = least;
        let mut a = (across - spread).max(-side);
        while a <= (across + spread).min(side) {
            let mut b = 0.0;
            while b <= deep {
                let p = mouth.point(a, 0.0, b);
                top = top.max(route.grid.height(p.x, p.z) - mouth.at.y + PORTAL_OVER_M);
                b += 0.5;
            }
            a += 0.5;
        }
        top
    };
    let (stone, arch, coping) = (rgb(PORTAL), rgb(ARCH), rgb(COPING));
    let grass = rgb(grass_of(route.climate));
    let out = Vec3::new(-mouth.into.x, 0.0, -mouth.into.y);
    let foot = -0.4;
    let section = section(mouth.half);
    // The face's columns, across: where it stands on the ground beside the
    // arch, and where the arch is under it.
    let mut columns: Vec<(f32, f32)> = Vec::new();
    let pillar = |from: f32, to: f32, columns: &mut Vec<(f32, f32)>| {
        let steps = ((to - from) / 0.5).ceil().max(1.0) as usize;
        for n in 0..=steps {
            columns.push((from + (to - from) * n as f32 / steps as f32, foot));
        }
    };
    pillar(-side, -mouth.half, &mut columns);
    columns.extend(section[1..section.len() - 1].iter().map(|v| (v.x, v.y)));
    pillar(mouth.half, side, &mut columns);
    let tops: Vec<f32> = columns.iter().map(|&(u, _)| top_at(u)).collect();
    for k in 0..columns.len() - 1 {
        let ((u0, b0), (u1, b1), (t0, t1)) = (columns[k], columns[k + 1], (tops[k], tops[k + 1]));
        if (u1 - u0).abs() < 1e-3 {
            continue;
        }
        m.quad_facing(
            mouth.point(u0, b0, 0.0),
            mouth.point(u1, b1, 0.0),
            mouth.point(u1, t1, 0.0),
            mouth.point(u0, t0, 0.0),
            out,
            stone,
        );
        // The coping, along its top.
        m.quad_facing(
            mouth.point(u0, t0 - 0.1, -0.12),
            mouth.point(u1, t1 - 0.1, -0.12),
            mouth.point(u1, t1 + 0.2, -0.12),
            mouth.point(u0, t0 + 0.2, -0.12),
            out,
            coping,
        );
        // Its top, grown over, and its back, open on the bore as its face
        // is: the way out of the tunnel goes through it.
        m.quad_facing(
            mouth.point(u0, t0, 0.0),
            mouth.point(u1, t1, 0.0),
            mouth.point(u1, t1, deep),
            mouth.point(u0, t0, deep),
            Vec3::Y,
            grass,
        );
        m.quad_facing(
            mouth.point(u0, b0, deep),
            mouth.point(u1, b1, deep),
            mouth.point(u1, t1, deep),
            mouth.point(u0, t0, deep),
            -out,
            stone,
        );
    }
    // The ring of the arch, a little proud of the face.
    let centre = Vec2::new(0.0, (TUNNEL_CROWN_M - mouth.half).max(1.5));
    let ring =
        |v: Vec2| centre + (v - centre).normalize_or(Vec2::Y) * ((v - centre).length() + 0.55);
    for pair in section[1..section.len() - 1].windows(2) {
        let (p, q) = (pair[0], pair[1]);
        let (pp, qq) = (ring(p), ring(q));
        m.quad_facing(
            mouth.point(p.x, p.y, -0.06),
            mouth.point(q.x, q.y, -0.06),
            mouth.point(qq.x, qq.y, -0.06),
            mouth.point(pp.x, pp.y, -0.06),
            out,
            arch,
        );
    }
    // The block's sides.
    for (sign, top) in [(-1.0f32, tops[0]), (1.0, tops[tops.len() - 1])] {
        let x = side * sign;
        m.quad_facing(
            mouth.point(x, foot, 0.0),
            mouth.point(x, foot, deep),
            mouth.point(x, top, deep),
            mouth.point(x, top, 0.0),
            Vec3::new(mouth.across.x, 0.0, mouth.across.y) * sign,
            stone,
        );
    }
    // The apron, just under the road and its walkways.
    m.quad_facing(
        mouth.point(-side, -0.05, -deep),
        mouth.point(side, -0.05, -deep),
        mouth.point(side, -0.05, 0.0),
        mouth.point(-side, -0.05, 0.0),
        Vec3::Y,
        brighten(rgb(crate::route::VERGE), 0.9),
    );
}

/// Whether a point (the camera) is inside a tunnel's bore: no rain falls
/// there.
pub fn under(route: &Route, p: Vec3) -> bool {
    Bores::of(route).hold(p)
}

/// The bores of a route's tunnels: each stretch of the road in one, from
/// a point of its line to the next (on the ground and how high, each
/// end), and how wide the bore is there.
pub struct Bores(Vec<([Vec2; 2], [f32; 2], f32)>);

impl Bores {
    pub fn of(route: &Route) -> Self {
        let count = route.line.len();
        let mut stretches = Vec::new();
        for tunnel in &route.tunnels {
            let points: Vec<usize> = tunnel.points(count).collect();
            for pair in points.windows(2) {
                let (a, b) = (route.line[pair[0]], route.line[pair[1]]);
                stretches.push((
                    [Vec2::new(a[0], a[1]), Vec2::new(b[0], b[1])],
                    [a[2], b[2]],
                    route.bore_half_width_at(pair[0]),
                ));
            }
        }
        Self(stretches)
    }

    /// Whether a point is inside one of them.
    pub fn hold(&self, p: Vec3) -> bool {
        self.0.iter().any(|([a, b], [low, high], half)| {
            let ab = *b - *a;
            let t = ((Vec2::new(p.x, p.z) - *a).dot(ab) / ab.length_squared().max(1e-6))
                .clamp(0.0, 1.0);
            let foot = *a + ab * t;
            let road = low + (high - low) * t;
            foot.distance(Vec2::new(p.x, p.z)) <= half + 0.5
                && p.y < road + TUNNEL_CROWN_M + 0.5
                && p.y > road - 1.0
        })
    }
}

/// A mesh of the road's (or of other ways'), dry where it runs through a
/// tunnel: no rain falls there, and nothing of it shines for the rain
/// (`geometry::shining`).
pub fn dried(route: &Route, mut m: FlatMesh) -> FlatMesh {
    if route.tunnels.is_empty() {
        return m;
    }
    let bores = Bores::of(route);
    m.paint_at(|p, color| {
        if crate::geometry::shine_of(color) > 0.0 && bores.hold(p) {
            crate::geometry::shining(color, 0.0)
        } else {
            color
        }
    });
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::tests::through_a_ridge;

    #[test]
    fn the_road_is_dry_in_its_tunnel() {
        use crate::geometry::shine_of;
        let route = through_a_ridge();
        let bores = Bores::of(&route);
        // The corners that shine when wet, in the bore and out of it.
        let shining = |m: &FlatMesh| {
            m.positions()
                .iter()
                .zip(m.colors())
                .filter(|(_, color)| shine_of(**color) > 0.0)
                .fold((0, 0), |(inside, outside), (p, _)| {
                    if bores.hold(Vec3::from_array(*p)) {
                        (inside + 1, outside)
                    } else {
                        (inside, outside + 1)
                    }
                })
        };
        let road = crate::route::road_in(&route, crate::season::Look::default());
        let (inside, outside) = shining(&road);
        assert!(inside > 50 && outside > 50, "{inside} {outside}");
        // Dried: nothing of it in the bore shines, all of it outside does
        // as before, and no triangle is gone.
        let triangles = road.triangle_count();
        let dry = dried(&route, road);
        assert_eq!(shining(&dry), (0, outside));
        assert_eq!(dry.triangle_count(), triangles);
        // The camera in the bore is under it, as ever.
        let bored: Vec<usize> = route.tunnels[0].points(route.line.len()).collect();
        let middle = route.line[bored[bored.len() / 2]];
        assert!(under(
            &route,
            Vec3::new(middle[0], middle[2] + 1.5, middle[1])
        ));
        assert!(!under(
            &route,
            Vec3::new(middle[0], middle[2] + 60.0, middle[1])
        ));
    }

    #[test]
    fn a_tunnel_has_its_bore_its_lamps_and_two_portals() {
        let route = through_a_ridge();
        assert_eq!(route.tunnels.len(), 1);
        let mouths = mouths(&route);
        assert_eq!(mouths.len(), 2);
        // Each faces the other, across the road.
        assert!(mouths[0].into.dot(mouths[1].into) < -0.9);
        let drawn = tunnels(&route);
        assert!(drawn.stone.triangle_count() > 200);
        // A lamp every fourteen metres or so.
        let length = mouths[0].at.distance(mouths[1].at);
        let lamps = drawn.lamps.triangle_count() / 12;
        assert!(
            lamps as f32 >= length / LAMPS_EVERY_M - 1.5,
            "{lamps} in {length} m"
        );
        assert_eq!(drawn.lights.len(), lamps);
        // Nothing of the bore is above the ground over it, but at its
        // mouths: it is under the hill.
        let g = &route.grid;
        for corner in drawn.stone.corners() {
            let (along0, _) = mouths[0].local(corner.x, corner.z);
            let (along1, _) = mouths[1].local(corner.x, corner.z);
            if along0 > 6.0 && along1 > 6.0 {
                assert!(corner.y < g.height(corner.x, corner.z), "{corner}");
            }
        }
    }

    #[test]
    fn the_ground_opens_only_at_the_mouths_and_never_into_the_bore() {
        let route = through_a_ridge();
        let mouths = mouths(&route);
        let ground = crate::route::terrain(&route, false);
        let mut whole = route.clone();
        whole.tunnels.clear();
        let left_out =
            crate::route::terrain(&whole, false).triangle_count() - ground.triangle_count();
        assert!(left_out > 0 && left_out < 200, "{left_out}");
        // What is left of the ground never comes into the bore: over the
        // road between the mouths, it stands over the vault.
        let count = route.line.len();
        let inside: Vec<usize> = route.tunnels[0].points(count).collect();
        for corner in ground.corners() {
            // Behind both portals' faces.
            if mouths
                .iter()
                .any(|mouth| mouth.local(corner.x, corner.z).0 <= 0.0)
            {
                continue;
            }
            for &k in &inside {
                let p = route.line[k];
                let d = Vec2::new(corner.x - p[0], corner.z - p[1]).length();
                if d < route.bore_half_width_at(k) {
                    assert!(
                        corner.y > p[2] + TUNNEL_CROWN_M,
                        "ground at {corner} in the bore at point {k}"
                    );
                }
            }
        }
        // And the portal's block covers every hole.
        for mouth in &mouths {
            let (deep, side) = mouth.block();
            let (reach, half) = mouth.hole();
            assert!(deep >= reach + mouth.spread() && side >= half + mouth.spread());
        }
    }

    #[test]
    fn no_tree_stands_where_a_portal_does() {
        // What crates/world keeps trees off at a mouth (`at_a_portal`)
        // covers the portal's block and its apron, all of it (to its very
        // edges, a millimetre in).
        let route = through_a_ridge();
        for mouth in mouths(&route) {
            let (deep, side) = mouth.block();
            let (deep, side) = (deep - 0.001, side - 0.001);
            for a in -10..=10 {
                for b in -10..=10 {
                    let p = mouth.point(side * b as f32 / 10.0, 0.0, deep * a as f32 / 10.0);
                    assert!(route.at_a_portal(p.x, p.z, 0.0), "{p} at a mouth");
                }
            }
            let far = mouth.point(0.0, 0.0, -(deep + 3.0));
            assert!(!route.at_a_portal(far.x, far.z, 0.0));
        }
        // None of the trees drawn stands there.
        assert!(
            route
                .trees
                .iter()
                .all(|tree| !route.at_a_portal(tree.0, tree.1, 0.0))
        );
    }

    #[test]
    fn the_way_through_a_portal_is_open_both_ways() {
        // From the middle of the bore, nothing of either portal stands
        // across the road between the walkways, under the vault's crown.
        let route = through_a_ridge();
        let mut stone = FlatMesh::new();
        for mouth in mouths(&route) {
            portal(&route, &mouth, &mut stone);
        }
        for mouth in mouths(&route) {
            for ([a, b, c], _) in stone.faces() {
                let middle = (a + b + c) / 3.0;
                let (along, across) = mouth.local(middle.x, middle.z);
                let up = middle.y - mouth.at.y;
                let inside = (0.05..8.0).contains(&along)
                    && across.abs() < mouth.half - 0.3
                    && up > 0.2
                    && up < 2.5;
                assert!(!inside, "a face across the bore at {middle}");
            }
        }
    }

    #[test]
    fn no_rain_falls_in_the_bore() {
        let route = through_a_ridge();
        let count = route.line.len();
        let inside: Vec<usize> = route.tunnels[0].points(count).collect();
        let p = route.line[inside[inside.len() / 2]];
        assert!(under(&route, Vec3::new(p[0], p[2] + 4.4, p[1])));
        assert!(!under(&route, Vec3::new(p[0], p[2] + 30.0, p[1])));
        let out = route.line[(inside[0] + count - 10) % count];
        assert!(!under(&route, Vec3::new(out[0], out[2] + 4.4, out[1])));
    }
}
