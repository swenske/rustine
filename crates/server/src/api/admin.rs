//! What administrators do: approve or refuse the accounts asked for,
//! switch accounts off and on, ban their addresses, remove them; and what
//! they are told by mail as administrators.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use rustine_net::api::{
    AccountState, AdminMails, AdminUser, AdminWaiting, Ban, BanRequest, ErrorCode, StravaCapacity,
};
use rustine_net::rules;
use rustine_net::security::EventKind;
use serde::Deserialize;

use super::account::last_admin;
use crate::db::{self, User};
use crate::error::{ApiError, ApiResult};
use crate::extract::Admin;
use crate::security::{self, Happened};
use crate::state::AppState;

#[derive(Deserialize)]
pub struct Filter {
    state: Option<AccountState>,
}

pub async fn list(
    State(state): State<AppState>,
    Admin(_): Admin,
    Query(filter): Query<Filter>,
) -> ApiResult<Json<Vec<AdminUser>>> {
    if filter.state == Some(AccountState::Unknown) {
        return Err(ApiError::bad_request(
            ErrorCode::WrongState,
            "unknown account state",
        ));
    }
    Ok(Json(db::list_users(&state.db(), filter.state)?))
}

fn wrong_state() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorCode::WrongState,
        "the account is not in a state this applies to",
    )
}

/// Moves an account from one of `from` to `to`, and returns it as it then
/// is.
fn change(
    state: &AppState,
    id: i64,
    from: &[AccountState],
    to: AccountState,
) -> ApiResult<AdminUser> {
    let conn = state.db();
    let user = db::admin_user(&conn, id)?.ok_or_else(ApiError::not_found)?;
    if !from.contains(&user.state) {
        return Err(wrong_state());
    }
    db::set_state(&conn, id, to)?;
    Ok(AdminUser { state: to, ..user })
}

pub async fn approve(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<Json<AdminUser>> {
    let user = change(&state, id, &[AccountState::Pending], AccountState::Active)?;
    tracing::info!(username = %user.username, by = %admin.username, "account approved");
    if let Some(address) = &user.email {
        let mail = state
            .texts()
            .speaking(db::lang_of(&state.db(), id)?)
            .approved(address, &user.display_name, &user.username);
        state.mailer().send(mail, db::now());
    }
    Ok(Json(user))
}

pub async fn reject(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<Json<AdminUser>> {
    let user = change(&state, id, &[AccountState::Pending], AccountState::Rejected)?;
    tracing::info!(username = %user.username, by = %admin.username, "account refused");
    if let Some(address) = &user.email {
        let mail = state
            .texts()
            .speaking(db::lang_of(&state.db(), id)?)
            .rejected(address, &user.display_name);
        state.mailer().send(mail, db::now());
    }
    Ok(Json(user))
}

/// Refuses to act on oneself, or on the last administrator who can log in.
fn not_self_nor_last_admin(state: &AppState, admin_id: i64, id: i64) -> ApiResult<()> {
    if admin_id == id {
        return Err(ApiError::forbidden());
    }
    let conn = state.db();
    let user = db::admin_user(&conn, id)?.ok_or_else(ApiError::not_found)?;
    if user.is_admin && user.state == AccountState::Active && db::active_admins(&conn)? <= 1 {
        return Err(last_admin());
    }
    Ok(())
}

pub async fn disable(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<Json<AdminUser>> {
    not_self_nor_last_admin(&state, admin.id, id)?;
    let user = change(&state, id, &[AccountState::Active], AccountState::Disabled)?;
    db::delete_sessions(&state.db(), id, None)?;
    state.room().remove_user(id);
    journal(&state, id, EventKind::Disabled, &admin)?;
    Ok(Json(user))
}

pub async fn enable(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<Json<AdminUser>> {
    // A banned address has no account that logs in.
    if db::admin_user(&state.db(), id)?.is_some_and(|user| user.ban.is_some()) {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::AddressBanned,
            "the account's address is banned: lift the ban first",
        ));
    }
    let user = change(
        &state,
        id,
        &[AccountState::Disabled, AccountState::Rejected],
        AccountState::Active,
    )?;
    journal(&state, id, EventKind::Enabled, &admin)?;
    Ok(Json(user))
}

/// Bans an account's address, for an administrator who typed its user name
/// again and said why: the account is switched off whatever it was (its
/// sessions and its links end), its address is made no account with nor
/// taken again until the ban is lifted, and its owner is told why.
pub async fn ban(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
    Json(req): Json<BanRequest>,
) -> ApiResult<Json<AdminUser>> {
    not_self_nor_last_admin(&state, admin.id, id)?;
    let reason = super::written(&req.reason, rules::MESSAGE_MAX_CHARS);
    let (user, ban, lang) = {
        let conn = state.db();
        let user = db::admin_user(&conn, id)?.ok_or_else(ApiError::not_found)?;
        let Some(reason) =
            reason.filter(|_| req.username.trim().eq_ignore_ascii_case(&user.username))
        else {
            return Err(ApiError::bad_request(
                ErrorCode::InvalidBan,
                "a ban needs the account's user name typed again and a reason",
            ));
        };
        let Some(address) = user.email.clone() else {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                ErrorCode::WrongState,
                "an account without an address cannot be banned",
            ));
        };
        let ban = db::ban(
            &conn,
            id,
            &user.username,
            &address,
            &reason,
            &admin.username,
        )?
        .ok_or_else(wrong_state)?;
        if user.state != AccountState::Disabled {
            db::set_state(&conn, id, AccountState::Disabled)?;
        }
        db::delete_sessions(&conn, id, None)?;
        db::delete_tokens(&conn, id)?;
        (user, ban, db::lang_of(&conn, id)?)
    };
    state.room().remove_user(id);
    journal(&state, id, EventKind::Banned, &admin)?;
    tracing::info!(username = %user.username, by = %admin.username, "account banned");
    let mail = state
        .texts()
        .speaking(lang)
        .banned(&ban.email, &user.display_name, &ban.reason);
    state.mailer().send(mail, db::now());
    Ok(Json(AdminUser {
        state: AccountState::Disabled,
        ban: Some(ban),
        ..user
    }))
}

