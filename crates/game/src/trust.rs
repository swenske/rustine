//! What the game remembers of the servers it met, apart from
//! `config.json` (which an older game would rewrite without what it does
//! not know): the key each proved (`rustine_net::identity`), to see it
//! change, and the accounts whose password it proves there
//! (`crate::proven`), never to send it again. In `trust.json` in the
//! configuration's folder; a demo, a capture or a test remembers in memory
//! only. Nothing secret: public keys and user names.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tracing::warn;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Trust {
    #[serde(default)]
    servers: BTreeMap<String, Known>,
    /// Accounts that take proofs: their server's address, a space, their
    /// name.
    #[serde(default)]
    proven: BTreeSet<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Known {
    /// The key it proved, base64url.
    key: String,
    /// When it was first remembered.
    since: i64,
}

static TRUST: Mutex<Option<Trust>> = Mutex::new(None);
static IN_MEMORY: AtomicBool = AtomicBool::new(cfg!(test));

/// Remembers in memory only, from now on: for a demo or a capture.
pub fn in_memory() {
    IN_MEMORY.store(true, Ordering::Relaxed);
}

fn path() -> Option<PathBuf> {
    if IN_MEMORY.load(Ordering::Relaxed) {
        return None;
    }
    let dirs = directories::ProjectDirs::from("", "", "Rustine")?;
    Some(dirs.config_dir().join("trust.json"))
}

fn with<T>(work: impl FnOnce(&mut Trust) -> T) -> T {
    let mut held = TRUST.lock().unwrap_or_else(|e| e.into_inner());
    let trust = held.get_or_insert_with(|| {
        path()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    });
    work(trust)
}

/// How a server is known here: by its address, without a trailing slash.
fn named(server: &str) -> String {
    server.trim_end_matches('/').to_ascii_lowercase()
}

/// The key `server` proved when it was last met, if it was.
pub fn key_of(server: &str) -> Option<String> {
    with(|trust| {
        trust
            .servers
            .get(&named(server))
            .map(|known| known.key.clone())
    })
}

/// Whether `username` on `server` was seen taking proofs of its password.
pub fn proves(server: &str, username: &str) -> bool {
    let account = account(server, username);
    with(|trust| trust.proven.contains(&account))
}

fn account(server: &str, username: &str) -> String {
    format!("{} {}", named(server), username.trim().to_lowercase())
}

/// Remembers that `username` on `server` takes proofs of its password.
pub fn proven(server: &str, username: &str) {
    let account = account(server, username);
    if !proves(server, username) {
        keep(|trust| {
            trust.proven.insert(account);
        });
    }
}

/// Remembers the key `server` proved.
pub fn remember(server: &str, key: &str, now: i64) {
    keep(|trust| {
        let known = trust.servers.entry(named(server)).or_insert_with(|| Known {
            key: key.to_string(),
            since: now,
        });
        if known.key != key {
            *known = Known {
                key: key.to_string(),
                since: now,
            };
        }
    });
}

/// Changes what is remembered, and writes it.
fn keep(change: impl FnOnce(&mut Trust)) {
    let json = with(|trust| {
        change(trust);
        serde_json::to_vec_pretty(trust)
    });
    let (Some(path), Ok(json)) = (path(), json) else {
        return;
    };
    let next = path.with_extension("json.new");
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&next, json))
        .and_then(|()| std::fs::rename(&next, &path));
    if let Err(e) = written {
        warn!("trust: not kept ({e})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_servers_key_is_remembered_by_its_address() {
        assert_eq!(key_of("https://trust.example.org"), None);
        remember("https://Trust.example.org/", "k1", 1);
        assert_eq!(key_of("https://trust.example.org").as_deref(), Some("k1"));
        remember("https://trust.example.org", "k2", 2);
        assert_eq!(key_of("https://trust.example.org/").as_deref(), Some("k2"));
    }

    #[test]
    fn an_account_that_takes_proofs_is_remembered() {
        assert!(!proves("https://proofs.example.org", "lea"));
        proven("https://Proofs.example.org/", "Lea");
        assert!(proves("https://proofs.example.org", "lea"));
        assert!(!proves("https://proofs.example.org", "tom"));
        assert!(!proves("https://other.example.org", "lea"));
    }
}
