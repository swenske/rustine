//! What a logged-in user does with their own account.

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use rustine_i18n::Lang;
use rustine_net::api::{
    AGES, AVATAR_PX, DeleteAccount, EmailChange, ErrorCode, MAX_AVATAR_BYTES, MAX_NAME_CHARS,
    PasswordChange, Profile, SEXES, UserInfo, short_name, strava_athlete,
};
use rustine_net::countries::is_country;
use rustine_net::security::{Event, EventKind};

use super::register::VERIFY_SECONDS;
use super::session::Moving;
use super::{clean, confirm_password, email, password};
use crate::auth::{self, Secret};
use crate::db::{self, Purpose};
use crate::error::{ApiError, ApiResult};
use crate::extract::{Auth, ClientIp, Enrolling};
use crate::security::{self, Happened};
use crate::state::AppState;

/// Who is logged in, and what the server asks of them; a session that can
/// only add a second factor learns it here.
pub async fn me(
    State(state): State<AppState>,
    Enrolling(auth): Enrolling,
) -> ApiResult<Json<UserInfo>> {
    let mut info = auth.user.info();
    info.enrol = state.enrol_of(&state.db(), &auth.user)?;
    Ok(Json(info))
}

fn invalid_profile(what: &str) -> ApiError {
    ApiError::bad_request(ErrorCode::InvalidProfile, what)
}

/// Changes how others see the player: their name (once a month), their
/// rider's colours, their country, where they ride and their page at
/// Strava (an empty one: they no longer say); what only they and the
/// administrators read: their names, the language of their mails; and
/// what only they read: the year they were born and their sex, whether
/// the virtual riders may ride their laps again. All of it is checked
/// before any of it is kept.
pub async fn update_profile(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<Profile>,
) -> ApiResult<Json<UserInfo>> {
    let names = match (req.first_name.as_deref(), req.last_name.as_deref()) {
        (None, None) => None,
        (first, last) => Some((
            clean(first, MAX_NAME_CHARS).ok_or_else(|| invalid_profile("a first name"))?,
            clean(last, MAX_NAME_CHARS).ok_or_else(|| invalid_profile("a last name"))?,
        )),
    };
    let region = req
        .region
        .as_deref()
        .map(|region| clean(Some(region), MAX_NAME_CHARS));
    let strava = match req.strava_url.as_deref().map(str::trim) {
        None => None,
        Some("") => Some(None),
        Some(pasted) => {
            Some(Some(strava_athlete(pasted).ok_or_else(|| {
                invalid_profile("not the page of an athlete at Strava")
            })?))
        }
    };
    let lang = req
        .lang
        .as_deref()
        .map(|code| Lang::from_tag(code).ok_or_else(|| invalid_profile("not a language")))
        .transpose()?;
    let now = db::now();
    let birth_year = match req.birth_year {
        None => None,
        Some(0) => Some(None),
        Some(year) if AGES.contains(&(this_year(now) - i32::from(year))) => Some(Some(year)),
        Some(_) => {
            return Err(ApiError::bad_request(
                ErrorCode::InvalidFitness,
                "not a year a rider was born",
            ));
        }
    };
    let sex = match req.sex.as_deref().map(str::trim) {
        None => None,
        Some("") => Some(None),
        Some(sex) if SEXES.contains(&sex) => Some(Some(sex)),
        Some(_) => {
            return Err(ApiError::bad_request(
                ErrorCode::InvalidFitness,
                "not a sex a rider may say",
            ));
        }
    };
    let renamed = clean(req.display_name.as_deref(), MAX_NAME_CHARS)
        .filter(|name| *name != auth.user.display_name);
    if renamed.is_some() && auth.user.rename_from(now).is_some() {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::TooSoon,
            "the display name was chosen less than a month ago",
        ));
    }
    let country = match req.country.as_deref().map(str::trim) {
        None => None,
        Some("") => Some(None),
        Some(code) if is_country(code) => Some(Some(code)),
        Some(_) => {
            return Err(ApiError::bad_request(
                ErrorCode::InvalidCountry,
                "not a country this server knows",
            ));
        }
    };
    let conn = state.db();
    if let Some(country) = country {
        db::set_country(&conn, auth.user.id, country)?;
    }
    let id = auth.user.id;
    if let Some((first, last)) = &names {
        db::set_names(&conn, id, first, last)?;
        // An account whose name was its user name takes one made of
        // them, which does not count as choosing one.
        let unnamed = auth.user.first_name.is_none()
            && auth.user.named_at.is_none()
            && auth.user.display_name == auth.user.username;
        if unnamed && renamed.is_none() {
            db::set_display_name(&conn, id, &short_name(first, last))?;
        }
    }
    if let Some(name) = &renamed {
        db::rename(&conn, id, name, now)?;
    }
    if let Some(region) = &region {
        db::set_region(&conn, id, region.as_deref())?;
    }
    if let Some(lends) = req.virtual_laps {
        db::set_virtual_laps(&conn, id, lends)?;
    }
    if let Some(url) = &strava {
        db::set_strava_url(&conn, id, url.as_deref())?;
    }
    if let Some(lang) = lang {
        db::set_lang(&conn, id, lang)?;
    }
    if let Some(appearance) = &req.appearance {
        db::set_appearance(&conn, id, appearance)?;
    }
    if let Some(year) = birth_year {
        db::set_birth_year(&conn, id, year)?;
    }
    if let Some(sex) = sex {
        db::set_sex(&conn, id, sex)?;
    }
    let user = db::user_by_id(&conn, auth.user.id)?.ok_or_else(ApiError::not_logged_in)?;
    Ok(Json(user.info()))
}

