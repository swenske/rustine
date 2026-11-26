//! Roundabouts (`rustine_world::Roundabout`): the island in the middle of
//! their ring, behind a kerb, its apron of setts round a mound of grass;
//! on it, as large as it is, a bed of shrubs, cypresses (olive trees in
//! the south) or, on the largest now and then, a sculpture on its plinth,
//! and facing each road that comes in a blue balise whose chevron points
//! the way round; and where a road comes into the ring, the route's
//! included, the line it gives way at, across the lanes that come in, and
//! on its right the signs that say so: a roundabout ahead, give way.

use std::f32::consts::TAU;

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Cover, Houses, Line, Roundabout, Route, Way, Ways};

use crate::geometry::{FlatMesh, rgb};
use crate::life::{cover_at, dice, facing};
use crate::route::{Ends, KERB, grass_of, heading, lift_of, way_line_in};

/// The paint of the lines on the road.
const PAINT: u32 = 0xe8e2d2;
/// The setts of an island's apron.
const SETTS: u32 = 0x8f877b;
/// How high an island's kerb stands above the ring.
const KERB_UP_M: f32 = 0.15;
/// How wide the apron of setts round an island is, where it is large.
const APRON_M: f32 = 1.2;
/// The smallest island drawn: a ring tighter than this is painted.
const SMALLEST_M: f32 = 1.5;
/// How far from the ring's outer edge the give-way line lies, and how
/// deep and long its dashes are.
const LINE_OUT_M: f32 = 0.4;
const DASH_DEEP_M: f32 = 0.4;
const DASH_M: f32 = 0.5;
/// How far before the line the signs stand.
const SIGN_BACK_M: f32 = 4.0;

/// What the roundabouts of a route are drawn with: their islands, the
/// lines of their entries and their signs.
pub fn roundabouts(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    if route.roundabouts.is_empty() {
        return m;
    }
    let (line, ways) = (Line::of(route), Ways::of(route));
    let houses = Houses::of(&route.buildings);
    // Where a sign may stand: beyond all that lies beside the route's
    // road, off the other roads, the houses and the water.
    let clear = |p: Vec2| {
        line.off(p.x, p.y).is_none_or(|(d, k, _)| {
            let beside = route.beside(k);
            let taken = [
                beside.edge + route.shoulder_at(k),
                beside.walk.1,
                beside.park.map_or(0.0, |park| park.1),
            ]
            .into_iter()
            .fold(0.0, f32::max);
            d > taken + 0.6
        }) && !ways.within(p.x, p.y, |way| {
            (way.kind != Way::STREAM).then_some(way.width / 2.0 + 0.6)
        }) && !houses.within(p.x, p.y, 0.6)
            && cover_at(route, p) != Some(Cover::Water)
    };
    let mut ends = None;
    for roundabout in &route.roundabouts {
        let inner = island_radius(route, roundabout);
        let entries = entries(route, roundabout, &mut ends);
        if inner >= SMALLEST_M {
            island(&mut m, route, roundabout, inner);
            furnish(&mut m, route, roundabout, inner, &entries);
        }
        for entry in entries {
            give_way(&mut m, &entry);
            if let Some((spot, turn)) = sign_spot(&entry, &clear) {
                let foot = Vec3::new(spot.x, route.grid.height(spot.x, spot.y), spot.y);
                signs(&mut m, foot, turn);
            }
        }
    }
    m
}

/// How far out from its middle a roundabout's island goes: to the inner
/// edge of its ring, and short of the route's road where the route goes
/// round closer.
pub fn island_radius(route: &Route, roundabout: &Roundabout) -> f32 {
    let middle = Vec2::from(roundabout.middle);
    let mut inner = roundabout.radius - roundabout.width / 2.0;
    let n = route.line.len();
    let segments = if route.closed { n } else { n - 1 };
    for k in 0..segments {
        let (a, b) = (route.line[k], route.line[(k + 1) % n]);
        let (a, b) = (Vec2::new(a[0], a[1]), Vec2::new(b[0], b[1]));
        if a.distance(middle) > roundabout.radius + roundabout.width + 10.0 {
            continue;
        }
        let d = crate::route::to_segment(middle, a, b);
        inner = inner.min(d - route.half_width_at(k).max(route.half_width_at((k + 1) % n)) - 0.4);
    }
    inner
}

