//! What players tell the administrators of their server: a problem their
//! game met, which the game offers to send itself, a comment they wrote,
//! or something wrong they saw on a route, from the photo mode, with the
//! picture they saw it in and where it was ([`Place`]).
//!
//! Under [`crate::api::PREFIX`]:
//!
//! | Method | Path                           | Body             | Answer                        |
//! |--------|--------------------------------|------------------|-------------------------------|
//! | POST   | `/feedback`                    | [`NewReport`]    | 201 [`Sent`] (session)        |
//! | PUT    | `/feedback/{id}/picture`       | the picture      | 204 (its sender, once)        |
//! | GET    | `/me/feedback`                 | –                | `[`[`OwnReport`]`]`           |
//! | GET    | `/me/feedback/{id}/picture`    | –                | the picture (its sender)      |
//! | GET    | `/admin/feedback`              | –                | `[`[`Report`]`]`, no log      |
//! | GET    | `/admin/feedback/{id}`         | –                | [`Report`], with its log      |
//! | GET    | `/admin/feedback/{id}/picture` | –                | the picture                   |
//! | POST   | `/admin/feedback/{id}/answer`  | [`ReportAnswer`] | [`Report`]; its sender mailed |
//! | POST   | `/admin/feedback/{id}/done`    | –                | 204                           |
//! | DELETE | `/admin/feedback/{id}`         | –                | 204                           |
//!
//! The administrators are told of each by mail, and its sender of what
//! they answer. Nothing is sent without the player: the game shows what
//! would go, and sends it when asked to. A server that takes reports of
//! routes says so (`crate::api::ServerInfo::route_reports`).

use serde::{Deserialize, Serialize};

use crate::social::Rider;

/// As many characters as a player writes.
pub const MAX_TEXT_CHARS: usize = 4000;
/// As much as is said of what went wrong (a panic, its place, its stack).
pub const MAX_PROBLEM_BYTES: usize = 32 << 10;
/// As much of the game's log as goes with a report.
pub const MAX_LOG_BYTES: usize = 256 << 10;
/// As large as the picture of a report of a route may be: a JPEG of some
/// 1920 pixels across takes well under it.
pub const MAX_PICTURE_BYTES: usize = 3 << 20;
/// As many characters as an administrator's answer.
pub const MAX_ANSWER_CHARS: usize = 4000;

/// What a report is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    /// Something went wrong in the game, which offered to say so.
    Problem,
    /// What a player wrote, from the menu.
    Comment,
    /// Something wrong a player saw on a route, from the photo mode: what
    /// they wrote, where it was ([`Place`]) and the picture.
    Route,
    /// What a newer build knows.
    #[default]
    #[serde(other)]
    Unknown,
}

impl ReportKind {
    /// As it goes in a database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Problem => "problem",
            Self::Comment => "comment",
            Self::Route => "route",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_text(text: &str) -> Self {
        match text {
            "problem" => Self::Problem,
            "comment" => Self::Comment,
            "route" => Self::Route,
            _ => Self::Unknown,
        }
    }
}

/// Where a report stands, as the administrators say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus {
    /// Nobody has said anything of it yet.
    #[default]
    Received,
    /// An administrator is on it.
    InProgress,
    /// Dealt with: put right, or answered.
    Done,
    /// Not to be acted on.
    Declined,
    /// What a newer server knows.
    #[serde(other)]
    Unknown,
}

impl ReportStatus {
    /// As it goes in a database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Received => "received",
            Self::InProgress => "in_progress",
            Self::Done => "done",
            Self::Declined => "declined",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_text(text: &str) -> Self {
        match text {
            "received" => Self::Received,
            "in_progress" => Self::InProgress,
            "done" => Self::Done,
            "declined" => Self::Declined,
            _ => Self::Unknown,
        }
    }

    /// Whether nothing more is to be done of it.
    pub fn closed(self) -> bool {
        matches!(self, Self::Done | Self::Declined)
    }
}

/// Where a player was when they reported something on a route, and what
/// their camera saw: enough to find it on the ground, in the route's file
/// and in the game. Every part may be left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// How far along the road the rider was, metres from its start.
    #[serde(default)]
    pub road_m: f64,
    /// How long the route is, metres: with its name, which file it was.
    #[serde(default)]
    pub length_m: f64,
    /// Where the rider was, where the camera was and the point it looked
    /// at: latitude and longitude, degrees. None on a route that does not
    /// say where it is (the track).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rider: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub looked_at: Option<[f64; 2]>,
    /// The camera in the route's own frame (`x` east, `y` up, `z` south,
    /// metres): where it was and what it looked at.
    #[serde(default)]
    pub eye: [f32; 3],
    #[serde(default)]
    pub target: [f32; 3],
    /// The lens's focal length, millimetres on a full frame.
    #[serde(default)]
    pub focal_mm: f32,
    /// The hour of the world, 0 to 24.
    #[serde(default)]
    pub hour: f32,
    /// The weather and the season of the picture, as the game names them
    /// (`fine`, `rain`…; `spring`…).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub weather: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub season: String,
}

