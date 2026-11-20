//! The routes a server shares with its members: added by its
//! administrators, listed and downloaded by every member's game, which
//! keeps them up to date (`GET /routes`, `GET /routes/{id}`; an
//! administrator adds one with `POST /admin/routes`, the file as it is,
//! and removes one with `DELETE /admin/routes/{id}`).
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
//! their name; stars only ever as their average.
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

use crate::social::Rider;

/// The largest GPX file a member may propose.
pub const MAX_GPX_BYTES: usize = 16 << 20;
/// As many proposals as a member may have waiting at once.
pub const MAX_WAITING: i64 = 5;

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
}

/// The stars a rider gives a route (1 to 5): their last word is the one
/// counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingChange {
    /// Its room ([`crate::ride::route_room`]).
    pub route: String,
    pub stars: u8,
}
