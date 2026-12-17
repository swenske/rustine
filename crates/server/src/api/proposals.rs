//! The tracks members propose for routes (`rustine_net::routes::
//! NewProposal`): a GPX file, read to know what it is, kept gzipped in
//! the database until an administrator decides. The administrators are
//! mailed of each; one downloads the track, makes the route of it with
//! the importer, out of the server, and publishes it from the admin page
//! (`POST /admin/routes?proposal=`, `routes.rs`), the route then saying
//! whose track it was; or declines it. A tool of theirs may list and
//! download them with a key (`Scope::Proposals`), never decide. Either way the track is let go and
//! its member told by mail.

use std::io::{Read, Write};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use rustine_net::api::ErrorCode;
use rustine_net::routes::{
    Decline, MAX_GPX_BYTES, MAX_WAITING, NewProposal, Proposal, ProposalState,
};

use super::{clean, written};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::{Admin, Auth, ProposalReader};
use crate::state::AppState;

/// The largest body a proposal comes in: its file, written as JSON text
/// (its quotes and its lines escaped), and a word.
pub const MAX_BODY_BYTES: usize = MAX_GPX_BYTES + (MAX_GPX_BYTES / 2);
/// The shortest track a route is made of, metres.
const SHORTEST_M: f64 = 1000.0;
/// As many as the admin page lists.
const LISTED: i64 = 300;

fn invalid(what: &str) -> ApiError {
    ApiError::bad_request(ErrorCode::InvalidTrack, what)
}

fn already_decided() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorCode::AlreadyDecided,
        "this proposal was already decided",
    )
}

/// Proposals go with shared routes: a server that shares none takes
/// none.
fn open(state: &AppState) -> ApiResult<()> {
    match state.settings().routes_dir {
        Some(_) => Ok(()),
        None => Err(ApiError::not_found()),
    }
}

/// A member proposes a track.
pub async fn propose(
    State(state): State<AppState>,
    auth: Auth,
    Json(new): Json<NewProposal>,
) -> ApiResult<(StatusCode, Json<Proposal>)> {
    open(&state)?;
    state.limit("proposal", &auth.user.username, 10, 86_400)?;
    let name = clean(Some(&new.name), 120).ok_or_else(|| invalid("a route needs a name"))?;
    let note = written(&new.note, 2000).unwrap_or_default();
    if new.gpx.len() > MAX_GPX_BYTES {
        return Err(invalid("too large a file"));
    }
    if db::waiting_proposals(&state.db(), auth.user.id)? >= MAX_WAITING {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::TooManyProposals,
            "as many proposals wait as may",
        ));
    }
    // Reading and packing a long track takes a moment: not on a thread
    // that serves others, and not while holding the database.
    let (track, gz) = tokio::task::spawn_blocking(move || {
        let track = rustine_world::gpx::read(&new.gpx).map_err(|e| invalid(&e))?;
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(new.gpx.as_bytes())
            .map_err(anyhow::Error::from)?;
        let gz = gz.finish().map_err(anyhow::Error::from)?;
        Ok::<_, ApiError>((track, gz))
    })
    .await
    .map_err(anyhow::Error::from)??;
    if track.length_m < SHORTEST_M {
        return Err(invalid("a track of a kilometre at least"));
    }
    let texts = state.texts();
    let (proposal, mails) = {
        let conn = state.db();
        let id = db::keep_proposal(
            &conn,
            auth.user.id,
            &name,
            &note,
            track.points as u32,
            track.length_m,
            &gz,
            db::now(),
        )?;
        let (proposal, _) = db::proposal(&conn, id)?.ok_or_else(ApiError::not_found)?;
        let mails: Vec<_> = db::admin_mailboxes(&conn)?
            .iter()
            .map(|(_, to, lang)| {
                texts.speaking(*lang).proposal(
                    to,
                    &auth.user.username,
                    &name,
                    track.length_m,
                    &note,
                )
            })
            .collect();
        (proposal, mails)
    };
    tracing::info!(
        id = proposal.id,
        user = %auth.user.username,
        points = track.points,
        km = track.length_m / 1000.0,
        "track proposed"
    );
    for mail in mails {
        state.mailer().send(mail, db::now());
    }
    Ok((
        StatusCode::CREATED,
        Json(Proposal {
            from: None,
            ..proposal
        }),
    ))
}

