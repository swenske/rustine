//! The routes this server shares with its members (`rustine_net::routes`):
//! an administrator adds a route file from the website, every member's
//! game lists them and downloads what it does not have.
//!
//! A file is checked by reading it as the game does, then kept gzipped
//! in the data directory (`routes/<id>.route.json.gz`), out of the
//! database and of its daily copies; the list is in the database. A
//! route added under the name of one already shared replaces it.
//!
//! Any route a game rides, shared or not, has its board: the best times
//! of its riders and their stars, under its room, which says nothing of
//! which route it is.

#[cfg(test)]
use std::io::Read;
use std::io::Write;
use std::path::PathBuf;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use flate2::Compression;
#[cfg(test)]
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use rustine_net::api::ErrorCode;
use rustine_net::ride::valid_room;
use rustine_net::routes::{Board, Rating, RatingChange, SharedRoute};
use rustine_world::Route;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::{Admin, Auth};
use crate::state::AppState;

/// The largest route file taken: a long route through a town is some
/// fifteen megabytes.
pub const MAX_BODY_BYTES: usize = 64 << 20;

fn invalid(what: impl Into<String>) -> ApiError {
    ApiError::bad_request(ErrorCode::InvalidRoute, what)
}

/// Where the files are, on a server that shares routes.
fn dir(state: &AppState) -> ApiResult<PathBuf> {
    state
        .settings()
        .routes_dir
        .clone()
        .ok_or_else(ApiError::not_found)
}

fn file_of(dir: &std::path::Path, id: i64) -> PathBuf {
    dir.join(format!("{id}.route.json.gz"))
}

/// What a route file says of itself, checked as the game reads it, with
/// the file gzipped.
fn read(body: &[u8]) -> Result<(SharedRoute, Vec<u8>), ApiError> {
    let json = std::str::from_utf8(body).map_err(|_| invalid("not a route file: not text"))?;
    let summary = Route::summary(json).map_err(|e| invalid(format!("not a route file: {e}")))?;
    // All of it, as a ride will read it.
    Route::parse(json).map_err(|e| invalid(format!("a route file that does not read: {e}")))?;
    let name = summary.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(invalid("a route needs a name of 1 to 120 characters"));
    }
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(body)
        .and_then(|()| gz.flush())
        .map_err(anyhow::Error::from)?;
    let gz = gz.finish().map_err(anyhow::Error::from)?;
    let route = SharedRoute {
        id: 0,
        name,
        country: summary
            .country
            .map(|c| c.chars().take(8).collect::<String>()),
        length_m: summary.length,
        climb_m: summary.climb,
        sha256: hex(&Sha256::digest(body)),
        size: body.len() as u64,
        updated_at: db::now(),
        author: None,
    };
    Ok((route, gz))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The routes shared here, for a member.
pub async fn list(State(state): State<AppState>, _auth: Auth) -> ApiResult<Json<Vec<SharedRoute>>> {
    dir(&state)?;
    Ok(Json(db::routes(&state.db())?))
}

#[derive(Deserialize)]
pub struct BoardOf {
    route: String,
}

fn no_room() -> ApiError {
    ApiError::bad_request(
        ErrorCode::InvalidRating,
        "a route is named by its room, as riding together names it",
    )
}

/// A route's best times and stars, for a member.
pub async fn board(
    State(state): State<AppState>,
    auth: Auth,
    Query(of): Query<BoardOf>,
) -> ApiResult<Json<Board>> {
    if !valid_room(&of.route) {
        return Err(no_room());
    }
    Ok(Json(db::board(
        &state.db(),
        &of.route,
        auth.user.id,
        db::now(),
    )?))
}

/// The stars a member gives a route: what its riders think of it now.
pub async fn rate(
    State(state): State<AppState>,
    auth: Auth,
    Json(change): Json<RatingChange>,
) -> ApiResult<Json<Rating>> {
    state.limit("rating", &auth.user.username, 60, 3600)?;
    if !valid_room(&change.route) {
        return Err(no_room());
    }
    if !(1..=5).contains(&change.stars) {
        return Err(ApiError::bad_request(
            ErrorCode::InvalidRating,
            "a route has 1 to 5 stars",
        ));
    }
    let conn = state.db();
    db::rate(&conn, auth.user.id, &change.route, change.stars, db::now())?;
    Ok(Json(db::rating(&conn, &change.route, auth.user.id)?))
}

/// A route's file, gzipped, for a member.
pub async fn file(
    State(state): State<AppState>,
    _auth: Auth,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let dir = dir(&state)?;
    if db::route(&state.db(), id)?.is_none() {
        return Err(ApiError::not_found());
    }
    let path = file_of(&dir, id);
    let data = tokio::fs::read(&path)
        .await
        .map_err(|_| ApiError::not_found())?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/gzip"),
            (header::CACHE_CONTROL, "private, no-cache"),
        ],
        data,
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct Publishing {
    /// The member's proposal the route was made of.
    proposal: Option<i64>,
}

/// Adds a route, or replaces the one of its name, for an administrator;
/// made of a member's proposal, the route says whose track it was.
pub async fn add(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Query(publishing): Query<Publishing>,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<SharedRoute>)> {
    let dir = dir(&state)?;
    let author = publishing
        .proposal
        .map(|id| super::proposals::waiting(&state, id))
        .transpose()?
        .map(|(user_id, _)| user_id);
    // Reading fifteen megabytes takes a moment: not on a thread that
    // serves others, and not while holding the database.
    let (route, gz) = tokio::task::spawn_blocking(move || read(&body))
        .await
        .map_err(anyhow::Error::from)??;
    // The file first, under a name of its own: the list never names a
    // route whose file is not there.
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(anyhow::Error::from)?;
    let part = dir.join(format!("{}.part", route.sha256));
    tokio::fs::write(&part, &gz)
        .await
        .map_err(anyhow::Error::from)?;
    let put = db::put_route(&state.db(), &route, admin.id, author);
    let id = match put {
        Ok(id) => id,
        Err(e) => {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(e.into());
        }
    };
    tokio::fs::rename(&part, file_of(&dir, id))
        .await
        .map_err(anyhow::Error::from)?;
    tracing::info!(id, name = %route.name, size = route.size, by = %admin.username, "route shared");
    if let Some(proposal) = publishing.proposal {
        super::proposals::published(&state, proposal, id, &route.name)?;
    }
    // The rides of older games on a route of this name go on its board.
    super::activities::place_old_rides_now(&state).await;
    // As the list says it, its author's name with it.
    let route = db::route(&state.db(), id)?.unwrap_or(SharedRoute { id, ..route });
    Ok((StatusCode::CREATED, Json(route)))
}

/// Stops sharing a route, for an administrator.
pub async fn remove(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let dir = dir(&state)?;
    if !db::delete_route(&state.db(), id)? {
        return Err(ApiError::not_found());
    }
    let _ = tokio::fs::remove_file(file_of(&dir, id)).await;
    tracing::info!(id, by = %admin.username, "route no longer shared");
    Ok(StatusCode::NO_CONTENT)
}

/// A route file from what a server sends: gunzipped, no larger than a
/// route can be.
#[cfg(test)]
pub fn unpack(gz: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    GzDecoder::new(gz)
        .take(MAX_BODY_BYTES as u64 + 1)
        .read_to_end(&mut out)?;
    Ok(out)
}
