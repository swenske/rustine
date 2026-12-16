//! Security keys and passkeys (`crate::passkeys`), from the website: added
//! on the account page, given as the second factor of a sign-in there,
//! and given on `/valider` to approve a game's sign-in, the game showing
//! the code the page asks for (a link alone, sent by someone else, would
//! not do). WebAuthn's own JSON goes as it is between the page and the
//! server.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use rustine_net::api::ErrorCode;
use rustine_net::mfa::{BrowserApproval, Method, Proof, RecoveryCodes, SignedIn, ToBrowser, Wait};
use rustine_net::security::EventKind;
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use webauthn_rs::prelude::{
    CreationChallengeResponse, Passkey, PublicKeyCredential, RegisterPublicKeyCredential,
    RequestChallengeResponse,
};

use super::clean;
use super::mfa::proven;
use super::session::{Through, failed, passed, speaks, waiting, web_session};
use crate::auth;
use crate::db::{self, User};
use crate::error::{ApiError, ApiResult};
use crate::extract::{ClientIp, Enrolling, Language, asked_language, same_origin};
use crate::passkeys::{self, Passkeys};
use crate::security::{self, Happened};
use crate::state::AppState;

/// How long a game waits for a browser to approve its sign-in.
const APPROVAL_S: i64 = 10 * 60;
/// Tries at the code the game shows, before the approval is over.
const APPROVAL_TRIES: u32 = 5;
/// Characters of a key's name.
const NAME_CHARS: usize = 64;

fn here(state: &AppState) -> ApiResult<&Passkeys> {
    state.passkeys().ok_or_else(ApiError::not_found)
}

fn refused() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        ErrorCode::WrongCode,
        "the security key's answer was refused",
    )
}

fn from_this_site(state: &AppState, headers: &HeaderMap) -> ApiResult<()> {
    if same_origin(headers, state) {
        Ok(())
    } else {
        Err(ApiError::forbidden())
    }
}

/// The account's keys, as WebAuthn reads them, by their ids.
fn keys_of(conn: &rusqlite::Connection, user_id: i64) -> ApiResult<Vec<(i64, Passkey)>> {
    let mut keys = Vec::new();
    for row in db::passkeys(conn, user_id)? {
        keys.push((row.id, passkeys::read(&row.credential)?));
    }
    Ok(keys)
}

/// What a browser asks a key, to add it to the account.
pub async fn start(
    State(state): State<AppState>,
    Enrolling(auth): Enrolling,
) -> ApiResult<Json<CreationChallengeResponse>> {
    let passkeys = here(&state)?;
    state.limit("passkey", &auth.user.username, 20, 600)?;
    let existing: Vec<Passkey> = keys_of(&state.db(), auth.user.id)?
        .into_iter()
        .map(|(_, key)| key)
        .collect();
    let options = passkeys.start_registration(
        state.keys(),
        auth.user.id,
        &auth.user.username,
        &auth.user.display_name,
        &existing,
        db::now(),
    )?;
    Ok(Json(options))
}

#[derive(Deserialize)]
pub struct NewPasskey {
    #[serde(default)]
    name: String,
    credential: RegisterPublicKeyCredential,
}