/// The island: a kerb all round, an apron of setts inside it where it is
/// large, and a mound of grass, all on the ground as it slopes.
fn island(m: &mut FlatMesh, route: &Route, roundabout: &Roundabout, inner: f32) {
    let middle = Vec2::from(roundabout.middle);
    let g = &route.grid;
    let sides = ((inner * 1.5).ceil() as usize).clamp(16, 48);
    let road = |p: Vec2| g.height(p.x, p.y) + lift_of(Way::ROAD);
    let around = |r: f32, s: usize| {
        let a = s as f32 / sides as f32 * TAU;
        middle + Vec2::new(a.cos(), a.sin()) * r
    };
    let mound = if inner > 4.0 { 0.5 } else { 0.15 };
    let top = |p: Vec2| {
        let r = (p.distance(middle) / inner).min(1.0);
        road(p) + KERB_UP_M + mound * (1.0 - r * r)
    };
    let at = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let kerb = rgb(KERB);
    let grass = rgb(grass_of(route.climate));
    // The kerb, facing out.
    for s in 0..sides {
        let (a, b) = (around(inner, s), around(inner, s + 1));
        let out = ((a + b) / 2.0 - middle).normalize_or(Vec2::X);
        m.quad_facing(
            at(a, road(a) - 0.05),
            at(b, road(b) - 0.05),
            at(b, top(b)),
            at(a, top(a)),
            Vec3::new(out.x, 0.0, out.y),
            kerb,
        );
    }
    // Rings inwards, then a fan to the middle.
    let apron = if inner > 4.0 { inner - APRON_M } else { inner };
    let mut rings = vec![(inner, rgb(SETTS)), (apron, grass)];
    let more = ((apron / 2.5).ceil() as usize).clamp(1, 6);
    rings.extend((1..more).map(|i| (apron * (1.0 - i as f32 / more as f32), grass)));
    for pair in rings.windows(2) {
        let ((outer, color), (within, _)) = (pair[0], pair[1]);
        if outer - within < 1e-3 {
            continue;
        }
        for s in 0..sides {
            let (a, b) = (around(outer, s), around(outer, s + 1));
            let (c, d) = (around(within, s + 1), around(within, s));
            m.quad_facing(
                at(a, top(a)),
                at(b, top(b)),
                at(c, top(c)),
                at(d, top(d)),
                Vec3::Y,
                color,
            );
        }
    }
    let last = rings.last().map_or(apron, |ring| ring.0);
    for s in 0..sides {
        let (a, b) = (around(last, s), around(last, s + 1));
        m.tri_facing(
            at(middle, top(middle)),
            at(a, top(a)),
            at(b, top(b)),
            Vec3::Y,
            grass,
        );
    }
}

/// An island this wide has a balise facing each entry, a bed of shrubs,
/// trees, and now and then a sculpture, metres of radius.
const BALISES_FROM_M: f32 = 2.5;
const BED_FROM_M: f32 = 4.5;
const TREES_FROM_M: f32 = 6.0;
const SCULPTURE_FROM_M: f32 = 8.0;

