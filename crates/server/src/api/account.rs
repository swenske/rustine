//! What a logged-in user does with their own account.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use rustine_net::api::{DeleteAccount, EmailChange, ErrorCode, PasswordChange, Profile, UserInfo};
use rustine_net::countries::is_country;

use super::register::VERIFY_SECONDS;
use super::{clean, confirm_password, email, password};
use crate::auth;
use crate::db::{self, Purpose};
use crate::error::{ApiError, ApiResult};
use crate::extract::Auth;
use crate::state::AppState;

pub async fn me(auth: Auth) -> Json<UserInfo> {
    Json(auth.user.info())
}

/// Changes how others see the player: their name, their rider's colours,
/// their country (an empty one: they no longer say).
pub async fn update_profile(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<Profile>,
) -> ApiResult<Json<UserInfo>> {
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
    if let Some(name) = clean(req.display_name.as_deref(), 64) {
        db::set_display_name(&conn, auth.user.id, &name)?;
    }
    if let Some(appearance) = &req.appearance {
        db::set_appearance(&conn, auth.user.id, appearance)?;
    }
    let user = db::user_by_id(&conn, auth.user.id)?.ok_or_else(ApiError::not_logged_in)?;
    Ok(Json(user.info()))
}

pub async fn change_password(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<PasswordChange>,
) -> ApiResult<StatusCode> {
    password(&req.new)?;
    confirm_password(&state, &auth.user, req.current).await?;
    let secret = req.new;
    let phc = state
        .hashing(move || auth::hash_password(&secret))
        .await??;
    let conn = state.db();
    db::set_password(&conn, auth.user.id, &phc)?;
    // Every other session ends; this one goes on.
    db::delete_sessions(&conn, auth.user.id, Some(&auth.token_hash))?;
    tracing::info!(username = %auth.user.username, "password changed");
    Ok(StatusCode::NO_CONTENT)
}

/// Asks for a new address: it replaces the current one once the link sent
/// to it is opened.
pub async fn change_email(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<EmailChange>,
) -> ApiResult<StatusCode> {
    let address = email(&req.email)?;
    confirm_password(&state, &auth.user, req.password).await?;
    let texts = state.texts().speaking(auth.user.lang);
    let mail = {
        let conn = state.db();
        let taken =
            db::user_by_email(&conn, &address)?.is_some_and(|other| other.id != auth.user.id);
        if taken {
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
    confirm_password(&state, &auth.user, req.password).await?;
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
