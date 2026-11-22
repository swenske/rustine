//! Players' vaults (`rustine_net::vault`): what the game keeps here sealed
//! with a key the server never has. The server checks sizes and revisions,
//! and keeps what comes as it comes; it opens nothing.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rustine_net::api::ErrorCode;
use rustine_net::security::EventKind;
use rustine_net::vault::{
    Item, MAX_ITEM_CHARS, MAX_ITEMS, NewRecovery, NewVault, PutItem, Rewrapped, VERSION, Vault,
    is_kind,
};

use crate::db::{self, ItemRow, Put, VaultRow};
use crate::error::{ApiError, ApiResult};
use crate::extract::{Auth, ClientIp};
use crate::security::{self, Happened};
use crate::state::AppState;

/// A wrapped data key is a few dozen bytes: more is not one.
const MAX_WRAPPED_CHARS: usize = 256;

fn bytes(text: &str, max_chars: usize) -> ApiResult<Vec<u8>> {
    if text.len() > max_chars {
        return Err(ApiError::bad_request(
            ErrorCode::InvalidVault,
            "too long for the vault",
        ));
    }
    URL_SAFE_NO_PAD
        .decode(text)
        .ok()
        .filter(|bytes| !bytes.is_empty())
        .ok_or_else(|| ApiError::bad_request(ErrorCode::InvalidVault, "not base64url"))
}

/// A data key wrapped, as a request gives it.
pub(super) fn wrapped(text: &str) -> ApiResult<Vec<u8>> {
    bytes(text, MAX_WRAPPED_CHARS)
}

/// A new password for `user`: the vault's key wrapped by it, given with
/// it, opens the vault; without, the vault (if any) is locked.
pub(super) fn follow_password(
    conn: &rusqlite::Connection,
    state: &AppState,
    user: &db::User,
    rewrapped: Option<&[u8]>,
    ip: Option<std::net::IpAddr>,
) -> ApiResult<()> {
    let now = db::now();
    match rewrapped {
        Some(wrapped) => {
            db::rewrap_vault(conn, user.id, wrapped, now)?;
        }
        None => {
            if db::lock_vault(conn, user.id, now)? {
                let happened = Happened::by_owner(EventKind::VaultLocked, ip);
                security::record(conn, state, user, happened)?;
            }
        }
    }
    Ok(())
}

fn vault_of(row: VaultRow) -> Vault {
    Vault {
        version: row.version,
        by_password: URL_SAFE_NO_PAD.encode(row.by_password),
        by_recovery: URL_SAFE_NO_PAD.encode(row.by_recovery),
        locked: row.locked,
        created_at: row.created_at,
    }
}

fn item_of(row: ItemRow) -> Item {
    Item {
        kind: row.kind,
        revision: row.revision,
        envelope: URL_SAFE_NO_PAD.encode(row.envelope),
        updated_at: row.updated_at,
    }
}

fn no_vault() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, ErrorCode::NotFound, "no vault")
}

pub async fn get(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Vault>> {
    let row = db::vault(&state.db(), auth.user.id)?.ok_or_else(no_vault)?;
    Ok(Json(vault_of(row)))
}

/// Makes the account's vault, once. Only for an account whose password
/// the server never sees: the key that wraps it comes from that password.
pub async fn create(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    auth: Auth,
    Json(req): Json<NewVault>,
) -> ApiResult<(StatusCode, Json<Vault>)> {
    let by_password = bytes(&req.by_password, MAX_WRAPPED_CHARS)?;
    let by_recovery = bytes(&req.by_recovery, MAX_WRAPPED_CHARS)?;
    let conn = state.db();
    if !db::credentials(&conn, auth.user.id)?.proves() {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::UpdateRequired,
            "the account's password is to be proven first",
        ));
    }
    let now = db::now();
    if !db::create_vault(
        &conn,
        auth.user.id,
        VERSION,
        &by_password,
        &by_recovery,
        now,
    )? {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::VaultExists,
            "the account has a vault",
        ));
    }
    let happened = Happened::by_owner(EventKind::VaultCreated, Some(ip));
    security::record(&conn, &state, &auth.user, happened)?;
    let row = db::vault(&conn, auth.user.id)?.ok_or_else(no_vault)?;
    Ok((StatusCode::CREATED, Json(vault_of(row))))
}

/// The password's key wraps the data key again: the recovery key, or a
/// computer that still held the data key, opened the vault.
pub async fn recover(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    auth: Auth,
    Json(req): Json<Rewrapped>,
) -> ApiResult<StatusCode> {
    let by_password = bytes(&req.by_password, MAX_WRAPPED_CHARS)?;
    let conn = state.db();
    let was_locked = db::vault(&conn, auth.user.id)?.ok_or_else(no_vault)?.locked;
    db::rewrap_vault(&conn, auth.user.id, &by_password, db::now())?;
    if was_locked {
        let happened = Happened::by_owner(EventKind::VaultUnlocked, Some(ip));
        security::record(&conn, &state, &auth.user, happened)?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// A new recovery key: the old one opens nothing any more.
pub async fn renew_recovery(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    auth: Auth,
    Json(req): Json<NewRecovery>,
) -> ApiResult<StatusCode> {
    let by_recovery = bytes(&req.by_recovery, MAX_WRAPPED_CHARS)?;
    let conn = state.db();
    if !db::set_recovery(&conn, auth.user.id, &by_recovery, db::now())? {
        return Err(no_vault());
    }
    let happened = Happened::by_owner(EventKind::RecoveryKeyRenewed, Some(ip));
    security::record(&conn, &state, &auth.user, happened)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The vault is given up, by a player who lost both its keys: what it held
/// goes with it.
pub async fn delete(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    auth: Auth,
) -> ApiResult<StatusCode> {
    let conn = state.db();
    if !db::delete_vault(&conn, auth.user.id)? {
        return Err(no_vault());
    }
    let happened = Happened::by_owner(EventKind::VaultDeleted, Some(ip));
    security::record(&conn, &state, &auth.user, happened)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn items(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Vec<Item>>> {
    let conn = state.db();
    db::vault(&conn, auth.user.id)?.ok_or_else(no_vault)?;
    let items = db::vault_items(&conn, auth.user.id)?;
    Ok(Json(items.into_iter().map(item_of).collect()))
}

/// Keeps an item, if it replaces the revision it says.
pub async fn put_item(
    State(state): State<AppState>,
    auth: Auth,
    Path(kind): Path<String>,
    Json(req): Json<PutItem>,
) -> ApiResult<Json<Item>> {
    if !is_kind(&kind) {
        return Err(ApiError::bad_request(
            ErrorCode::InvalidVault,
            "no such kind",
        ));
    }
    let envelope = bytes(&req.envelope, MAX_ITEM_CHARS)?;
    let conn = state.db();
    db::vault(&conn, auth.user.id)?.ok_or_else(no_vault)?;
    let now = db::now();
    match db::put_item(
        &conn,
        auth.user.id,
        &kind,
        req.revision,
        &envelope,
        MAX_ITEMS,
        now,
    )? {
        Put::Kept(item) => Ok(Json(item_of(item))),
        Put::Stale(_) => Err(ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::StaleRevision,
            "the item changed meanwhile",
        )),
        Put::Full => Err(ApiError::bad_request(
            ErrorCode::InvalidVault,
            "the vault holds as many items as it may",
        )),
    }
}