/// What stands on an island: as large as it is, a bed of shrubs round
/// its middle, cypresses (olive trees in the south) or, on the largest
/// now and then, a sculpture on its plinth; and at its edge, facing each
/// road that comes in, a blue balise whose chevron points the way round
/// (to the right: one goes round anticlockwise).
fn furnish(
    m: &mut FlatMesh,
    route: &Route,
    roundabout: &Roundabout,
    inner: f32,
    entries: &[Entry],
) {
    let middle = Vec2::from(roundabout.middle);
    let g = &route.grid;
    let mound = if inner > 4.0 { 0.5 } else { 0.15 };
    let ground = |p: Vec2| {
        let r = (p.distance(middle) / inner).min(1.0);
        Vec3::new(
            p.x,
            g.height(p.x, p.y) + lift_of(Way::ROAD) + KERB_UP_M + mound * (1.0 - r * r),
            p.y,
        )
    };
    let seed =
        (roundabout.middle[0].to_bits() ^ roundabout.middle[1].to_bits().rotate_left(11)) >> 3;
    if inner >= BALISES_FROM_M {
        for entry in entries {
            let toward = (entry.at - middle).normalize_or(Vec2::X);
            let at = middle + toward * (inner - 0.6);
            crate::heritage::bend_balise(m, ground(at), facing(toward), true);
        }
    }
    if inner < BED_FROM_M {
        return;
    }
    // A bed of mulch round the middle, shrubs along it.
    let bed = inner * 0.55;
    let sides = 24;
    let mulch = rgb(0x6b513b);
    for s in 0..sides {
        let (a0, a1) = (
            s as f32 / sides as f32 * TAU,
            (s + 1) as f32 / sides as f32 * TAU,
        );
        let ring = |r: f32, a: f32| middle + Vec2::new(a.cos(), a.sin()) * r;
        let lift = Vec3::Y * 0.03;
        m.quad_facing(
            ground(ring(bed + 0.9, a0)) + lift,
            ground(ring(bed + 0.9, a1)) + lift,
            ground(ring(bed - 0.9, a1)) + lift,
            ground(ring(bed - 0.9, a0)) + lift,
            Vec3::Y,
            mulch,
        );
    }
    let shrubs = ((TAU * bed / 1.6) as u32).clamp(6, 40);
    let greens = [0x4f7a3c, 0x5d8a46, 0x3f6b3a];
    let blooms = [0xb04a6e, 0xd9a43b, 0x8f6cc0];
    for k in 0..shrubs {
        let a = k as f32 / shrubs as f32 * TAU + 0.3 * dice(seed, k);
        let p = middle + Vec2::new(a.cos(), a.sin()) * (bed + 0.5 * (dice(seed ^ 0x51, k) - 0.5));
        let size = 0.45 + 0.35 * dice(seed ^ 0x52, k);
        let color = if dice(seed ^ 0x53, k) < 0.2 {
            rgb(*blooms
                .get((dice(seed ^ 0x54, k) * 3.0) as usize)
                .unwrap_or(&blooms[0]))
        } else {
            rgb(*greens
                .get((dice(seed ^ 0x55, k) * 3.0) as usize)
                .unwrap_or(&greens[0]))
        };
        m.icosahedron(
            ground(p) + Vec3::Y * size * 0.6,
            Vec3::new(size, size * 0.75, size),
            color,
            crate::route::brighten(color, 1.12),
        );
    }
    if inner < TREES_FROM_M {
        return;
    }
    let top = ground(middle);
    if inner >= SCULPTURE_FROM_M && dice(seed, 99) < 0.5 {
        sculpture(m, top, (dice(seed, 98) * 3.0) as u32, inner, seed);
        return;
    }
    // Trees in the middle: cypresses, or olive trees in the south.
    let count = if inner > 10.0 { 3 } else { 1 };
    for k in 0..count {
        let a = k as f32 / count as f32 * TAU + dice(seed, 97);
        let p = if count == 1 {
            middle
        } else {
            middle + Vec2::new(a.cos(), a.sin()) * inner * 0.22
        };
        let foot = ground(p);
        if route.climate.south() {
            let (bark, leaves) = (rgb(0x7a6a58), rgb(0x8a9a6a));
            m.beam(foot, foot + Vec3::new(0.3, 1.8, 0.2), 0.22, bark);
            m.icosahedron(
                foot + Vec3::Y * 2.6,
                Vec3::new(1.8, 1.1, 1.8),
                leaves,
                crate::route::brighten(leaves, 1.1),
            );
        } else {
            let tall = 5.0 + 2.5 * dice(seed ^ 0x61, k);
            let green = rgb(0x3a5e3c);
            m.cone(foot + Vec3::Y * 0.3, 0.9, tall, 8, 0.0, green);
        }
    }
}

