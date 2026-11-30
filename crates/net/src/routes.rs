//! The routes a server shares with its members: added by its
//! administrators, listed and downloaded by every member's game, which
//! keeps them up to date (`GET /routes`, `GET /routes/{id}`; an
//! administrator adds one with `POST /admin/routes`, the file as it is,
//! and removes one with `DELETE /admin/routes/{id}`).
//!
//! A route may have its travel poster, a WebP picture in each language
//! ([`Poster`]), which a game shows while the route gets ready and keeps
//! up to date as it does the file:
//!
//! | Method | Path                               | Body        | Answer             |
//! |--------|------------------------------------|-------------|--------------------|
//! | GET    | `/routes/{id}/poster?lang=`        | –           | the WebP picture   |
//! | PUT    | `/admin/routes/{id}/poster?lang=`  | the picture | [`SharedRoute`]    |
//! | DELETE | `/admin/routes/{id}/poster?lang=`  | –           | [`SharedRoute`]    |
//!
//! Any route, shared or of a player's own, has its best times and its
//! riders' stars, under its room ([`crate::ride::route_room`]: the server
//! never learns which route it is):
//!
//! | Method | Path                    | Body             | Answer             |
//! |--------|-------------------------|------------------|--------------------|
//! | GET    | `/routes/board?route=`  | –                | [`Board`]          |
//! | PUT    | `/routes/rating`        | [`RatingChange`] | [`Rating`]         |
//!
//! A time is a rider's fastest whole lap of a ride on a trainer
//! ([`crate::activity::Samples::best_lap_s`]), shown to every member with
//! their name; stars only ever as their average. A route's climbs, as the
//! games that ride it find them, have their times too ([`ClimbBoard`]).
//!
//! How a time's lap went, second by second, is a ghost a member may ride
//! against ([`Ghost`]: where it was along the route, nothing else of the
//! ride). The server works it out from the samples it reads; of a ride
//! kept sealed before, the game that opens it says how its lap went, which
//! the server takes only where it is the lap it knows:
//!
//! | Method | Path                                    | Body         | Answer             |
//! |--------|-----------------------------------------|--------------|--------------------|
//! | GET    | `/routes/ghost?route=&rider=&recent=1`  | –            | [`Ghost`]          |
//! | GET    | `/activities/untraced`                  | –            | `[`[`Untraced`]`]` |
//! | PUT    | `/activities/{id}/lap`                  | [`LapTrace`] | 204                |
//!
//! A member may propose a track for a route ([`NewProposal`], a GPX file);
//! an administrator makes the route of it, out of the server, and
//! publishes it, the route then saying whose it is ([`SharedRoute::author`],
//! "community routes"), or declines it:
//!
//! | Method | Path                                | Body            | Answer                        |
//! |--------|-------------------------------------|-----------------|-------------------------------|
//! | POST   | `/routes/proposals`                 | [`NewProposal`] | 201 [`Proposal`]              |
//! | GET    | `/routes/proposals/mine`            | –               | `[`[`Proposal`]`]`            |
//! | GET    | `/admin/proposals`                  | –               | `[`[`Proposal`]`]`, with who  |
//! | GET    | `/admin/proposals/{id}/gpx`         | –               | the GPX file                  |
//! | POST   | `/admin/proposals/{id}/decline`     | [`Decline`]     | [`Proposal`]                  |
//! | POST   | `/admin/routes?proposal={id}`       | the route file  | 201 [`SharedRoute`]           |
//!
//! A proposal's track is kept until it is decided, then let go.

use serde::{Deserialize, Serialize};

use crate::appearance::Appearance;
use crate::social::Rider;

/// The largest GPX file a member may propose.
pub const MAX_GPX_BYTES: usize = 16 << 20;
/// As many proposals as a member may have waiting at once.
pub const MAX_WAITING: i64 = 5;

