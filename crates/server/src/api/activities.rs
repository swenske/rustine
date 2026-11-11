//! A player's rides (`rustine_net::activity`): kept when a game sends
//! them, listed, given back, as they are or as a file, and forgotten.
//!
//! A rider's rides are their own: nobody else, administrators included,
//! reads them through the API, and somebody else's ride is not found.

use std::io::{Read, Write};

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use rustine_net::activity::{
    ActivityDetail, ActivitySummary, MAX_SAMPLES, NewActivity, Samples, fit, valid_id,
};
use rustine_net::api::ErrorCode;
use serde::Deserialize;

use super::clean;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::Auth;
use crate::state::AppState;

/// The largest body a ride is sent in: twelve hours of samples are some
/// two megabytes of JSON.
pub const MAX_BODY_BYTES: usize = 4 << 20;
/// As many rides as an account keeps.
const MAX_RIDES: i64 = 5000;
/// As many as a list gives at once.
const MAX_LISTED: u32 = 100;
/// A ride cannot have started before the game existed, nor after tomorrow.
const EARLIEST: i64 = 1_760_000_000;

fn invalid(what: &str) -> ApiError {
    ApiError::bad_request(ErrorCode::InvalidActivity, what)
}

fn compress(samples: &Samples) -> anyhow::Result<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&serde_json::to_vec(samples)?)?;
    Ok(encoder.finish()?)
}

fn expand(format: i64, data: &[u8]) -> anyhow::Result<Samples> {
    anyhow::ensure!(
        format == db::SAMPLES_ZLIB_JSON,
        "samples kept in a way this server does not read ({format})"
    );
    let mut json = Vec::new();
    // No ride is larger than this: a blob that claims to be is not one.
    ZlibDecoder::new(data)
        .take(64 << 20)
        .read_to_end(&mut json)?;
    Ok(serde_json::from_slice(&json)?)
}

/// Keeps a ride. Sent again under the same name, it is the same ride.
pub async fn create(
    State(state): State<AppState>,
    auth: Auth,
    Json(mut ride): Json<NewActivity>,
) -> ApiResult<(StatusCode, Json<ActivitySummary>)> {
    state.limit("activity", &auth.user.username, 60, 3600)?;
    if !valid_id(&ride.id) {
        return Err(invalid(
            "a ride needs an identifier of 32 hexadecimal digits",
        ));
    }
    ride.samples.check().map_err(invalid)?;
    if !ride.samples.worth_keeping() {
        return Err(invalid("too short a ride to keep"));
    }
    if ride.started_at < EARLIEST || ride.started_at > db::now() + 86_400 {
        return Err(invalid("a ride starts at a date that can be"));
    }
    // What people typed, or their game worded, goes in as text, bounded.
    ride.title = clean(Some(&ride.title), 120).ok_or_else(|| invalid("a ride needs a title"))?;
    ride.route = clean(ride.route.as_deref(), 120);
    ride.country = clean(ride.country.as_deref(), 8);
    ride.utc_offset_s = ride.utc_offset_s.filter(|s| s.abs() <= 16 * 3600);
    {
        let conn = state.db();
        if let Some(known) = db::activity_sent(&conn, auth.user.id, &ride.id.to_lowercase())? {
            return Ok((StatusCode::OK, Json(known)));
        }
        if db::count_activities(&conn, auth.user.id)? >= MAX_RIDES {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                ErrorCode::TooManyActivities,
                "this account keeps as many rides as it may",
            ));
        }
    }
    // Adding up and compressing a long ride takes a moment: not on a
    // thread that serves others, and not while holding the database.
    let (ride, totals, data) = tokio::task::spawn_blocking(move || {
        let totals = ride.samples.totals();
        compress(&ride.samples).map(|data| (ride, totals, data))
    })
    .await
    .map_err(anyhow::Error::from)??;
    let conn = state.db();
    // Two sendings of the same ride at once: the second finds the first.
    if let Some(known) = db::activity_sent(&conn, auth.user.id, &ride.id.to_lowercase())? {
        return Ok((StatusCode::OK, Json(known)));
    }
    let kept = db::keep_activity(&conn, auth.user.id, &ride, &totals, &data)?;
    tracing::info!(
        user = %auth.user.username,
        id = kept.id,
        seconds = kept.elapsed_s,
        bytes = data.len(),
        "ride kept"
    );
    Ok((StatusCode::CREATED, Json(kept)))
}

#[derive(Deserialize)]
pub struct Listing {
    limit: Option<u32>,
    /// Only rides started before this Unix time: the next page.
    before: Option<i64>,
}

pub async fn list(
    State(state): State<AppState>,
    auth: Auth,
    Query(asked): Query<Listing>,
) -> ApiResult<Json<Vec<ActivitySummary>>> {
    let limit = asked.limit.unwrap_or(20).clamp(1, MAX_LISTED);
    Ok(Json(db::activities(
        &state.db(),
        auth.user.id,
        asked.before,
        i64::from(limit),
    )?))
}

/// One ride of the rider's own, with its samples.
fn detail(state: &AppState, auth: &Auth, id: i64) -> ApiResult<ActivityDetail> {
    let (summary, format, data) =
        db::activity(&state.db(), auth.user.id, id)?.ok_or_else(ApiError::not_found)?;
    let samples = expand(format, &data)?;
    if samples.len() > MAX_SAMPLES {
        return Err(anyhow::anyhow!("ride {id} is longer than rides are").into());
    }
    Ok(ActivityDetail { summary, samples })
}

pub async fn one(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> ApiResult<Json<ActivityDetail>> {
    Ok(Json(detail(&state, &auth, id)?))
}

pub async fn delete(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    if db::delete_activity(&state.db(), auth.user.id, id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found())
    }
}

/// The ride as a FIT file, to save: what training sites take in.
pub async fn file(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let ride = detail(&state, &auth, id)?;
    let bytes = fit(&ride, true);
    let name = HeaderValue::from_str(&format!("attachment; filename=\"rustine-{id}.fit\""))
        .map_err(anyhow::Error::from)?;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/vnd.ant.fit"),
            ),
            (header::CONTENT_DISPOSITION, name),
        ],
        bytes,
    )
        .into_response())
}