/// A sculpture on its plinth in an island's middle, one of a few of the
/// game's own: a wheel of steel on its edge (a cyclist's wink), stones
/// stacked, an arch of weathering steel.
fn sculpture(m: &mut FlatMesh, foot: Vec3, kind: u32, inner: f32, seed: u32) {
    let stone = rgb(0xc9c2b2);
    let plinth = (inner * 0.12).clamp(0.9, 1.6);
    m.cuboid(
        foot + Vec3::Y * 0.3,
        Vec3::new(plinth, 0.3, plinth),
        Quat::from_rotation_y(dice(seed, 90) * TAU),
        stone,
    );
    let base = foot + Vec3::Y * 0.6;
    let turn = dice(seed, 91) * TAU;
    let along = Vec3::new(turn.cos(), 0.0, turn.sin());
    match kind {
        0 => {
            // A wheel on its edge: rim, hub and spokes.
            let (steel, r) = (rgb(0x8c9196), 2.4);
            let centre = base + Vec3::Y * (r + 0.1);
            let at = |a: f32, radius: f32| {
                centre + along * a.cos() * radius + Vec3::Y * a.sin() * radius
            };
            for s in 0..24 {
                let (a0, a1) = (s as f32 / 24.0 * TAU, (s + 1) as f32 / 24.0 * TAU);
                m.beam(at(a0, r), at(a1, r), 0.12, steel);
            }
            for s in 0..12 {
                let a = s as f32 / 12.0 * TAU;
                m.beam(centre, at(a, r), 0.03, steel);
            }
            m.beam(base, centre, 0.1, steel);
            m.icosahedron(centre, Vec3::splat(0.18), steel, steel);
        }
        1 => {
            // Stones stacked, each turned a little.
            let mut y = 0.0;
            for k in 0..4 {
                let size = 0.9 - 0.15 * k as f32;
                let h = 0.35 + 0.1 * dice(seed, 92 + k);
                m.cuboid(
                    base + Vec3::Y * (y + h / 2.0),
                    Vec3::new(size, h / 2.0, size * 0.8),
                    Quat::from_rotation_y(turn + 0.4 * k as f32),
                    crate::route::brighten(rgb(0xb7ad99), 0.9 + 0.2 * dice(seed, 96 + k)),
                );
                y += h;
            }
        }
        _ => {
            // An arch of weathering steel.
            let (rust, r) = (rgb(0x9b5a3a), 2.2);
            let at = |a: f32| base + along * a.cos() * r + Vec3::Y * a.sin() * r * 1.3;
            for s in 0..16 {
                let (a0, a1) = (
                    s as f32 / 16.0 * std::f32::consts::PI,
                    (s + 1) as f32 / 16.0 * std::f32::consts::PI,
                );
                m.beam(at(a0), at(a1), 0.28, rust);
            }
        }
    }
}

/// Where a road comes into a ring: the middle of its line there, the way
/// it comes in (a unit vector), how far its line goes to the right of its
/// middle and to the left (the lanes that come in), how high the road is
/// there, and how far beyond its edge on the right its signs may stand.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub at: Vec2,
    pub comes: Vec2,
    pub right: f32,
    pub left: f32,
    pub y: f32,
    pub edge: f32,
}

/// Whether a way is a piece of a roundabout's ring: all of it on the ring.
pub fn on_a_ring(roundabout: &Roundabout, way: &Way) -> bool {
    let middle = Vec2::from(roundabout.middle);
    way.points.iter().all(|p| {
        (Vec2::from(*p).distance(middle) - roundabout.radius).abs() < roundabout.width / 2.0 + 1.5
    })
}

