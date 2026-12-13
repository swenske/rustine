//! Riding together: the live channel between a game and its server.
//!
//! A WebSocket at [`PATH`] under the API's prefix, opened with the
//! session's bearer token. Messages are JSON text frames. The game says
//! where its rider is a few times a second ([`ClientMessage`]); the server
//! says who is there and where the others are ([`ServerMessage`]).
//! The server relays, it does not simulate: each game moves its own rider,
//! and draws the others where they said they were, a moment later.
//!
//! Riders meet on the track, or on a route: a game on a route opens the
//! channel with `?route=` its [`route_room`], and meets only those who
//! ride the same route (the same name and length: the same file, as a
//! server shares it). A server that says `riding_routes`
//! (`crate::api::ServerInfo`) has them; an older one would put everyone
//! on the track, and a game does not ask it.
//!
//! A server that says `virtual_riders` adds riders of its own to a room
//! where somebody rides, for the games that ask (`?virtual=1`,
//! [`VIRTUAL_QUERY`]): each rides again a whole lap of the room's board,
//! second by second, under a name and a country it makes up
//! ([`Rider::virtual_rider`]). It plays them back and simulates nothing:
//! they come and go and say where they are as the others do; their line
//! is each game's to choose, and they push no watts. How many ride each
//! room is told to every member (`GET /ride/rooms`, [`RoomCount`]).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::appearance::Appearance;

/// Under `rustine_net::api::PREFIX`.
pub const PATH: &str = "/ride/ws";

/// What a game sends its state at, and the server relays everyone's, per
/// second (5 up to 0.40).
pub const STATES_PER_SECOND: u32 = 10;

/// The query that names a route's room.
pub const ROUTE_QUERY: &str = "route";

/// The query by which a game asks for the virtual riders of its room
/// (`virtual=1`): a game that does not ask hears of none.
pub const VIRTUAL_QUERY: &str = "virtual";

/// Under `rustine_net::api::PREFIX`: how many ride in each room now
/// (`[`[`RoomCount`]`]`).
pub const ROOMS_PATH: &str = "/ride/rooms";

/// Where the finish line of the velodrome's track is along its
/// measurement line, metres from its origin: where the laps of its board
/// begin, and so a virtual rider's (`crates/game`'s
/// `velodrome::finish_line_m`, which a test holds to it).
pub const TRACK_FINISH_M: f64 = 152.942_48;

/// How many ride a room now: those who ride it, and the virtual riders
/// the server adds to it while they do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomCount {
    /// A route's room ([`route_room`]), or the track's ([`track_room`]).
    pub room: String,
    pub riders: u32,
    #[serde(default)]
    pub virtual_riders: u32,
}

