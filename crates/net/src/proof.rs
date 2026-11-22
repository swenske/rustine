//! Passwords the server never sees (`rustine_vault::password`): the game,
//! or a page of the website, stretches the password with the account's
//! salt and sends what proves it, which the server hashes again and
//! keeps. Where the server says `sign_in` 2 or more:
//!
//! | Method | Path            | Body        | Answer  |
//! |--------|-----------------|-------------|---------|
//! | POST   | `/sign-in/kdf`  | [`KdfAsk`]  | [`Kdf`] |
//!
//! Then the requests that took a password take its proof instead
//! (`proof`, `current_proof`), and those that set one take a
//! [`NewPassword`]. An account made before keeps its password until a
//! game that knows proofs signs in to it: it sends the password one last
//! time, with its new keys ([`NewPassword`] in `migrate`); from then on
//! the account takes proofs only, and older games are told to update.

use serde::{Deserialize, Serialize};

/// What a password is stretched with, as the server says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Costs {
    pub version: u32,
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl Costs {
    /// What accounts are made with (`rustine_vault::password::KdfParams::V1`).
    pub const V1: Self = Self {
        version: 1,
        memory_kib: 64 * 1024,
        iterations: 3,
        parallelism: 1,
    };

    /// Whether they are at least what accounts are made with, and not
    /// absurd: a server asking less would make the password easier to
    /// guess from what it keeps.
    pub fn strong_enough(&self) -> bool {
        self.version == 1
            && self.memory_kib >= Self::V1.memory_kib
            && self.iterations >= Self::V1.iterations
            && self.parallelism >= 1
            && self.memory_kib <= 1024 * 1024
            && self.iterations <= 64
            && self.parallelism <= 16
    }
}

/// Asking how an account's password is stretched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfAsk {
    pub username: String,
}

/// How an account's password is stretched: its costs and its salt
/// (base64url). `legacy`: the account still takes its password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kdf {
    #[serde(flatten)]
    pub costs: Costs,
    pub salt: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legacy: bool,
}

/// A password set, as its keys: what it is stretched with, and what
/// proves it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewPassword {
    #[serde(flatten)]
    pub costs: Costs,
    pub salt: String,
    pub proof: String,
}

impl std::fmt::Debug for NewPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewPassword")
            .field("costs", &self.costs)
            .finish_non_exhaustive()
    }
}

/// Bytes of a salt, and characters of a salt and of a proof as sent.
pub const SALT_LEN: usize = 16;
pub const SALT_CHARS: usize = 22;
pub const PROOF_CHARS: usize = 43;

/// Whether `text` is base64url of `chars` characters, nothing else.
fn base64url(text: &str, chars: usize) -> bool {
    text.len() == chars
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl NewPassword {
    /// Whether it is one: costs strong enough, a salt and a proof of the
    /// right lengths.
    pub fn well_formed(&self) -> bool {
        self.costs.strong_enough()
            && base64url(&self.salt, SALT_CHARS)
            && base64url(&self.proof, PROOF_CHARS)
    }
}

/// Whether `proof` looks like one.
pub fn is_proof(proof: &str) -> bool {
    base64url(proof, PROOF_CHARS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_password_is_checked_before_it_is_kept() {
        let new = NewPassword {
            costs: Costs::V1,
            salt: "A".repeat(SALT_CHARS),
            proof: "b".repeat(PROOF_CHARS),
        };
        assert!(new.well_formed());
        let weak = NewPassword {
            costs: Costs {
                memory_kib: 1024,
                ..Costs::V1
            },
            ..new.clone()
        };
        assert!(!weak.well_formed());
        let odd = NewPassword {
            proof: "not a proof".into(),
            ..new.clone()
        };
        assert!(!odd.well_formed());
        assert!(!format!("{new:?}").contains("bbbb"));
        let json = serde_json::to_value(&new).unwrap();
        assert_eq!(json["memory_kib"], 65536);
        assert_eq!(serde_json::from_value::<NewPassword>(json).unwrap(), new);
    }
}
