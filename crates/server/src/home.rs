//! The pictures of the home page (`rustine_net::home`): the game's own two
//! until an administrator gives others from the admin page, which crops
//! each to the frame the page shows it in.
//!
//! A picture is read as far as it takes to know it is a WebP or a JPEG of
//! the size asked, and kept without what a camera wrote beside it
//! (`crate::picture`), in the data directory (`home/<id>.webp`, and
//! `<id>-2x.webp` for the same twice as large), out of the database and
//! of its daily copies; the list is in the database. The website serves
//! them to everyone (`/img/shots/…`), as it does its own.
//!
//! A place of the page that has several shows one drawn at random, and
//! the page's script another every few seconds (`web/index.js`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use rustine_net::api::ErrorCode;
use rustine_net::home::{
    Alts, Format, LARGE_SIZE, MAX_ALT_CHARS, MAX_LARGE_BYTES, MAX_SHOT_BYTES, MAX_SHOTS, SHOT_SIZE,
    Shot, Shown as Public,
};

use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::Admin;
use crate::i18n::{self, Lang};
use crate::picture::{self, Picture};
use crate::state::AppState;

/// Where the website serves the pictures.
pub const PATH: &str = "/img/shots/";

fn invalid(what: impl Into<String>) -> ApiError {
    ApiError::bad_request(ErrorCode::InvalidPicture, what)
}

/// Where the files are, on a server that keeps some.
fn dir(state: &AppState) -> ApiResult<PathBuf> {
    state
        .settings()
        .home_dir
        .clone()
        .ok_or_else(ApiError::not_found)
}

/// A picture's file: `12.webp`, and `12-2x.webp` for the large one.
fn file_name(id: i64, large: bool, format: Format) -> String {
    let twice = if large { "-2x" } else { "" };
    format!("{id}{twice}.{}", format.extension())
}

/// The picture a file's name is, if it is one: its number, whether it is
/// the large one, what it is kept as.
fn named(name: &str) -> Option<(i64, bool, Format)> {
    let (stem, format) = match name.rsplit_once('.')? {
        (stem, "webp") => (stem, Format::Webp),
        (stem, "jpg") => (stem, Format::Jpeg),
        _ => return None,
    };
    let (number, large) = match stem.strip_suffix("-2x") {
        Some(number) => (number, true),
        None => (stem, false),
    };
    let plain = !number.is_empty()
        && number.len() <= 12
        && !number.starts_with('0')
        && number.bytes().all(|b| b.is_ascii_digit());
    if !plain {
        return None;
    }
    Some((number.parse().ok()?, large, format))
}

/// A picture as the list keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub id: i64,
    pub format: Format,
    pub size: u64,
    pub large: Option<Format>,
    /// What it shows, by language, as JSON.
    pub alts: Option<String>,
    pub created_at: i64,
}

impl Kept {
    fn src(&self) -> String {
        format!("{PATH}{}", file_name(self.id, false, self.format))
    }

    fn large_src(&self) -> Option<String> {
        self.large
            .map(|format| format!("{PATH}{}", file_name(self.id, true, format)))
    }

    fn alts(&self) -> BTreeMap<String, String> {
        self.alts
            .as_deref()
            .and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default()
    }

    fn shot(&self) -> Shot {
        Shot {
            id: self.id,
            src: self.src(),
            size: self.size,
            large: self.large_src(),
            alts: self.alts(),
            created_at: self.created_at,
        }
    }
}

