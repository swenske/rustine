//! Rides with friends, agreed on beforehand: a road, a day and an hour,
//! and who is asked along.
//!
//! | Method | Path                    | Body          | Answer                              |
//! |--------|-------------------------|---------------|-------------------------------------|
//! | GET    | `/meetups`              | –             | `[`[`Meetup`]`]`, the soonest first |
//! | POST   | `/meetups`              | [`NewMeetup`] | [`Meetup`]                          |
//! | PUT    | `/meetups/{id}/answer`  | [`Answered`]  | [`Meetup`]                          |
//! | DELETE | `/meetups/{id}`         | –             | 204                                 |
//!
//! All of them need a session, on a server that says `meetups`
//! (`crate::api::ServerInfo`). Whoever makes one is its host, and asks
//! along riders they follow or who follow them, each having said yes to
//! the other at least one way: nobody is asked by a stranger. A guest
//! says yes or no, and may say otherwise until it starts; the host calls
//! it off by deleting it. Host and guests see it, with who was asked and
//! what each said, and nobody else: somebody else's is a 404.
//!
//! The road is named as riding together names it: its room
//! (`crate::ride::route_room`; the track's, `crate::ride::track_room`),
//! by which each game finds it among its own, and its name, for people.
//! From a little before its hour ([`OPENS_BEFORE_S`]) a game offers to go
//! there; those who went are on the road together as on any, and set off
//! from its line at its hour. Where its host ticked it ([`Meetup::together`]),
//! those riding it stay together: each game draws its rider towards the
//! others, whatever their legs, and a ride so ridden goes on no board
//! (`crate::activity::NewActivity::together`).

use serde::{Deserialize, Serialize};

use crate::social::Rider;

/// The longest a meetup's title may be, in characters.
pub const TITLE_CHARS: usize = 80;
/// As many riders as one may ask along.
pub const GUESTS: usize = 30;
/// As many meetups to come as a rider may host.
pub const AHEAD: usize = 20;
/// How far ahead one may be set, seconds: a year.
pub const FURTHEST_S: i64 = 366 * 86_400;
/// From how long before its hour a game offers to go there, seconds.
pub const OPENS_BEFORE_S: i64 = 600;
/// How long after its hour it is still listed, and gone to, seconds.
pub const OPEN_FOR_S: i64 = 2 * 3600;
/// How long before its hour host and guests are reminded of it, seconds.
pub const REMIND_BEFORE_S: i64 = 900;

/// What a guest said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// Nothing yet.
    #[default]
    Invited,
    Yes,
    No,
    /// Something a newer build knows.
    #[serde(other)]
    Unknown,
}

/// A rider asked along, and what they said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guest {
    #[serde(flatten)]
    pub rider: Rider,
    #[serde(default)]
    pub answer: Answer,
}

/// A ride with friends, as its host and its guests see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meetup {
    pub id: i64,
    pub host: Rider,
    pub title: String,
    /// The road's name; none on the track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// Its room, as riding together names it.
    pub room: String,
    /// When it starts: Unix time.
    pub starts_at: i64,
    /// Whether those riding it stay together.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub together: bool,
    #[serde(default)]
    pub guests: Vec<Guest>,
    /// Whether who asks is its host; else what they said, as a guest.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub yours: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
}

impl Meetup {
    /// Whether it is time to go there, at `now`: from a little before its
    /// hour, for as long as it is listed.
    pub fn open(&self, now: i64) -> bool {
        (self.starts_at - OPENS_BEFORE_S..=self.starts_at + OPEN_FOR_S).contains(&now)
    }

    /// Whether who asks goes: its host, or a guest who said yes.
    pub fn going(&self) -> bool {
        self.yours || self.answer == Some(Answer::Yes)
    }
}

/// A meetup to make.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewMeetup {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    pub room: String,
    pub starts_at: i64,
    #[serde(default)]
    pub together: bool,
    /// The user names of those asked along.
    #[serde(default)]
    pub guests: Vec<String>,
}

/// What a guest says: yes or no.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answered {
    pub answer: Answer,
}

/// What a rider's phone is told of a meetup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum News {
    /// They are asked along.
    Invited,
    /// It starts soon.
    Soon,
    /// Its host called it off.
    CalledOff,
    #[serde(other)]
    Unknown,
}

/// A meetup in a few words, for a notification: who hosts it, what it is
/// called, where and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brief {
    pub id: i64,
    pub host: Rider,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    pub starts_at: i64,
}

/// A road a meetup may be on, as a server names it for who holds no
/// route file (a phone's web app; a game names its own): its room, and
/// its name. The track has none: who reads it words it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Road {
    pub room: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lea() -> Rider {
        Rider {
            username: "lea".into(),
            display_name: "Léa".into(),
            country: None,
        }
    }

    #[test]
    fn on_the_wire() {
        let guest = Guest {
            rider: lea(),
            answer: Answer::Yes,
        };
        assert_eq!(
            serde_json::to_string(&guest).unwrap(),
            r#"{"username":"lea","display_name":"Léa","answer":"yes"}"#
        );
        // What a newer server says that this build does not know.
        let newer: Guest = serde_json::from_str(
            r#"{"username":"tom","display_name":"Tom","answer":"maybe","mood":"sunny"}"#,
        )
        .unwrap();
        assert_eq!(newer.answer, Answer::Unknown);
        let meetup: Meetup = serde_json::from_str(
            r#"{"id":4,"host":{"username":"lea","display_name":"Léa"},"title":"Dimanche",
                "room":"abc","starts_at":1800000000}"#,
        )
        .unwrap();
        assert_eq!(meetup.route, None);
        assert!(!meetup.together && !meetup.yours && meetup.guests.is_empty());
        assert_eq!(meetup.answer, None);
        let news: News = serde_json::from_str(r#""postponed""#).unwrap();
        assert_eq!(news, News::Unknown);
    }

    #[test]
    fn a_meetup_is_gone_to_around_its_hour_by_those_who_go() {
        let mut meetup = Meetup {
            id: 1,
            host: lea(),
            title: "Dimanche".into(),
            route: None,
            room: "abc".into(),
            starts_at: 10_000,
            together: true,
            guests: Vec::new(),
            yours: false,
            answer: Some(Answer::Invited),
        };
        assert!(!meetup.open(10_000 - OPENS_BEFORE_S - 1));
        assert!(meetup.open(10_000 - OPENS_BEFORE_S));
        assert!(meetup.open(10_000 + OPEN_FOR_S));
        assert!(!meetup.open(10_000 + OPEN_FOR_S + 1));
        assert!(!meetup.going());
        meetup.answer = Some(Answer::Yes);
        assert!(meetup.going());
        meetup.answer = Some(Answer::No);
        assert!(!meetup.going());
        meetup.yours = true;
        assert!(meetup.going());
    }
}
