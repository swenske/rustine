//! API keys: what an administrator makes on the website's admin page for a
//! tool to do one kind of thing without a session (`Authorization: Bearer
//! <key>`), as long as they are an administrator: read the players'
//! reports and answer them (`Scope::Feedback`, `crate::feedback`'s
//! `/admin/feedback` but deleting), read how many ride now
//! (`Scope::Riding`, `GET /admin/riding`,
//! [`crate::social::RidingCount`]), or read the tracks members propose
//! for routes and download them (`Scope::Proposals`, `crate::routes`'
//! `GET /admin/proposals` and `GET /admin/proposals/{id}/gpx`: never a
//! decision). A key is shown once, when it is made, and kept as its
//! SHA-256.
//!
//! Under [`crate::api::PREFIX`], an administrator's session only:
//!
//! | Method | Path               | Body       | Answer                    |
//! |--------|--------------------|------------|---------------------------|
//! | GET    | `/admin/keys`      | –          | `[`[`ApiKey`]`]`          |
//! | POST   | `/admin/keys`      | [`NewKey`] | [`MadeKey`] (201)         |
//! | DELETE | `/admin/keys/{id}` | –          | 204                       |

use serde::{Deserialize, Serialize};

/// What a key begins with, for whoever finds one to know what it is.
pub const KEY_PREFIX: &str = "rk_";
/// As many characters as a key's name has.
pub const MAX_NAME_CHARS: usize = 60;

/// What a key may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Read the reports, their logs and pictures, and answer them.
    Feedback,
    /// Read the proposed tracks and download them: never publish nor
    /// decline one.
    Proposals,
    /// Read how many ride now, and who among those its maker sees riding.
    Riding,
    /// What a newer server knows.
    #[default]
    #[serde(other)]
    Unknown,
}

impl Scope {
    /// As it goes in a database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Feedback => "feedback",
            Self::Proposals => "proposals",
            Self::Riding => "riding",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_text(text: &str) -> Self {
        match text {
            "feedback" => Self::Feedback,
            "proposals" => Self::Proposals,
            "riding" => Self::Riding,
            _ => Self::Unknown,
        }
    }
}

/// A key to make.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewKey {
    /// What it is for, or where it is kept.
    pub name: String,
    pub scope: Scope,
}

/// A key just made: the only time it is shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MadeKey {
    pub id: i64,
    pub api_key: String,
}

/// A key, as the admin page lists it (never the key itself).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiKey {
    pub id: i64,
    pub name: String,
    pub scope: Scope,
    /// The administrator who made it, whose rights it has (their user
    /// name).
    pub owner: String,
    /// Unix seconds.
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_at: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_reads_as_it_is_kept_and_a_newer_one_as_unknown() {
        for scope in [Scope::Feedback, Scope::Proposals, Scope::Riding] {
            assert_eq!(Scope::from_text(scope.as_str()), scope);
        }
        let newer: NewKey = serde_json::from_str(r#"{"name":"x","scope":"everything"}"#).unwrap();
        assert_eq!(newer.scope, Scope::Unknown);
    }
}