/// The key's answer: added. The account's first second factor turns
/// two-step verification on, its recovery codes shown this once, every
/// other session ended.
pub async fn finish(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Enrolling(auth): Enrolling,
    Json(req): Json<NewPasskey>,
) -> ApiResult<Json<RecoveryCodes>> {
    let passkeys = here(&state)?;
    let now = db::now();
    let id = auth.user.id;
    let passkey = passkeys
        .finish_registration(id, &req.credential, now)
        .ok_or_else(refused)?;
    let conn = state.db();
    let name = match clean(Some(&req.name), NAME_CHARS) {
        Some(name) => name,
        None => unnamed(&conn, &auth.user)?,
    };
    let first = !db::has_second_factor(&conn, id)?;
    db::add_passkey(&conn, id, &name, &passkeys::write(&passkey)?, now)?;
    let codes = if db::recovery_codes_left(&conn, id)? == 0 {
        let (shown, tags) = crate::mfa::new_recovery_codes(state.keys(), id)?;
        db::set_recovery_codes(&conn, id, &tags)?;
        shown
    } else {
        Vec::new()
    };
    let by_owner = |kind| Happened::by_owner(kind, Some(ip));
    if first {
        db::delete_sessions(&conn, id, Some(&auth.token_hash))?;
        security::record(&conn, &state, &auth.user, by_owner(EventKind::MfaEnabled))?;
    }
    let happened = by_owner(EventKind::PasskeyAdded).with_detail(&name);
    security::record(&conn, &state, &auth.user, happened)?;
    Ok(Json(RecoveryCodes { codes }))
}

/// The name of a key added without one, in its owner's language: "Clé de
/// sécurité 2", the next number no key of theirs is named with.
fn unnamed(conn: &rusqlite::Connection, user: &User) -> ApiResult<String> {
    let names: Vec<String> = db::passkeys(conn, user.id)?
        .into_iter()
        .map(|key| key.name)
        .collect();
    let lang = user.lang.unwrap_or_else(crate::i18n::fallback);
    let name = (names.len() as u64 + 1..)
        .map(|n| crate::i18n::format(lang, "passkey.unnamed", &[("n", &n.to_string())]))
        .find(|name| !names.contains(name))
        .unwrap_or_default();
    Ok(name)
}

