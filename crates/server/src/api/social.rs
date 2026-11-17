//! Riders who follow each other, and the bravos they give each other's
//! rides (`rustine_net::social`).
//!
//! To follow is to ask: a rider's rides are shown to nobody before they
//! said yes, and then only what a ride adds up to, never its seconds nor
//! where it went. Somebody who is not an active rider of this server, or
//! oneself, is not found.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use rustine_net::api::ErrorCode;
use rustine_net::social::{Bravos, Circle, FOUND, FeedRide, Found, SEARCH_MIN_CHARS};
use serde::Deserialize;

use super::clean;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::Auth;
use crate::state::AppState;

/// As many riders as one follows, or asks to.
const MAX_FOLLOWING: i64 = 500;
/// As many rides as the feed gives at once.
const MAX_LISTED: u32 = 100;

/// Another active rider of this server, by their user name: never
/// oneself.
fn other(state: &AppState, auth: &Auth, username: &str) -> ApiResult<i64> {
    db::active_user_id(&state.db(), username)?
        .filter(|id| *id != auth.user.id)
        .ok_or_else(ApiError::not_found)
}

fn circle_of(state: &AppState, auth: &Auth) -> ApiResult<Json<Circle>> {
    Ok(Json(db::circle(&state.db(), auth.user.id)?))
}

pub async fn circle(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Circle>> {
    circle_of(&state, &auth)
}

#[derive(Deserialize)]
pub struct Search {
    #[serde(default)]
    q: String,
}

/// The riders whose user name starts with what was typed, or whose name
/// holds it.
pub async fn search(
    State(state): State<AppState>,
    auth: Auth,
    Query(search): Query<Search>,
) -> ApiResult<Json<Vec<Found>>> {
    state.limit("search", &auth.user.username, 600, 3600)?;
    let typed = clean(Some(&search.q), 64).unwrap_or_default();
    if typed.chars().count() < SEARCH_MIN_CHARS {
        return Ok(Json(Vec::new()));
    }
    Ok(Json(db::search_riders(
        &state.db(),
        auth.user.id,
        &typed,
        FOUND,
    )?))
}

/// Asks to follow a rider; asking again changes nothing.
pub async fn follow(
    State(state): State<AppState>,
    auth: Auth,
    Path(username): Path<String>,
) -> ApiResult<Json<Circle>> {
    state.limit("follow", &auth.user.username, 120, 3600)?;
    let them = other(&state, &auth, &username)?;
    {
        let conn = state.db();
        if db::count_following(&conn, auth.user.id)? >= MAX_FOLLOWING {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                ErrorCode::TooManyFollowed,
                "this account follows as many riders as it may",
            ));
        }
        db::ask_to_follow(&conn, auth.user.id, them, db::now())?;
    }
    tracing::info!(user = %auth.user.username, followed = %username, "asked to follow");
    circle_of(&state, &auth)
}

/// No longer follows a rider, or takes back the asking.
pub async fn unfollow(
    State(state): State<AppState>,
    auth: Auth,
    Path(username): Path<String>,
) -> ApiResult<Json<Circle>> {
    let them = other(&state, &auth, &username)?;
    db::stop_following(&state.db(), auth.user.id, them)?;
    circle_of(&state, &auth)
}

/// Says yes to a rider who asked to follow.
pub async fn accept(
    State(state): State<AppState>,
    auth: Auth,
    Path(username): Path<String>,
) -> ApiResult<Json<Circle>> {
    let them = other(&state, &auth, &username)?;
    if !db::accept_follower(&state.db(), auth.user.id, them)? {
        return Err(ApiError::not_found());
    }
    tracing::info!(user = %auth.user.username, follower = %username, "follower accepted");
    circle_of(&state, &auth)
}

/// Says no to a rider who asked to follow, or no longer lets them.
pub async fn refuse(
    State(state): State<AppState>,
    auth: Auth,
    Path(username): Path<String>,
) -> ApiResult<Json<Circle>> {
    let them = other(&state, &auth, &username)?;
    db::stop_following(&state.db(), them, auth.user.id)?;
    circle_of(&state, &auth)
}

#[derive(Deserialize)]
pub struct Listing {
    limit: Option<u32>,
    /// Only rides started before this Unix time: the next page.
    before: Option<i64>,
}

/// The rides of those the rider follows, the latest first.
pub async fn feed(
    State(state): State<AppState>,
    auth: Auth,
    Query(asked): Query<Listing>,
) -> ApiResult<Json<Vec<FeedRide>>> {
    let limit = asked.limit.unwrap_or(20).clamp(1, MAX_LISTED);
    Ok(Json(db::feed(
        &state.db(),
        auth.user.id,
        asked.before,
        i64::from(limit),
    )?))
}

/// Gives a bravo to the ride of a rider one follows, or takes it back.
async fn bravo(state: &AppState, auth: &Auth, id: i64, given: bool) -> ApiResult<Json<Bravos>> {
    state.limit("bravo", &auth.user.username, 600, 3600)?;
    let conn = state.db();
    match db::ride_seen_by(&conn, auth.user.id, id)? {
        Some((owner, _)) if owner == auth.user.id => Err(ApiError::new(
            StatusCode::FORBIDDEN,
            ErrorCode::Forbidden,
            "a rider gives no bravo to their own ride",
        )),
        Some((_, true)) => {
            db::set_bravo(&conn, auth.user.id, id, given, db::now())?;
            Ok(Json(db::bravos(&conn, auth.user.id, id, false)?))
        }
        _ => Err(ApiError::not_found()),
    }
}

pub async fn give_bravo(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> ApiResult<Json<Bravos>> {
    bravo(&state, &auth, id, true).await
}

pub async fn take_bravo(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> ApiResult<Json<Bravos>> {
    bravo(&state, &auth, id, false).await
}

/// Who gave a bravo to one of the rider's own rides.
pub async fn bravos(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> ApiResult<Json<Bravos>> {
    let conn = state.db();
    match db::ride_seen_by(&conn, auth.user.id, id)? {
        Some((owner, _)) if owner == auth.user.id => {
            Ok(Json(db::bravos(&conn, auth.user.id, id, true)?))
        }
        _ => Err(ApiError::not_found()),
    }
}
