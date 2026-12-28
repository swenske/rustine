//! A rider's phone as a remote for their game (the companion): while a
//! ride is on, the game says what it shows of it ([`Status`]), and the
//! phone asks the game for what the Ride's pad would ([`Command`]: a
//! camera, a sign, a gear, the next step of a session, the end of the
//! ride, a picture).
//!
//! | Method | Path          | Query            | Answer                |
//! |--------|---------------|------------------|-----------------------|
//! | GET    | `/remote/ws`  | `as=game\|phone` | a WebSocket ([`Word`]) |
//!
//! For a session, on a server that says `remote`
//! (`crate::api::ServerInfo`). The server relays between an account's own
//! game and its own phones, and nothing more: it keeps nothing of what
//! goes by, and nothing of a rider reaches anyone else. One game an
//! account, the latest; a few phones. The game hears who is there
//! ([`Word::There`]) and says nothing while no phone listens.

use serde::{Deserialize, Serialize};

use crate::ride::Emote;

/// Path of the live channel, under the API prefix.
pub const PATH: &str = "/remote/ws";
/// The query that says which end connects: [`Role::key`].
pub const ROLE_QUERY: &str = "as";
/// How often a game says where its ride stands; at once when its rider
/// changes gear or camera.
pub const STATUS_PER_SECOND: u32 = 4;
/// The phones an account may have on its game at once.
pub const PHONES: usize = 4;

/// Which end of the remote a connection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Game,
    Phone,
}

impl Role {
    /// As the address says it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Phone => "phone",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Game, Self::Phone]
            .into_iter()
            .find(|role| role.key() == key)
    }
}

/// What a phone asks of the game: what the Ride's pad and the keys ask.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Command {
    /// Another camera, by the key the game names it (`behind`, `drone`…).
    Camera { view: String },
    /// A sign, for those riding together and over the rider.
    Emote { emote: Emote },
    /// A gear harder (`by` 1) or easier (-1), on a trainer that has
    /// gears: what the Ride's shifters ask.
    Shift { by: i8 },
    /// On to the next step of the session ridden.
    Skip,
    /// The ride ends, kept as when its rider ends it: the phone asked
    /// them first.
    End,
    /// A picture of the ride as the game draws it, kept with the game's.
    Photo,
    /// Something a newer phone asks: let go.
    #[serde(other)]
    Unknown,
}

/// The virtual gear a trainer is in, of how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gear {
    pub at: u8,
    pub of: u8,
}

/// The step of a session a ride is in, as the game's HUD words it: in
/// the account's language, which its phone speaks too.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Step {
    /// The session's name.
    #[serde(default)]
    pub session: String,
    /// Where the step is in the session, and what it asks now.
    #[serde(default)]
    pub step: String,
    #[serde(default)]
    pub target: String,
    /// What is left of it.
    #[serde(default)]
    pub left: String,
    /// The step after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// What the game says of the ride on, for a phone to show: what its HUD
/// shows its rider.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Status {
    /// Whether a ride is on: none in the menus.
    #[serde(default)]
    pub riding: bool,
    /// The road's name; none on the track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    #[serde(default)]
    pub elapsed_s: u32,
    #[serde(default)]
    pub distance_m: f64,
    #[serde(default)]
    pub speed_mps: f32,
    /// The slope under the wheels, thousandths: 50 climbs five metres in
    /// a hundred.
    #[serde(default)]
    pub grade_pm: i16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_w: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cadence_rpm: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heart_bpm: Option<u16>,
    /// The camera in use, and those the game has, by their keys, in its
    /// order.
    #[serde(default)]
    pub camera: String,
    #[serde(default)]
    pub cameras: Vec<String>,
    /// The gear, where the trainer has gears.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gear: Option<Gear>,
    /// The session's step, where the ride follows one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<Step>,
}

/// What came of something a phone asked, where the game has a word for
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Done {
    /// The picture is kept.
    PhotoKept,
    /// It could not be.
    PhotoFailed,
    /// The ride is over.
    Ended,
    #[serde(other)]
    Unknown,
}

/// What goes over the channel, either way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Word {
    /// From the server, when a connection opens and each time it
    /// changes: whether the account's game is there, and how many of its
    /// phones.
    There { game: bool, phones: u32 },
    /// From the game, to its phones.
    Status(Box<Status>),
    /// From a phone, to the game.
    Command(Command),
    /// From the game, to its phones.
    Done { done: Done },
    /// A word this build does not know: the other end is newer.
    #[serde(other)]
    Unknown,
}

impl Word {
    /// Whether the end `from` may say it: a server relays nothing else.
    pub fn said_by(&self, from: Role) -> bool {
        match (self, from) {
            (Self::Status(_) | Self::Done { .. }, Role::Game) => true,
            (Self::Command(command), Role::Phone) => *command != Command::Unknown,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_the_wire() {
        let word = Word::Command(Command::Camera {
            view: "drone".into(),
        });
        assert_eq!(
            serde_json::to_string(&word).unwrap(),
            r#"{"type":"command","do":"camera","view":"drone"}"#
        );
        let word = Word::Command(Command::Shift { by: -1 });
        assert_eq!(
            serde_json::to_string(&word).unwrap(),
            r#"{"type":"command","do":"shift","by":-1}"#
        );
        assert_eq!(
            serde_json::to_string(&Word::There {
                game: true,
                phones: 1
            })
            .unwrap(),
            r#"{"type":"there","game":true,"phones":1}"#
        );
        // A status says only what it has.
        let status = Status {
            riding: true,
            power_w: Some(210),
            camera: "behind".into(),
            ..Status::default()
        };
        let said = serde_json::to_value(Word::Status(Box::new(status.clone()))).unwrap();
        assert_eq!(said["type"], "status");
        assert_eq!(said["power_w"], 210);
        assert_eq!(said.get("heart_bpm"), None);
        assert_eq!(said.get("gear"), None);
        let read: Word = serde_json::from_value(said).unwrap();
        assert_eq!(read, Word::Status(Box::new(status)));
    }

    #[test]
    fn what_a_newer_end_says_is_read_and_let_go() {
        let word: Word = serde_json::from_str(r#"{"type":"dance","with":"lea"}"#).unwrap();
        assert_eq!(word, Word::Unknown);
        let word: Word =
            serde_json::from_str(r#"{"type":"command","do":"wheelie","high":2}"#).unwrap();
        assert_eq!(word, Word::Command(Command::Unknown));
        assert!(!word.said_by(Role::Phone));
        let status: Word = serde_json::from_str(r#"{"type":"status","mood":"sunny"}"#).unwrap();
        assert_eq!(status, Word::Status(Box::default()));
        let done: Word = serde_json::from_str(r#"{"type":"done","done":"applauded"}"#).unwrap();
        assert_eq!(
            done,
            Word::Done {
                done: Done::Unknown
            }
        );
    }

    #[test]
    fn each_end_says_only_its_own() {
        let status = Word::Status(Box::default());
        let command = Word::Command(Command::End);
        let there = Word::There {
            game: true,
            phones: 2,
        };
        assert!(status.said_by(Role::Game) && !status.said_by(Role::Phone));
        assert!(command.said_by(Role::Phone) && !command.said_by(Role::Game));
        // Only the server says who is there.
        assert!(!there.said_by(Role::Game) && !there.said_by(Role::Phone));
        assert_eq!(Role::from_key("phone"), Some(Role::Phone));
        assert_eq!(Role::from_key("tv"), None);
    }
}