/// The room of a route: the SHA-256 of its name and its length in whole
/// metres, in lowercase hexadecimal. Those who ride the same file meet
/// there, and the server never learns which route it is.
pub fn route_room(name: &str, length_m: f32) -> String {
    let digest = Sha256::digest(format!("{}\n{}", name.trim(), length_m.round() as i64));
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// The velodrome's track where a route's name goes (a first place taken
/// there, `crate::social::NoticeKind::FirstLost`): what reads it words it
/// in its language; a game up to 0.93 shows it as it is.
pub const TRACK_ROUTE: &str = "V\u{e9}lodrome de Lurenberg";

/// The room of the velodrome's track: its laps' best times are kept under
/// it as a route's are (`rustine_net::routes::Board`), the rides without
/// a route timed from its finish line. A name no route file holds.
pub fn track_room() -> String {
    route_room(
        "Rustine \u{b7} piste du v\u{e9}lodrome",
        crate::activity::TRACK_LAP_M,
    )
}

/// Whether `room` is one a game may name: as [`route_room`] writes them.
pub fn valid_room(room: &str) -> bool {
    room.len() == 64 && room.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Where a rider is and what it is doing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RiderState {
    /// Where the rider is along the track's measurement line, metres from
    /// the track's origin; laps add up. On a route, along its road from
    /// its start; laps of a loop add up too.
    pub distance_m: f64,
    /// The rider's line: metres from the inner edge of the track; on a
    /// route, from the left edge of a road of the usual width.
    pub lateral_m: f32,
    /// Angle of the bike to the track, radians, positive up the banking;
    /// on a route, to the road, positive to the right.
    pub heading: f32,
    pub speed_mps: f32,
    pub power_w: f32,
    pub cadence_rpm: f32,
    /// When the rider was there, on its game's own clock, seconds: so that
    /// the others draw it smoothly however long each word took on its way,
    /// and take a word relayed twice for one. Games up to 0.40 say none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_s: Option<f64>,
}

impl RiderState {
    /// The state with every value brought back to what a bike can do: what
    /// a server relays is never taken at a stranger's word.
    pub fn bounded(self) -> Self {
        let finite = |value: f32, max: f32| {
            if value.is_finite() {
                value.clamp(0.0, max)
            } else {
                0.0
            }
        };
        Self {
            distance_m: if self.distance_m.is_finite() {
                self.distance_m.clamp(0.0, 1.0e9)
            } else {
                0.0
            },
            lateral_m: finite(self.lateral_m, 20.0),
            heading: if self.heading.is_finite() {
                self.heading.clamp(-0.5, 0.5)
            } else {
                0.0
            },
            speed_mps: finite(self.speed_mps, 40.0),
            power_w: finite(self.power_w, 3000.0),
            cadence_rpm: finite(self.cadence_rpm, 250.0),
            at_s: self.at_s.filter(|at| at.is_finite()),
        }
    }
}

/// Someone on the track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rider {
    /// Names this rider for as long as it stays connected.
    pub id: u64,
    pub username: String,
    pub display_name: String,
    #[serde(default)]
    pub appearance: Appearance,
    /// The country the rider says they are from, when they say
    /// ([`crate::countries`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// A rider the server makes up, who rides again a lap of the room's
    /// board: nobody's account, its name and country made up. It says
    /// where it is as anybody does (on the track its laps begin at the
    /// finish line, [`TRACK_FINISH_M`], and add up; on a route each
    /// begins at its start again, as on a road with ends).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub virtual_rider: bool,
}

/// A rider's state, with whose it is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub id: u64,
    #[serde(flatten)]
    pub state: RiderState,
}

/// A sign a rider sends those riding with them, from the icons' menu:
/// shown over their rider for a few seconds. One a newer game sends that
/// this one does not know is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Emote {
    ThumbsUp,
    Wave,
    Fire,
    Strong,
    Phew,
    Cheers,
}

impl Emote {
    pub const ALL: [Emote; 6] = [
        Emote::ThumbsUp,
        Emote::Wave,
        Emote::Fire,
        Emote::Strong,
        Emote::Phew,
        Emote::Cheers,
    ];

    /// How it is drawn.
    pub fn glyph(self) -> &'static str {
        match self {
            Emote::ThumbsUp => "👍",
            Emote::Wave => "👋",
            Emote::Fire => "🔥",
            Emote::Strong => "💪",
            Emote::Phew => "😅",
            Emote::Cheers => "🎉",
        }
    }
}

/// A server relays a rider's sign at most this often, seconds: more are
/// let go.
pub const EMOTE_EVERY_S: f32 = 1.5;

/// From the game to the server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// Where this game's rider is now.
    State(RiderState),
    /// A sign for those riding with them (a server before 0.76 does not
    /// read it, and so relays nothing).
    Emote { emote: Emote },
}

