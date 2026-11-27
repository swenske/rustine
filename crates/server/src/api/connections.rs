//! Where a player's rides go on to (`rustine_net::connections`): linking
//! an account with Strava, taking the link back, and what is sent.
//!
//! Linking starts in the game, or on the account's page of this server's
//! site ("Connected services"), and ends on a page of that site, where
//! Strava sends the player's browser back. What comes back says nothing
//! of who started: a state, which only the game or the page that asked
//! was given, names the account, for a quarter of an hour and for one use.
//! The page shows that account and waits for a click before anything is
//! linked: somebody led to that page by another's link sees whose
//! account it is, and can leave.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use rustine_net::api::ErrorCode;
use rustine_net::connections::{
    ConnectionSettings, Connections, Export, ExportState, LinkAnswer, LinkStart, LinkState,
    PendingLink,
};
use rustine_net::security::EventKind;

use crate::auth;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::{Auth, ClientIp, Language};
use crate::security::{self, Happened};
use crate::state::AppState;
use crate::strava::{self, App, SERVICE};

/// This server's application at Strava, when it has one.
fn app(state: &AppState) -> ApiResult<&App> {
    state.settings().strava.as_ref().ok_or_else(|| {
        ApiError::new(
            StatusCode::NOT_FOUND,
            ErrorCode::StravaUnavailable,
            "this server has no application at Strava",
        )
    })
}

fn not_linked() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorCode::NotLinked,
        "this account is not linked with Strava",
    )
}

fn connections(state: &AppState, user_id: i64) -> ApiResult<Connections> {
    let conn = state.db();
    Ok(Connections {
        strava: db::strava_link(&conn, &state.keys().strava(), user_id)?.map(|row| row.link),
        export_position: db::export_position(&conn, user_id)?,
    })
}

pub async fn get(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Connections>> {
    Ok(Json(connections(&state, auth.user.id)?))
}

pub async fn put(
    State(state): State<AppState>,
    auth: Auth,
    Json(asked): Json<ConnectionSettings>,
) -> ApiResult<Json<Connections>> {
    {
        let conn = state.db();
        if let Some(position) = asked.export_position {
            db::set_export_position(&conn, auth.user.id, position)?;
        }
        if let Some(auto) = asked.strava_auto {
            db::set_strava_auto(&conn, auth.user.id, auto)?;
        }
    }
    Ok(Json(connections(&state, auth.user.id)?))
}

/// Starts a linking: the address to open in the player's browser.
pub async fn link(
    State(state): State<AppState>,
    auth: Auth,
    Language(asked): Language,
) -> ApiResult<Json<LinkStart>> {
    let app = app(&state)?;
    state.limit("strava-link", &auth.user.username, 20, 3600)?;
    // As many athletes as Strava lets the application have: no use going
    // there, but for an account linked already (linked again).
    if let Some(athletes) = app.athletes {
        let conn = state.db();
        if db::strava_links(&conn)? >= athletes && !db::has_strava_link(&conn, auth.user.id)? {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                ErrorCode::StravaFull,
                "this server's application at Strava takes no more athletes",
            ));
        }
    }
    // Checked when the server started: a link needs somewhere to come back.
    let site = state
        .settings()
        .public_url
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("an application at Strava without a public URL"))?;
    let token = auth::new_token()?;
    db::put_link_state(
        &state.db(),
        &auth::token_hash(&token),
        auth.user.id,
        SERVICE,
    )?;
    // The page the player comes back to, in the language of their game.
    let lang = asked
        .or(auth.user.lang)
        .unwrap_or_else(crate::i18n::fallback);
    let back = format!("{site}/{}/strava", lang.code());
    Ok(Json(LinkStart {
        url: strava::authorize_url(app, &back, &token),
    }))
}

/// Whose account a linking is for: what the page shows before its button.
pub async fn pending(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(asked): Json<LinkState>,
) -> ApiResult<Json<PendingLink>> {
    state.limit("strava-page", &ip.to_string(), 120, 3600)?;
    let user = db::link_state_user(&state.db(), &auth::token_hash(&asked.state), SERVICE)?
        .ok_or_else(ApiError::invalid_token)?;
    Ok(Json(PendingLink {
        username: user.username,
        display_name: user.display_name,
    }))
}

