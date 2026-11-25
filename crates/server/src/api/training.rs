//! A rider's training plan (`rustine_net::training`, `crate::training`):
//! read, followed, changed and left, by the rider alone.

use axum::Json;
use axum::extract::State;
use rustine_net::api::ErrorCode;
use rustine_net::training::{Enrol, Training};

use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::Auth;
use crate::state::AppState;
use crate::training;

pub async fn get(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Training>> {
    Ok(Json(training::training(&state.db(), auth.user.id)?))
}

/// The rider follows a plan, or changes the days and the reminder of the
/// one they follow.
pub async fn enrol(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<Enrol>,
) -> ApiResult<Json<Training>> {
    state.limit("training", &auth.user.username, 60, 3600)?;
    if !req.fits() {
        return Err(ApiError::bad_request(
            ErrorCode::InvalidPlan,
            "not a plan of this server's, on days of the week, at an hour of the day",
        ));
    }
    let conn = state.db();
    training::enrol(&conn, auth.user.id, &req, db::now())?;
    tracing::info!(user = %auth.user.username, plan = %req.key, "a plan followed");
    Ok(Json(training::training(&conn, auth.user.id)?))
}

/// The rider follows no plan any more.
pub async fn leave(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Training>> {
    let conn = state.db();
    training::leave(&conn, auth.user.id)?;
    Ok(Json(training::training(&conn, auth.user.id)?))
}
