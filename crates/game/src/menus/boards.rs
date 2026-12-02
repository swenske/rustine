//! A route's board (`rustine_net::routes::Board`): its best times, each
//! rider's best over 90 days or since the beginning, and the stars its
//! riders gave it, asked of the server for the route whose details show,
//! once a session (again once a ride reached the server; the track's
//! every two minutes while the velodrome's screens show it, others
//! riding meanwhile). And the stars a rider is asked to give a route they
//! rode whole, at the end of the ride.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use rustine_net::ride::{route_room, track_room};
use rustine_net::routes::{Board, Rating, RatingChange};

use super::feedback::Form;
use super::{Menus, Reply, Screen};
use crate::api::Client;
use crate::config::RouteSort;
use crate::i18n::t;
use crate::route::Found;

/// What is known of a route's board.
#[derive(Debug, Clone, PartialEq)]
pub enum Known {
    Asking,
    Got(Box<Board>),
    Failed,
}

/// The boards asked for this session, by room, and the times shown.
#[derive(Debug, Default)]
pub struct Boards {
    of: HashMap<String, Known>,
    /// The times since the beginning, rather than the last 90 days.
    pub ever: bool,
    /// When the track's board came last, and whether it is asked again.
    track_came: Option<Instant>,
    track_asked: bool,
}

/// How long the track's board shows before it is asked again, while the
/// velodrome's screens show it.
const TRACK_AGAIN: Duration = Duration::from_secs(120);

impl Boards {
    /// The boards the server gave.
    pub fn got(&self) -> impl Iterator<Item = &Board> {
        self.of.values().filter_map(|known| match known {
            Known::Got(board) => Some(board.as_ref()),
            _ => None,
        })
    }
}

/// The velodrome's track's room, worked out once.
static TRACK_ROOM: LazyLock<String> = LazyLock::new(track_room);

/// The room of a route of the list: what its board is under.
pub fn room_of(route: &Found) -> String {
    route_room(&route.name, route.length_m)
}

impl Boards {
    /// What is known of a route's board.
    pub fn of(&self, route: &Found) -> Option<&Known> {
        self.of.get(&room_of(route))
    }

    /// The board of a room, when the server gave it.
    pub fn of_room(&self, room: &str) -> Option<&Board> {
        match self.of.get(room)? {
            Known::Got(board) => Some(board),
            _ => None,
        }
    }

    /// Asked for again, when next shown: a ride may have changed them.
    pub fn forget(&mut self) {
        self.of.clear();
    }
}

/// Boards that are nobody's, for the first of `found` (`--preview`).
#[cfg(debug_assertions)]
pub fn preview(found: &[Found]) -> Boards {
    use rustine_net::routes::Time;
    use rustine_net::social::Rider;
    let rider = |username: &str, name: &str, country: &str| Rider {
        username: username.to_string(),
        display_name: name.to_string(),
        country: Some(country.to_string()),
    };
    let time = |rank, rider, time_s, days_ago: i64| Time {
        rank,
        rider,
        time_s,
        at: 1_794_400_000 - days_ago * 86_400,
        time_ds: None,
        time_cs: None,
    };
    let recent = vec![
        time(1, rider("tom", "Tom", "FR"), 5_412, 3),
        time(2, rider("ana", "Ana", "ES"), 5_530, 12),
        time(3, rider("jules", "Jules", "BE"), 5_901, 40),
        time(4, rider("mia", "Mia", "DE"), 6_010, 2),
        time(5, rider("yann", "Yann", "FR"), 6_244, 61),
    ];
    let mut ever = recent.clone();
    ever.insert(0, time(1, rider("seb", "Séb", "FR"), 5_200, 200));
    ever.truncate(5);
    for (k, time) in ever.iter_mut().enumerate() {
        time.rank = k as u32 + 1;
    }
    let mut boards = Boards::default();
    if let Some(route) = found.first() {
        boards.of.insert(
            room_of(route),
            Known::Got(Box::new(Board {
                recent,
                ever,
                mine_recent: Some(time(8, rider("lea", "Léa", "FR"), 6_731, 1)),
                mine_ever: Some(time(9, rider("lea", "Léa", "FR"), 6_731, 1)),
                rating: Rating {
                    count: 12,
                    average: 4.3,
                    mine: Some(5),
                },
                climbs: vec![
                    rustine_net::routes::ClimbBoard {
                        climb: rustine_net::activity::Climb {
                            from_m: 8_200,
                            to_m: 12_900,
                        },
                        leader: time(1, rider("ana", "Ana", "ES"), 1_032, 12),
                        mine: Some(time(3, rider("lea", "Léa", "FR"), 1_221, 1)),
                    },
                    rustine_net::routes::ClimbBoard {
                        climb: rustine_net::activity::Climb {
                            from_m: 31_400,
                            to_m: 36_100,
                        },
                        leader: time(1, rider("lea", "Léa", "FR"), 948, 1),
                        mine: Some(time(1, rider("lea", "Léa", "FR"), 948, 1)),
                    },
                ],
            })),
        );
    }
    boards
}

