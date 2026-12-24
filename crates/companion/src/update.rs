//! The app's own updates. A release of the instance a build is for
//! carries the companion beside the game (`scripts/make-manifest.sh`),
//! and the app asks for it as the game does (`rustine_game::update`: the
//! manifest signed by a key the build was told, a strictly newer version,
//! the file served from where the releases are and checked against the
//! manifest). The file downloaded is handed to Android by Kotlin
//! (`Update.kt`), which installs it once the rider says yes, and only
//! over an app signed with the same key. A build told of no releases (a
//! trial's) asks nothing.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use rustine_game::update::{self, Offer};
use rustine_game::{folders, i18n};
use serde_json::{Value, json};
use tracing::{info, warn};

/// The app's file among a release's: phones', and the emulator's (no
/// release has it, a trial may).
const PLATFORM: &str = if cfg!(target_arch = "aarch64") {
    "companion-android-arm64"
} else {
    "companion-android-x86_64"
};
/// The name the download is kept under until Android has it: never one
/// from the manifest.
const FILE: &str = "rustine-companion.apk";

/// The newer app last heard of, and how much of it has come so far.
static OFFERED: Mutex<Option<Offer>> = Mutex::new(None);
static RECEIVED: AtomicU64 = AtomicU64::new(0);

fn offered() -> MutexGuard<'static, Option<Offer>> {
    OFFERED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where a download waits for Android: among what the app may lose.
fn updates() -> Option<PathBuf> {
    folders::cache().map(|dir| dir.join("updates"))
}

/// What the app shows of an offer: its version, what is new in a few
/// words, in the app's language, and how large its file is.
fn said(offer: &Offer) -> Value {
    json!({
        "version": offer.version.to_string(),
        "notes": offer.notes_in(i18n::language().code()),
        "size": offer.asset.as_ref().map_or(0, |asset| asset.size),
    })
}

/// Asks whether a newer app is out, at the app's start: what to show of
/// it, or nothing: none newer, a release without the app, a build told
/// of no releases, or nobody to ask (said in the log alone: the app is
/// used all the same).
pub fn check() -> Value {
    if !update::announced() {
        return Value::Null;
    }
    // What a past update left has done its job.
    if let Some(dir) = updates() {
        let _ = fs::remove_dir_all(dir);
    }
    let found = update::check_as(PLATFORM, update::current_version());
    let mut offered = offered();
    *offered = match found {
        Ok(offer) => offer.filter(|offer| offer.asset.is_some()),
        Err(why) => {
            warn!("update: not asked: {why}");
            None
        }
    };
    match offered.as_ref() {
        Some(offer) => {
            info!(version = %offer.version, "update: a newer app is out");
            said(offer)
        }
        None => Value::Null,
    }
}

/// Downloads the app offered, checked against what the release says of
/// it: where it is, for Android to install. Blocks until it is there;
/// [`received`] says how far it is meanwhile.
pub fn fetch() -> Result<Value, String> {
    let offer = offered().clone().ok_or("no update offered")?;
    let dir = updates().ok_or("nowhere to keep it")?;
    RECEIVED.store(0, Ordering::Relaxed);
    let file = update::fetch_as(&offer, &dir, FILE, |received| {
        RECEIVED.store(received, Ordering::Relaxed);
    })?;
    info!(version = %offer.version, "update: downloaded");
    Ok(json!({ "path": file }))
}

/// How many bytes of the download have come.
pub fn received() -> Value {
    json!({ "received": RECEIVED.load(Ordering::Relaxed) })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rustine_game::update::Asset;
    use rustine_net::version::Version;

    use super::*;

    #[test]
    fn an_offer_is_said_in_the_apps_language_and_nothing_is_asked_of_a_trial() {
        let _alone = crate::session::tests::fresh();
        let offer = Offer {
            version: Version::new(1, 2, 3),
            notes: "Du nouveau.".to_string(),
            notes_i18n: BTreeMap::from([("en".to_string(), "Something new.".to_string())]),
            news: BTreeMap::new(),
            asset: Some(Asset {
                url: "https://rustine.example.org/download/android/rustine-companion-1.2.3.apk"
                    .to_string(),
                size: 7_340_032,
                sha256: "ab".repeat(32),
            }),
            required: false,
        };
        // Tests read French.
        let shown = said(&offer);
        assert_eq!(shown["version"], "1.2.3");
        assert_eq!(shown["notes"], "Du nouveau.");
        assert_eq!(shown["size"], 7_340_032);
        // A build told of no releases, as a test's: nothing offered,
        // nothing to download.
        if !update::announced() {
            assert_eq!(check(), Value::Null);
            assert!(fetch().is_err());
        }
        assert_eq!(received()["received"], 0);
    }
}
