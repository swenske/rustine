//! The pictures of a server's home page: the game's own two (the road
//! above the sea at the page's opening, the velodrome at its close) until
//! an administrator gives others from the website's admin page, cropped
//! there to the frame the page shows them in.
//!
//! A picture is a WebP or a JPEG of exactly [`SHOT_SIZE`], and may have
//! the same twice as large ([`LARGE_SIZE`]) for screens with more pixels;
//! what a camera wrote in it besides the picture is let go. The pictures
//! given are one lot: the page shows two of them drawn at random, one at
//! its opening and one at its close, and changes one then the other now
//! and then; one alone goes at its opening, the game's own staying at its
//! close.
//!
//! Under [`crate::api::PREFIX`], an administrator's session only:
//!
//! | Method | Path                           | Body          | Answer            |
//! |--------|--------------------------------|---------------|-------------------|
//! | GET    | `/admin/home/shots`            | –             | `[`[`Shot`]`]`    |
//! | POST   | `/admin/home/shots`            | the picture   | [`Shot`] (201)    |
//! | PUT    | `/admin/home/shots/{id}/large` | twice as large| [`Shot`]          |
//! | PUT    | `/admin/home/shots/{id}/alt`   | [`Alts`]      | [`Shot`]          |
//! | DELETE | `/admin/home/shots/{id}`       | –             | 204               |
//!
//! The pictures themselves are the website's, for everyone:
//! `/img/shots/<id>.webp` (or `.jpg`), and `<id>-2x` for the large one;
//! and so is their list, which the game shows on its Accueil before
//! anyone is in: `GET /home/shots` answers `[`[`Shown`]`]`, in the
//! page's order, empty where none was given (the game then shows its
//! own). A server older than that answers 404.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The width and the height of a picture of the home page, pixels: what
/// the game's photo mode makes for the website (2480 × 1395), halved.
pub const SHOT_SIZE: (u32, u32) = (1240, 698);
/// The same picture for a screen with twice the pixels, each way.
pub const LARGE_SIZE: (u32, u32) = (2480, 1396);
/// The largest picture taken, bytes, and the largest large one.
pub const MAX_SHOT_BYTES: usize = 1 << 20;
pub const MAX_LARGE_BYTES: usize = 4 << 20;
/// As many pictures as the page holds.
pub const MAX_SHOTS: usize = 24;
/// As many characters as say what a picture shows.
pub const MAX_ALT_CHARS: usize = 300;

/// What a picture is kept as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Webp,
    Jpeg,
    #[default]
    #[serde(other)]
    Unknown,
}

impl Format {
    /// As it goes in a database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Webp => "webp",
            Self::Jpeg => "jpeg",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_text(text: &str) -> Self {
        match text {
            "webp" => Self::Webp,
            "jpeg" => Self::Jpeg,
            _ => Self::Unknown,
        }
    }

    /// What its file's name ends with.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Webp | Self::Unknown => "webp",
        }
    }

    pub fn media_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Webp | Self::Unknown => "image/webp",
        }
    }
}

/// A picture an administrator gave the home page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shot {
    pub id: i64,
    /// Where the website serves it (`/img/shots/12.webp`).
    pub src: String,
    /// Its size, bytes.
    pub size: u64,
    /// Where it serves the same twice as large, once given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub large: Option<String>,
    /// What it shows, for who cannot see it, by language (`fr`, `en`,
    /// `de`): a language without words has the page's own, which say no
    /// more than that it is a picture of the game.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub alts: BTreeMap<String, String>,
    /// Unix time.
    pub created_at: i64,
}

/// A picture of the home page as anyone may have it: where the website
/// serves it, and the same twice as large, and what it shows by
/// language, as [`Shot`] has them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    pub src: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub large: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub alts: BTreeMap<String, String>,
}

impl From<Shot> for Shown {
    fn from(shot: Shot) -> Self {
        Self {
            src: shot.src,
            large: shot.large,
            alts: shot.alts,
        }
    }
}

/// What a picture shows, by language; a language left out, or without
/// words, has none.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Alts {
    #[serde(default)]
    pub alts: BTreeMap<String, String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_server_s_words_read() {
        // What a newer server adds is let go.
        let shot: Shot = serde_json::from_str(
            r#"{"id":3,"slot":"middle","src":"/img/shots/3.avif","size":9,"created_at":1}"#,
        )
        .unwrap();
        assert_eq!(shot.large, None);
        assert!(shot.alts.is_empty());
        assert_eq!(Format::from_text("jpeg").extension(), "jpg");
        assert_eq!(Format::from_text("webp").media_type(), "image/webp");
        // The large picture has twice the pixels each way, as the
        // website's own.
        assert_eq!(LARGE_SIZE, (2 * SHOT_SIZE.0, 2 * SHOT_SIZE.1));
        assert_eq!(
            crate::routes::webp_size(include_bytes!("../../server/web/img/opening.webp")),
            Some(SHOT_SIZE)
        );
        assert_eq!(
            crate::routes::webp_size(include_bytes!("../../server/web/img/opening-2x.webp")),
            Some(LARGE_SIZE)
        );
    }
}