/// A picture of the website's own, for everyone: the file `name` of the
/// pictures an administrator gave.
pub async fn picture(state: &AppState, name: &str) -> Response {
    let found = async {
        let dir = state.settings().home_dir.clone()?;
        let (id, large, format) = named(name)?;
        // One the list knows, kept as the name says.
        let kept = db::home_shot(&state.db(), id).ok()??;
        let known = if large { kept.large } else { Some(kept.format) };
        if known != Some(format) {
            return None;
        }
        let data = tokio::fs::read(dir.join(file_name(id, large, format)))
            .await
            .ok()?;
        Some((format, data))
    };
    match found.await {
        Some((format, data)) => (
            [
                (header::CONTENT_TYPE, format.media_type()),
                // A number never serves twice, but its large picture may
                // be given again.
                (header::CACHE_CONTROL, "public, max-age=86400"),
            ],
            data,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Text made fit to stand in an HTML attribute.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// What stands for a picture where the page shows one: its address, the
/// addresses by width when it has a large one, and what it shows.
#[derive(Clone)]
struct Shown {
    src: String,
    srcset: Option<String>,
    alt: String,
}

impl Shown {
    fn of(kept: &Kept, lang: Lang) -> Self {
        let src = kept.src();
        Self {
            srcset: kept
                .large_src()
                .map(|large| format!("{src} {}w, {large} {}w", SHOT_SIZE.0, LARGE_SIZE.0)),
            src,
            alt: kept
                .alts()
                .remove(lang.code())
                .filter(|words| !words.trim().is_empty())
                .unwrap_or_else(|| i18n::format(lang, "web.home.shot_given", &[])),
        }
    }

    /// The game's own picture `name` (`opening`, `velodrome`).
    fn own(name: &str, lang: Lang) -> Self {
        Self {
            src: format!("/img/{name}.webp"),
            srcset: Some(format!(
                "/img/{name}.webp {}w, /img/{name}-2x.webp {}w",
                SHOT_SIZE.0, LARGE_SIZE.0
            )),
            alt: i18n::format(lang, &format!("web.home.shot_{name}"), &[]),
        }
    }
}

/// The picture of a place of the page, as HTML: the one of `shown` at
/// `now`, and all of them for the page's script, which changes the
/// page's two pictures in turn when there are more than it shows
/// (`data-shots`: a list of `[src, srcset, alt]`, the same at both
/// places; `data-at`: which of them this place shows).
fn tag(shown: &[Shown], now: usize, lazy: bool) -> String {
    let Some(first) = shown.get(now) else {
        return String::new();
    };
    let srcset = first
        .srcset
        .as_deref()
        .map(|srcset| format!(" srcset=\"{}\"", escape(srcset)))
        .unwrap_or_default();
    let lazy = if lazy { " loading=\"lazy\"" } else { "" };
    let others = if shown.len() > 2 {
        let list: Vec<[&str; 3]> = shown
            .iter()
            .map(|s| {
                [
                    s.src.as_str(),
                    s.srcset.as_deref().unwrap_or(""),
                    s.alt.as_str(),
                ]
            })
            .collect();
        let json = serde_json::to_string(&list).unwrap_or_default();
        format!(" data-shots=\"{}\" data-at=\"{now}\"", escape(&json))
    } else {
        String::new()
    };
    format!(
        "<img class=\"shot\" src=\"{}\"{srcset} sizes=\"(min-width: 1100px) 570px, 100vw\" \
         width=\"{}\" height=\"{}\"{lazy} alt=\"{}\"{others}>",
        escape(&first.src),
        SHOT_SIZE.0,
        SHOT_SIZE.1,
        escape(&first.alt),
    )
}

/// A number drawn at random under `n`.
fn drawn(n: usize) -> usize {
    let mut byte = [0u8; 1];
    // Without randomness, the first one.
    let _ = getrandom::fill(&mut byte);
    usize::from(byte[0]) % n.max(1)
}

/// Which two of `n` pictures a page shows, at its opening and at its
/// close: two different ones, as `first` and `second` draw them (numbers
/// under `n` and under `n - 1`).
fn pair(n: usize, first: usize, second: usize) -> (usize, usize) {
    let opening = first % n.max(1);
    let closing = (opening + 1 + second % n.saturating_sub(1).max(1)) % n.max(1);
    (opening, closing)
}

/// The home page's pictures, at its opening and at its close
/// (`{{shot_opening}}`, `{{shot_closing}}`): two of those an
/// administrator gave, drawn at random, never the same at both; one
/// alone at its opening, the game's own at its close; without any, the
/// game's own two.
pub fn pictures(state: &AppState, lang: Lang) -> [String; 2] {
    let kept = if state.settings().home_dir.is_some() {
        db::home_shots(&state.db()).unwrap_or_default()
    } else {
        Vec::new()
    };
    let given: Vec<Shown> = kept.iter().map(|shot| Shown::of(shot, lang)).collect();
    match given.len() {
        0 => [
            tag(&[Shown::own("opening", lang)], 0, false),
            tag(&[Shown::own("velodrome", lang)], 0, true),
        ],
        1 => [
            tag(&given, 0, false),
            tag(&[Shown::own("velodrome", lang)], 0, true),
        ],
        n => {
            let (opening, closing) = pair(n, drawn(n), drawn(n - 1));
            [tag(&given, opening, false), tag(&given, closing, true)]
        }
    }
}

/// The pictures given, for anyone: the game's Accueil shows them. None
/// on a server that keeps none.
pub async fn shown(State(state): State<AppState>) -> ApiResult<Json<Vec<Public>>> {
    if state.settings().home_dir.is_none() {
        return Ok(Json(Vec::new()));
    }
    let kept = db::home_shots(&state.db())?;
    Ok(Json(kept.iter().map(|kept| kept.shot().into()).collect()))
}

/// The pictures given, for an administrator.
pub async fn list(State(state): State<AppState>, Admin(_): Admin) -> ApiResult<Json<Vec<Shot>>> {
    dir(&state)?;
    let kept = db::home_shots(&state.db())?;
    Ok(Json(kept.iter().map(Kept::shot).collect()))
}

/// A picture as a browser sent it: one of ours, of `size` exactly, with
/// nothing but the picture left in it.
fn checked(body: &[u8], size: (u32, u32)) -> ApiResult<Picture> {
    let picture = picture::read(body).ok_or_else(|| invalid("a WebP or a JPEG picture"))?;
    if (picture.width, picture.height) != size {
        return Err(invalid(format!(
            "a picture of {} by {} pixels: this one is {} by {}",
            size.0, size.1, picture.width, picture.height
        )));
    }
    Ok(picture)
}

/// Writes a picture's file: under a name of its own first, so that the
/// page never shows half a picture.
async fn write(dir: &std::path::Path, name: &str, bytes: &[u8]) -> ApiResult<()> {
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(anyhow::Error::from)?;
    let part = dir.join(format!("{name}.part"));
    tokio::fs::write(&part, bytes)
        .await
        .map_err(anyhow::Error::from)?;
    tokio::fs::rename(&part, dir.join(name))
        .await
        .map_err(anyhow::Error::from)?;
    Ok(())
}

/// Gives the home page a picture, for an administrator.
pub async fn add(
    State(state): State<AppState>,
    Admin(admin): Admin,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<Shot>)> {
    let dir = dir(&state)?;
    if body.len() > MAX_SHOT_BYTES {
        return Err(invalid("too large a picture"));
    }
    let picture = checked(&body, SHOT_SIZE)?;
    if db::home_shots(&state.db())?.len() >= MAX_SHOTS {
        return Err(invalid(format!(
            "the page holds {MAX_SHOTS} pictures already"
        )));
    }
    // Its number first: the file is named after it. The page shows a
    // picture only once its file is there (`picture` reads it).
    let id = db::add_home_shot(
        &state.db(),
        picture.format,
        picture.bytes.len() as u64,
        db::now(),
    )?;
    let name = file_name(id, false, picture.format);
    if let Err(e) = write(&dir, &name, &picture.bytes).await {
        db::delete_home_shot(&state.db(), id)?;
        return Err(e);
    }
    tracing::info!(id, size = picture.bytes.len(), by = %admin.username, "home picture given");
    let kept = db::home_shot(&state.db(), id)?.ok_or_else(ApiError::not_found)?;
    Ok((StatusCode::CREATED, Json(kept.shot())))
}

/// Gives a picture the same twice as large, or replaces it.
pub async fn put_large(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
    body: Bytes,
) -> ApiResult<Json<Shot>> {
    let dir = dir(&state)?;
    let kept = db::home_shot(&state.db(), id)?.ok_or_else(ApiError::not_found)?;
    if body.len() > MAX_LARGE_BYTES {
        return Err(invalid("too large a picture"));
    }
    let picture = checked(&body, LARGE_SIZE)?;
    write(&dir, &file_name(id, true, picture.format), &picture.bytes).await?;
    // Kept another way before: that file serves no more.
    if let Some(before) = kept.large.filter(|format| *format != picture.format) {
        let _ = tokio::fs::remove_file(dir.join(file_name(id, true, before))).await;
    }
    db::set_home_shot_large(&state.db(), id, picture.format)?;
    tracing::info!(id, size = picture.bytes.len(), by = %admin.username, "home picture given twice as large");
    let kept = db::home_shot(&state.db(), id)?.ok_or_else(ApiError::not_found)?;
    Ok(Json(kept.shot()))
}

/// Says what a picture shows, in the languages given.
pub async fn put_alt(
    State(state): State<AppState>,
    Admin(_): Admin,
    Path(id): Path<i64>,
    Json(said): Json<Alts>,
) -> ApiResult<Json<Shot>> {
    dir(&state)?;
    let mut alts = BTreeMap::new();
    for (code, words) in &said.alts {
        let Some(lang) = Lang::ALL.into_iter().find(|lang| lang.code() == code) else {
            return Err(invalid("words in one of the site's languages: fr, en, de"));
        };
        if let Some(words) = crate::api::clean(Some(words), MAX_ALT_CHARS) {
            alts.insert(lang.code().to_string(), words);
        }
    }
    let json = (!alts.is_empty())
        .then(|| serde_json::to_string(&alts))
        .transpose()
        .map_err(anyhow::Error::from)?;
    if !db::set_home_shot_alts(&state.db(), id, json.as_deref())? {
        return Err(ApiError::not_found());
    }
    let kept = db::home_shot(&state.db(), id)?.ok_or_else(ApiError::not_found)?;
    Ok(Json(kept.shot()))
}

/// Takes a picture back: the page shows the others of its place, or the
/// game's own again.
pub async fn remove(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let dir = dir(&state)?;
    let kept = db::delete_home_shot(&state.db(), id)?.ok_or_else(ApiError::not_found)?;
    let _ = tokio::fs::remove_file(dir.join(file_name(id, false, kept.format))).await;
    if let Some(format) = kept.large {
        let _ = tokio::fs::remove_file(dir.join(file_name(id, true, format))).await;
    }
    tracing::info!(id, by = %admin.username, "home picture taken back");
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_s_name_is_a_picture_or_nothing() {
        assert_eq!(named("12.webp"), Some((12, false, Format::Webp)));
        assert_eq!(named("12-2x.jpg"), Some((12, true, Format::Jpeg)));
        assert_eq!(file_name(12, true, Format::Jpeg), "12-2x.jpg");
        assert_eq!(file_name(7, false, Format::Webp), "7.webp");
        for other in [
            "",
            "12",
            ".webp",
            "12.png",
            "012.webp",
            "-2x.webp",
            "1-2x-2x.webp",
            "../12.webp",
            "12.webp/x",
            "1 2.webp",
            "+12.webp",
            "12.webp.part",
            "9999999999999.webp",
        ] {
            assert_eq!(named(other), None, "{other}");
        }
    }

    #[test]
    fn a_place_shows_a_picture_and_names_the_others() {
        let own = tag(&[Shown::own("opening", Lang::Fr)], 0, false);
        assert_eq!(
            own,
            "<img class=\"shot\" src=\"/img/opening.webp\" srcset=\"/img/opening.webp 1240w, \
             /img/opening-2x.webp 2480w\" sizes=\"(min-width: 1100px) 570px, 100vw\" \
             width=\"1240\" height=\"698\" alt=\"Un cycliste en low-poly sur une route à flanc \
             de colline au-dessus du Port de la Selva, une voiture plus loin dans le virage, un \
             chemin de terre sur la pente.\">"
        );
        let kept = |id, large, alts: Option<&str>| Kept {
            id,
            format: Format::Webp,
            size: 9,
            large,
            alts: alts.map(str::to_string),
            created_at: 1,
        };
        // What an administrator typed is text, never HTML.
        let typed = kept(
            3,
            Some(Format::Jpeg),
            Some(r#"{"fr":"Le col \"du\" <Firn> & son lac","de":" "}"#),
        );
        let shown = [
            Shown::of(&kept(2, None, None), Lang::Fr),
            Shown::of(&typed, Lang::Fr),
        ];
        let one = tag(&shown[..1], 0, true);
        assert_eq!(
            one,
            "<img class=\"shot\" src=\"/img/shots/2.webp\" sizes=\"(min-width: 1100px) 570px, \
             100vw\" width=\"1240\" height=\"698\" loading=\"lazy\" \
             alt=\"Une image du jeu Rustine.\">"
        );
        // Two given: each place shows its own, with nothing to change to.
        assert!(!tag(&shown, 1, true).contains("data-shots"));
        // More than the page shows: the script is told of them all, and
        // which this place shows.
        let third = Shown::of(&kept(5, None, None), Lang::Fr);
        let shown = [shown[0].clone(), shown[1].clone(), third];
        let two = tag(&shown, 1, true);
        assert!(two.contains(" data-at=\"1\""), "{two}");
        assert!(
            two.contains(
                "src=\"/img/shots/3.webp\" srcset=\"/img/shots/3.webp 1240w, \
                 /img/shots/3-2x.jpg 2480w\""
            ),
            "{two}"
        );
        assert!(
            two.contains("alt=\"Le col &quot;du&quot; &lt;Firn&gt; &amp; son lac\""),
            "{two}"
        );
        // All of them, in their order: what the script reads.
        let list = two
            .split("data-shots=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap()
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&");
        let list: Vec<[String; 3]> = serde_json::from_str(&list).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[1][0], "/img/shots/3.webp");
        assert_eq!(list[1][2], "Le col \"du\" <Firn> & son lac");
        assert_eq!(
            list[0],
            ["/img/shots/2.webp", "", "Une image du jeu Rustine."]
        );
        // A language without words has the page's own.
        assert_eq!(
            Shown::of(&typed, Lang::De).alt,
            "Ein Bild aus dem Spiel Rustine."
        );
        assert!(drawn(3) < 3 && drawn(0) == 0);
        // The page's two places never show the same picture.
        for n in 2..7 {
            for first in 0..n {
                for second in 0..n {
                    let (opening, closing) = pair(n, first, second);
                    assert!(opening < n && closing < n && opening != closing, "{n}");
                }
            }
        }
    }
}