/// The entries of a roundabout: the roads that end on its ring (but for
/// those that go out only), and the route where it comes onto it.
pub fn entries(route: &Route, roundabout: &Roundabout, ends: &mut Option<Ends>) -> Vec<Entry> {
    let middle = Vec2::from(roundabout.middle);
    let outer = roundabout.radius + roundabout.width / 2.0;
    let mut found = Vec::new();
    for way in &route.ways {
        if way.kind != Way::ROAD || way.heights.is_some() || way.points.len() < 2 {
            continue;
        }
        let points: Vec<Vec2> = way.points.iter().map(|p| Vec2::from(*p)).collect();
        if on_a_ring(roundabout, way) {
            continue;
        }
        // Its profile only for an end on the ring: worked out for every
        // road at every roundabout, it took minutes on a large town.
        let mut profile: Option<Vec<Vec3>> = None;
        for (end, before, last) in [
            (points[0], points[1], false),
            (points[points.len() - 1], points[points.len() - 2], true),
        ] {
            let d = end.distance(middle);
            if d > outer + 2.5 || d < roundabout.radius - roundabout.width {
                continue;
            }
            // Traffic in the order of its points (1), against it (-1), or
            // both ways.
            let into_it = if last { 1 } else { -1 };
            if way.oneway == -into_it {
                continue;
            }
            let at = middle + (end - middle).normalize_or(Vec2::X) * (outer + LINE_OUT_M);
            let comes = (end - before)
                .normalize_or(middle - at)
                .lerp((middle - at).normalize_or(Vec2::X), 0.5);
            let comes = comes.normalize_or(Vec2::X);
            let half = way.width / 2.0;
            let y = profile
                .get_or_insert_with(|| way_line_in(route, way, ends))
                .iter()
                .min_by(|a, b| {
                    let d = |p: &&Vec3| Vec2::new(p.x, p.z).distance(at);
                    d(a).total_cmp(&d(b))
                })
                .map_or(route.grid.height(at.x, at.y), |p| p.y)
                + lift_of(Way::ROAD)
                + 0.015;
            found.push(Entry {
                at,
                comes,
                right: half - 0.2,
                left: if way.oneway == 0 { -0.15 } else { half - 0.2 },
                y,
                edge: half,
            });
        }
    }
    // The route: where its line crosses into the ring.
    let n = route.line.len();
    let segments = if route.closed { n } else { n - 1 };
    let point = |k: usize| Vec2::new(route.line[k % n][0], route.line[k % n][1]);
    for k in 0..segments {
        let (a, b) = (point(k), point(k + 1));
        let (da, db) = (a.distance(middle), b.distance(middle));
        let ring = outer + LINE_OUT_M;
        if !(da >= ring && db < ring) {
            continue;
        }
        let t = (da - ring) / (da - db).max(1e-4);
        let at = a.lerp(b, t);
        let y = route.line[k][2] + (route.line[(k + 1) % n][2] - route.line[k][2]) * t + 0.055;
        let half = route.half_width_at(k);
        found.push(Entry {
            at,
            comes: heading(route, k),
            right: half - 0.2,
            left: -0.15,
            y,
            edge: half + route.shoulder_at(k),
        });
    }
    found
}

/// The line an entry gives way at: dashes across the lanes that come in.
fn give_way(m: &mut FlatMesh, entry: &Entry) {
    let paint = rgb(PAINT);
    let across = Vec2::new(-entry.comes.y, entry.comes.x);
    let width = entry.right + entry.left;
    if width < DASH_M {
        return;
    }
    let dashes = ((width + DASH_M) / (2.0 * DASH_M)).floor().max(1.0) as usize;
    let used = dashes as f32 * 2.0 * DASH_M - DASH_M;
    let from = -entry.left + (width - used) / 2.0;
    for i in 0..dashes {
        let a = from + i as f32 * 2.0 * DASH_M;
        let corner = |along: f32, out: f32| {
            let p = entry.at + across * out - entry.comes * along;
            Vec3::new(p.x, entry.y, p.y)
        };
        m.quad_facing(
            corner(0.0, a),
            corner(0.0, a + DASH_M),
            corner(DASH_DEEP_M, a + DASH_M),
            corner(DASH_DEEP_M, a),
            Vec3::Y,
            paint,
        );
    }
}

