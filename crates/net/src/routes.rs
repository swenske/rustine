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

use serde::{Deserialize, Serialize};

use crate::social::Rider;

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