/// The year it is at `now` (Unix time), give or take the last hours of
/// a year.
fn this_year(now: i64) -> i32 {
    1970 + (now / 31_556_952) as i32
}

/// The player's picture: a PNG of `AVATAR_PX` square at most, which the
/// game made of theirs (`crates/godot`), kept without its chunks of text.
pub async fn put_avatar(
    State(state): State<AppState>,
    auth: Auth,
    body: Bytes,
) -> ApiResult<Json<UserInfo>> {
    state.limit("avatar", &auth.user.username, 20, 3600)?;
    let png =
        picture(&body).map_err(|what| ApiError::bad_request(ErrorCode::InvalidAvatar, what))?;
    let conn = state.db();
    db::put_avatar(&conn, auth.user.id, &png, db::now())?;
    let user = db::user_by_id(&conn, auth.user.id)?.ok_or_else(ApiError::not_logged_in)?;
    Ok(Json(user.info()))
}

/// The player no longer has a picture.
pub async fn delete_avatar(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<UserInfo>> {
    let conn = state.db();
    db::delete_avatar(&conn, auth.user.id)?;
    let user = db::user_by_id(&conn, auth.user.id)?.ok_or_else(ApiError::not_logged_in)?;
    Ok(Json(user.info()))
}

/// A picture as it is to be kept: a PNG, square, of `AVATAR_PX` at most
/// and a little at least, with only what draws it (its header, palette,
/// transparency and pixels), its other chunks (text, dates, places) left
/// out.
pub fn picture(body: &[u8]) -> Result<Vec<u8>, &'static str> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    const KEPT: [&[u8; 4]; 5] = [b"IHDR", b"PLTE", b"tRNS", b"IDAT", b"IEND"];
    if body.len() > MAX_AVATAR_BYTES {
        return Err("too large a picture");
    }
    let mut rest = body.strip_prefix(SIGNATURE).ok_or("not a PNG")?;
    let mut kept = SIGNATURE.to_vec();
    let mut first = true;
    loop {
        if rest.len() < 12 {
            return Err("a PNG cut short");
        }
        let length = u32::from_be_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
        let kind: [u8; 4] = [rest[4], rest[5], rest[6], rest[7]];
        let whole = length.checked_add(12).ok_or("a PNG cut short")?;
        if rest.len() < whole {
            return Err("a PNG cut short");
        }
        let (chunk, after) = rest.split_at(whole);
        if first {
            if &kind != b"IHDR" || length != 13 {
                return Err("a PNG without its header");
            }
            let size = |at: usize| {
                u32::from_be_bytes([chunk[at], chunk[at + 1], chunk[at + 2], chunk[at + 3]])
            };
            let (width, height) = (size(8), size(12));
            if width != height || !(32..=AVATAR_PX).contains(&width) {
                return Err("not a square picture of the size a rider's is");
            }
            first = false;
        }
        if KEPT.contains(&&kind) {
            kept.extend_from_slice(chunk);
        }
        rest = after;
        if &kind == b"IEND" {
            return Ok(kept);
        }
    }
}