/// The largest poster taken: one of 1320 pixels across is some sixty
/// kilobytes.
pub const MAX_POSTER_BYTES: usize = 4 << 20;
/// How wide a poster may be, pixels: enough for a screen 1080 pixels
/// high, not more than a print.
pub const POSTER_WIDTH: (u32, u32) = (400, 5000);

/// As many riders as a board names.
pub const BOARD_SIZE: usize = 5;
/// The days the recent board looks back on.
pub const RECENT_DAYS: i64 = 90;

/// What the list says of a route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedRoute {
    pub id: i64,
    pub name: String,
    /// Where it is filed (`FR`, `ES-CT`…), as the file says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    pub length_m: f32,
    pub climb_m: f32,
    /// SHA-256 of the file, in hexadecimal: a game that has this one has
    /// nothing to download.
    pub sha256: String,
    /// The file's size, bytes.
    pub size: u64,
    /// When it was added or last replaced, Unix seconds.
    pub updated_at: i64,
    /// The member whose track it was made of, as others see their name:
    /// a community route. None for the administrators' own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Its travel posters, a language each; none from a server before
    /// them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub posters: Vec<Poster>,
}

/// A route's travel poster in one language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Poster {
    /// The language it is written in: `fr`, `en` or `de`.
    pub lang: String,
    /// SHA-256 of the picture, in hexadecimal: a game that has this one
    /// has nothing to download.
    pub sha256: String,
    /// Its size, bytes.
    pub size: u64,
}

/// The width and the height of a WebP picture, as its header says them;
/// None for what is not one. Whatever the picture (lossy, lossless, or
/// with more in it).
pub fn webp_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 30 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    let data = &bytes[20..];
    let le = |at: usize, n: usize| (0..n).fold(0u32, |v, k| v | u32::from(data[at + k]) << (8 * k));
    match &bytes[12..16] {
        b"VP8 " if data[3..6] == [0x9d, 0x01, 0x2a] => Some((le(6, 2) & 0x3fff, le(8, 2) & 0x3fff)),
        b"VP8L" if data[0] == 0x2f => {
            let bits = le(1, 4);
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
        }
        b"VP8X" => Some((le(4, 3) + 1, le(7, 3) + 1)),
        _ => None,
    }
}

/// A track a member proposes for a route.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewProposal {
    /// What to call the route, 1 to 120 characters.
    pub name: String,
    /// A word for the administrators.
    #[serde(default)]
    pub note: String,
    /// The GPX file, as it is.
    pub gpx: String,
}

/// Where a proposal stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalState {
    /// An administrator has not decided yet.
    Waiting,
    /// A route was made of it.
    Published,
    Declined,
    /// What a newer server knows.
    #[default]
    #[serde(other)]
    Unknown,
}

impl ProposalState {
    /// As it goes in a database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Published => "published",
            Self::Declined => "declined",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_text(text: &str) -> Self {
        match text {
            "waiting" => Self::Waiting,
            "published" => Self::Published,
            "declined" => Self::Declined,
            _ => Self::Unknown,
        }
    }
}

/// A proposal, as its member sees it, and as an administrator does (with
/// who proposed it).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub id: i64,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// How many points its track has, and how long it is, metres.
    pub points: u32,
    pub length_m: f32,
    /// Unix seconds.
    pub created_at: i64,
    #[serde(default)]
    pub state: ProposalState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<i64>,
    /// The name of the route made of it, once published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// What an administrator said when declining it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// Who proposed it: for administrators.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Rider>,
}

/// An administrator declines a proposal, with a word for its member or
/// not.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decline {
    #[serde(default)]
    pub answer: String,
}

/// A rider's best time on a route.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Time {
    /// Where it stands: 1 for the fastest.
    pub rank: u32,
    pub rider: Rider,
    /// Their fastest whole lap, seconds.
    pub time_s: u32,
    /// When the ride it was in started, Unix seconds.
    pub at: i64,
    /// The same lap in tenths of a second, where the server knows them
    /// (rides kept since 0.89, and the velodrome's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_ds: Option<u32>,
    /// The same lap in hundredths of a second, where the server knows
    /// them (rides kept since 0.90).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_cs: Option<u32>,
}

