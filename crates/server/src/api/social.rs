//! Riders who follow each other, and the bravos they give each other's
//! rides (`rustine_net::social`).
//!
//! To follow is to ask: a rider's rides are shown to nobody before they
//! said yes, and then only what a ride adds up to, never its seconds nor
//! where it went. Somebody who is not an active rider of this server, or
//! oneself, is not found. A rider is told of what others did (`notices`):
//! in the game, and by mail a little later (`crate::notices`).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rustine_net::api::ErrorCode;
use rustine_net::social::{
    Accepting, Bravos, Circle, FOUND, FeedRide, Found, MailChange, MailSettings, Notices, Rider,
    RiderCard, RidingCount, RidingNow, SEARCH_MIN_CHARS,
};
use serde::Deserialize;

use super::clean;
use crate::db::{self, Told};
use crate::error::{ApiError, ApiResult};
use crate::extract::{Auth, RidingReader};
use crate::state::AppState;

/// As many riders as one follows, or asks to.
const MAX_FOLLOWING: i64 = 500;
/// As many rides as the feed gives at once.
const MAX_LISTED: u32 = 100;
/// As many notices as a rider is shown.
const NOTICES: i64 = 30;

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

/// A rider as members see them on their card; one not active is a 404.
pub async fn card(
    State(state): State<AppState>,
    _auth: Auth,
    Path(username): Path<String>,
) -> ApiResult<Json<RiderCard>> {
    let card = db::rider_card(&state.db(), &username)?.ok_or_else(ApiError::not_found)?;
    Ok(Json(card))
}

/// A rider's picture, for a member; none, or a rider not active, is a
/// 404.
pub async fn avatar(
    State(state): State<AppState>,
    _auth: Auth,
    Path(username): Path<String>,
) -> ApiResult<Response> {
    let png = db::avatar_of(&state.db(), &username)?.ok_or_else(ApiError::not_found)?;
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("image/png")),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, max-age=3600"),
            ),
        ],
        png,
    )
        .into_response())
}

