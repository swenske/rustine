//! What a barn, a shed or a garage near the road has in its walls. Data
//! tell them from houses, and they were drawn blind: a village street had
//! walls of stone 7 m high without a door. A small low one is a garage:
//! its door (two where it is wide) on the wall towards the road, a small
//! window here and there. A larger one is a barn: a gate of planks in two
//! leaves, a loft's shutter over it where it is high, and on its other
//! walls a few small openings, one at least on any that is not short. A
//! great shed of sheet metal has a sliding gate, and a strip of clear
//! sheets under its gutter. All of it stands on the ground in front of
//! the wall, as a house's doors do; drawn from the building's own number,
//! the same at every ride.

use glam::{Vec2, Vec3};
use rustine_world::{Building, Style};

use crate::geometry::{FlatMesh, Matter, made_of, rgb};
use crate::route::{Ground, brighten, chance};

/// A wall: from and to at its foot, the way out, and how far its middle
/// is from the road (`f32::MAX` far from it).
pub(crate) struct Wall {
    pub from: Vec3,
    pub to: Vec3,
    pub out: Vec3,
    pub road_m: f32,
}

/// Behind its small panes nobody lights a lamp: not a house's glass.
const PANE: u32 = 0x3a444e;
const FRAME: u32 = 0xa79d8c;
/// The least a wall is long for an opening of its own, metres.
const LONG_M: f32 = 3.2;

/// One wall being given its openings.
struct Face<'a, 'b> {
    m: &'a mut FlatMesh,
    wall: &'b Wall,
    along: Vec3,
    length: f32,
    eaves: f32,
    ground: Ground<'b>,
}

impl Face<'_, '_> {
    /// A plane pane `wide` and `high`, its foot at height `y`, `off` out
    /// of the wall.
    fn pane(&mut self, centre: f32, y: f32, wide: f32, high: f32, off: f32, color: [f32; 4]) {
        let a =
            (self.wall.from + self.along * (centre - wide / 2.0)).with_y(y) + self.wall.out * off;
        let b = a + self.along * wide;
        let up = Vec3::Y * high;
        self.m
            .quad_facing(a, b, b + up, a + up, self.wall.out, color);
    }

    /// The highest ground in front of an opening.
    fn step(&self, centre: f32, wide: f32) -> f32 {
        [-0.5f32, 0.0, 0.5]
            .into_iter()
            .map(|t| {
                let at = self.wall.from + self.along * (centre + t * wide) + self.wall.out * 0.5;
                (self.ground)(at.x, at.z)
            })
            .fold(self.wall.from.y, f32::max)
    }

    /// A door on the ground, as high as the wall leaves room for: its
    /// foot and its height, none where it would be too low to go in by.
    fn door(&self, centre: f32, wide: f32, high: f32) -> Option<(f32, f32)> {
        let foot = self.step(centre, wide) - 0.02;
        let high = high.min(self.eaves - 0.2 - foot);
        (high >= 1.7).then_some((foot, high))
    }

    /// A gate of planks in two leaves, under its lintel.
    fn gate(&mut self, centre: f32, wide: f32, high: f32, color: [f32; 4]) -> Option<f32> {
        let (foot, high) = self.door(centre, wide, high)?;
        self.pane(centre, foot, wide + 0.36, high + 0.22, 0.03, rgb(FRAME));
        for side in [-1.0f32, 1.0] {
            let leaf = wide / 2.0 - 0.03;
            let at = centre + side * wide / 4.0;
            self.pane(at, foot, leaf, high, 0.05, made_of(color, Matter::Wood));
            // Its two iron hinges.
            for up in [0.18, 0.78] {
                let hinge = centre + side * (wide / 2.0 - 0.35);
                self.pane(hinge, foot + high * up, 0.6, 0.07, 0.06, rgb(0x2e2c2a));
            }
        }
        Some(foot + high)
    }

    /// A garage's door: panels from side to side.
    fn garage(&mut self, centre: f32, wide: f32, color: [f32; 4]) {
        let Some((foot, high)) = self.door(centre, wide, 2.1) else {
            return;
        };
        self.pane(centre, foot, wide + 0.2, high + 0.1, 0.03, rgb(FRAME));
        self.pane(centre, foot, wide, high, 0.05, color);
        for k in 1..4 {
            let y = foot + high * k as f32 / 4.0;
            self.pane(
                centre,
                y - 0.02,
                wide - 0.06,
                0.035,
                0.06,
                brighten(color, 0.72),
            );
        }
    }

