//! What riders achieve (`rustine_net::achievements`, worked out by
//! `crate::achievements`): their own, what they show, and another
//! member's as they let them see it.

use axum::Json;
use axum::extract::{Path, State};
use rustine_net::achievements::{Choice, Mine, Shown};
use rustine_net::api::ErrorCode;

use crate::achievements;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::Auth;
use crate::state::AppState;

/// A rider's own, measured now.
pub async fn mine(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Mine>> {
    Ok(Json(achievements::mine(
        &state.db(),
        auth.user.id,
        db::now(),
    )?))
}

/// What a rider shows on their card, and who sees the rest.
pub async fn choose(
    State(state): State<AppState>,
    auth: Auth,
    Json(choice): Json<Choice>,
) -> ApiResult<Json<Mine>> {
    let conn = state.db();
    let got = achievements::got(&conn, auth.user.id)?;
    if !achievements::valid(&choice, &got) {
        return Err(ApiError::bad_request(
            ErrorCode::InvalidProfile,
            "a card shows at most three achievements, each reached, none twice",
        ));
    }
    achievements::choose(&conn, auth.user.id, &choice)?;
    Ok(Json(achievements::mine(&conn, auth.user.id, db::now())?))
}

/// Another member's, as they let them be seen; a rider not active or
/// unknown is a 404.
pub async fn rider(
    State(state): State<AppState>,
    auth: Auth,
    Path(username): Path<String>,
) -> ApiResult<Json<Shown>> {
    let conn = state.db();
    let user = db::active_user_id(&conn, &username)?.ok_or_else(ApiError::not_found)?;
    Ok(Json(achievements::shown(
        &conn,
        auth.user.id,
        user,
        db::now(),
    )?))
}
