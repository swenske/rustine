//! Names painted on the road before the top of a route's climbs, as fans
//! paint them: the fastest up each climb over the last 90 days, as the
//! route's board says (`rustine_net::routes::ClimbBoard`), in capitals
//! across the road, for the rider coming up to read.
//!
//! What the game shell does: when a ride of a route starts, draw each of
//! [`painted`] flat on the road, where it says.

use rustine_net::routes::Board;
use rustine_world::Route;

use crate::presence::short;
use crate::tr;

/// How far before a climb's top the names are, metres.
const BEFORE_TOP_M: [f32; 2] = [450.0, 120.0];

/// A name painted on the road: how far along it, and what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct Paint {
    pub d: f64,
    pub text: String,
}

/// What is painted on `route`'s road, as its `board` says.
pub fn painted(board: &Board, route: &Route) -> Vec<Paint> {
    let length = route.length;
    let mut paints = Vec::new();
    for climb in &board.climbs {
        if climb.climb.to_m as f32 > length {
            continue;
        }
        let name = short(&climb.leader.rider.display_name).to_uppercase();
        let text = tr!("climbs.painted", name = name);
        for before in BEFORE_TOP_M {
            let d = climb.climb.to_m as f32 - before;
            if d > climb.climb.from_m as f32 {
                paints.push(Paint {
                    d: f64::from(d),
                    text: text.clone(),
                });
            }
        }
    }
    paints
}

/// `--painted NAME`: that name before the top of every climb of `route`,
/// as if it were the fastest up each.
#[cfg(debug_assertions)]
pub fn on_every_climb(route: &Route, name: &str) -> Vec<Paint> {
    use rustine_net::routes::{ClimbBoard, Time};
    use rustine_net::social::Rider;
    let leader = Time {
        rank: 1,
        rider: Rider {
            username: name.to_lowercase(),
            display_name: name.to_string(),
            country: None,
        },
        time_s: 1,
        at: 0,
        time_ds: None,
        time_cs: None,
    };
    let board = Board {
        climbs: crate::poi::climb_spans(route)
            .into_iter()
            .map(|climb| ClimbBoard {
                climb,
                leader: leader.clone(),
                mine: None,
            })
            .collect(),
        ..Board::default()
    };
    painted(&board, route)
}

#[cfg(test)]
mod tests {
    use rustine_net::activity::Climb;
    use rustine_net::routes::{ClimbBoard, Time};
    use rustine_net::social::Rider;

    use super::*;

    #[test]
    fn the_fastest_up_a_climb_is_painted_before_its_top() {
        let route = crate::route::tests::village();
        let rider = Rider {
            username: "lea".into(),
            display_name: "Léa M.".into(),
            country: None,
        };
        let leader = Time {
            rank: 1,
            rider,
            time_s: 300,
            at: 0,
            time_ds: None,
            time_cs: None,
        };
        let length = route.length.floor() as u32;
        let board = Board {
            climbs: vec![
                ClimbBoard {
                    climb: Climb {
                        from_m: 0,
                        to_m: length,
                    },
                    leader: leader.clone(),
                    mine: None,
                },
                // Of another length of the route: not this one's.
                ClimbBoard {
                    climb: Climb {
                        from_m: 0,
                        to_m: length + 5000,
                    },
                    leader,
                    mine: None,
                },
            ],
            ..Board::default()
        };
        let paints = painted(&board, &route);
        assert!(!paints.is_empty());
        assert!(paints.iter().all(|p| p.text == "ALLEZ LÉA M."));
        assert!(
            paints
                .iter()
                .all(|p| p.d < f64::from(length) && p.d > f64::from(length) - 500.0)
        );
        assert!(painted(&Board::default(), &route).is_empty());
    }
}