/// A member's own proposals.
pub async fn mine(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Vec<Proposal>>> {
    open(&state)?;
    Ok(Json(db::proposals_of(&state.db(), auth.user.id)?))
}

/// Every proposal, for an administrator or their key that reads them.
pub async fn list(
    State(state): State<AppState>,
    _admin: ProposalReader,
) -> ApiResult<Json<Vec<Proposal>>> {
    open(&state)?;
    Ok(Json(db::all_proposals(&state.db(), LISTED)?))
}

/// A file name of the words of a name: letters and digits, the rest a
/// dash.
fn file_name(name: &str) -> String {
    let words: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let words = words
        .split('-')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if words.is_empty() {
        "track".to_string()
    } else {
        words
    }
}

/// A proposal's track, as it was sent, for an administrator (or their
/// key that reads them) to make the route of it.
pub async fn gpx(
    State(state): State<AppState>,
    _admin: ProposalReader,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    open(&state)?;
    let (proposal, _) = db::proposal(&state.db(), id)?.ok_or_else(ApiError::not_found)?;
    let gz = db::proposal_gpx(&state.db(), id)?.ok_or_else(ApiError::not_found)?;
    let mut gpx = Vec::new();
    GzDecoder::new(gz.as_slice())
        .take(MAX_GPX_BYTES as u64 + 1)
        .read_to_end(&mut gpx)
        .map_err(anyhow::Error::from)?;
    let disposition = HeaderValue::from_str(&format!(
        "attachment; filename=\"{id}-{}.gpx\"",
        file_name(&proposal.name)
    ))
    .map_err(anyhow::Error::from)?;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/gpx+xml"),
            ),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        gpx,
    )
        .into_response())
}

/// An administrator declines a proposal: its member is told, with the
/// administrator's word if there is one.
pub async fn decline(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<i64>,
    Json(decline): Json<Decline>,
) -> ApiResult<Json<Proposal>> {
    open(&state)?;
    let answer = written(&decline.answer, 2000);
    let texts = state.texts();
    let (proposal, mail) = {
        let conn = state.db();
        let (proposal, user_id) = db::proposal(&conn, id)?.ok_or_else(ApiError::not_found)?;
        if !db::decide_proposal(
            &conn,
            id,
            ProposalState::Declined,
            None,
            answer.as_deref(),
            db::now(),
        )? {
            return Err(already_decided());
        }
        let mail = db::user_by_id(&conn, user_id)?.and_then(|user| {
            let to = user.email.clone()?;
            Some(texts.speaking(user.lang).proposal_declined(
                &to,
                &user.display_name,
                &proposal.name,
                answer.as_deref(),
            ))
        });
        let (proposal, _) = db::proposal(&conn, id)?.ok_or_else(ApiError::not_found)?;
        (proposal, mail)
    };
    tracing::info!(id, by = %admin.username, "proposal declined");
    if let Some(mail) = mail {
        state.mailer().notify(mail, db::now());
    }
    Ok(Json(proposal))
}

/// A proposal waiting for a decision, before a route is made of it: its
/// member, and its name.
pub(crate) fn waiting(state: &AppState, id: i64) -> ApiResult<(i64, String)> {
    open(state)?;
    let (proposal, user_id) = db::proposal(&state.db(), id)?.ok_or_else(ApiError::not_found)?;
    if proposal.state != ProposalState::Waiting {
        return Err(already_decided());
    }
    Ok((user_id, proposal.name))
}

/// The route `route_id`, named `route`, was made of the proposal `id`:
/// it is decided, its track let go, its member told.
pub(crate) fn published(state: &AppState, id: i64, route_id: i64, route: &str) -> ApiResult<()> {
    let texts = state.texts();
    let mail = {
        let conn = state.db();
        let Some((proposal, user_id)) = db::proposal(&conn, id)? else {
            return Ok(());
        };
        if !db::decide_proposal(
            &conn,
            id,
            ProposalState::Published,
            Some(route_id),
            None,
            db::now(),
        )? {
            return Ok(());
        }
        db::user_by_id(&conn, user_id)?.and_then(|user| {
            let to = user.email.clone()?;
            Some(texts.speaking(user.lang).proposal_published(
                &to,
                &user.display_name,
                &proposal.name,
                route,
            ))
        })
    };
    tracing::info!(id, route_id, "proposal published");
    if let Some(mail) = mail {
        state.mailer().notify(mail, db::now());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_is_downloaded_under_a_name_of_its_own() {
        assert_eq!(file_name("Tour du lac (été)"), "Tour-du-lac-t");
        assert_eq!(file_name("«  »"), "track");
        assert_eq!(file_name("Col d'Èze"), "Col-d-ze");
    }
}