pub async fn change_password(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    auth: Auth,
    Json(req): Json<PasswordChange>,
) -> ApiResult<StatusCode> {
    let current = Secret::of(req.current, req.current_proof);
    let happened = Happened::by_owner(EventKind::PasswordChanged, Some(ip));
    // Its keys: the account takes proofs from now on, if it did not.
    if let Some(new) = &req.new_password {
        let rewrapped = req
            .by_password
            .as_deref()
            .map(super::vault::wrapped)
            .transpose()?;
        let moving = Moving::of(&state, new).await?;
        confirm_password(&state, &auth.user, current).await?;
        // Every other session ends; this one goes on. The vault's key
        // wrapped anew goes with the password, else the vault is locked
        // until its recovery key opens it.
        let conn = state.db();
        moving.take(&conn, &state, &auth.user, Some(&auth.token_hash), happened)?;
        super::vault::follow_password(&conn, &state, &auth.user, rewrapped.as_deref(), Some(ip))?;
        return Ok(StatusCode::NO_CONTENT);
    }
    // The password itself, from a game before proofs: for an account that
    // still takes it.
    password(&req.new)?;
    if matches!(current, Secret::Proof(_)) {
        return Err(ApiError::bad_request(
            ErrorCode::InvalidPassword,
            "a proven password changes for another proven one",
        ));
    }
    confirm_password(&state, &auth.user, current).await?;
    let secret = req.new;
    let phc = state
        .hashing(move || auth::hash_password(&secret))
        .await??;
    let conn = state.db();
    db::set_password(&conn, auth.user.id, &phc)?;
    db::delete_sessions(&conn, auth.user.id, Some(&auth.token_hash))?;
    security::record(&conn, &state, &auth.user, happened)?;
    super::vault::follow_password(&conn, &state, &auth.user, None, Some(ip))?;
    Ok(StatusCode::NO_CONTENT)
}

/// The account's security journal, the latest first.
pub async fn security_events(
    State(state): State<AppState>,
    Enrolling(auth): Enrolling,
) -> ApiResult<Json<Vec<Event>>> {
    Ok(Json(db::security_events(&state.db(), auth.user.id)?))
}

/// Asks for a new address: it replaces the current one once the link sent
/// to it is opened.
pub async fn change_email(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<EmailChange>,
) -> ApiResult<StatusCode> {
    let address = email(&req.email)?;
    confirm_password(&state, &auth.user, Secret::of(req.password, req.proof)).await?;
    let texts = state.texts().speaking(auth.user.lang);
    let mail = {
        let conn = state.db();
        let taken =
            db::user_by_email(&conn, &address)?.is_some_and(|other| other.id != auth.user.id);
        if db::is_banned(&conn, &address)? {
            texts.banned_address(&address)
        } else if taken {
            texts.already_registered(&address)
        } else {
            let token = auth::new_token()?;
            db::put_token(
                &conn,
                &auth::token_hash(&token),
                auth.user.id,
                Purpose::Verify,
                &address,
                VERIFY_SECONDS,
            )?;
            texts.new_address(&address, &auth.user.display_name, &token)
        }
    };
    state.mailer().send(mail, db::now());
    Ok(StatusCode::NO_CONTENT)
}

/// Removes the account and everything attached to it.
pub async fn delete(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<DeleteAccount>,
) -> ApiResult<StatusCode> {
    confirm_password(&state, &auth.user, Secret::of(req.password, req.proof)).await?;
    if auth.user.is_admin && db::active_admins(&state.db())? <= 1 {
        return Err(last_admin());
    }
    // What Strava gave for this account goes back there.
    crate::strava::unlink(&state, auth.user.id)?;
    db::delete_user(&state.db(), auth.user.id)?;
    state.room().remove_user(auth.user.id);
    tracing::info!(username = %auth.user.username, "account deleted by its owner");
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn last_admin() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorCode::LastAdmin,
        "the server must keep an administrator",
    )
}
