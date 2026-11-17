//! Riders of a server who follow each other, and the bravos they give
//! each other's rides.
//!
//! | Method | Path                            | Body              | Answer                    |
//! |--------|---------------------------------|-------------------|---------------------------|
//! | GET    | `/social`                       | –                 | [`Circle`]                |
//! | GET    | `/social/riders`                | `?q=`             | `[`[`Found`]`]`           |
//! | PUT    | `/social/following/{username}`  | –                 | [`Circle`]                |
//! | DELETE | `/social/following/{username}`  | –                 | [`Circle`]                |
//! | PUT    | `/social/followers/{username}`  | –                 | [`Circle`]                |
//! | DELETE | `/social/followers/{username}`  | –                 | [`Circle`]                |
//! | GET    | `/social/feed`                  | `?limit=&before=` | `[`[`FeedRide`]`]`, the latest first |
//! | PUT    | `/activities/{id}/bravo`        | –                 | [`Bravos`]                |
//! | DELETE | `/activities/{id}/bravo`        | –                 | [`Bravos`]                |
//! | GET    | `/activities/{id}/bravos`       | –                 | [`Bravos`], with who      |
//!
//! All of them need a session. To follow someone is to ask them: nothing
//! of their rides is shown before they said yes (`PUT /followers/…` on
//! their side), and they may say no, or take it back, at any time. A
//! follower sees what a ride adds up to ([`FeedRide`]), never its seconds
//! nor where it went, and may give it a bravo; whose ride it is sees who
//! did. Somebody who is not on this server, not active, or oneself, is
//! not found; a ride one may not see neither.

use serde::{Deserialize, Serialize};

use crate::activity::Source;

/// As many riders as a search finds.
pub const FOUND: usize = 20;
/// As few letters as a search takes.
pub const SEARCH_MIN_CHARS: usize = 2;

/// A rider, as other riders see them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rider {
    pub username: String,
    pub display_name: String,
    /// The code of the country they say they are from
    /// ([`crate::countries`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
}

/// Who a rider follows and who follows them, and what waits for a yes,
/// each list by name.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Circle {
    /// Those whose rides this rider sees.
    #[serde(default)]
    pub following: Vec<Rider>,
    /// Those this rider asked to follow, who did not say yet.
    #[serde(default)]
    pub asked: Vec<Rider>,
    /// Those who see this rider's rides.
    #[serde(default)]
    pub followers: Vec<Rider>,
    /// Those who asked to follow this rider, and wait for their word.
    #[serde(default)]
    pub requests: Vec<Rider>,
}

/// Where a rider stands with another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    #[default]
    None,
    /// Asked to follow them; they did not say yet.
    Asked,
    Following,
    /// Something a newer build knows.
    #[serde(other)]
    Unknown,
}

/// A rider a search found, and where the one who searched stands with
/// them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    #[serde(flatten)]
    pub rider: Rider,
    #[serde(default)]
    pub relation: Relation,
    /// Whether they follow, or asked to follow, the one who searched.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follows_you: bool,
}

/// A ride of someone followed, as their followers see it: what it adds up
/// to, not its seconds nor where it went.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedRide {
    /// The server's number for it.
    pub id: i64,
    pub rider: Rider,
    pub started_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utc_offset_s: Option<i32>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    #[serde(default)]
    pub source: Source,
    pub moving_s: u32,
    pub distance_m: f32,
    pub climb_m: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_power_w: Option<u16>,
    #[serde(default)]
    pub bravos: Bravos,
}

/// The bravos a ride was given.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Bravos {
    #[serde(default)]
    pub count: u32,
    /// Whether the one who asks gave one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub given: bool,
    /// Who gave them, the latest first: told to whose ride it is only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub who: Vec<Rider>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_the_wire() {
        let found = Found {
            rider: Rider {
                username: "lea".into(),
                display_name: "Léa".into(),
                country: Some("FR".into()),
            },
            relation: Relation::Asked,
            follows_you: false,
        };
        assert_eq!(
            serde_json::to_string(&found).unwrap(),
            r#"{"username":"lea","display_name":"Léa","country":"FR","relation":"asked"}"#
        );
        // What a newer server says that this build does not know.
        let newer: Found = serde_json::from_str(
            r#"{"username":"tom","display_name":"Tom","relation":"blocked","mood":"sunny"}"#,
        )
        .unwrap();
        assert_eq!(newer.relation, Relation::Unknown);
        assert_eq!(newer.rider.country, None);
        let circle: Circle = serde_json::from_str("{}").unwrap();
        assert_eq!(circle, Circle::default());
        assert_eq!(
            serde_json::to_string(&Bravos::default()).unwrap(),
            r#"{"count":0}"#
        );
    }
}