/// Links the account a state names with the Strava member a code stands
/// for. The state has served, whatever Strava answers.
pub async fn callback(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(answer): Json<LinkAnswer>,
) -> ApiResult<StatusCode> {
    let app = app(&state)?.clone();
    state.limit("strava-page", &ip.to_string(), 120, 3600)?;
    let user = db::take_link_state(&state.db(), &auth::token_hash(&answer.state), SERVICE)?
        .ok_or_else(ApiError::invalid_token)?;
    let code = answer.code.clone();
    let asked = app.clone();
    let granted = tokio::task::spawn_blocking(move || strava::exchange(&asked, &code))
        .await
        .map_err(anyhow::Error::from)?
        .map_err(|failure| {
            tracing::warn!(user = %user.username, "strava: no link: {failure}");
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                ErrorCode::StravaRefused,
                "Strava did not link this account",
            )
        })?;
    // Strava's own word for what was allowed, else what it sent back with
    // the member.
    let allowed = granted.scope.as_deref().unwrap_or(&answer.scope);
    if !strava::may_upload(allowed) {
        // A link that cannot add rides is of no use: given back at once.
        let tokens = granted.tokens.clone();
        tokio::task::spawn_blocking(move || {
            let _ = strava::revoke(&app, &tokens);
        });
        return Err(ApiError::bad_request(
            ErrorCode::MissingPermission,
            "the link needs the right to add activities",
        ));
    }
    // The link this account had, if any, goes back to Strava.
    let before = strava::unlink(&state, user.id)?;
    db::set_strava_link(
        &state.db(),
        &state.keys().strava(),
        user.id,
        granted.athlete_id,
        &granted.athlete_name,
        &granted.tokens,
    )?;
    drop(before);
    let happened = Happened::by_owner(EventKind::StravaLinked, Some(ip));
    security::record(&state.db(), &state, &user, happened)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes the link back: here, and at Strava.
pub async fn unlink(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    auth: Auth,
) -> ApiResult<StatusCode> {
    if let Some(told) = strava::unlink(&state, auth.user.id)? {
        // The player waits for Strava's word: "unlinked" then means it.
        let _ = told.await;
        let happened = Happened::by_owner(EventKind::StravaUnlinked, Some(ip));
        security::record(&state.db(), &state, &auth.user, happened)?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Where a ride stands at Strava: for a game that waits for it to get
/// there.
pub async fn export_state(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> ApiResult<Json<Export>> {
    let conn = state.db();
    if !db::owns_activity(&conn, auth.user.id, id)? {
        return Err(ApiError::not_found());
    }
    db::export_of(&conn, id)?
        .map(Json)
        .ok_or_else(ApiError::not_found)
}

/// Sends a ride to Strava: one that did not go by itself, or again one
/// that failed. A ride on its way or there stays as it is.
/// A sealed ride comes with its samples (`rustine_net::activity::ForExport`),
/// which the server keeps only until Strava has them.
pub async fn export(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    body: axum::body::Bytes,
) -> ApiResult<(StatusCode, Json<Export>)> {
    app(&state)?;
    state.limit("export", &auth.user.username, 60, 3600)?;
    {
        let conn = state.db();
        if !db::owns_activity(&conn, auth.user.id, id)? {
            return Err(ApiError::not_found());
        }
        db::strava_link(&conn, &state.keys().strava(), auth.user.id)?
            .filter(|row| !row.link.broken)
            .ok_or_else(not_linked)?;
    }
    super::activities::for_export(&state, id, &body)?;
    let export = {
        let conn = state.db();
        db::queue_export(&conn, id)?;
        db::export_of(&conn, id)?.unwrap_or(Export {
            state: ExportState::Queued,
            ..Export::default()
        })
    };
    state.exports().notify_one();
    Ok((StatusCode::ACCEPTED, Json(export)))
}