/// Takes a key away, with the password and a code (the app's, or a
/// recovery code). The last second factor gone, two-step verification is
/// off.
pub async fn remove(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Enrolling(auth): Enrolling,
    Path(key): Path<i64>,
    Json(proof): Json<Proof>,
) -> ApiResult<StatusCode> {
    if !db::passkeys(&state.db(), auth.user.id)?
        .iter()
        .any(|row| row.id == key)
    {
        return Err(ApiError::not_found());
    }
    proven(&state, &auth.user, proof, ip).await?;
    let conn = state.db();
    db::remove_passkey(&conn, auth.user.id, key)?;
    let by_owner = |kind| Happened::by_owner(kind, Some(ip));
    security::record(
        &conn,
        &state,
        &auth.user,
        by_owner(EventKind::PasskeyRemoved),
    )?;
    if !db::has_second_factor(&conn, auth.user.id)? {
        db::detach_session(&conn, &auth.token_hash)?;
        db::remove_second_factors(&conn, auth.user.id)?;
        security::record(&conn, &state, &auth.user, by_owner(EventKind::MfaDisabled))?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Signing in on the website with a key: what the browser asks it.
pub async fn sign_in_start(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(req): Json<Wait>,
) -> ApiResult<Json<RequestChallengeResponse>> {
    from_this_site(&state, &headers)?;
    state.limit("second-factor", &ip.to_string(), 30, 600)?;
    let passkeys = here(&state)?;
    let now = db::now();
    let hash = auth::token_hash(req.challenge.trim());
    let conn = state.db();
    let (_, user) = waiting(&state, &conn, &hash, Through::Web, now)?;
    let keys: Vec<Passkey> = keys_of(&conn, user.id)?
        .into_iter()
        .map(|(_, k)| k)
        .collect();
    if keys.is_empty() {
        return Err(ApiError::not_found());
    }
    Ok(Json(passkeys.start_authentication(&hash, &keys, now)?))
}

#[derive(Deserialize)]
pub struct Signed {
    challenge: String,
    credential: PublicKeyCredential,
    #[serde(default)]
    remember: bool,
}

/// The key's answer: signed in, the session in its cookie.
pub async fn sign_in_finish(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(req): Json<Signed>,
) -> ApiResult<Response> {
    from_this_site(&state, &headers)?;
    state.limit("second-factor", &ip.to_string(), 30, 600)?;
    let passkeys = here(&state)?;
    let now = db::now();
    let hash = auth::token_hash(req.challenge.trim());
    let outcome = {
        let conn = state.db();
        let (waiting, user) = waiting(&state, &conn, &hash, Through::Web, now)?;
        let mut keys = keys_of(&conn, user.id)?;
        match passkeys.finish_authentication(&hash, &req.credential, &mut keys, now) {
            Some((key, updated)) => {
                db::passkey_used(&conn, key, &passkeys::write(&updated)?, now)?;
                passed(
                    &state,
                    &conn,
                    &hash,
                    user,
                    waiting.device,
                    Method::Passkey,
                    req.remember,
                    ip,
                    Through::Web,
                )
            }
            None => Err(failed(&state, &conn, &user, ip)?),
        }
    };
    let mut passed = match outcome {
        Ok(passed) => passed,
        Err(e) => {
            state.fail_slowly().await;
            return Err(e);
        }
    };
    speaks(&state, &mut passed.user, asked_language(&headers))?;
    let (device, grant) = match &passed.trusted {
        Some((id, grant)) => (Some(*id), Some(grant)),
        None => (None, None),
    };
    web_session(&state, &passed.user, device, grant)
}

/// Four digits, each as likely.
fn digits() -> ApiResult<String> {
    loop {
        let [a, b] = auth::random_bytes::<2>()?;
        let n = u16::from_be_bytes([a, b]);
        // Rejection sampling: 60 000 is a multiple of 10 000.
        if n < 60_000 {
            return Ok(format!("{:04}", n % 10_000));
        }
    }
}

/// A game's sign-in, to be approved with a key in a browser: the page to
/// open, and the code the game shows for it.
pub async fn to_browser(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Language(lang): Language,
    Json(req): Json<ToBrowser>,
) -> ApiResult<Json<BrowserApproval>> {
    here(&state)?;
    state.limit("second-factor", &ip.to_string(), 30, 600)?;
    let now = db::now();
    let hash = auth::token_hash(req.challenge.trim());
    let site = state.settings().public_url.clone().unwrap_or_default();
    let conn = state.db();
    let (_, user) = waiting(&state, &conn, &hash, Through::Game, now)?;
    if db::passkeys(&conn, user.id)?.is_empty() {
        return Err(ApiError::not_found());
    }
    let approval = auth::new_token()?;
    let code = digits()?;
    let expires_at = now + APPROVAL_S;
    db::ask_approval(
        &conn,
        &hash,
        &auth::token_hash(&approval),
        &code,
        req.remember,
        expires_at,
    )?;
    let lang = lang.unwrap_or_else(crate::i18n::fallback);
    Ok(Json(BrowserApproval {
        url: format!("{site}/{}/valider#token={approval}", lang.code()),
        code,
        expires_at,
    }))
}

/// Whether the browser approved the game's sign-in: its session when it
/// did.
pub async fn wait(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Language(lang): Language,
    Json(req): Json<Wait>,
) -> ApiResult<Json<SignedIn>> {
    // A game asks every two seconds, ten minutes at most.
    state.limit("sign-in-wait", &ip.to_string(), 400, 600)?;
    let now = db::now();
    let hash = auth::token_hash(req.challenge.trim());
    let mut passed = {
        let conn = state.db();
        match db::approved(&conn, &hash, now)? {
            None => return Err(ApiError::invalid_token()),
            Some((false, _)) => return Ok(Json(SignedIn::Waiting)),
            Some((true, remember)) => {
                let (waiting, user) = waiting(&state, &conn, &hash, Through::Game, now)?;
                passed(
                    &state,
                    &conn,
                    &hash,
                    user,
                    waiting.device,
                    Method::Passkey,
                    remember,
                    ip,
                    Through::Game,
                )?
            }
        }
    };
    speaks(&state, &mut passed.user, lang)?;
    let mut session = state.new_session(&passed.user, passed.trusted.as_ref().map(|t| t.0))?;
    session.trusted = passed.trusted.map(|t| t.1);
    Ok(Json(SignedIn::Session(Box::new(session))))
}

#[derive(Deserialize)]
pub struct ApprovalAsk {
    token: String,
    code: String,
}

/// What the approval page shows, and what it asks the key.
#[derive(Serialize)]
pub struct ApprovalOptions {
    username: String,
    display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    device: Option<String>,
    options: RequestChallengeResponse,
}

/// The approval page, the code the game shows typed: whose sign-in it
/// is, and what to ask the key.
pub async fn approval_start(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(req): Json<ApprovalAsk>,
) -> ApiResult<Json<ApprovalOptions>> {
    from_this_site(&state, &headers)?;
    state.limit("approval", &ip.to_string(), 30, 600)?;
    let passkeys = here(&state)?;
    let now = db::now();
    let outcome = {
        let conn = state.db();
        let approval = db::approval(&conn, &auth::token_hash(req.token.trim()), now)?
            .ok_or_else(ApiError::invalid_token)?;
        if approval.attempts > APPROVAL_TRIES {
            db::delete_sign_in(&conn, &approval.id_hash)?;
            return Err(ApiError::invalid_token());
        }
        let typed: String = req.code.chars().filter(char::is_ascii_digit).collect();
        if !bool::from(typed.as_bytes().ct_eq(approval.code.as_bytes())) {
            Err(wrong_code())
        } else {
            let user = active(&conn, approval.user_id)?;
            let keys: Vec<Passkey> = keys_of(&conn, user.id)?
                .into_iter()
                .map(|(_, k)| k)
                .collect();
            let options = passkeys.start_authentication(&approval.id_hash, &keys, now)?;
            Ok(ApprovalOptions {
                username: user.username,
                display_name: user.display_name,
                device: approval.device,
                options,
            })
        }
    };
    match outcome {
        Ok(options) => Ok(Json(options)),
        Err(e) => {
            state.fail_slowly().await;
            Err(e)
        }
    }
}

fn wrong_code() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        ErrorCode::WrongCode,
        "not the code the game shows",
    )
}