    /// A door for whoever walks in.
    fn wicket(&mut self, centre: f32, color: [f32; 4]) {
        if let Some((foot, high)) = self.door(centre, 0.95, 2.0) {
            self.pane(centre, foot, 1.15, high + 0.1, 0.03, rgb(FRAME));
            self.pane(centre, foot, 0.95, high, 0.05, made_of(color, Matter::Wood));
        }
    }

    /// A small window, `up` metres over the foot of the wall or the
    /// ground in front of it; whether there is room for it.
    fn window(&mut self, centre: f32, up: f32, wide: f32, high: f32) -> bool {
        let y = (self.wall.from.y + 0.4 + up).max(self.step(centre, wide) + 0.9);
        if y + high > self.eaves - 0.2 {
            return false;
        }
        self.pane(centre, y - 0.1, wide + 0.2, high + 0.2, 0.03, rgb(FRAME));
        self.pane(centre, y, wide, high, 0.05, rgb(PANE));
        // Its cross bars.
        self.pane(centre, y, 0.05, high, 0.06, rgb(0xd9d2c4));
        self.pane(
            centre,
            y + high / 2.0 - 0.025,
            wide,
            0.05,
            0.06,
            rgb(0xd9d2c4),
        );
        true
    }
}

/// Gives the walls of building `b` (`n`: its number) their openings: its
/// eaves at `eaves`, `area` square metres on the ground.
pub(crate) fn openings(
    m: &mut FlatMesh,
    walls: &[Wall],
    b: &Building,
    eaves: f32,
    area: f32,
    n: u32,
    ground: Ground<'_>,
) {
    let length = |wall: &Wall| wall.from.distance(wall.to);
    // Its door on the wall nearest to the road, else on its longest.
    let main = (0..walls.len())
        .filter(|k| length(&walls[*k]) >= 1.6)
        .min_by(|a, b| {
            let key = |k: usize| (walls[k].road_m, -length(&walls[k]));
            let ((da, la), (db, lb)) = (key(*a), key(*b));
            da.total_cmp(&db).then(la.total_cmp(&lb))
        });
    let pick = |colors: &[u32], salt: u32| {
        rgb(colors[(chance(n, salt) * colors.len() as f32) as usize % colors.len()])
    };
    let of_stone = matches!(b.3.walls[0], Style::STONE | Style::MILLSTONE);
    let small = b.1 < 3.6 && area < 90.0;
    let of_metal = area > 350.0 && !of_stone;
    let wood = pick(&[0x7a5a3c, 0x5f6b4e, 0x6d4634, 0x59636b, 0x8a6f50], 71);
    for (k, wall) in walls.iter().enumerate() {
        let long = length(wall);
        if long < 1.6 {
            continue;
        }
        let mut face = Face {
            along: (wall.to - wall.from) / long,
            length: long,
            m: &mut *m,
            wall,
            eaves,
            ground,
        };
        let front = main == Some(k);
        if small {
            if front {
                let color = pick(&[0xdedacf, 0xb9b4a8, 0x8b6a49, 0x6f7d6a, 0x8d959c], 72);
                if long >= 6.0 {
                    face.garage(long * 0.27, 2.4, color);
                    face.garage(long * 0.73, 2.4, color);
                } else if long >= 2.9 {
                    face.garage(long / 2.0, 2.4, color);
                } else {
                    face.wicket(long / 2.0, wood);
                }
            } else if long >= LONG_M && chance(n + k as u32, 73) < 0.5 {
                face.window(long / 2.0, 1.2, 0.8, 0.55);
            }
            continue;
        }
        if of_metal {
            if front {
                let steel = pick(&[0x9aa2a6, 0x7f8f86, 0x8c7f70], 74);
                let wide = (long - 1.0).min(4.6);
                if let Some((foot, high)) = face.door(long / 2.0, wide, 4.2) {
                    face.pane(long / 2.0, foot, wide, high, 0.05, steel);
                    // The rail it slides on.
                    face.pane(
                        long / 2.0,
                        foot + high,
                        (wide * 2.0).min(long),
                        0.12,
                        0.07,
                        rgb(0x5c6266),
                    );
                }
            }
            if long >= 6.0 && b.1 >= 4.0 {
                let y = eaves - 1.15;
                if y > face.step(long / 2.0, long) + 3.0 || !front {
                    face.pane(long / 2.0, y, long - 1.2, 0.75, 0.04, rgb(0xc4cdc9));
                }
            }
            continue;
        }
        let mut taken: Option<(f32, f32)> = None;
        if front {
            let wide = (long - 0.8).min(3.1);
            let centre = if long > 8.0 {
                long * if chance(n, 75) < 0.5 { 0.33 } else { 0.67 }
            } else {
                long / 2.0
            };
            let top = if wide >= 2.0 {
                face.gate(centre, wide, 3.3, wood)
            } else {
                face.wicket(long / 2.0, wood);
                None
            };
            taken = Some((centre - wide / 2.0 - 0.7, centre + wide / 2.0 + 0.7));
            // The loft's shutter over its gate.
            if let Some(top) = top.filter(|top| eaves - top > 2.2) {
                let y = top + 0.6;
                face.pane(centre, y - 0.1, 1.4, 1.5, 0.03, rgb(FRAME));
                face.pane(centre, y, 1.2, 1.3, 0.05, made_of(wood, Matter::Wood));
            }
        }
        // Small openings every few metres, on one floor or two.
        if long < LONG_M {
            continue;
        }
        let bays = (long / 4.2).round().max(1.0) as u32;
        let rows: &[f32] = if b.1 > 5.6 { &[1.2, 4.1] } else { &[1.2] };
        let mut any = front;
        for bay in 0..bays {
            let centre = (bay as f32 + 0.5) / bays as f32 * face.length;
            if taken.is_some_and(|(from, to)| (from..to).contains(&centre)) {
                continue;
            }
            for (row, up) in rows.iter().enumerate() {
                let salt = 76 + bay * 2 + row as u32;
                let must = !any && bay + 1 == bays;
                if must || chance(n + k as u32 * 31, salt) < 0.6 {
                    any |= face.window(centre, *up, 0.75, 0.8);
                }
            }
        }
    }
}

