//! A board that says which lap the rider is on: a few metres after the
//! start of a loop, on its right, turned to the rider who comes (an
//! advertising board on its post in a street, or hung from a wall over the
//! pavement where the houses stand along it; a board under a little
//! wooden roof in the country, as at the edge of a wood), and the
//! scoreboard of the velodrome. A game shell writes the lap on its face.

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Cover, Houses, Line, Rails, Route, Way, Ways};

use crate::geometry::{FlatMesh, rgb};
use crate::life::{cover_at, facing, heading_at, right_of};
use crate::tr;
use crate::velodrome::RADIUS_M;

/// How far after the start of a loop the board stands at the soonest,
/// and how much further it may be, metres, where there is no room.
const AFTER_M: f32 = 25.0;
const FURTHER_M: f32 = 200.0;
/// Its room: how far from the strips beside the road it stands, and how
/// much free ground it needs around it.
const BACK_M: f32 = 0.9;
const ROOM_M: f32 = 1.4;
/// How wide a board hung from a wall is at most, and how high its middle
/// is: people walk under it.
const HANGING_M: f32 = 1.3;
const FROM_WALL_M: f32 = 0.35;
const HUNG_AT_M: f32 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// On its post, in a street.
    Town,
    /// Hung from a house's wall, over the pavement, so wide.
    Hanging { wide: f32 },
    /// Under a little wooden roof, in the country.
    Country,
    /// The velodrome's lap counter, at the edge of its infield.
    Scoreboard,
}

/// Where a board stands, which way its face looks (the angle a model whose
/// face looks to +z is turned by), and what kind it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LapBoard {
    pub foot: Vec3,
    pub turn: f32,
    pub kind: Kind,
}

/// The lap a rider is on, `ridden` metres into a loop `length` long.
pub fn lap_of(ridden: f64, length: f32) -> u32 {
    (ridden.max(0.0) / f64::from(length.max(1.0))) as u32 + 1
}

/// What the board says.
pub fn words(lap: u32) -> String {
    tr!("hud.lap_board", n = lap)
}

impl LapBoard {
    /// A loop's: a few metres after its start, on its right beyond what
    /// lies beside the road (its shoulder, pavement, parking), its face to
    /// the rider who comes; a little further where that ground is taken (a
    /// house, a way that opens there, water, a tree, a railway, a bridge).
    /// None for a road with ends, or where no room is found.
    pub fn of_route(route: &Route) -> Option<Self> {
        if !route.closed || route.line.len() < 4 {
            return None;
        }
        let step = route.step().max(0.5);
        let (line, ways, rails) = (Line::of(route), Ways::of(route), Rails::of(route));
        let houses = Houses::of(&route.buildings);
        let first = (AFTER_M / step) as usize;
        let last = (((AFTER_M + FURTHER_M) / step) as usize).min(route.line.len() - 2);
        let mouth_near = |k: usize| {
            let reach = (6.0 / step).ceil() as usize;
            (k.saturating_sub(reach)..=k + reach).any(|i| route.in_mouth(i, 1.0))
        };
        (first..=last).find_map(|k| {
            if route.on_bridge(k) || mouth_near(k) {
                return None;
            }
            let beside = route.beside(k);
            let taken = [
                beside.edge + route.shoulder_at(k),
                beside.walk.1,
                beside.park.map_or(0.0, |park| park.1),
            ];
            let out = taken.into_iter().fold(0.0, f32::max) + BACK_M;
            let p = route.line[k];
            let heading = heading_at(route, k);
            let at = Vec2::new(p[0], p[1]) + right_of(heading) * out;
            let room = !houses.within(at.x, at.y, ROOM_M)
                && !ways.within(at.x, at.y, |way| {
                    (way.kind != Way::STREAM).then_some(way.width / 2.0 + ROOM_M)
                })
                && !rails.near(at.x, at.y, ROOM_M)
                && cover_at(route, at) != Some(Cover::Water)
                && !route
                    .trees
                    .iter()
                    .any(|tree| Vec2::new(tree.0, tree.1).distance(at) < ROOM_M + 1.0)
                // Another stretch of the road that passes near.
                && line.off(at.x, at.y).is_none_or(|(d, _, _)| d >= out - 0.3);
            let street = route.street_at(k);
            if room {
                return Some(Self {
                    foot: Vec3::new(at.x, route.grid.height(at.x, at.y), at.y),
                    turn: facing(heading),
                    kind: if street { Kind::Town } else { Kind::Country },
                });
            }
            // Houses along the pavement: from the first wall, over it; the
            // nearest wall a few metres back too, so that a house coming
            // further forward does not hide it.
            if !street {
                return None;
            }
            let road = Vec2::new(p[0], p[1]);
            let near_edge = beside.edge + 0.4;
            let wall_from = |back: f32| {
                let from = road - heading * back;
                (0..40).map(|n| near_edge + 0.1 * n as f32).find(|d| {
                    let at = from + right_of(heading) * *d;
                    houses.within(at.x, at.y, 0.0)
                })
            };
            let wall = [1.5, 3.0, 4.5]
                .into_iter()
                .filter_map(wall_from)
                .fold(wall_from(0.0)?, f32::min);
            let wide = (wall - FROM_WALL_M - near_edge).min(HANGING_M);
            if wide < 0.6 {
                return None;
            }
            let at = road + right_of(heading) * (wall - FROM_WALL_M - wide / 2.0);
            Some(Self {
                foot: Vec3::new(at.x, p[2].max(route.grid.height(at.x, at.y)), at.y),
                turn: facing(heading),
                kind: Kind::Hanging { wide },
            })
        })
    }