pub async fn circle(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Circle>> {
    circle_of(&state, &auth)
}

/// Who of those this rider follows (they said yes) rides now: where
/// riding together has them, by their name. Nothing of anyone else, nor
/// of one who has not said where they are yet.
pub async fn riding(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Vec<RidingNow>>> {
    state.limit("riding", &auth.user.username, 1800, 3600)?;
    let following = db::circle(&state.db(), auth.user.id)?.following;
    Ok(Json(riding_among(&state, &following)))
}

/// Those of `known` who ride now and said where.
fn riding_among(state: &AppState, known: &[Rider]) -> Vec<RidingNow> {
    let mut riding: Vec<RidingNow> = state
        .room()
        .riding()
        .into_iter()
        .filter_map(|(username, room, said)| {
            let rider = known.iter().find(|r| r.username == username)?;
            Some(RidingNow {
                rider: rider.clone(),
                room,
                distance_m: said.distance_m,
                speed_mps: said.speed_mps,
            })
        })
        .collect();
    riding.sort_by(|a, b| a.rider.username.cmp(&b.rider.username));
    riding
}

/// How many ride now, for an administrator or a key of theirs: a count,
/// and by their names only the administrator and whom they follow, as
/// [`riding`] tells them. Being an administrator shows nobody more.
pub async fn riding_count(
    State(state): State<AppState>,
    RidingReader(admin): RidingReader,
) -> ApiResult<Json<RidingCount>> {
    let known = {
        let conn = state.db();
        let mut known = db::circle(&conn, admin.id)?.following;
        known.extend(db::rider_card(&conn, &admin.username)?.map(|card| card.rider));
        known
    };
    let rooms = state.room().rooms();
    Ok(Json(RidingCount {
        riders: rooms.iter().map(|room| room.riders).sum(),
        virtual_riders: rooms.iter().map(|room| room.virtual_riders).sum(),
        known: riding_among(&state, &known),
    }))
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
        if db::ask_to_follow(&conn, auth.user.id, them, db::now())? {
            tracing::info!(user = %auth.user.username, followed = %username, "asked to follow");
            db::tell(&conn, them, Told::Asked, auth.user.id, None, db::now())?;
        }
    }
    circle_of(&state, &auth)
}

/// No longer follows a rider, or takes back the asking.
pub async fn unfollow(
    State(state): State<AppState>,
    auth: Auth,
    Path(username): Path<String>,
) -> ApiResult<Json<Circle>> {
    let them = other(&state, &auth, &username)?;
    {
        let conn = state.db();
        db::stop_following(&conn, auth.user.id, them)?;
        db::untell(&conn, them, Told::Asked, auth.user.id, None)?;
    }
    circle_of(&state, &auth)
}

/// Says yes to a rider who asked to follow; and follows them back at
/// once, where asked to: they asked first, which is their yes.
pub async fn accept(
    State(state): State<AppState>,
    auth: Auth,
    Path(username): Path<String>,
    Query(accepting): Query<Accepting>,
) -> ApiResult<Json<Circle>> {
    let them = other(&state, &auth, &username)?;
    {
        let conn = state.db();
        match db::accept_follower(&conn, auth.user.id, them)? {
            None => return Err(ApiError::not_found()),
            Some(true) => {
                tracing::info!(user = %auth.user.username, follower = %username, "follower accepted");
                // The asking is answered: seen.
                db::see_notice(&conn, auth.user.id, Told::Asked, them)?;
                db::tell(&conn, them, Told::Accepted, auth.user.id, None, db::now())?;
            }
            Some(false) => {}
        }
        // As far as one may follow: past it, the yes alone.
        if accepting.follow_back
            && db::count_following(&conn, auth.user.id)? < MAX_FOLLOWING
            && db::follow_back(&conn, auth.user.id, them, db::now())?
        {
            tracing::info!(user = %auth.user.username, followed = %username, "followed back");
            // A request of theirs waiting for this one: answered.
            db::see_notice(&conn, them, Told::Asked, auth.user.id)?;
        }
    }
    circle_of(&state, &auth)
}

/// Says no to a rider who asked to follow, or no longer lets them.
pub async fn refuse(
    State(state): State<AppState>,
    auth: Auth,
    Path(username): Path<String>,
) -> ApiResult<Json<Circle>> {
    let them = other(&state, &auth, &username)?;
    {
        let conn = state.db();
        db::stop_following(&conn, them, auth.user.id)?;
        db::untell(&conn, auth.user.id, Told::Asked, them, None)?;
    }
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
    let owner = match db::ride_seen_by(&conn, auth.user.id, id)? {
        Some((owner, _)) if owner == auth.user.id => {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                ErrorCode::Forbidden,
                "a rider gives no bravo to their own ride",
            ));
        }
        Some((owner, true)) => owner,
        _ => return Err(ApiError::not_found()),
    };
    // Told once, and no longer when taken back; given again, the same.
    if db::set_bravo(&conn, auth.user.id, id, given, db::now())? {
        if given {
            db::tell(&conn, owner, Told::Bravo, auth.user.id, Some(id), db::now())?;
        } else {
            db::untell(&conn, owner, Told::Bravo, auth.user.id, Some(id))?;
        }
    }
    Ok(Json(db::bravos(&conn, auth.user.id, id, false)?))
}

/// What the rider logged in is told of, the latest first.
pub async fn notices(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Notices>> {
    Ok(Json(db::notices(&state.db(), auth.user.id, NOTICES)?))
}

/// All of it is seen.
pub async fn notices_seen(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Notices>> {
    let conn = state.db();
    db::see_notices(&conn, auth.user.id)?;
    Ok(Json(db::notices(&conn, auth.user.id, NOTICES)?))
}

/// Of what the rider logged in is told by mail.
pub async fn mails(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<MailSettings>> {
    Ok(Json(db::mail_settings(&state.db(), auth.user.id)?))
}

pub async fn set_mails(
    State(state): State<AppState>,
    auth: Auth,
    Json(change): Json<MailChange>,
) -> ApiResult<Json<MailSettings>> {
    let conn = state.db();
    db::set_mail_settings(&conn, auth.user.id, change)?;
    Ok(Json(db::mail_settings(&conn, auth.user.id)?))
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