fn active(conn: &rusqlite::Connection, user_id: i64) -> ApiResult<User> {
    db::user_by_id(conn, user_id)?
        .filter(|user| user.state == rustine_net::api::AccountState::Active)
        .ok_or_else(ApiError::invalid_token)
}

#[derive(Deserialize)]
pub struct ApprovalAnswer {
    token: String,
    credential: PublicKeyCredential,
}

/// The key's answer: the game's sign-in is approved; the game gets its
/// session at its next look.
pub async fn approval_finish(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(req): Json<ApprovalAnswer>,
) -> ApiResult<StatusCode> {
    from_this_site(&state, &headers)?;
    state.limit("approval", &ip.to_string(), 30, 600)?;
    let passkeys = here(&state)?;
    let now = db::now();
    let outcome = {
        let conn = state.db();
        let approval = db::approval(&conn, &auth::token_hash(req.token.trim()), now)?
            .ok_or_else(ApiError::invalid_token)?;
        let user = active(&conn, approval.user_id)?;
        let mut keys = keys_of(&conn, user.id)?;
        match passkeys.finish_authentication(&approval.id_hash, &req.credential, &mut keys, now) {
            Some((key, updated)) => {
                db::passkey_used(&conn, key, &passkeys::write(&updated)?, now)?;
                db::approve(&conn, &approval.id_hash, now)?;
                tracing::info!(username = %user.username, %ip, "a game's sign-in approved in a browser");
                Ok(StatusCode::NO_CONTENT)
            }
            None => Err(failed(&state, &conn, &user, ip)?),
        }
    };
    if outcome.is_err() {
        state.fail_slowly().await;
    }
    outcome
}