/// How far a wall's middle is from the road, a step out of it.
pub(crate) fn from_road(distance: impl Fn(Vec2) -> f32, from: Vec3, to: Vec3, out: Vec3) -> f32 {
    let p = (from + to) / 2.0 + out;
    distance(Vec2::new(p.x, p.z))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The openings of a building 10 m by 8, `tall` to its eaves, on flat
    /// ground, its first wall along the road.
    fn drawn(kind: u8, tall: f32) -> FlatMesh {
        let ring = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 8.0], [0.0, 8.0]];
        let b = Building(kind, tall, ring.clone(), Style::default());
        let walls: Vec<Wall> = (0..4)
            .map(|k| {
                let (a, c) = (ring[k], ring[(k + 1) % 4]);
                let (from, to) = (Vec3::new(a[0], -0.4, a[1]), Vec3::new(c[0], -0.4, c[1]));
                let middle = (from + to) / 2.0 - Vec3::new(5.0, -0.4, 4.0);
                Wall {
                    from,
                    to,
                    out: middle.with_y(0.0).normalize(),
                    road_m: 6.0 + 4.0 * k as f32,
                }
            })
            .collect();
        let mut m = FlatMesh::new();
        openings(&mut m, &walls, &b, tall, 80.0, 7, &|_, _| 0.0);
        m
    }

    #[test]
    fn a_barn_has_its_gate_on_the_road_and_no_long_wall_is_blind() {
        let barn = drawn(Building::SHED, 7.4);
        let on = |z: f32| {
            barn.corners()
                .filter(move |c| (c.z - z).abs() < 0.2)
                .collect::<Vec<_>>()
        };
        // Its gate, from the ground up, higher than a man, by the road.
        let gate = on(0.0);
        assert!(gate.iter().any(|c| c.y < 0.1) && gate.iter().any(|c| c.y > 3.0));
        // The wall across from it has a window at least.
        assert!(!on(8.0).is_empty());
        // Nothing above the eaves, nothing under the ground.
        assert!(barn.corners().all(|c| (-0.1..7.4).contains(&c.y)));
        // A low one is a garage: its door by the road.
        let garage = drawn(Building::SHED, 2.8);
        assert!(garage.triangle_count() > 0);
        assert!(garage.corners().all(|c| c.y < 2.8));
    }
}
