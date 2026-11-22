//! An account's own two-step verification (`rustine_net::mfa`): adding an
//! authenticator app (its first code confirms it, and gives the recovery
//! codes), taking it away and asking for new recovery codes (the password
//! and a code, both), the computers and browsers it trusts, keeping its
//! second factors when whoever runs the server asked for them to go.
//! A session that can only add a second factor reaches all of this.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rustine_net::api::{ErrorCode, TokenRequest};
use rustine_net::mfa::{
    Confirm, Device, Method, PasskeyInfo, Proof, RecoveryCodes, Status, TotpSetup,
};
use rustine_net::security::EventKind;

use super::confirm_password;
use crate::auth::{self, Secret};
use crate::db::{self, User};
use crate::error::{ApiError, ApiResult};
use crate::extract::{ClientIp, Enrolling};
use crate::mfa;
use crate::security::{self, Happened};
use crate::state::AppState;

fn wrong_state(what: &str) -> ApiError {
    ApiError::new(StatusCode::CONFLICT, ErrorCode::WrongState, what)
}

fn wrong_code() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        ErrorCode::WrongCode,
        "not a code of this account's second factor",
    )
}

/// Who an app's codes are for, as the app lists them.
fn issuer(state: &AppState) -> String {
    state.settings().name.clone()
}

pub async fn status(
    State(state): State<AppState>,
    Enrolling(auth): Enrolling,
) -> ApiResult<Json<Status>> {
    let conn = state.db();
    let id = auth.user.id;
    let passkeys = db::passkeys(&conn, id)?
        .into_iter()
        .map(|row| PasskeyInfo {
            id: row.id,
            name: row.name,
            created_at: row.created_at,
            last_used_at: row.last_used_at,
        })
        .collect();
    Ok(Json(Status {
        totp: db::totp(&conn, id)?.is_some_and(|app| app.confirmed),
        passkeys,
        recovery_left: db::recovery_codes_left(&conn, id)?,
        enrol: state.enrol_of(&conn, &auth.user)?,
        reset_at: db::mfa_reset_at(&conn, id)?,
    }))
}

/// A new secret for an app, until its first code confirms it.
pub async fn start_totp(
    State(state): State<AppState>,
    Enrolling(auth): Enrolling,
) -> ApiResult<Json<TotpSetup>> {
    let conn = state.db();
    let id = auth.user.id;
    if db::totp(&conn, id)?.is_some_and(|app| app.confirmed) {
        return Err(wrong_state("this account already has an app"));
    }
    let (sealed, setup) = mfa::new_app(state.keys(), id, &issuer(&state), &auth.user.username)?;
    db::put_pending_totp(&conn, id, &sealed, db::now())?;
    Ok(Json(setup))
}

/// The QR code of the app being added, for its owner's eyes only.
pub async fn totp_qr(
    State(state): State<AppState>,
    Enrolling(auth): Enrolling,
) -> ApiResult<Response> {
    let app = db::totp(&state.db(), auth.user.id)?
        .filter(|app| !app.confirmed)
        .ok_or_else(ApiError::not_found)?;
    let setup = mfa::setup_of(
        state.keys(),
        auth.user.id,
        &app.secret,
        &issuer(&state),
        &auth.user.username,
    )?;
    let svg = mfa::qr_svg(&setup.uri)?;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("image/svg+xml"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        svg,
    )
        .into_response())
}

/// The app's first code: two-step verification is on. Its recovery codes
/// come with it, shown this once; every other session ends.
pub async fn confirm_totp(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Enrolling(auth): Enrolling,
    Json(req): Json<Confirm>,
) -> ApiResult<Json<RecoveryCodes>> {
    state.limit("confirm-app", &auth.user.username, 10, 600)?;
    let now = db::now();
    let id = auth.user.id;
    let conn = state.db();
    let app = db::totp(&conn, id)?
        .filter(|app| !app.confirmed)
        .ok_or_else(|| wrong_state("no app is being added"))?;
    let step = mfa::step_of(state.keys(), id, &app.secret, &req.code, now)?;
    if !step.is_some_and(|step| db::serve_totp_step(&conn, id, step, now).unwrap_or(false)) {
        return Err(wrong_code());
    }
    let codes = if db::recovery_codes_left(&conn, id)? == 0 {
        let (shown, tags) = mfa::new_recovery_codes(state.keys(), id)?;
        db::set_recovery_codes(&conn, id, &tags)?;
        shown
    } else {
        Vec::new()
    };
    db::delete_sessions(&conn, id, Some(&auth.token_hash))?;
    let happened = Happened::by_owner(EventKind::MfaEnabled, Some(ip));
    security::record(&conn, &state, &auth.user, happened)?;
    Ok(Json(RecoveryCodes { codes }))
}

