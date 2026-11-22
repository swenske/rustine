//! The secrets the game keeps for its player, out of `config.json`: their
//! sessions, the tokens of the computers their servers trust to skip the
//! second factor (`rustine_net::mfa`), the keys of their vaults
//! (`crate::vault`). In the system's own store when it has one
//! (Windows' Credential Manager, the Secret Service of a Linux desktop),
//! else in a file of the configuration's folder that only its user reads,
//! `secrets.json`. A demo, a capture or a test keeps them in memory and
//! writes nothing.
//!
//! The system's store may take a moment (or ask to be unlocked): it is
//! only ever reached from the threads that talk to servers, never from
//! the one that draws. A secret is never written to the log.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use keyring_core::{CredentialStore, Entry, Error};
use tracing::{info, warn};

/// What the system's store files them under.
const SERVICE: &str = "Rustine";

enum Store {
    System(Arc<CredentialStore>),
    File(PathBuf),
    Memory(Mutex<BTreeMap<String, String>>),
}

static STORE: OnceLock<Store> = OnceLock::new();
/// One writer of the file at a time.
static FILE: Mutex<()> = Mutex::new(());

/// Keeps the secrets in memory only, from now on: for a demo or a
/// capture. To be called before anything asks for one.
pub fn in_memory() {
    let _ = STORE.set(Store::Memory(Mutex::new(BTreeMap::new())));
}

fn store() -> &'static Store {
    STORE.get_or_init(|| {
        if cfg!(test) {
            return Store::Memory(Mutex::new(BTreeMap::new()));
        }
        match system() {
            Some(store) => {
                info!("secrets: in the system's store");
                Store::System(store)
            }
            None => match file() {
                Some(path) => {
                    info!(path = %path.display(), "secrets: in a file of the configuration");
                    Store::File(path)
                }
                None => Store::Memory(Mutex::new(BTreeMap::new())),
            },
        }
    })
}

/// The system's store, if it has one that answers.
fn system() -> Option<Arc<CredentialStore>> {
    #[cfg(target_os = "linux")]
    let store: Arc<CredentialStore> = match dbus_secret_service_keyring_store::Store::new() {
        Ok(store) => store,
        Err(e) => {
            info!("secrets: no Secret Service ({e})");
            return None;
        }
    };
    #[cfg(windows)]
    let store: Arc<CredentialStore> = match windows_native_keyring_store::Store::new() {
        Ok(store) => store,
        Err(e) => {
            warn!("secrets: no Credential Manager ({e})");
            return None;
        }
    };
    #[cfg(not(any(target_os = "linux", windows)))]
    return None;
    // It answers: a secret that is not there is not there, not an error.
    #[cfg(any(target_os = "linux", windows))]
    match Entry::new_in_store(&store, SERVICE, "probe").and_then(|entry| entry.get_password()) {
        Ok(_) | Err(Error::NoEntry) => Some(store),
        Err(e) => {
            info!("secrets: the system's store does not answer ({e})");
            None
        }
    }
}

fn file() -> Option<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", "Rustine")?;
    Some(dirs.config_dir().join("secrets.json"))
}

/// The secret kept as `key`, if one is.
pub fn get(key: &str) -> Option<String> {
    match store() {
        Store::System(store) => {
            match Entry::new_in_store(store, SERVICE, key).and_then(|e| e.get_password()) {
                Ok(secret) => Some(secret),
                Err(Error::NoEntry) => None,
                Err(e) => {
                    warn!(key, "secrets: not read ({e})");
                    None
                }
            }
        }
        Store::File(path) => read(path).remove(key),
        Store::Memory(map) => map.lock().ok()?.get(key).cloned(),
    }
}