/// The addresses banned, the latest first.
pub async fn bans(State(state): State<AppState>, Admin(_): Admin) -> ApiResult<Json<Vec<Ban>>> {
    Ok(Json(db::bans(&state.db())?))
}

/// Lifts a ban: the address may have an account again. Its account, if it
/// is still there, stays switched off until an administrator switches it
/// on.
pub async fn lift_ban(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let ban = db::lift_ban(&state.db(), id)?.ok_or_else(ApiError::not_found)?;
    tracing::info!(username = %ban.username, by = %admin.username, "ban lifted");
    Ok(StatusCode::NO_CONTENT)
}

/// Takes a member's picture away, for an administrator.
pub async fn delete_avatar(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    if !db::delete_avatar(&state.db(), id)? {
        return Err(ApiError::not_found());
    }
    journal(&state, id, EventKind::AvatarRemoved, &admin)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes an account's link with Strava back, for an administrator: here,
/// and at Strava, where its tokens are given back (as when its owner
/// does); noted in its journal.
pub async fn unlink_strava(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let Some(told) = crate::strava::unlink(&state, id)? else {
        return Err(ApiError::not_found());
    };
    let _ = told.await;
    journal(&state, id, EventKind::StravaUnlinked, &admin)?;
    Ok(StatusCode::NO_CONTENT)
}

/// How many accounts are linked with Strava, and how many the
/// application takes.
pub async fn strava_capacity(
    State(state): State<AppState>,
    Admin(_): Admin,
) -> ApiResult<Json<StravaCapacity>> {
    Ok(Json(StravaCapacity {
        linked: db::strava_links(&state.db())?,
        athletes: state
            .settings()
            .strava
            .as_ref()
            .and_then(|app| app.athletes),
    }))
}

/// What waits for the administrators, counted (a game in the
/// notification area tells them).
pub async fn waiting(
    State(state): State<AppState>,
    Admin(_): Admin,
) -> ApiResult<Json<AdminWaiting>> {
    Ok(Json(db::waiting(&state.db())?))
}

/// Of what the administrator is told by mail as one.
pub async fn mails(
    State(state): State<AppState>,
    Admin(admin): Admin,
) -> ApiResult<Json<AdminMails>> {
    Ok(Json(AdminMails {
        news: Some(db::admin_mails(&state.db(), admin.id)?),
    }))
}

/// A change to it: what it does not say stays as it is.
pub async fn set_mails(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Json(change): Json<AdminMails>,
) -> ApiResult<Json<AdminMails>> {
    let conn = state.db();
    if let Some(news) = change.news {
        db::set_admin_mails(&conn, admin.id, news)?;
    }
    Ok(Json(AdminMails {
        news: Some(db::admin_mails(&conn, admin.id)?),
    }))
}

/// Notes in an account's journal what an administrator did to it.
fn journal(state: &AppState, id: i64, kind: EventKind, admin: &User) -> ApiResult<()> {
    let conn = state.db();
    if let Some(user) = db::user_by_id(&conn, id)? {
        security::record(
            &conn,
            state,
            &user,
            Happened::by_admin(kind, &admin.username),
        )?;
    }
    Ok(())
}

pub async fn delete(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    not_self_nor_last_admin(&state, admin.id, id)?;
    let user = db::admin_user(&state.db(), id)?.ok_or_else(ApiError::not_found)?;
    crate::strava::unlink(&state, id)?;
    db::delete_user(&state.db(), id)?;
    state.room().remove_user(id);
    tracing::info!(username = %user.username, by = %admin.username, "account deleted");
    Ok(StatusCode::NO_CONTENT)
}
