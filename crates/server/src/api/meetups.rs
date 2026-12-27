//! Rides with friends, agreed on beforehand (`rustine_net::meetups`): a
//! rider hosts one and asks along riders they are linked with, who say
//! yes or no; host and guests see it, and nobody else.
//!
//! What a host types is checked and made fit to keep before anything is
//! kept; a guest who is no rider the host may ask refuses the whole. The
//! phones of those concerned are told by `crate::push`.

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use rustine_net::api::ErrorCode;
use rustine_net::meetups::{
    AHEAD, Answer, Answered, FURTHEST_S, GUESTS, Meetup, NewMeetup, Road, TITLE_CHARS,
};
use rustine_net::ride::{route_room, track_room, valid_room};

use super::clean;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::Auth;
use crate::state::AppState;

/// The longest a road's name is kept, in characters.
const ROUTE_CHARS: usize = 120;

fn wrong(what: &'static str) -> ApiError {
    ApiError::bad_request(ErrorCode::WrongState, what)
}

/// `GET /meetups`: those the rider hosts or is asked along to.
pub async fn list(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Vec<Meetup>>> {
    Ok(Json(db::meetups_of(
        &state.db(),
        auth.user.id,
        None,
        db::now(),
    )?))
}

/// `GET /meetups/roads`: the roads a meetup may be on, as this server
/// can name them by their rooms: the track, Listenbourg's own roads, then
/// the routes it shares, by name. For who holds no route file (the
/// companion's web app, which also names where a friend rides with it).
pub async fn roads(State(state): State<AppState>, _auth: Auth) -> ApiResult<Json<Vec<Road>>> {
    let shared = db::routes(&state.db())?;
    let mut named: Vec<(&str, f32)> = shared
        .iter()
        .map(|route| (route.name.as_str(), route.length_m))
        .collect();
    named.sort_by_key(|(name, _)| name.to_lowercase());
    let listenbourg = std::iter::once((
        rustine_world::listenbourg::NAME,
        rustine_world::listenbourg::LENGTH_M,
    ))
    .chain(rustine_world::corridor::roads());
    let track = Road {
        room: track_room(),
        route: None,
    };
    let roads = std::iter::once(track)
        .chain(listenbourg.chain(named).map(|(name, length_m)| Road {
            room: route_room(name, length_m),
            route: Some(name.to_string()),
        }))
        .collect();
    Ok(Json(roads))
}

/// `POST /meetups`: the rider hosts one.
pub async fn create(
    State(state): State<AppState>,
    auth: Auth,
    Json(mut new): Json<NewMeetup>,
) -> ApiResult<(StatusCode, Json<Meetup>)> {
    state.limit("meetups", &auth.user.username, 30, 3600)?;
    let now = db::now();
    new.title =
        clean(Some(&new.title), TITLE_CHARS).ok_or_else(|| wrong("a meetup has a title"))?;
    new.route = clean(new.route.as_deref(), ROUTE_CHARS);
    if !valid_room(&new.room) {
        return Err(wrong("not the room of a road"));
    }
    if new.starts_at <= now || new.starts_at > now + FURTHEST_S {
        return Err(wrong("a meetup starts later, within a year"));
    }
    let names: BTreeSet<String> = new
        .guests
        .iter()
        .map(|name| name.trim().to_lowercase())
        .collect();
    if names.is_empty() || names.len() > GUESTS {
        return Err(wrong("a meetup asks somebody along, not too many"));
    }
    let conn = state.db();
    if db::meetups_hosted(&conn, auth.user.id, now)? >= AHEAD {
        return Err(wrong("too many meetups to come"));
    }
    let mut guests = Vec::with_capacity(names.len());
    for name in &names {
        // A stranger, or nobody: the same answer.
        let guest = db::meetup_linked(&conn, auth.user.id, name)?
            .ok_or_else(|| wrong("a guest is a rider one follows, or who follows"))?;
        guests.push(guest);
    }
    let id = db::new_meetup(&conn, auth.user.id, &new, &guests, now)?;
    let meetup = db::meetups_of(&conn, auth.user.id, Some(id), now)?
        .pop()
        .ok_or_else(ApiError::not_found)?;
    tracing::info!(username = %auth.user.username, id, guests = guests.len(), "meetup made");
    Ok((StatusCode::CREATED, Json(meetup)))
}

/// `PUT /meetups/{id}/answer`: a guest says yes or no.
pub async fn answer(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(said): Json<Answered>,
) -> ApiResult<Json<Meetup>> {
    let yes = match said.answer {
        Answer::Yes => true,
        Answer::No => false,
        Answer::Invited | Answer::Unknown => return Err(wrong("yes or no")),
    };
    let now = db::now();
    let conn = state.db();
    // Somebody else's, called off or long begun: none.
    if !db::answer_meetup(&conn, auth.user.id, id, yes, now)? {
        return Err(ApiError::not_found());
    }
    db::meetups_of(&conn, auth.user.id, Some(id), now)?
        .pop()
        .map(Json)
        .ok_or_else(ApiError::not_found)
}

/// `DELETE /meetups/{id}`: its host calls it off.
pub async fn call_off(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    if !db::call_off_meetup(&state.db(), auth.user.id, id)? {
        return Err(ApiError::not_found());
    }
    tracing::info!(username = %auth.user.username, id, "meetup called off");
    Ok(StatusCode::NO_CONTENT)
}
