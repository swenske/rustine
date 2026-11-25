//! A rider's fitness (`rustine_net::fitness`): the FTP and the highest
//! heart rate they took, what their rides say of them, and what the
//! server offers to change. For them alone: no card, no follower, no
//! administrator sees any of it.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use rustine_net::api::ErrorCode;
use rustine_net::fitness::{
    CURVE_DAYS, Decline, FTP_W, Fitness, How, Kind, MAX_HEART_BPM, Mark, SetFitness,
};

use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::Auth;
use crate::state::AppState;

fn invalid(what: &str) -> ApiError {
    ApiError::bad_request(ErrorCode::InvalidFitness, what)
}

/// What a rider's fitness is now.
fn fitness_of(state: &AppState, user_id: i64) -> anyhow::Result<Fitness> {
    let now = db::now();
    let (history, rides, declined) = {
        let conn = state.db();
        (
            db::fitness_marks(&conn, user_id)?,
            db::rides_said(&conn, user_id, now - CURVE_DAYS * 86_400)?,
            db::declined(&conn, user_id)?,
        )
    };
    Ok(Fitness::of(history, &rides, &declined, now))
}

pub async fn get(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Fitness>> {
    Ok(Json(fitness_of(&state, auth.user.id)?))
}

/// The rider takes an FTP, a highest heart rate, or both: each goes on
/// their history, unless it is the one they have.
pub async fn set(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<SetFitness>,
) -> ApiResult<Json<Fitness>> {
    state.limit("fitness", &auth.user.username, 60, 3600)?;
    if req.how == How::Unknown {
        return Err(invalid("not a way a value can come"));
    }
    if req.ftp_w.is_some_and(|w| !FTP_W.contains(&w)) {
        return Err(invalid("not an FTP a rider has"));
    }
    if req
        .max_heart_bpm
        .is_some_and(|b| !MAX_HEART_BPM.contains(&b))
    {
        return Err(invalid("not a heart rate a heart beats at"));
    }
    let now = db::now();
    {
        let conn = state.db();
        // A ride that is not theirs says nothing.
        let ride = match req.ride {
            Some(id) if db::owns_activity(&conn, auth.user.id, id)? => Some(id),
            _ => None,
        };
        let marks = db::fitness_marks(&conn, auth.user.id)?;
        for (kind, value) in [(Kind::Ftp, req.ftp_w), (Kind::MaxHeart, req.max_heart_bpm)] {
            let Some(value) = value else { continue };
            let held = marks.iter().rev().find(|m| m.kind == kind);
            if held.is_some_and(|m| m.value == value) {
                continue;
            }
            let how = match (kind, req.how) {
                // Only a heart rate comes of an age.
                (Kind::Ftp, How::Age) => How::Entered,
                (_, how) => how,
            };
            let mark = Mark {
                kind,
                value,
                at: now,
                how,
                ride,
            };
            db::add_mark(&conn, auth.user.id, &mark)?;
            // An FTP from a test: the test of the rider's plan.
            if kind == Kind::Ftp && how == How::Test {
                crate::training::test_taken(&conn, auth.user.id, now)?;
            }
        }
    }
    Ok(Json(fitness_of(&state, auth.user.id)?))
}

/// The rider says no to an offer: it comes again only later, or further.
pub async fn decline(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<Decline>,
) -> ApiResult<StatusCode> {
    state.limit("fitness", &auth.user.username, 60, 3600)?;
    let fits = match req.kind {
        Kind::Ftp => FTP_W.contains(&req.value),
        Kind::MaxHeart => MAX_HEART_BPM.contains(&req.value),
        Kind::Unknown => false,
    };
    if !fits {
        return Err(invalid("not an offer this server makes"));
    }
    db::decline(&state.db(), auth.user.id, req.kind, req.value, db::now())?;
    Ok(StatusCode::NO_CONTENT)
}
