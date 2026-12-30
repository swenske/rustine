//! Riders of a server who follow each other, and the bravos they give
//! each other's rides.
//!
//! | Method | Path                            | Body              | Answer                    |
//! |--------|---------------------------------|-------------------|---------------------------|
//! | GET    | `/social`                       | –                 | [`Circle`]                |
//! | GET    | `/social/riders`                | `?q=`             | `[`[`Found`]`]`           |
//! | PUT    | `/social/following/{username}`  | –                 | [`Circle`]                |
//! | DELETE | `/social/following/{username}`  | –                 | [`Circle`]                |
//! | PUT    | `/social/followers/{username}`  | `?follow_back=`   | [`Circle`]                |
//! | DELETE | `/social/followers/{username}`  | –                 | [`Circle`]                |
//! | GET    | `/social/feed`                  | `?limit=&before=` | `[`[`FeedRide`]`]`, the latest first |
//! | GET    | `/social/riding`                | –                 | `[`[`RidingNow`]`]`       |
//! | PUT    | `/activities/{id}/bravo`        | –                 | [`Bravos`]                |
//! | DELETE | `/activities/{id}/bravo`        | –                 | [`Bravos`]                |
//! | GET    | `/activities/{id}/bravos`       | –                 | [`Bravos`], with who      |
//! | GET    | `/social/notices`               | –                 | [`Notices`]               |
//! | POST   | `/social/notices/seen`          | –                 | [`Notices`], all seen     |
//! | GET    | `/me/mails`                     | –                 | [`MailSettings`]          |
//! | PUT    | `/me/mails`                     | [`MailChange`]    | [`MailSettings`]          |
//!
//! A rider is told of what others did that concerns them ([`Notice`]):
//! who asks to follow them, who said yes to them, who gave one of their
//! rides a bravo; in the game, and by mail unless they said not to, a
//! kind at a time ([`MailSettings`]). What is taken back (a request
//! withdrawn or refused, a bravo taken back) is no longer told.
//!
//! All of them need a session. To follow someone is to ask them: nothing
//! of their rides is shown before they said yes (`PUT /followers/…` on
//! their side), and they may say no, or take it back, at any time. Who
//! says yes may follow back at once ([`Accepting`]): who asked does not
//! say yes to that, having asked first. A
//! follower sees what a ride adds up to ([`FeedRide`]), never its seconds
//! nor where it went, and may give it a bravo; whose ride it is sees who
//! did. A follower also sees who of those they follow rides now
//! ([`RidingNow`]: in which room, how far along and how fast, as riding
//! together would show them), to go and ride beside them. Somebody who is not on this server, not active, or oneself, is
//! not found; a ride one may not see neither.

use serde::{Deserialize, Serialize};

use crate::activity::Source;

/// How a rider says yes to someone asking to follow them
/// (`PUT /social/followers/{username}`, in the query), on a server that
/// says `follow_back`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Accepting {
    /// Follows them back at once, without their yes (they asked first):
    /// as far as one may follow riders.
    #[serde(default)]
    pub follow_back: bool,
}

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

/// A rider as members see them on their card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiderCard {
    pub rider: Rider,
    /// Where they ride, in their own words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// Their page at Strava (`crate::api::strava_athlete`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strava_url: Option<String>,
    /// When their picture was last changed, if they have one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<i64>,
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

/// Someone followed who rides now, on a server that says `riding_now`
/// (`crate::api::ServerInfo`): where riding together has them. The room
/// names their route only to a game that has the same file
/// (`crate::ride::route_room`); the server knows no more of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RidingNow {
    pub rider: Rider,
    /// The room of the route they ride; none on the track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    /// How far along they are, metres, laps adding up
    /// (`crate::ride::RiderState::distance_m`), and how fast.
    pub distance_m: f64,
    pub speed_mps: f32,
}

/// How many ride now, for an administrator or their tool (`GET
/// /admin/riding`, `crate::keys::Scope::Riding`): everybody is counted,
/// nobody is named but those the administrator sees riding anyway,
/// themselves and whom they follow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RidingCount {
    pub riders: u32,
    /// The virtual riders the server adds to them.
    #[serde(default)]
    pub virtual_riders: u32,
    #[serde(default)]
    pub known: Vec<RidingNow>,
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

/// What someone did that concerns a rider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    /// They ask to follow the rider.
    Asked,
    /// They said yes to the rider's asking.
    Accepted,
    /// They gave one of the rider's rides a bravo.
    Bravo,
    /// They took the rider's first place on a route's board.
    FirstLost,
    /// Something a newer build knows.
    #[default]
    #[serde(other)]
    Unknown,
}

/// One thing a rider is told of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub id: i64,
    #[serde(default)]
    pub kind: NoticeKind,
    /// Who did it.
    pub rider: Rider,
    /// The ride it is about, for a bravo: its number and its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ride: Option<(i64, String)>,
    /// The route's name, for a first place lost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// When: Unix time.
    pub at: i64,
    /// Whether the rider has seen it already.
    #[serde(default)]
    pub seen: bool,
}

/// What a rider is told of, the latest first.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Notices {
    /// How many they have not seen.
    #[serde(default)]
    pub unseen: u32,
    #[serde(default)]
    pub notices: Vec<Notice>,
}

/// Of what a rider is told by mail, a kind at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailSettings {
    /// Who asks to follow them, and who said yes to them.
    pub follows: bool,
    /// The bravos their rides are given.
    pub bravos: bool,
    /// What is new on the server, once a week at most; none from a
    /// server before 0.50.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub news: Option<bool>,
    /// A first place on a route's board taken from them; none from a
    /// server before 0.50.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firsts: Option<bool>,
}

/// A change to them; what is absent stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MailChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bravos: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub news: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firsts: Option<bool>,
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
        // A notice of a kind a newer server knows still reads.
        let notice: Notice = serde_json::from_str(
            r#"{"id":3,"kind":"cheered_loudly","rider":{"username":"tom","display_name":"Tom"},"at":1}"#,
        )
        .unwrap();
        assert_eq!(
            (notice.kind, notice.ride, notice.seen),
            (NoticeKind::Unknown, None, false)
        );
        assert_eq!(
            serde_json::to_string(&MailChange {
                bravos: Some(false),
                ..MailChange::default()
            })
            .unwrap(),
            r#"{"bravos":false}"#
        );
    }
}