impl Menus {
    /// Whether this server keeps the routes' times and stars, for a player
    /// logged in.
    pub fn takes_boards(&self) -> bool {
        self.user.is_some() && self.server_info.as_ref().is_some_and(|i| i.boards)
    }

    /// Every frame: the board of the road whose details show is asked
    /// for, once (the velodrome's, its track's).
    pub fn want_board(&mut self, found: &[Found], sort: RouteSort, token: Option<&str>) {
        if self.screen != Screen::Routes || !self.takes_boards() {
            return;
        }
        let path = match self.picked(found, sort, |key| t(key).to_string()) {
            super::routes::Pick::Route(path) => path,
            // The velodrome's are its track's.
            super::routes::Pick::Velodrome => return self.want_track_board(token),
        };
        let (Some(route), Some(token)) = (found.iter().find(|f| f.path == path), token) else {
            return;
        };
        let room = room_of(route);
        if self.boards.of.contains_key(&room) {
            return;
        }
        self.boards.of.insert(room.clone(), Known::Asking);
        let (server, token) = (self.server.clone(), token.to_string());
        self.run_quietly(move || {
            let answer = Client::new(&server).board(&token, &room);
            Reply::Board(room, answer)
        });
    }

    /// Every frame at the velodrome, its rider's or the menus': the
    /// track's board, for its big screen, asked for once (again once a
    /// ride reached the server).
    pub fn want_track_board(&mut self, token: Option<&str>) {
        if !self.takes_boards() {
            return;
        }
        let Some(token) = token else {
            return;
        };
        let room = TRACK_ROOM.clone();
        // Shown meanwhile, as it was.
        let again = matches!(self.boards.of.get(&room), Some(Known::Got(_)))
            && !self.boards.track_asked
            && self
                .boards
                .track_came
                .is_some_and(|came| came.elapsed() >= TRACK_AGAIN);
        if self.boards.of.contains_key(&room) && !again {
            return;
        }
        if !again {
            self.boards.of.insert(room.clone(), Known::Asking);
        }
        self.boards.track_asked = true;
        let (server, token) = (self.server.clone(), token.to_string());
        self.run_quietly(move || {
            let answer = Client::new(&server).board(&token, &room);
            Reply::Board(room, answer)
        });
    }

    /// The track's board, once the server gave it.
    pub fn track_board(&self) -> Option<&Board> {
        self.boards.of_room(&TRACK_ROOM)
    }

    /// What is known of the track's board.
    pub fn track_known(&self) -> Option<&Known> {
        self.boards.of.get(TRACK_ROOM.as_str())
    }

    /// What the server said of a board.
    pub(super) fn board_came(&mut self, room: String, answer: Result<Board, crate::api::ApiError>) {
        if room == *TRACK_ROOM {
            self.boards.track_asked = false;
            self.boards.track_came = Some(Instant::now());
        }
        let known = match answer {
            Ok(board) => Known::Got(Box::new(board)),
            Err(e) => {
                tracing::warn!("board: {}", e.message());
                // Asked again and not given: the one shown stays.
                if matches!(self.boards.of.get(&room), Some(Known::Got(_))) {
                    return;
                }
                Known::Failed
            }
        };
        self.boards.of.insert(room, known);
    }

    /// A route was ridden whole (a lap of a loop, a road to its end), and
    /// the ride kept: its stars are asked for, on a server that keeps
    /// them.
    pub fn ask_rating(&mut self, name: &str, length_m: f32) {
        if !self.takes_boards() {
            return;
        }
        self.feedback.form = Some(Form::Rate {
            name: name.to_string(),
            room: route_room(name, length_m),
        });
        self.error = None;
    }

    /// The stars the player gives the route asked about.
    pub fn rate(&mut self, token: Option<String>, stars: u8) {
        let (Some(Form::Rate { room, .. }), Some(token)) = (&self.feedback.form, token) else {
            return;
        };
        let change = RatingChange {
            route: room.clone(),
            stars,
        };
        let server = self.server.clone();
        self.run(move || {
            let answer = Client::new(&server).rate(&token, &change);
            Reply::Rated(change.route, answer)
        });
    }

    /// What the server said of the stars given.
    pub(super) fn rated(&mut self, room: String, answer: Result<Rating, crate::api::ApiError>) {
        match answer {
            Ok(rating) => {
                if let Some(Known::Got(board)) = self.boards.of.get_mut(&room) {
                    board.rating = rating;
                }
                if matches!(&self.feedback.form, Some(Form::Rate { room: asked, .. }) if *asked == room)
                {
                    self.feedback.form = None;
                }
            }
            Err(e) => self.error = Some(e.message()),
        }
    }
}

