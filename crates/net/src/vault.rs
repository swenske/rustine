//! The vault: what a player keeps on their server sealed with a key the
//! server never has (`rustine_vault`). Its data key (the DEK) is drawn by
//! the game, and kept twice, wrapped: by the key the password gives
//! (`rustine/v1/kek`, never sent) and by a recovery key the player keeps.
//! Items are sealed with the data key, each under its own context
//! ([`item_context`]); the server keeps them as they come.
//!
//! Where the server says `vault`, for an account that takes proofs
//! (`crate::proof`):
//!
//! | Method | Path                     | Body           | Answer        |
//! |--------|--------------------------|----------------|---------------|
//! | GET    | `/me/vault`              |                | [`Vault`] (404: none yet) |
//! | POST   | `/me/vault`              | [`NewVault`]   | [`Vault`] (409: one is there) |
//! | POST   | `/me/vault/recover`      | [`Rewrapped`]  | 204           |
//! | PUT    | `/me/vault/recovery`     | [`NewRecovery`]| 204           |
//! | DELETE | `/me/vault`              |                | 204           |
//! | GET    | `/me/vault/items`        |                | [`Item`]s     |
//! | PUT    | `/me/vault/items/{kind}` | [`PutItem`]    | [`Item`] (409: not the revision said) |
//!
//! A new password wraps the data key anew in the same request
//! (`PasswordChange::by_password`); a password reset cannot: the vault is
//! then locked until the recovery key, or a game that still holds the data
//! key, opens it again (`/me/vault/recover`). Deleting the vault, for a
//! player who lost both, deletes what it held.

use serde::{Deserialize, Serialize};

/// The version of the vault's format this build makes.
pub const VERSION: u32 = 1;

/// The longest envelope an item may be, as sent (base64url).
pub const MAX_ITEM_CHARS: usize = 32 * 1024;
/// Items an account may keep.
pub const MAX_ITEMS: usize = 32;

/// What the vault holds: its kinds of items.
pub mod kinds {
    /// [`super::ProfileItem`].
    pub const PROFILE: &str = "profile";
}

/// Whether `kind` may name an item: a few lowercase letters or `_`.
pub fn is_kind(kind: &str) -> bool {
    (1..=32).contains(&kind.len()) && kind.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// What an item of `username`'s of `kind` is sealed with: it cannot be
/// taken for another's, or for another kind.
pub fn item_context(username: &str, kind: &str) -> Vec<u8> {
    format!("rustine/v1/item|{username}|{kind}").into_bytes()
}

/// An account's vault, as the server keeps it: its data key wrapped twice
/// (base64url), and whether the password's wrapping still opens it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vault {
    pub version: u32,
    pub by_password: String,
    pub by_recovery: String,
    /// A reset password does not open it: the recovery key does.
    #[serde(default)]
    pub locked: bool,
    /// Unix time.
    pub created_at: i64,
}

/// A new vault: its data key wrapped by the password's key and by the
/// recovery key (base64url).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewVault {
    pub by_password: String,
    pub by_recovery: String,
}

/// The data key wrapped anew by the password's key, once the recovery key
/// (or a game that held it) opened the vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rewrapped {
    pub by_password: String,
}

/// The data key wrapped by a new recovery key: the old one opens nothing
/// any more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewRecovery {
    pub by_recovery: String,
}

/// An item of the vault: its envelope (base64url), and its revision, which
/// a change names so that two computers do not undo each other's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub kind: String,
    pub revision: i64,
    pub envelope: String,
    /// Unix time.
    pub updated_at: i64,
}

/// An item changed: the revision it replaces (0 for a new one).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PutItem {
    pub revision: i64,
    pub envelope: String,
}

/// What the `profile` item holds, sealed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfileItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_kg: Option<f32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_contexts() {
        assert!(is_kind(kinds::PROFILE) && is_kind("rides_index"));
        assert!(
            !is_kind("") && !is_kind("Profile") && !is_kind("a/b") && !is_kind(&"a".repeat(33))
        );
        assert_eq!(
            item_context("lea", "profile"),
            b"rustine/v1/item|lea|profile"
        );
        assert_ne!(
            item_context("lea", "profile"),
            item_context("tom", "profile")
        );
    }
}