    /// The velodrome's lap counter: at the edge of the infield a little
    /// after the finish line, low, facing the riders who come along the
    /// home straight.
    pub fn velodrome() -> Self {
        // The finish line is in the middle of the home straight (x = 0),
        // which is ridden towards -x along z = -RADIUS_M.
        Self {
            foot: Vec3::new(-6.0, 0.0, -RADIUS_M + 2.8),
            turn: facing(Vec2::new(-1.0, 0.0)),
            kind: Kind::Scoreboard,
        }
    }

    /// Its frame, around its foot, its face to +z.
    pub fn mesh(&self) -> FlatMesh {
        let mut m = FlatMesh::new();
        let block = |m: &mut FlatMesh, center: Vec3, half: Vec3, color: u32| {
            m.cuboid(center, half, Quat::IDENTITY, rgb(color));
        };
        match self.kind {
            Kind::Town => {
                block(
                    &mut m,
                    Vec3::new(0.0, 0.4, 0.0),
                    Vec3::new(0.08, 0.4, 0.08),
                    0x5d6168,
                );
                block(
                    &mut m,
                    Vec3::new(0.0, 1.6, 0.0),
                    Vec3::new(0.72, 0.95, 0.1),
                    0x5d6168,
                );
                block(
                    &mut m,
                    Vec3::new(0.0, 1.6, 0.06),
                    Vec3::new(0.62, 0.85, 0.05),
                    0xf3efe6,
                );
            }
            Kind::Hanging { wide } => {
                let half = wide / 2.0;
                // Its arm from the wall (on its right, +x), and the board.
                block(
                    &mut m,
                    Vec3::new(FROM_WALL_M / 2.0, HUNG_AT_M + 0.55, 0.0),
                    Vec3::new(half + FROM_WALL_M / 2.0, 0.03, 0.03),
                    0x2f3136,
                );
                block(
                    &mut m,
                    Vec3::new(0.0, HUNG_AT_M, 0.0),
                    Vec3::new(half, 0.48, 0.06),
                    0x2f3136,
                );
                block(
                    &mut m,
                    Vec3::new(0.0, HUNG_AT_M, 0.0),
                    Vec3::new(half - 0.06, 0.42, 0.08),
                    0xf3efe6,
                );
            }
            Kind::Country => {
                for x in [-0.95, 0.95] {
                    block(
                        &mut m,
                        Vec3::new(x, 1.25, -0.1),
                        Vec3::new(0.07, 1.25, 0.07),
                        0x6e4a2e,
                    );
                }
                // The little roof, a little forward.
                m.cuboid(
                    Vec3::new(0.0, 2.6, 0.05),
                    Vec3::new(1.2, 0.05, 0.5),
                    Quat::from_rotation_x(0.25),
                    rgb(0x4f3524),
                );
                block(
                    &mut m,
                    Vec3::new(0.0, 1.55, -0.1),
                    Vec3::new(0.85, 0.55, 0.04),
                    0xd2b07a,
                );
            }
            Kind::Scoreboard => {
                for x in [-1.1, 1.1] {
                    block(
                        &mut m,
                        Vec3::new(x, 0.4, -0.05),
                        Vec3::new(0.08, 0.4, 0.08),
                        0x6a6f78,
                    );
                }
                block(
                    &mut m,
                    Vec3::new(0.0, 1.45, 0.0),
                    Vec3::new(1.5, 0.7, 0.14),
                    0x30333a,
                );
                block(
                    &mut m,
                    Vec3::new(0.0, 1.45, 0.06),
                    Vec3::new(1.4, 0.6, 0.1),
                    0x15161a,
                );
            }
        }
        m
    }

    /// Where its words are written, around its foot, and how high a
    /// letter is, metres.
    pub fn face(&self) -> (Vec3, f32) {
        match self.kind {
            Kind::Town => (Vec3::new(0.0, 1.6, 0.12), 0.5),
            Kind::Hanging { wide } => (Vec3::new(0.0, HUNG_AT_M, 0.09), (wide * 0.3).min(0.38)),
            Kind::Country => (Vec3::new(0.0, 1.55, -0.05), 0.5),
            Kind::Scoreboard => (Vec3::new(0.0, 1.45, 0.17), 0.85),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laps_count_from_one() {
        assert_eq!(lap_of(0.0, 1000.0), 1);
        assert_eq!(lap_of(999.0, 1000.0), 1);
        assert_eq!(lap_of(1000.0, 1000.0), 2);
        assert_eq!(lap_of(2500.0, 1000.0), 3);
        assert_eq!(words(2), "Tour 2");
    }

    #[test]
    fn a_loop_has_its_board_by_the_road_and_a_road_with_ends_none() {
        let mut route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        assert!(LapBoard::of_route(&route).is_none());
        route.closed = true;
        let board = LapBoard::of_route(&route).unwrap();
        let line = rustine_world::Line::of(&route);
        let (d, k, _) = line.off(board.foot.x, board.foot.z).unwrap();
        assert!(
            d > route.half_width_at(k) + route.shoulder_at(k) + 0.5,
            "{d}"
        );
        assert!(!Houses::of(&route.buildings).within(board.foot.x, board.foot.z, 1.0));
        assert!(board.mesh().triangle_count() > 0);
        assert!(LapBoard::velodrome().mesh().triangle_count() > 0);
    }
}