/// From the server to the game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// First message: the id of this game's rider, and who else is there.
    Welcome {
        you: u64,
        riders: Vec<Rider>,
    },
    Joined {
        rider: Rider,
    },
    Left {
        id: u64,
    },
    /// Where the others are, a few times a second.
    States {
        riders: Vec<Position>,
    },
    /// A sign one of them sent.
    Emote {
        id: u64,
        emote: Emote,
    },
    /// A message this build does not know: the server is newer.
    #[serde(other)]
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> RiderState {
        RiderState {
            distance_m: 1234.5,
            lateral_m: 1.2,
            heading: 0.05,
            speed_mps: 11.0,
            power_w: 230.0,
            cadence_rpm: 88.0,
            at_s: Some(12.5),
        }
    }

    #[test]
    fn messages_on_the_wire() {
        let json = serde_json::to_string(&ClientMessage::State(state())).unwrap();
        assert!(
            json.starts_with(r#"{"type":"state","distance_m":1234.5,"#),
            "{json}"
        );
        assert_eq!(
            serde_json::from_str::<ClientMessage>(&json).unwrap(),
            ClientMessage::State(state())
        );
        let states = ServerMessage::States {
            riders: vec![Position {
                id: 7,
                state: state(),
            }],
        };
        let json = serde_json::to_string(&states).unwrap();
        assert!(
            json.starts_with(r#"{"type":"states","riders":[{"id":7,"distance_m":1234.5,"#),
            "{json}"
        );
        assert_eq!(
            serde_json::from_str::<ServerMessage>(&json).unwrap(),
            states
        );
        // A game up to 0.40 says not when.
        let old = r#"{"type":"state","distance_m":1,"lateral_m":1,"heading":0,"speed_mps":9,"power_w":180,"cadence_rpm":85}"#;
        let Ok(ClientMessage::State(said)) = serde_json::from_str::<ClientMessage>(old) else {
            panic!("an older game's state is not read");
        };
        assert_eq!(said.at_s, None);
        // A rider without colours wears the defaults; a newer server's
        // message is skipped, not an error.
        let joined: ServerMessage = serde_json::from_str(
            r#"{"type":"joined","rider":{"id":3,"username":"lea","display_name":"Léa"}}"#,
        )
        .unwrap();
        let ServerMessage::Joined { rider } = joined else {
            panic!("not a joined message");
        };
        assert_eq!(rider.appearance, Appearance::default());
        assert_eq!(rider.country, None);
        assert_eq!(
            serde_json::from_str::<ServerMessage>(r#"{"type":"fireworks","at":3}"#).unwrap(),
            ServerMessage::Unknown
        );
    }

    #[test]
    fn signs_on_the_wire() {
        let json = serde_json::to_string(&ClientMessage::Emote {
            emote: Emote::ThumbsUp,
        })
        .unwrap();
        assert_eq!(json, r#"{"type":"emote","emote":"thumbs_up"}"#);
        let relayed: ServerMessage =
            serde_json::from_str(r#"{"type":"emote","id":4,"emote":"fire"}"#).unwrap();
        assert_eq!(
            relayed,
            ServerMessage::Emote {
                id: 4,
                emote: Emote::Fire
            }
        );
        // A sign this build does not know is not read.
        assert!(
            serde_json::from_str::<ClientMessage>(r#"{"type":"emote","emote":"rocket"}"#).is_err()
        );
        let glyphs: std::collections::HashSet<&str> =
            Emote::ALL.iter().map(|emote| emote.glyph()).collect();
        assert_eq!(glyphs.len(), Emote::ALL.len());
    }

    #[test]
    fn a_route_s_room_is_its_name_and_length_and_tells_neither() {
        let room = route_room("Tour du lac", 24_640.4);
        assert!(valid_room(&room));
        assert!(!room.contains("lac"));
        // The same file, wherever it comes from.
        assert_eq!(route_room(" Tour du lac ", 24_639.6), room);
        // Another route, or another length of it: another room.
        assert_ne!(route_room("Tour du lac", 24_700.0), room);
        assert_ne!(route_room("Tour du lac bis", 24_640.0), room);
        for wrong in [
            "",
            "track",
            &room.to_uppercase(),
            &room[1..],
            &format!("{room}0"),
        ] {
            assert!(!valid_room(wrong), "{wrong}");
        }
    }

    #[test]
    fn states_are_brought_back_to_what_a_bike_can_do() {
        let wild = RiderState {
            distance_m: f64::NAN,
            lateral_m: -3.0,
            heading: 9.0,
            speed_mps: f32::INFINITY,
            power_w: 1.0e9,
            cadence_rpm: -1.0,
            at_s: Some(f64::INFINITY),
        }
        .bounded();
        assert_eq!(wild.distance_m, 0.0);
        assert_eq!(wild.lateral_m, 0.0);
        assert_eq!(wild.heading, 0.5);
        assert_eq!(wild.speed_mps, 0.0);
        assert_eq!(wild.power_w, 3000.0);
        assert_eq!(wild.cadence_rpm, 0.0);
        assert_eq!(wild.at_s, None);
        assert_eq!(state().bounded(), state());
    }
}