/// What the riders of a route think of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Rating {
    /// How many gave it stars.
    pub count: u32,
    /// Their stars on average, 1 to 5; 0 when nobody gave any.
    pub average: f32,
    /// The player's own, when they gave some.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mine: Option<u8>,
}

/// A route's best times, each rider's best once, the fastest first: over
/// the last [`RECENT_DAYS`] and since the beginning; the player's own
/// beside them, where they stand; and its stars.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Board {
    #[serde(default)]
    pub recent: Vec<Time>,
    #[serde(default)]
    pub ever: Vec<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mine_recent: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mine_ever: Option<Time>,
    #[serde(default)]
    pub rating: Rating,
    /// Its climbs' best times over the last [`RECENT_DAYS`], the fastest
    /// rider's and the player's own, along the road.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub climbs: Vec<ClimbBoard>,
}

/// A climb of a route and who went up it fastest
/// ([`crate::activity::Samples::best_climb_s`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClimbBoard {
    pub climb: crate::activity::Climb,
    pub leader: Time,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mine: Option<Time>,
}

/// A rider's fastest lap of a route as it went, to ride against: their
/// best whose lap the server knows how it went, over the last
/// [`RECENT_DAYS`] or since the beginning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ghost {
    pub rider: Rider,
    /// Their colours, to draw them in.
    #[serde(default)]
    pub appearance: Appearance,
    /// The lap, seconds.
    pub time_s: u32,
    /// When the ride it was in started, Unix seconds.
    pub at: i64,
    /// Decimetres from the lap's line at each second from its start
    /// ([`crate::activity::Samples::best_lap_trace`]).
    pub trace_dm: Vec<u32>,
}

/// A ride of the player's whose best lap the server cannot trace, as it
/// keeps it sealed: the game that opens it may.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Untraced {
    pub id: i64,
    /// The length of the route its lap is of, metres.
    pub length_m: u32,
}

/// How a ride's best lap went, as its game says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapTrace {
    pub trace_dm: Vec<u32>,
}

/// The stars a rider gives a route (1 to 5): their last word is the one
/// counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingChange {
    /// Its room ([`crate::ride::route_room`]).
    pub route: String,
    pub stars: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_webp_says_its_size() {
        // A poster of the website's, lossy.
        let poster = include_bytes!("../../server/web/img/affiches/fr/cesar-large.webp");
        assert_eq!(webp_size(poster), Some((1320, 1867)));
        // A header of each kind, the rest left out.
        let header = |kind: &[u8], data: &[u8]| {
            let mut bytes = b"RIFF\0\0\0\0WEBP".to_vec();
            bytes.extend_from_slice(kind);
            bytes.extend_from_slice(&[0; 4]);
            bytes.extend_from_slice(data);
            bytes.resize(40, 0);
            bytes
        };
        // Lossless: 14 bits each of the width and the height, less one.
        let (w, h) = (800u32 - 1, 1131u32 - 1);
        let bits = w | h << 14;
        let lossless = header(b"VP8L", &[&[0x2f][..], &bits.to_le_bytes()].concat());
        assert_eq!(webp_size(&lossless), Some((800, 1131)));
        // With more in it: 24 bits each, less one, after its flags.
        let extended = header(b"VP8X", &[0, 0, 0, 0, 0x1f, 0x03, 0, 0x6a, 0x04, 0]);
        assert_eq!(webp_size(&extended), Some((800, 1131)));
        // Not one.
        for junk in [
            &b"RIFF"[..],
            b"\x89PNG\r\n\x1a\n0000000000000000000000000000",
        ] {
            assert_eq!(webp_size(junk), None);
        }
        assert_eq!(webp_size(&header(b"VP8 ", &[0; 10])), None);
    }
}