/// Keeps `secret` as `key`, in place of what was.
pub fn set(key: &str, secret: &str) {
    let done = match store() {
        Store::System(store) => Entry::new_in_store(store, SERVICE, key)
            .and_then(|e| e.set_password(secret))
            .map_err(|e| e.to_string()),
        Store::File(path) => {
            let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
            let mut all = read(path);
            all.insert(key.to_string(), secret.to_string());
            write(path, &all)
        }
        Store::Memory(map) => {
            if let Ok(mut map) = map.lock() {
                map.insert(key.to_string(), secret.to_string());
            }
            Ok(())
        }
    };
    if let Err(e) = done {
        warn!(key, "secrets: not kept ({e})");
    }
}

/// Forgets what is kept as `key`.
pub fn delete(key: &str) {
    let done = match store() {
        Store::System(store) => {
            match Entry::new_in_store(store, SERVICE, key).and_then(|e| e.delete_credential()) {
                Ok(()) | Err(Error::NoEntry) => Ok(()),
                Err(e) => Err(e.to_string()),
            }
        }
        Store::File(path) => {
            let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
            let mut all = read(path);
            if all.remove(key).is_some() {
                write(path, &all)
            } else {
                Ok(())
            }
        }
        Store::Memory(map) => {
            if let Ok(mut map) = map.lock() {
                map.remove(key);
            }
            Ok(())
        }
    };
    if let Err(e) = done {
        warn!(key, "secrets: not forgotten ({e})");
    }
}

/// What the file keeps; nothing when there is none, or it does not read.
fn read(path: &PathBuf) -> BTreeMap<String, String> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Writes the file whole, for its user's eyes only: beside it first, then
/// in its place, so that it is never half written.
fn write(path: &PathBuf, all: &BTreeMap<String, String>) -> Result<(), String> {
    use std::io::Write;

    let dir = path.parent().ok_or("no folder")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let next = path.with_extension("json.new");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&next).map_err(|e| e.to_string())?;
    let json = serde_json::to_vec_pretty(all).map_err(|e| e.to_string())?;
    file.write_all(&json).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    std::fs::rename(&next, path).map_err(|e| e.to_string())
}

/// Where the session of `username` on `server` is kept.
pub fn session_key(server: &str, username: &str) -> String {
    format!("session {} {}", server.trim_end_matches('/'), username)
}

/// A session token read from the store: its `Debug` says nothing of it.
#[derive(Clone, PartialEq, Eq)]
pub struct Remembered(pub String);

impl std::fmt::Debug for Remembered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Remembered(…)")
    }
}

/// Keeps, or forgets, the session of `username` on `server`, off the
/// thread that draws.
pub fn remember_session(server: &str, username: &str, token: Option<&str>) {
    let key = session_key(server, username);
    let token = token.map(str::to_string);
    std::thread::spawn(move || match token {
        Some(token) => set(&key, &token),
        None => delete(&key),
    });
}

/// Where the token of this computer, trusted by `server` for `username`,
/// is kept.
pub fn device_key(server: &str, username: &str) -> String {
    format!("device {} {}", server.trim_end_matches('/'), username)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_until_forgotten() {
        let key = device_key("https://rustine.example.org/", "lea");
        assert_eq!(key, "device https://rustine.example.org lea");
        assert_eq!(get(&key), None);
        set(&key, "token");
        assert_eq!(get(&key).as_deref(), Some("token"));
        set(&key, "another");
        assert_eq!(get(&key).as_deref(), Some("another"));
        delete(&key);
        assert_eq!(get(&key), None);
    }

    #[test]
    fn the_file_is_whole_and_its_users_alone() {
        let dir = std::env::temp_dir().join(format!("rustine-secrets-{}", std::process::id()));
        let path = dir.join("secrets.json");
        let mut all = BTreeMap::new();
        all.insert("device a lea".to_string(), "t1".to_string());
        write(&path, &all).unwrap();
        assert_eq!(read(&path), all);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(!path.with_extension("json.new").exists());
        std::fs::write(&path, b"not json").unwrap();
        assert!(read(&path).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
