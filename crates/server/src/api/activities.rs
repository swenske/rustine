//! A player's rides (`rustine_net::activity`): kept when a game sends
//! them, listed, given back, as they are or as a file, and forgotten.
//!
//! A game that keeps its rider's vault (`rustine_net::vault`) sends a
//! ride's samples twice: as they are, which the server reads once to work
//! out what it keeps (what they add up to, the best lap, the best efforts),
//! and sealed, which is all it keeps of them (`db::SAMPLES_SEALED`), with
//! a copy as they came for Strava until Strava has it. Rides kept before
//! are sealed again by the game once its vault is open (`reseal`), when
//! the server no longer needs them as they are.
//!
//! A rider's rides are their own: nobody else, administrators included,
//! reads them here, and somebody else's ride is not found. The followers
//! they accepted see what each adds up to, and nothing more
//! (`social.rs`); every member sees, with their name, their fastest lap
//! of a route on its board (`routes.rs`), and nothing else of the ride.

use std::io::{Read, Write};

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use rustine_net::activity::{
    ActivityDetail, ActivitySummary, ForExport, MAX_SAMPLES, MAX_SEALED_CHARS, NewActivity,
    Resealed, Samples, Source, fit, valid_id,
};
use rustine_net::api::ErrorCode;
use rustine_net::ride::route_room;
use serde::Deserialize;

use super::clean;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::Auth;
use crate::state::AppState;

/// The largest body a ride is sent in: twelve hours of samples are some
/// two megabytes of JSON, and their sealed copy (compressed) one more at
/// most.
pub const MAX_BODY_BYTES: usize = 6 << 20;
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

/// A sealed copy as sent, as bytes.
fn sealed_bytes(text: &str) -> ApiResult<Vec<u8>> {
    if text.len() > MAX_SEALED_CHARS {
        return Err(invalid("too large a sealed ride"));
    }
    URL_SAFE_NO_PAD
        .decode(text)
        .ok()
        .filter(|bytes| bytes.len() > rustine_vault::OVERHEAD)
        .ok_or_else(|| invalid("a sealed ride that is none"))
}

fn sealed_ride() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorCode::UpdateRequired,
        "this ride is sealed in its rider's vault: a recent game opens it",
    )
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

/// What a ride is on its route's board: its route's room, from its name
/// and length, and its fastest whole lap, on a trainer only (the keys,
/// or power the game made up, make no time).
fn lapped(ride: &NewActivity) -> db::Lapped {
    let room = ride
        .route
        .as_deref()
        .zip(ride.route_length_m)
        .map(|(name, length)| route_room(name, length as f32));
    let best_s = room
        .as_ref()
        .filter(|_| ride.source == Source::Trainer)
        .and(ride.route_length_m)
        .and_then(|length| ride.samples.best_lap_s(length));
    db::Lapped { room, best_s }
}

/// Rides kept before games said how long their route is (up to 0.48) go
/// on the board of their route once it is shared here, as long as the
/// shared file says it is: their room and best lap worked out as a new
/// ride's. Says how many found their place.
pub fn place_old_rides(state: &AppState) -> anyhow::Result<usize> {
    let waiting = db::unplaced_rides(&state.db())?;
    let mut placed = 0;
    for ride in waiting {
        let length_m = ride.length_m.round().max(0.0) as u32;
        let best_s = if Source::from_text(&ride.source) == Source::Trainer {
            let (format, data) = db::samples_of(&state.db(), ride.id)?;
            match expand(format, &data) {
                Ok(samples) => samples.best_lap_s(length_m),
                Err(e) => {
                    tracing::warn!(id = ride.id, "a ride's samples do not read: {e:#}");
                    None
                }
            }
        } else {
            None
        };
        let lapped = db::Lapped {
            room: Some(route_room(&ride.route, length_m as f32)),
            best_s,
        };
        if db::place_ride(&state.db(), ride.id, &lapped)? {
            placed += 1;
        }
    }
    if placed > 0 {
        tracing::info!(placed, "rides of older games put on their route's board");
    }
    Ok(placed)
}

/// [`place_old_rides`], off the threads that serve; what goes wrong is
/// only said in the log.
pub async fn place_old_rides_now(state: &AppState) {
    let state = state.clone();
    match tokio::task::spawn_blocking(move || place_old_rides(&state)).await {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => tracing::error!("old rides not put on their boards: {e:#}"),
        Err(e) => tracing::error!("putting old rides on their boards stopped: {e}"),
    }
}