/// A report, as a game sends it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewReport {
    pub kind: ReportKind,
    /// What the player wrote; may be empty for a problem.
    #[serde(default)]
    pub text: String,
    /// The game's version.
    pub version: String,
    /// The system it runs on, and what draws its picture.
    #[serde(default)]
    pub system: String,
    /// The route it was on, or was getting ready, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// What went wrong, as the game saw it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// The end of the game's log, when the player sends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
    /// Where it was seen, for a report of a route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
}

/// What the server says of a report it kept: its number, which its
/// picture goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub id: i64,
}

/// A report, as an administrator reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub id: i64,
    pub kind: ReportKind,
    /// Who sent it.
    pub from: Rider,
    /// Unix seconds.
    pub created_at: i64,
    #[serde(default)]
    pub text: String,
    pub version: String,
    #[serde(default)]
    pub system: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Whether a log came with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_log: bool,
    /// The log, when one report is asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
    /// Whether an administrator has dealt with it: its status closed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
    #[serde(default)]
    pub status: ReportStatus,
    /// What an administrator answered its sender, and when (Unix
    /// seconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_at: Option<i64>,
    /// Where it was seen, for a report of a route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// Whether a picture came with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_picture: bool,
}

/// A report, as its sender reads it again: what they sent, where it
/// stands and what the administrators answered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OwnReport {
    pub id: i64,
    pub kind: ReportKind,
    /// Unix seconds.
    pub created_at: i64,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// How far along the route, metres, for a report of a route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub road_m: Option<f64>,
    #[serde(default)]
    pub status: ReportStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_at: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_picture: bool,
}

/// An administrator says where a report stands, with a word to its sender
/// (empty: none, or the one said before taken back).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportAnswer {
    pub status: ReportStatus,
    #[serde(default)]
    pub answer: String,
}

/// What a report's picture is, from its first bytes: its media type, if
/// it is a JPEG, a WebP or a PNG.
pub fn picture_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else {
        None
    }
}

/// `text` cut to `max_bytes` at most, on a character's edge; the end
/// kept when `from_end` (a log's last lines say the most).
pub fn cut(text: &str, max_bytes: usize, from_end: bool) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    if from_end {
        let mut start = text.len() - max_bytes;
        while !text.is_char_boundary(start) {
            start += 1;
        }
        &text[start..]
    } else {
        let mut end = max_bytes;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        &text[..end]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_reads_with_what_it_leaves_out() {
        let json = r#"{"kind":"comment","text":"Super !","version":"0.49.0"}"#;
        let report: NewReport = serde_json::from_str(json).unwrap();
        assert_eq!(report.kind, ReportKind::Comment);
        assert_eq!((report.problem, report.log), (None, None));
        let newer: NewReport =
            serde_json::from_str(r#"{"kind":"idea","version":"9.0.0"}"#).unwrap();
        assert_eq!(newer.kind, ReportKind::Unknown);
        for kind in [ReportKind::Problem, ReportKind::Comment, ReportKind::Route] {
            assert_eq!(ReportKind::from_text(kind.as_str()), kind);
        }
        for status in [
            ReportStatus::Received,
            ReportStatus::InProgress,
            ReportStatus::Done,
            ReportStatus::Declined,
        ] {
            assert_eq!(ReportStatus::from_text(status.as_str()), status);
        }
        assert!(ReportStatus::Declined.closed() && !ReportStatus::InProgress.closed());
        // A place says what it knows; an older report, nothing.
        let route: NewReport = serde_json::from_str(
            r#"{"kind":"route","text":"Un arbre sur la route","version":"0.73.0",
                "place":{"road_m":1234.5,"rider":[45.1,5.2]}}"#,
        )
        .unwrap();
        let place = route.place.unwrap();
        assert_eq!((place.road_m, place.rider), (1234.5, Some([45.1, 5.2])));
        assert_eq!((place.camera, place.focal_mm), (None, 0.0));
        let older: Report = serde_json::from_str(
            r#"{"id":1,"kind":"problem","from":{"username":"lea","display_name":"Léa"},
                "created_at":1,"version":"0.49.0","done":true}"#,
        )
        .unwrap();
        assert_eq!(older.status, ReportStatus::Received);
        assert!(older.done && !older.has_picture && older.place.is_none());
    }

    #[test]
    fn a_picture_is_known_by_its_first_bytes() {
        assert_eq!(
            picture_type(&[0xff, 0xd8, 0xff, 0xe0, 0]),
            Some("image/jpeg")
        );
        assert_eq!(picture_type(b"RIFF\x10\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(picture_type(b"\x89PNG\r\n\x1a\n\0\0"), Some("image/png"));
        assert_eq!(picture_type(b"<svg onload=x>"), None);
        assert_eq!(picture_type(b"RIFF"), None);
    }

    #[test]
    fn text_is_cut_on_a_character() {
        assert_eq!(cut("été", 10, false), "été");
        assert_eq!(cut("été", 2, false), "é");
        assert_eq!(cut("été", 3, false), "ét");
        assert_eq!(cut("été", 2, true), "é");
        assert_eq!(cut("abcdef", 3, true), "def");
    }
}
