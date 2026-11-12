//! The routes a server shares with its members: added by its
//! administrators, listed and downloaded by every member's game, which
//! keeps them up to date (`GET /routes`, `GET /routes/{id}`; an
//! administrator adds one with `POST /admin/routes`, the file as it is,
//! and removes one with `DELETE /admin/routes/{id}`).

use serde::{Deserialize, Serialize};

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