/// Where an entry's signs stand: on its right, a few metres before its
/// line, beyond its edge and all beside it; turned to who comes. None
/// where nothing is clear.
fn sign_spot(entry: &Entry, clear: &dyn Fn(Vec2) -> bool) -> Option<(Vec2, f32)> {
    let across = Vec2::new(-entry.comes.y, entry.comes.x);
    for back in [
        SIGN_BACK_M,
        SIGN_BACK_M + 3.0,
        SIGN_BACK_M + 6.0,
        SIGN_BACK_M - 2.0,
    ] {
        for out in [1.0, 1.8, 2.8] {
            let spot = entry.at - entry.comes * back + across * (entry.edge + out);
            if clear(spot) && clear(spot + entry.comes * 0.4) && clear(spot - entry.comes * 0.4) {
                let looks = (-entry.comes - across * 0.3).normalize_or(-entry.comes);
                return Some((spot, facing(-looks)));
            }
        }
    }
    None
}

/// A post with a roundabout's two signs, one above the other: the
/// triangle of a roundabout ahead (its three arrows going round), and
/// below it the triangle upside down that says give way. Their faces turn
/// to local +z, turned by `turn`; the post stands at `foot`, a little into
/// the ground.
pub fn signs(m: &mut FlatMesh, foot: Vec3, turn: f32) {
    let pt = |x: f32, y: f32, z: f32| place(foot, turn, Vec3::new(x, y, z));
    let out = Quat::from_rotation_y(turn) * Vec3::Z;
    let (red, white, black, grey) = (rgb(SIGN_RED), rgb(SIGN_WHITE), rgb(0x1d1d1f), rgb(0x8c9196));
    m.beam(pt(0.0, -0.3, -0.04), pt(0.0, 2.8, -0.04), 0.07, grey);
    const SIDE: f32 = 0.8;
    // A border of seven centimetres: the same middle, a smaller side.
    let inside = SIDE - 0.07 * 6.0 / 3f32.sqrt();
    for (y, up) in [(1.7, false), (2.4, true)] {
        let tri = |m: &mut FlatMesh, side: f32, z: f32, toward: Vec3, color: [f32; 4]| {
            let [a, b, c] = triangle(0.0, y, side, up);
            m.tri_facing(
                pt(a.x, a.y, z),
                pt(b.x, b.y, z),
                pt(c.x, c.y, z),
                toward,
                color,
            );
        };
        tri(m, SIDE, -0.005, -out, grey);
        tri(m, SIDE, 0.0, out, red);
        tri(m, inside, 0.006, out, white);
    }
    // Three arrows going round, as who faces the sign sees them: the
    // other way from the clock.
    let (cx, cy, r) = (0.0, 2.38, 0.09);
    let on = |a: f32, z: f32| pt(cx + r * a.cos(), cy + r * a.sin(), z);
    for i in 0..3 {
        let start = (90.0 + 120.0 * i as f32).to_radians();
        let steps = 4;
        let span = 75f32.to_radians();
        for s in 0..steps {
            let (a, b) = (
                start + span * s as f32 / steps as f32,
                start + span * (s + 1) as f32 / steps as f32,
            );
            m.beam(on(a, 0.012), on(b, 0.012), 0.022, black);
        }
        // Its head: a little triangle along the circle, where it ends.
        let end = start + span;
        let tangent = Vec2::new(-end.sin(), end.cos());
        let normal = Vec2::new(end.cos(), end.sin());
        let tip = Vec2::new(cx, cy) + normal * r + tangent * 0.045;
        let base = Vec2::new(cx, cy) + normal * r;
        let (l, rr) = (base + normal * 0.03, base - normal * 0.03);
        m.tri_facing(
            pt(tip.x, tip.y, 0.012),
            pt(l.x, l.y, 0.012),
            pt(rr.x, rr.y, 0.012),
            out,
            black,
        );
    }
}

/// The red and the white of a road sign.
const SIGN_RED: u32 = 0xc2202b;
const SIGN_WHITE: u32 = 0xf4f2ec;

/// The corners of a triangle `side` metres a side round (x, y), its point
/// up or down.
pub fn triangle(x: f32, y: f32, side: f32, up: bool) -> [Vec2; 3] {
    let h = side * 3f32.sqrt() / 2.0;
    let (apex, base) = if up {
        (y + h * 2.0 / 3.0, y - h / 3.0)
    } else {
        (y - h * 2.0 / 3.0, y + h / 3.0)
    };
    [
        Vec2::new(x - side / 2.0, base),
        Vec2::new(x + side / 2.0, base),
        Vec2::new(x, apex),
    ]
}