#[cfg(test)]
mod tests {
    use rustine_net::api::{ServerInfo, UserInfo};

    use super::*;

    fn menus(boards: bool) -> Menus {
        let user: UserInfo =
            serde_json::from_str(r#"{"username":"lea","display_name":"Léa","is_admin":false}"#)
                .unwrap();
        let info: ServerInfo = serde_json::from_str(&format!(
            r#"{{"name":"R","version":"0","initialized":true,"boards":{boards}}}"#
        ))
        .unwrap();
        Menus {
            user: Some(user),
            server_info: Some(info),
            screen: Screen::Menu,
            ..Menus::default()
        }
    }

    #[test]
    fn a_route_ridden_whole_asks_for_stars_on_a_server_that_keeps_them() {
        let mut elsewhere = menus(false);
        elsewhere.ask_rating("Tour du lac", 12_000.4);
        assert_eq!(elsewhere.feedback.form, None);
        let mut m = menus(true);
        m.ask_rating("Tour du lac", 12_000.4);
        let room = route_room("Tour du lac", 12_000.0);
        assert_eq!(
            m.feedback.form,
            Some(Form::Rate {
                name: "Tour du lac".to_string(),
                room: room.clone()
            })
        );
        // Given: the question goes, the board shown has them.
        m.boards.of.insert(room.clone(), Known::Got(Box::default()));
        let rating = Rating {
            count: 3,
            average: 4.3,
            mine: Some(5),
        };
        m.rated(room.clone(), Ok(rating.clone()));
        assert_eq!(m.feedback.form, None);
        assert_eq!(
            m.boards.of.get(&room),
            Some(&Known::Got(Box::new(Board {
                rating,
                ..Board::default()
            })))
        );
    }

    #[test]
    fn a_board_is_asked_for_once_for_the_route_whose_details_show() {
        let found = vec![Found {
            path: "lac.json".into(),
            name: "Tour du lac".to_string(),
            length_m: 12_000.0,
            climb_m: 90.0,
            country: Some("FR".to_string()),
            unpaved: None,
            author: None,
        }];
        let mut m = menus(true);
        // Not on the home page, nor without a session.
        m.want_board(&found, RouteSort::default(), Some("token"));
        assert!(m.boards.of.is_empty());
        m.screen = Screen::Routes;
        m.want_board(&found, RouteSort::default(), None);
        assert!(m.boards.of.is_empty());
        m.want_board(&found, RouteSort::default(), Some("token"));
        assert_eq!(m.boards.of(&found[0]), Some(&Known::Asking));
        assert_eq!(m.quiet.len(), 1);
        m.want_board(&found, RouteSort::default(), Some("token"));
        assert_eq!(m.quiet.len(), 1, "once");
        m.boards.forget();
        assert_eq!(m.boards.of(&found[0]), None);
    }

    #[test]
    fn the_velodrome_picked_asks_for_its_track_s_board() {
        let mut m = menus(true);
        m.screen = Screen::Routes;
        // No routes: the velodrome's details show.
        m.want_board(&[], RouteSort::default(), Some("token"));
        assert_eq!(m.track_known(), Some(&Known::Asking));
        assert_eq!(m.quiet.len(), 1);
        m.want_board(&[], RouteSort::default(), Some("token"));
        assert_eq!(m.quiet.len(), 1, "once");
    }

    #[test]
    fn the_track_board_is_asked_for_once_wherever_the_menus_are() {
        let mut m = menus(true);
        m.want_track_board(None);
        assert!(m.boards.of.is_empty());
        m.want_track_board(Some("token"));
        m.want_track_board(Some("token"));
        assert_eq!(m.quiet.len(), 1, "once");
        assert_eq!(m.track_board(), None);
        m.board_came(track_room(), Ok(Board::default()));
        assert_eq!(m.track_board(), Some(&Board::default()));
        // Two minutes on, asked again, the one shown staying meanwhile,
        // and if it does not come.
        m.want_track_board(Some("token"));
        assert_eq!(m.quiet.len(), 1, "not yet");
        m.boards.track_came = Instant::now().checked_sub(TRACK_AGAIN);
        m.want_track_board(Some("token"));
        m.want_track_board(Some("token"));
        assert_eq!(m.quiet.len(), 2, "once again");
        assert_eq!(m.track_board(), Some(&Board::default()));
        m.board_came(
            track_room(),
            Err(crate::api::ApiError::Network("down".to_string())),
        );
        assert_eq!(m.track_board(), Some(&Board::default()));
    }
}