/// The password and a code of the account's second factor (its app's, or
/// a recovery code), checked before a factor goes or new codes come.
pub(super) async fn proven(
    state: &AppState,
    user: &User,
    proof: Proof,
    ip: std::net::IpAddr,
) -> ApiResult<()> {
    confirm_password(state, user, Secret::of(proof.password, proof.proof)).await?;
    let used = {
        let conn = state.db();
        let used = mfa::use_code(&conn, state.keys(), user.id, &proof.code, db::now())?;
        if used == Some(Method::Recovery) {
            let happened = Happened::by_owner(EventKind::RecoveryCodeUsed, Some(ip));
            security::record(&conn, state, user, happened)?;
        }
        used
    };
    if used.is_none() {
        state.fail_slowly().await;
        return Err(wrong_code());
    }
    Ok(())
}

/// Takes the app away. Without a security key left, two-step
/// verification is off: the recovery codes and the trusted devices go too.
pub async fn remove_totp(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Enrolling(auth): Enrolling,
    Json(proof): Json<Proof>,
) -> ApiResult<StatusCode> {
    if !db::has_app(&state.db(), auth.user.id)? {
        return Err(wrong_state("this account has no app"));
    }
    proven(&state, &auth.user, proof, ip).await?;
    let conn = state.db();
    db::remove_app(&conn, auth.user.id)?;
    if !db::has_second_factor(&conn, auth.user.id)? {
        turned_off(&state, &conn, &auth.token_hash, &auth.user, ip)?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Turns two-step verification off: every second factor goes, the
/// recovery codes and the trusted devices with them.
pub async fn off(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Enrolling(auth): Enrolling,
    Json(proof): Json<Proof>,
) -> ApiResult<StatusCode> {
    if !db::has_second_factor(&state.db(), auth.user.id)? {
        return Err(wrong_state("this account has no second factor"));
    }
    proven(&state, &auth.user, proof, ip).await?;
    turned_off(&state, &state.db(), &auth.token_hash, &auth.user, ip)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Two-step verification is off for `user`; this session goes on, even
/// opened through a device trusted then.
fn turned_off(
    state: &AppState,
    conn: &rusqlite::Connection,
    session: &str,
    user: &User,
    ip: std::net::IpAddr,
) -> ApiResult<()> {
    db::detach_session(conn, session)?;
    db::remove_second_factors(conn, user.id)?;
    let happened = Happened::by_owner(EventKind::MfaDisabled, Some(ip));
    security::record(conn, state, user, happened)?;
    Ok(())
}

/// New recovery codes, the old ones good no more.
pub async fn renew_recovery(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Enrolling(auth): Enrolling,
    Json(proof): Json<Proof>,
) -> ApiResult<Json<RecoveryCodes>> {
    if !db::has_second_factor(&state.db(), auth.user.id)? {
        return Err(wrong_state("this account has no second factor"));
    }
    proven(&state, &auth.user, proof, ip).await?;
    let (shown, tags) = mfa::new_recovery_codes(state.keys(), auth.user.id)?;
    let conn = state.db();
    db::set_recovery_codes(&conn, auth.user.id, &tags)?;
    let happened = Happened::by_owner(EventKind::RecoveryCodesRenewed, Some(ip));
    security::record(&conn, &state, &auth.user, happened)?;
    Ok(Json(RecoveryCodes { codes: shown }))
}

/// "Not now": a recommendation is not made again for a month.
pub async fn later(
    State(state): State<AppState>,
    Enrolling(auth): Enrolling,
) -> ApiResult<StatusCode> {
    db::set_mfa_prompted(&state.db(), auth.user.id, db::now())?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn devices(
    State(state): State<AppState>,
    Enrolling(auth): Enrolling,
) -> ApiResult<Json<Vec<Device>>> {
    Ok(Json(db::trusted_devices(
        &state.db(),
        auth.user.id,
        db::now(),
    )?))
}

/// Takes a device back: it asks for the second factor again, and its
/// sessions end.
pub async fn forget_device(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Enrolling(auth): Enrolling,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let conn = state.db();
    if !db::forget_device(&conn, auth.user.id, id)? {
        return Err(ApiError::not_found());
    }
    let happened = Happened::by_owner(EventKind::DeviceForgotten, Some(ip));
    security::record(&conn, &state, &auth.user, happened)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The account keeps its second factors: what whoever runs the server
/// asked is off.
pub async fn keep(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Enrolling(auth): Enrolling,
) -> ApiResult<StatusCode> {
    let conn = state.db();
    if db::keep_second_factors(&conn, auth.user.id)? {
        let happened = Happened::by_owner(EventKind::MfaResetKept, Some(ip));
        security::record(&conn, &state, &auth.user, happened)?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The same, from the link of the mail that told of it.
pub async fn keep_by_mail(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<TokenRequest>,
) -> ApiResult<StatusCode> {
    state.limit("token", &ip.to_string(), 30, 600)?;
    let conn = state.db();
    let hash = auth::token_hash(req.token.trim());
    let user_id = db::keeping(&conn, &hash, db::now())?.ok_or_else(ApiError::invalid_token)?;
    let user = db::user_by_id(&conn, user_id)?.ok_or_else(ApiError::invalid_token)?;
    if db::keep_second_factors(&conn, user.id)? {
        let happened = Happened::by_owner(EventKind::MfaResetKept, Some(ip));
        security::record(&conn, &state, &user, happened)?;
    }
    Ok(StatusCode::NO_CONTENT)
}