/// A point of a sign in its own frame (x across, y up, z out of its face),
/// in the world's.
fn place(foot: Vec3, turn: f32, p: Vec3) -> Vec3 {
    foot + Quat::from_rotation_y(turn) * p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::{PAVEMENT, road};

    /// A route that comes from the west along a road, goes round a
    /// roundabout (its middle at (100, 60), twelve metres round, six wide)
    /// with its island on its left, and leaves it east; a road comes into
    /// the ring from the south, and the ring's other pieces are ways.
    fn round_one() -> Route {
        use base64::Engine;
        let encode = |data: &[u8]| base64::engine::general_purpose::STANDARD.encode(data);
        let (cx, cz, r) = (100.0f32, 60.0f32, 12.0f32);
        let mut corners: Vec<Vec2> = vec![Vec2::new(10.0, 60.0), Vec2::new(cx - r - 6.0, 60.0)];
        for i in 0..=12 {
            let a = (180.0 + 15.0 * i as f32).to_radians();
            corners.push(Vec2::new(cx + r * a.cos(), cz + r * a.sin()));
        }
        corners.extend([Vec2::new(cx + r + 6.0, 60.0), Vec2::new(190.0, 60.0)]);
        let mut line = Vec::new();
        let mut left = 0.0;
        for pair in corners.windows(2) {
            let length = pair[0].distance(pair[1]);
            let mut d = left;
            while d < length {
                let p = pair[0].lerp(pair[1], d / length);
                line.push(format!("[{},{},5]", p.x, p.y));
                d += 4.0;
            }
            left = d - length;
        }
        let length = 4.0 * (line.len() - 1) as f32;
        let ring: Vec<String> = (0..=24)
            .map(|i| {
                let a = (15.0 * i as f32).to_radians();
                format!("[{},{}]", cx + r * a.cos(), cz + r * a.sin())
            })
            .collect();
        let (nx, nz) = (20usize, 12usize);
        let heights: Vec<u8> = (0..(nx + 1) * (nz + 1))
            .flat_map(|_| 50i16.to_le_bytes())
            .collect();
        let json = format!(
            r#"{{"format":1,"name":"Giratoire","closed":false,"length":{length},"climb":0,"base":5,
               "line":[{}],
               "grid":{{"x0":0,"z0":0,"cell":10,"nx":{nx},"nz":{nz},"heights":"{}","cover":"{}","detail":"{}"}},
               "buildings":[],"trees":[],"landmarks":[],"wires":[],"signs":[],
               "roads":[{{"kind":0,"width":6,"points":[{}],"lanes":1,"oneway":1}},
                        {{"kind":0,"width":5,"points":[[100,110],[100,90],[100,72]],"lanes":2}}],
               "roundabouts":[[{cx},{cz},{r},6]]}}"#,
            line.join(","),
            encode(&heights),
            encode(&vec![0u8; nx * nz]),
            encode(&vec![0u8; nx * nz]),
            ring.join(","),
        );
        Route::parse(&json).unwrap()
    }

    fn same(a: [f32; 4], b: u32) -> bool {
        let b = rgb(b);
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5)
    }

    #[test]
    fn a_roundabout_has_its_island_its_lines_and_its_signs() {
        let route = round_one();
        let [roundabout] = route.roundabouts[..] else {
            panic!("{:?}", route.roundabouts)
        };
        let middle = Vec2::from(roundabout.middle);
        // Its island reaches the ring's inner edge, short of the route.
        let inner = island_radius(&route, &roundabout);
        assert!(inner > 7.0 && inner <= 9.0, "{inner}");
        // Two roads come in: the route from the west, the street from the
        // south; the route going out east and the ring itself do not.
        let entries = entries(&route, &roundabout, &mut None);
        assert_eq!(entries.len(), 2, "{entries:?}");
        let west = entries
            .iter()
            .find(|e| e.at.x < 90.0)
            .expect("the route's entry");
        let south = entries
            .iter()
            .find(|e| e.at.y > 70.0)
            .expect("the street's");
        assert!(west.comes.x > 0.9 && south.comes.y < -0.9);
        let drawn = roundabouts(&route);
        let middle_of = |face: &[Vec3; 3]| {
            let c = (face[0] + face[1] + face[2]) / 3.0;
            (Vec2::new(c.x, c.z), c.y)
        };
        // Grass on a mound behind a kerb, nothing of it on the road.
        let line = Line::of(&route);
        let mut grass = 0;
        for (face, color) in drawn.faces() {
            let (p, y) = middle_of(&face);
            if same(color, grass_of(route.climate)) {
                grass += 1;
                assert!(p.distance(middle) < inner + 0.01 && y > 5.2, "{p} {y}");
            }
            if same(color, KERB) || same(color, SETTS) || same(color, grass_of(route.climate)) {
                let (d, k, _) = line.off(p.x, p.y).unwrap();
                assert!(d > route.half_width_at(k), "{p} on the road");
            }
        }
        assert!(grass > 16);
        // On it, a balise facing each road that comes in, a bed of shrubs;
        // all of it on the island.
        let balise_faces: Vec<Vec2> = drawn
            .faces()
            .filter(|(_, color)| same(*color, 0x1b4f9c))
            .map(|(face, _)| middle_of(&face).0)
            .collect();
        for entry in &entries {
            let toward = (entry.at - middle).normalize();
            assert!(
                balise_faces
                    .iter()
                    .any(|p| (*p - middle).normalize().dot(toward) > 0.95),
                "no balise facing {entry:?}"
            );
        }
        let mulch = drawn.faces().filter(|(_, c)| same(*c, 0x6b513b)).count();
        assert!(mulch >= 24, "{mulch}");
        for (face, color) in drawn.faces() {
            if same(color, 0x6b513b) || same(color, 0x1b4f9c) {
                assert!(middle_of(&face).0.distance(middle) < inner, "{face:?}");
            }
        }
        // Each entry's dashes across its lanes that come in, and its signs
        // on its right, before it.
        for entry in [west, south] {
            let right = Vec2::new(-entry.comes.y, entry.comes.x);
            let dashes = drawn
                .faces()
                .filter(|(face, color)| {
                    same(*color, PAINT) && middle_of(face).0.distance(entry.at) < 3.5
                })
                .count();
            assert!(dashes >= 4, "{entry:?}: {dashes}");
            let signs = drawn.faces().filter(|(face, color)| {
                let p = middle_of(face).0;
                same(*color, SIGN_RED)
                    && (p - entry.at).dot(right) > entry.edge
                    && (p - entry.at).dot(entry.comes) < 0.0
                    && p.distance(entry.at) < 15.0
            });
            assert!(signs.count() >= 2, "{entry:?}");
        }
        // The route has no dashes in its middle round the ring.
        let road = road(&route);
        let painted_round: Vec<Vec2> = road
            .faces()
            .filter(|(face, color)| {
                let p = middle_of(face).0;
                same(*color, PAINT)
                    && (p.distance(middle) - roundabout.radius).abs() < 0.5
                    && !same(*color, PAVEMENT)
            })
            .map(|(face, _)| middle_of(&face).0)
            .collect();

        assert!(painted_round.is_empty(), "{painted_round:?}");
    }

    #[test]
    fn a_loop_whose_road_has_two_lanes_where_it_starts_is_drawn() {
        // The point after a loop's last is its first: none beyond (0.45.0
        // read one there, and the Route des Crêtes did not load).
        let mut route = round_one();
        route.closed = true;
        assert!(road(&route).triangle_count() > 0);
        route.roundabouts.clear();
        assert!(road(&route).triangle_count() > 0);
    }

    #[test]
    fn a_file_without_roundabouts_draws_none() {
        let mut route = round_one();
        route.roundabouts.clear();
        assert_eq!(roundabouts(&route).triangle_count(), 0);
    }
}