/// Rides kept before the server worked out what a ride says of its
/// rider (`rustine_net::fitness`) get it, a few at a time. Says how many.
pub fn measure_old_rides(state: &AppState) -> anyhow::Result<usize> {
    const AT_ONCE: i64 = 100;
    let mut measured = 0;
    loop {
        let waiting = db::unmeasured_rides(&state.db(), AT_ONCE)?;
        if waiting.is_empty() {
            break;
        }
        for (id, source) in waiting {
            let (format, data) = db::samples_of(&state.db(), id)?;
            // Samples that do not read say nothing, and are not read again.
            let bests = expand(format, &data)
                .map(|samples| samples.bests(source))
                .unwrap_or_else(|e| {
                    tracing::warn!(id, "a ride's samples do not read: {e:#}");
                    Default::default()
                });
            db::set_bests(&state.db(), id, &bests)?;
            measured += 1;
        }
    }
    if measured > 0 {
        tracing::info!(measured, "what older rides say of their riders worked out");
    }
    Ok(measured)
}

/// Who lost a first place to `rider`: whoever held one (over 90 days,
/// since the beginning) that `rider` holds now; each once.
fn firsts_taken(before: [Option<i64>; 2], after: [Option<i64>; 2], rider: i64) -> Vec<i64> {
    let mut lost = Vec::new();
    for (held, now) in before.into_iter().zip(after) {
        if let Some(held) = held
            && held != rider
            && now == Some(rider)
            && !lost.contains(&held)
        {
            lost.push(held);
        }
    }
    lost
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
        // A game before 0.49 does not say how long its route is: the
        // route shared here under its name does.
        if let (None, Some(name)) = (ride.route_length_m, ride.route.as_deref()) {
            ride.route_length_m =
                db::shared_length(&conn, name)?.map(|m| m.round().max(0.0) as u32);
        }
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
    let sealed = ride.sealed.as_deref().map(sealed_bytes).transpose()?;
    // A ride on a trainer goes on to Strava by itself, for who linked
    // their account and did not say otherwise. One on the keys, or made
    // up by the game, only goes when asked.
    let goes_on = state.settings().strava.is_some()
        && ride.source == Source::Trainer
        && db::strava_link(&state.db(), &state.keys().strava(), auth.user.id)?
            .is_some_and(|row| row.link.auto && !row.link.broken);
    // Adding up and compressing a long ride takes a moment: not on a
    // thread that serves others, and not while holding the database.
    let is_sealed = sealed.is_some();
    let (ride, totals, lapped, bests, data, digest) = tokio::task::spawn_blocking(move || {
        let totals = ride.samples.totals();
        let lapped = lapped(&ride);
        let bests = ride.samples.bests(ride.source);
        let digest = ride.samples.digest();
        // As they came: kept, or for Strava only when sealed.
        let data = if !is_sealed || goes_on {
            Some(compress(&ride.samples)?)
        } else {
            None
        };
        anyhow::Ok((ride, totals, lapped, bests, data, digest))
    })
    .await
    .map_err(anyhow::Error::from)??;
    let stored = match (&sealed, &data) {
        (Some(envelope), _) => db::Stored::Sealed {
            envelope,
            digest,
            for_strava: data.as_deref(),
        },
        (None, Some(data)) => db::Stored::Clear(data),
        (None, None) => unreachable!("kept as it came when not sealed"),
    };
    let bytes = sealed.as_ref().or(data.as_ref()).map_or(0, Vec::len);
    let conn = state.db();
    // Two sendings of the same ride at once: the second finds the first.
    if let Some(known) = db::activity_sent(&conn, auth.user.id, &ride.id.to_lowercase())? {
        return Ok((StatusCode::OK, Json(known)));
    }
    // Who held the route's first places: told if this ride takes one.
    let held = match (&lapped.room, lapped.best_s) {
        (Some(room), Some(_)) => Some(db::leaders(&conn, room, db::now())?),
        _ => None,
    };
    let mut kept = db::keep_activity(&conn, auth.user.id, &ride, &totals, &lapped, &bests, stored)?;
    if let (Some(before), Some(room), Some(route)) = (held, &lapped.room, ride.route.as_deref()) {
        let after = db::leaders(&conn, room, db::now())?;
        for lost in firsts_taken(before, after, auth.user.id) {
            db::first_lost(&conn, lost, auth.user.id, kept.id, route, db::now())?;
        }
    }
    tracing::info!(
        user = %auth.user.username,
        id = kept.id,
        seconds = kept.elapsed_s,
        bytes,
        sealed = kept.sealed,
        "ride kept"
    );
    // What the ride makes them reach.
    if let Err(e) = crate::achievements::update(&conn, auth.user.id, db::now()) {
        tracing::error!("achievements not measured: {e:#}");
    }
    if goes_on {
        db::queue_export(&conn, kept.id)?;
        kept.strava = db::export_of(&conn, kept.id)?;
        state.exports().notify_one();
    }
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

/// A ride as kept: its samples as they came, or sealed.
pub(crate) enum Kept {
    Clear(ActivityDetail),
    Sealed(ActivityDetail),
}

/// One ride of a rider's; none when it is not theirs.
fn kept(state: &AppState, user_id: i64, id: i64) -> anyhow::Result<Option<Kept>> {
    let Some((summary, format, data)) = db::activity(&state.db(), user_id, id)? else {
        return Ok(None);
    };
    let client_id = db::client_id_of(&state.db(), id)?;
    if format == db::SAMPLES_SEALED {
        return Ok(Some(Kept::Sealed(ActivityDetail {
            summary,
            samples: Samples::default(),
            client_id,
            seal: Some(URL_SAFE_NO_PAD.encode(data)),
        })));
    }
    let samples = expand(format, &data)?;
    anyhow::ensure!(
        samples.len() <= MAX_SAMPLES,
        "ride {id} is longer than rides are"
    );
    Ok(Some(Kept::Clear(ActivityDetail {
        summary,
        samples,
        client_id,
        seal: None,
    })))
}

/// One ride of a rider's with its samples, for Strava: as they came, or
/// the copy kept of them for Strava; none when it is not theirs.
pub(crate) fn read(
    state: &AppState,
    user_id: i64,
    id: i64,
) -> anyhow::Result<Option<ActivityDetail>> {
    match kept(state, user_id, id)? {
        None => Ok(None),
        Some(Kept::Clear(detail)) => Ok(Some(detail)),
        Some(Kept::Sealed(mut detail)) => {
            let data = db::clear_samples(&state.db(), id)?
                .ok_or_else(|| anyhow::anyhow!("ride {id} is sealed, and no copy is kept"))?;
            detail.samples = expand(db::SAMPLES_ZLIB_JSON, &data)?;
            detail.seal = None;
            Ok(Some(detail))
        }
    }
}

/// One ride of the rider's own, with its samples.
fn detail(state: &AppState, auth: &Auth, id: i64) -> ApiResult<ActivityDetail> {
    match kept(state, auth.user.id, id)?.ok_or_else(ApiError::not_found)? {
        Kept::Clear(detail) => Ok(detail),
        Kept::Sealed(_) => Err(sealed_ride()),
    }
}

#[derive(Deserialize)]
pub struct Asking {
    /// A game that opens sealed rides: given as they are kept.
    #[serde(default)]
    sealed: Option<u8>,
}

pub async fn one(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Query(asking): Query<Asking>,
) -> ApiResult<Json<ActivityDetail>> {
    match kept(&state, auth.user.id, id)?.ok_or_else(ApiError::not_found)? {
        Kept::Clear(detail) => Ok(Json(detail)),
        Kept::Sealed(detail) if asking.sealed == Some(1) => Ok(Json(detail)),
        Kept::Sealed(_) => Err(sealed_ride()),
    }
}

/// A ride kept as it came, sealed by the game now: once its copy matches
/// the samples sealed, and the server needs it no more (a route it may
/// yet go on the board of, a sending to Strava on its way).
pub async fn reseal(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(req): Json<Resealed>,
) -> ApiResult<StatusCode> {
    state.limit("reseal", &auth.user.username, 600, 3600)?;
    let envelope = sealed_bytes(&req.sealed)?;
    let digest: [u8; 32] = URL_SAFE_NO_PAD
        .decode(&req.digest)
        .ok()
        .and_then(|digest| digest.try_into().ok())
        .ok_or_else(|| invalid("a digest is 32 bytes"))?;
    let Some(Kept::Clear(detail)) = kept(&state, auth.user.id, id)? else {
        return Err(ApiError::not_found());
    };
    if db::needed_clear(&state.db(), id)? {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::StaleRevision,
            "this ride is still needed as it came",
        ));
    }
    let ours = tokio::task::spawn_blocking(move || detail.samples.digest())
        .await
        .map_err(anyhow::Error::from)?;
    if ours != digest {
        return Err(invalid("not the samples kept"));
    }
    if !db::seal_samples(&state.db(), id, &envelope, &digest)? {
        return Err(ApiError::not_found());
    }
    tracing::info!(user = %auth.user.username, id, "ride sealed again");
    Ok(StatusCode::NO_CONTENT)
}

/// The samples of a sealed ride, given back for Strava (`connections.rs`):
/// kept until Strava has them, once they are the ones sealed.
pub(crate) fn for_export(state: &AppState, id: i64, body: &[u8]) -> ApiResult<()> {
    let Some(sealed) = db::sealed_digest(&state.db(), id)? else {
        // Kept as it came: nothing to give.
        return Ok(());
    };
    let given: ForExport = serde_json::from_slice(body).map_err(|_| sealed_ride())?;
    given.samples.check().map_err(invalid)?;
    if given.samples.digest().as_slice() != sealed.as_slice() {
        return Err(invalid("not the samples sealed"));
    }
    let data = compress(&given.samples)?;
    db::keep_clear_samples(&state.db(), id, &data, db::now())?;
    Ok(())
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
    // With where the ride went, unless its rider would rather not say.
    let position = db::export_position(&state.db(), auth.user.id)?;
    let bytes = fit(&ride, position);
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
