//! A rider's phones subscribe to their notifications, and the rider says
//! of what they are told so (`rustine_net::push`; `crate::push` sends).
//!
//! What a phone gives is checked before it is kept: the address of a
//! known push service, a key and a secret of the right lengths. Nothing
//! of it is ever given back, nor logged.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use rustine_net::api::ErrorCode;
use rustine_net::mfa::DEVICE_NAME_CHARS;
use rustine_net::push::{Gone, NewSubscription, PushChange, PushSettings, audience};

use super::clean;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::Auth;
use crate::state::AppState;

fn offered(state: &AppState) -> ApiResult<()> {
    if state.settings().push_contact.is_some() {
        Ok(())
    } else {
        Err(ApiError::not_found())
    }
}

/// `GET /me/push`: of what the rider's phones are told, and how many are
/// subscribed.
pub async fn settings(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<PushSettings>> {
    offered(&state)?;
    Ok(Json(db::push_settings(&state.db(), auth.user.id)?))
}

/// `PUT /me/push`: a kind at a time.
pub async fn set_settings(
    State(state): State<AppState>,
    auth: Auth,
    Json(change): Json<PushChange>,
) -> ApiResult<Json<PushSettings>> {
    offered(&state)?;
    let conn = state.db();
    db::set_push_settings(&conn, auth.user.id, change)?;
    Ok(Json(db::push_settings(&conn, auth.user.id)?))
}

/// `PUT /me/push/subscription`: a phone of the rider's subscribes.
pub async fn subscribe(
    State(state): State<AppState>,
    auth: Auth,
    Json(mut new): Json<NewSubscription>,
) -> ApiResult<StatusCode> {
    offered(&state)?;
    state.limit("push", &auth.user.username, 60, 3600)?;
    let key = rustine_push::decoded(&new.p256dh);
    let secret = rustine_push::decoded(&new.auth);
    let fine = audience(&new.endpoint).is_some()
        && key.is_some_and(|key| key.len() == rustine_push::PUBLIC_KEY_LEN && key[0] == 4)
        && secret.is_some_and(|secret| secret.len() == rustine_push::AUTH_LEN);
    if !fine {
        return Err(ApiError::bad_request(
            ErrorCode::WrongState,
            "not a subscription of a known push service",
        ));
    }
    new.device = clean(new.device.as_deref(), DEVICE_NAME_CHARS);
    db::push_subscribe(&state.db(), auth.user.id, &new, db::now())?;
    tracing::info!(username = %auth.user.username, "a phone subscribed to notifications");
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /me/push/unsubscribe`: it subscribes no more.
pub async fn unsubscribe(
    State(state): State<AppState>,
    auth: Auth,
    Json(gone): Json<Gone>,
) -> ApiResult<StatusCode> {
    offered(&state)?;
    db::push_unsubscribe(&state.db(), auth.user.id, &gone.endpoint)?;
    Ok(StatusCode::NO_CONTENT)
}
