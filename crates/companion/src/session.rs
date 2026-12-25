//! Who the phone is signed in as, and where: the server it chose, what
//! that server proved of itself (`rustine_game::menus::identity`), the
//! account's session. What is remembered from a run to the next is in
//! `companion.json` in the app's folder, nothing secret (the server's
//! address, the user name, the account's language); the session's token
//! and the token of a phone trusted to skip the second factor are kept
//! with the game's secrets (`rustine_game::secrets`), under the keys the
//! game keeps its own.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use rustine_game::api::normalize_server;
use rustine_game::i18n::{self, Lang};
use rustine_game::{folders, secrets};
use rustine_net::api::{ServerInfo, UserInfo};
use rustine_net::identity::{DirectoryList, Standing};
use serde::{Deserialize, Serialize};
use tracing::warn;

/// What the app remembers from a run to the next.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// The server chosen, as `normalize_server` writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// Who signed in there last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// The account's language, which the app speaks from its start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// The address Android's push service gave this phone, while it is
    /// subscribed to the account's notifications (`push.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<String>,
    /// What an app newer than this one wrote there, kept as it is.
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
}

/// A sign-in that waits for its second factor.
#[derive(Debug, Clone)]
pub struct Second {
    pub challenge: String,
    pub username: String,
    /// Whether a browser was asked to approve it with a security key.
    pub browser: bool,
}

/// What the app holds while it runs.
#[derive(Debug, Default)]
pub struct Session {
    pub kept: Kept,
    pub token: Option<String>,
    /// What the server reached last says of itself.
    pub info: Option<ServerInfo>,
    /// What the app makes of that server, and the key it held then.
    pub standing: Option<Standing>,
    pub held_key: Option<String>,
    /// The directory's signed list, once read.
    pub signed: Option<DirectoryList>,
    pub second: Option<Second>,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
/// Tests remember in memory only.
static IN_MEMORY: AtomicBool = AtomicBool::new(cfg!(test));
/// Whether the language an account says becomes the one the app's texts
/// are read in. Not in a test: the language is the whole process's, and
/// the tests that run beside one that signs in read their words in
/// French (a pipeline of 2026-12-24 had two of them read German for the
/// instant a test's account spoke it).
static SPEAKS: AtomicBool = AtomicBool::new(!cfg!(test));

/// Remembers in memory only, from now on.
pub fn in_memory() {
    IN_MEMORY.store(true, Ordering::Relaxed);
}

fn path() -> Option<PathBuf> {
    if IN_MEMORY.load(Ordering::Relaxed) {
        return None;
    }
    Some(folders::config()?.join("companion.json"))
}

fn read() -> Kept {
    path()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write(kept: &Kept) {
    let (Some(path), Ok(json)) = (path(), serde_json::to_vec_pretty(kept)) else {
        return;
    };
    let next = path.with_extension("json.new");
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&next, json))
        .and_then(|()| std::fs::rename(&next, &path));
    if let Err(e) = written {
        warn!("session: not kept ({e})");
    }
}

/// The session, read from the app's folder the first time: never held
/// while a server is asked anything.
fn held() -> MutexGuard<'static, Option<Session>> {
    let mut held = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if held.is_none() {
        let kept = read();
        let token = match (&kept.server, &kept.username) {
            (Some(server), Some(username)) => secrets::get(&secrets::session_key(server, username)),
            _ => None,
        };
        *held = Some(Session {
            kept,
            token,
            ..Session::default()
        });
    }
    held
}

/// Reads the session.
pub fn with<T>(read: impl FnOnce(&Session) -> T) -> T {
    let held = held();
    read(held.as_ref().expect("made above"))
}

/// Changes the session, and writes what it remembers where that changed.
pub fn change<T>(change: impl FnOnce(&mut Session) -> T) -> T {
    let mut held = held();
    let session = held.as_mut().expect("made above");
    let before = session.kept.clone();
    let out = change(session);
    if session.kept != before {
        write(&session.kept);
    }
    out
}

/// The server chosen and the session there, for a call that needs both.
pub fn signed_in() -> Option<(String, String)> {
    with(|session| Some((session.kept.server.clone()?, session.token.clone()?)))
}

/// The app speaks the account's language once it knows it, the phone's
/// until then.
pub fn speak(lang: Option<&str>) {
    if let Some(lang) = lang.and_then(Lang::from_tag) {
        if SPEAKS.load(Ordering::Relaxed) {
            i18n::set_language(lang);
        }
        change(|session| session.kept.lang = Some(lang.code().to_string()));
    }
}

/// Signed in: the session's token kept, with who it is for.
pub fn opened(server: &str, user: &UserInfo, token: &str) {
    let server = normalize_server(server);
    secrets::set(&secrets::session_key(&server, &user.username), token);
    change(|session| {
        session.kept.server = Some(server);
        session.kept.username = Some(user.username.clone());
        session.token = Some(token.to_string());
        session.second = None;
    });
    speak(user.lang.as_deref());
}

/// The session is over (signed out, or the server knows it no more): its
/// token forgotten; the server and the name stay, for the next sign-in.
pub fn closed() {
    crate::remote::close();
    let forgotten = change(|session| {
        session.second = None;
        session.token.take().and(
            session
                .kept
                .server
                .clone()
                .zip(session.kept.username.clone()),
        )
    });
    if let Some((server, username)) = forgotten {
        secrets::delete(&secrets::session_key(&server, &username));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// One test at a time holds the session, which is the app's only one.
    pub static ALONE: Mutex<()> = Mutex::new(());

    /// A session as a first start has it, the game's secrets in memory.
    pub fn fresh() -> MutexGuard<'static, ()> {
        let alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        secrets::in_memory();
        rustine_game::trust::in_memory();
        *SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(Session::default());
        alone
    }

    fn lea() -> UserInfo {
        serde_json::from_value(serde_json::json!({
            "username": "lea", "display_name": "Léa M.", "is_admin": false, "lang": "de"
        }))
        .unwrap()
    }

    #[test]
    fn a_session_is_kept_until_it_is_closed() {
        let _alone = fresh();
        assert_eq!(signed_in(), None);
        opened("rustine.example.org/", &lea(), "token");
        assert_eq!(
            signed_in(),
            Some(("https://rustine.example.org".into(), "token".into()))
        );
        let key = secrets::session_key("https://rustine.example.org", "lea");
        assert_eq!(secrets::get(&key).as_deref(), Some("token"));
        // The account's language is the app's from then on, and at its
        // next start (`SPEAKS`: but for a test's own words, which stay
        // French for the tests that run beside this one).
        with(|session| assert_eq!(session.kept.lang.as_deref(), Some("de")));
        assert_eq!(i18n::language(), Lang::Fr);

        closed();
        assert_eq!(signed_in(), None);
        assert_eq!(secrets::get(&key), None);
        // Where and who stay, for the next sign-in.
        with(|session| {
            assert_eq!(
                session.kept.server.as_deref(),
                Some("https://rustine.example.org")
            );
            assert_eq!(session.kept.username.as_deref(), Some("lea"));
        });
    }

    #[test]
    fn what_a_newer_app_wrote_is_kept() {
        let written = r#"{"server":"https://a.example.org","later":{"a":1}}"#;
        let kept: Kept = serde_json::from_str(written).unwrap();
        assert_eq!(kept.server.as_deref(), Some("https://a.example.org"));
        let again = serde_json::to_value(&kept).unwrap();
        assert_eq!(again["later"]["a"], 1);
        assert_eq!(again.get("username"), None);
    }
}
