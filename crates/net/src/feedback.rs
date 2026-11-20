//! What players tell the administrators of their server: a problem their
//! game met, which the game offers to send itself, or a comment they
//! wrote.
//!
//! Under [`crate::api::PREFIX`]:
//!
//! | Method | Path                        | Body          | Answer                       |
//! |--------|-----------------------------|---------------|------------------------------|
//! | POST   | `/feedback`                 | [`NewReport`] | 201 (session)                |
//! | GET    | `/admin/feedback`           | –             | `[`[`Report`]`]`, no log     |
//! | GET    | `/admin/feedback/{id}`      | –             | [`Report`], with its log     |
//! | POST   | `/admin/feedback/{id}/done` | –             | 204                          |
//! | DELETE | `/admin/feedback/{id}`      | –             | 204                          |
//!
//! The administrators are told of each by mail. Nothing is sent without
//! the player: the game shows what would go, and sends it when asked to.

use serde::{Deserialize, Serialize};

use crate::social::Rider;

/// As many characters as a player writes.
pub const MAX_TEXT_CHARS: usize = 4000;
/// As much as is said of what went wrong (a panic, its place, its stack).
pub const MAX_PROBLEM_BYTES: usize = 32 << 10;
/// As much of the game's log as goes with a report.
pub const MAX_LOG_BYTES: usize = 256 << 10;

/// What a report is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    /// Something went wrong in the game, which offered to say so.
    Problem,
    /// What a player wrote, from the menu.
    Comment,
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
            Self::Unknown => "unknown",
        }
    }

    pub fn from_text(text: &str) -> Self {
        match text {
            "problem" => Self::Problem,
            "comment" => Self::Comment,
            _ => Self::Unknown,
        }
    }
}

/// A report, as a game sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
}

/// A report, as an administrator reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Whether an administrator has dealt with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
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
        for kind in [ReportKind::Problem, ReportKind::Comment] {
            assert_eq!(ReportKind::from_text(kind.as_str()), kind);
        }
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
