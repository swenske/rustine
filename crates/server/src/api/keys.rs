//! The API keys administrators make for their tools (`rustine_net::keys`):
//! made, listed and taken back from the admin page, by an administrator's
//! session only (a key never makes a key). A key is shown once, kept as
//! its SHA-256, and stands for the administrator who made it as long as
//! they are one; its making and its taking back go in their security
//! journal, and its making is mailed to them.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use rustine_net::api::ErrorCode;
use rustine_net::keys::{ApiKey, KEY_PREFIX, MAX_NAME_CHARS, MadeKey, NewKey, Scope};
use rustine_net::security::EventKind;

use super::clean;
use crate::auth;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::{Admin, ClientIp};
use crate::security::{self, Happened};
use crate::state::AppState;

/// As many keys as there may be.
const MAX_KEYS: usize = 20;

/// The keys there are, for an administrator: never the keys themselves.
pub async fn list(State(state): State<AppState>, _admin: Admin) -> ApiResult<Json<Vec<ApiKey>>> {
    Ok(Json(db::api_keys(&state.db())?))
}

/// An administrator makes a key: shown this once.
pub async fn create(
    State(state): State<AppState>,
    Admin(admin): Admin,
    ClientIp(ip): ClientIp,
    Json(new): Json<NewKey>,
) -> ApiResult<(StatusCode, Json<MadeKey>)> {
    let name = clean(Some(&new.name), MAX_NAME_CHARS)
        .ok_or_else(|| ApiError::bad_request(ErrorCode::InvalidKey, "a key needs a name"))?;
    if new.scope == Scope::Unknown {
        return Err(ApiError::bad_request(
            ErrorCode::InvalidKey,
            "a scope this server does not know",
        ));
    }
    let key = format!("{KEY_PREFIX}{}", auth::new_token()?);
    let conn = state.db();
    if db::api_keys(&conn)?.len() >= MAX_KEYS {
        return Err(ApiError::bad_request(
            ErrorCode::InvalidKey,
            "too many keys",
        ));
    }
    let id = db::create_api_key(
        &conn,
        admin.id,
        &name,
        &auth::token_hash(&key),
        new.scope,
        db::now(),
    )?;
    tracing::info!(id, by = %admin.username, scope = new.scope.as_str(), "API key made");
    security::record(
        &conn,
        &state,
        &admin,
        Happened::by_owner(EventKind::ApiKeyCreated, Some(ip)).with_detail(&name),
    )?;
    Ok((StatusCode::CREATED, Json(MadeKey { id, api_key: key })))
}

/// An administrator takes a key back, whoever made it: its maker is told
/// in their journal.
pub async fn revoke(
    State(state): State<AppState>,
    Admin(admin): Admin,
    ClientIp(ip): ClientIp,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let conn = state.db();
    let owner = db::api_key_owner(&conn, id)?.ok_or_else(ApiError::not_found)?;
    db::delete_api_key(&conn, id)?;
    tracing::info!(id, by = %admin.username, "API key taken back");
    if let Some(owner) = db::user_by_id(&conn, owner)? {
        let happened = if owner.id == admin.id {
            Happened::by_owner(EventKind::ApiKeyRevoked, Some(ip))
        } else {
            Happened::by_admin(EventKind::ApiKeyRevoked, &admin.username)
        };
        security::record(&conn, &state, &owner, happened)?;
    }
    Ok(StatusCode::NO_CONTENT)
}
