//! The game updating itself, at start.
//!
//! An official build knows where releases are announced
//! (`RUSTINE_UPDATE_URL`, set when it is built) and which keys sign those
//! announcements (`RUSTINE_UPDATE_KEYS`). At start it reads
//! `latest.json` and its minisign signature there. A newer version is
//! downloaded, checked against the size and SHA-256 the signed manifest
//! gives, and installed by running the installer silently, which starts
//! the game again.
//!
//! The signature is what makes this safe: the server the files come from
//! cannot make the game install anything the release key did not sign, and
//! an older release cannot be pushed back, since only a strictly newer
//! version is ever installed. A build without the URL or the keys (a
//! development build, a fork) never updates itself.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use directories::ProjectDirs;
use minisign_verify::{PublicKey, Signature};
use rustine_net::version::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::Args;
use crate::config::Config;
use crate::i18n::t;

/// Where releases are announced, e.g. `https://rustine.example.org/download`.
const UPDATE_URL: Option<&str> = option_env!("RUSTINE_UPDATE_URL");
/// The minisign public keys releases may be signed with, separated by
/// spaces: more than one so that a key can be replaced.
const UPDATE_KEYS: Option<&str> = option_env!("RUSTINE_UPDATE_KEYS");

const APP: &str = "rustine";
const CHANNEL: &str = "stable";
const MANIFEST: &str = "latest.json";
const MANIFEST_MAX_BYTES: u64 = 64 * 1024;
const INSTALLER_MAX_BYTES: u64 = 512 * 1024 * 1024;
/// An update that did not take is not tried again by itself for this long.
const RETRY_AFTER_S: i64 = 6 * 3600;

/// The asset of the manifest this build can install by itself.
const PLATFORM: &str = if cfg!(all(windows, target_arch = "x86_64")) {
    "windows-x86_64"
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    "linux-x86_64"
} else {
    "other"
};

#[derive(Debug, Deserialize)]
struct Manifest {
    app: String,
    channel: String,
    version: String,
    #[serde(default)]
    notes: String,
    /// The same in other languages, by their code; `notes` is what a game
    /// reads when its own is not there.
    #[serde(default)]
    notes_i18n: BTreeMap<String, String>,
    #[serde(default)]
    assets: BTreeMap<String, Asset>,
}

/// A file of a release.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Asset {
    pub url: String,
    pub size: u64,
    /// Lowercase hexadecimal.
    pub sha256: String,
}

/// A newer version than the one running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub version: Version,
    pub notes: String,
    /// The notes in other languages, by their code.
    pub notes_i18n: BTreeMap<String, String>,
    /// What to install it from, when the release has a file for this
    /// platform.
    pub asset: Option<Asset>,
}

impl Offer {
    /// What is new, in this language when the release says it in it.
    pub fn notes_in(&self, lang: &str) -> &str {
        self.notes_i18n
            .get(lang)
            .map_or(self.notes.as_str(), String::as_str)
            .trim()
    }
}

/// The update tried last, remembered in the configuration so that a
/// version that will not install is not downloaded at every start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attempt {
    pub version: String,
    /// Unix time.
    pub at: i64,
}

/// What a manifest offers a game of version `current`: nothing when it is
/// not newer. The manifest must be signed by one of `keys`, be Rustine's
/// stable channel, and its file for `platform` must be served from under
/// `base`.
fn read_manifest(
    manifest: &[u8],
    signature: &str,
    keys: &[&str],
    current: Version,
    platform: &str,
    base: &str,
) -> Result<Option<Offer>, String> {
    let signature = Signature::decode(signature).map_err(|e| format!("bad signature: {e}"))?;
    let signed = keys.iter().any(|key| {
        PublicKey::from_base64(key).is_ok_and(|key| key.verify(manifest, &signature, false).is_ok())
    });
    if !signed {
        return Err("the manifest is not signed by a release key".to_string());
    }
    let manifest: Manifest =
        serde_json::from_slice(manifest).map_err(|e| format!("bad manifest: {e}"))?;
    if manifest.app != APP || manifest.channel != CHANNEL {
        return Err(format!(
            "the manifest is for {} ({})",
            manifest.app, manifest.channel
        ));
    }
    let version = Version::parse(&manifest.version)
        .ok_or_else(|| format!("bad version in the manifest: {}", manifest.version))?;
    if version <= current {
        return Ok(None);
    }
    let asset = manifest.assets.get(platform).cloned();
    if let Some(asset) = &asset {
        let base = base.trim_end_matches('/');
        let hex = asset.sha256.len() == 64
            && asset
                .sha256
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if !asset.url.starts_with(&format!("{base}/"))
            || asset.url.contains("..")
            || !hex
            || asset.size == 0
            || asset.size > INSTALLER_MAX_BYTES
        {
            return Err("the manifest names a file this build will not fetch".to_string());
        }
    }
    Ok(Some(Offer {
        version,
        notes: manifest.notes,
        notes_i18n: manifest.notes_i18n,
        asset,
    }))
}

/// Whether an offered version is installed without asking: not when it was
/// tried recently and the game is still the old one.
fn install_unasked(offer: &Offer, attempt: Option<&Attempt>, now: i64) -> bool {
    match attempt {
        Some(attempt) if attempt.version == offer.version.to_string() => {
            now - attempt.at >= RETRY_AFTER_S
        }
        _ => true,
    }
}

fn agent(base: &str, body: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        // Releases travel over HTTPS; plain HTTP only when the build was
        // pointed at it, which tests do.
        .https_only(base.starts_with("https://"))
        .timeout_global(None)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(body))
        .build()
        .into()
}

fn get_small(agent: &ureq::Agent, url: &str, max: u64) -> Result<Vec<u8>, String> {
    let mut resp = agent.get(url).call().map_err(|e| e.to_string())?;
    if resp.status().as_u16() != 200 {
        return Err(format!("{url}: HTTP {}", resp.status().as_u16()));
    }
    resp.body_mut()
        .with_config()
        .limit(max)
        .read_to_vec()
        .map_err(|e| e.to_string())
}

/// Asks `base` whether there is a newer release.
fn check(base: &str, keys: &[&str], current: Version) -> Result<Option<Offer>, String> {
    let base = base.trim_end_matches('/');
    let agent = agent(base, Duration::from_secs(30));
    let manifest = get_small(&agent, &format!("{base}/{MANIFEST}"), MANIFEST_MAX_BYTES)?;
    let signature = get_small(&agent, &format!("{base}/{MANIFEST}.minisig"), 4096)?;
    let signature = String::from_utf8(signature).map_err(|_| "bad signature".to_string())?;
    read_manifest(&manifest, &signature, keys, current, PLATFORM, base)
}

/// Downloads an asset into `dir` and returns the file, once its size and
/// SHA-256 are the manifest's; nothing is left behind otherwise. `progress`
/// gets the bytes received so far.
fn download(
    base: &str,
    asset: &Asset,
    version: Version,
    dir: &Path,
    progress: impl Fn(u64),
) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // The name comes from the version, never from the URL.
    let file = dir.join(format!("rustine-setup-{version}.exe"));
    let partial = dir.join(format!("rustine-setup-{version}.part"));
    let fetched = fetch(base, asset, &partial, progress)
        .and_then(|()| fs::rename(&partial, &file).map_err(|e| e.to_string()));
    if fetched.is_err() {
        let _ = fs::remove_file(&partial);
    }
    fetched.map(|()| file)
}

fn fetch(base: &str, asset: &Asset, to: &Path, progress: impl Fn(u64)) -> Result<(), String> {
    let agent = agent(base, Duration::from_secs(3600));
    let mut resp = agent.get(&asset.url).call().map_err(|e| e.to_string())?;
    if resp.status().as_u16() != 200 {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let mut body = resp
        .body_mut()
        .with_config()
        // One byte more than announced shows as a wrong size.
        .limit(asset.size + 1)
        .reader();
    let mut out = File::create(to).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut received = 0u64;
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let n = body.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        received += n as u64;
        if received > asset.size {
            break;
        }
        hash.update(&buffer[..n]);
        out.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        progress(received);
    }
    out.sync_all().map_err(|e| e.to_string())?;
    let sha256: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if received != asset.size || sha256 != asset.sha256 {
        return Err("the downloaded file is not the one the release announces".to_string());
    }
    Ok(())
}

/// Where downloaded installers wait: next to the logs.
fn updates_dir() -> Option<PathBuf> {
    ProjectDirs::from("", "", "Rustine").map(|dirs| dirs.data_local_dir().join("updates"))
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Runs the installer silently; it waits for this game to close, replaces
/// it and starts it again.
#[cfg(windows)]
fn start_installer(installer: &Path) -> Result<(), String> {
    std::process::Command::new(installer)
        .args(["/S", "/UPDATE"])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn start_installer(_installer: &Path) -> Result<(), String> {
    Err("this platform has no installer".to_string())
}

/// Where the update is, for the menus.
#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    /// Nothing to show: no update, not asked yet, or not this build's
    /// business.
    Idle,
    /// A newer version exists, but this build cannot install it by itself.
    Available(Offer),
    Downloading {
        offer: Offer,
        received: u64,
    },
    /// The installer is running; the game is about to close.
    Installing(Offer),
    /// It did not work, or did not take last time: the player chooses.
    Failed {
        offer: Offer,
        reason: String,
    },
}

enum Event {
    Checked(Result<Option<Offer>, String>),
    Progress(u64),
    Downloaded(Result<PathBuf, String>),
}

#[derive(Resource)]
pub struct Updater {
    pub stage: Stage,
    events: Option<Mutex<mpsc::Receiver<Event>>>,
    base: Option<&'static str>,
}

impl Updater {
    /// Whether the update has the screen: the menus wait.
    pub fn busy(&self) -> bool {
        matches!(
            self.stage,
            Stage::Downloading { .. } | Stage::Installing(_) | Stage::Failed { .. }
        )
    }

    /// Carries on without the update.
    pub fn dismiss(&mut self) {
        self.stage = Stage::Idle;
        self.events = None;
    }

    /// Downloads and installs the offered version.
    pub fn install(&mut self, offer: Offer, config: &mut Config) {
        let (Some(base), Some(asset), Some(dir)) = (self.base, offer.asset.clone(), updates_dir())
        else {
            self.stage = Stage::Available(offer);
            return;
        };
        config.update_attempt = Some(Attempt {
            version: offer.version.to_string(),
            at: now(),
        });
        let _ = config.save();
        let (tx, rx) = mpsc::channel();
        let version = offer.version;
        std::thread::spawn(move || {
            let progress = tx.clone();
            let done = download(base, &asset, version, &dir, move |received| {
                let _ = progress.send(Event::Progress(received));
            });
            let _ = tx.send(Event::Downloaded(done));
        });
        self.events = Some(Mutex::new(rx));
        self.stage = Stage::Downloading { offer, received: 0 };
    }
}

pub struct UpdatePlugin;

impl Plugin for UpdatePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Updater {
            stage: Stage::Idle,
            events: None,
            base: UPDATE_URL,
        })
        .add_systems(Startup, start)
        .add_systems(Update, follow);
    }
}

fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0))
}

fn start(args: Res<Args>, mut config: ResMut<Config>, mut updater: ResMut<Updater>) {
    #[cfg(debug_assertions)]
    if args.preview.as_deref() == Some("update") {
        // To look at the update screen without a release to install.
        let asset = Asset {
            url: String::new(),
            size: 13_000_000,
            sha256: String::new(),
        };
        let mut version = current_version();
        version.minor += 1;
        updater.stage = Stage::Downloading {
            offer: Offer {
                version,
                notes: t("update.preview_notes").to_string(),
                notes_i18n: BTreeMap::new(),
                asset: Some(asset),
            },
            received: 5_200_000,
        };
        return;
    }
    // An attempt at a version this build has reached, or passed, is over.
    let current = current_version();
    let reached = config
        .update_attempt
        .as_ref()
        .and_then(|attempt| Version::parse(&attempt.version))
        .is_some_and(|version| version <= current);
    if reached {
        config.update_attempt = None;
        let _ = config.save();
    }
    let (Some(base), Some(keys)) = (UPDATE_URL, UPDATE_KEYS) else {
        return;
    };
    if args.no_update || args.demo || args.screenshot.is_some() {
        return;
    }
    // Installers of past updates have done their job.
    if let Some(dir) = updates_dir() {
        let _ = fs::remove_dir_all(dir);
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let keys: Vec<&str> = keys.split_whitespace().collect();
        let _ = tx.send(Event::Checked(check(base, &keys, current)));
    });
    updater.events = Some(Mutex::new(rx));
}

fn follow(
    mut updater: ResMut<Updater>,
    mut config: ResMut<Config>,
    mut exit: MessageWriter<AppExit>,
) {
    let events: Vec<Event> = match &updater.events {
        Some(rx) => rx
            .lock()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default(),
        None => return,
    };
    for event in events {
        match event {
            Event::Checked(Ok(None)) => updater.events = None,
            Event::Checked(Err(e)) => {
                // Not the player's problem: the game works without it.
                warn!("update check: {e}");
                updater.events = None;
            }
            Event::Checked(Ok(Some(offer))) => {
                info!("version {} is available", offer.version);
                updater.events = None;
                if offer.asset.is_none() || !cfg!(windows) {
                    updater.stage = Stage::Available(offer);
                } else if install_unasked(&offer, config.update_attempt.as_ref(), now()) {
                    updater.install(offer, &mut config);
                } else {
                    updater.stage = Stage::Failed {
                        offer,
                        reason: t("update.last_try_failed").to_string(),
                    };
                }
            }
            Event::Progress(bytes) => {
                if let Stage::Downloading { received, .. } = &mut updater.stage {
                    *received = bytes;
                }
            }
            Event::Downloaded(done) => {
                updater.events = None;
                let Stage::Downloading { offer, .. } = updater.stage.clone() else {
                    continue;
                };
                match done.and_then(|installer| start_installer(&installer)) {
                    Ok(()) => {
                        info!("installing version {}", offer.version);
                        updater.stage = Stage::Installing(offer);
                        exit.write(AppExit::Success);
                    }
                    Err(reason) => {
                        warn!("update to {}: {reason}", offer.version);
                        updater.stage = Stage::Failed {
                            offer,
                            reason: t("update.download_failed").to_string(),
                        };
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    use super::*;

    const MANIFEST_JSON: &[u8] = include_bytes!("testdata/latest.json");
    const SIGNATURE: &str = include_str!("testdata/latest.json.minisig");
    /// The key the fixture is signed with (its secret half no longer
    /// exists), and another one.
    const KEY: &str = "RWQXYG3TASE48L5aYVuCRH9gvB9xJgyKRztBsFli23GiASyGHV3qjeEN";
    const OTHER_KEY: &str = "RWQX8342i9fdFR3961nWJqJ6/gplA8S0fzAc0a9CxJ8h06WdTPl9P7q8";
    const BASE: &str = "https://rustine.example.org/download";

    fn read(
        manifest: &[u8],
        keys: &[&str],
        current: Version,
        platform: &str,
    ) -> Result<Option<Offer>, String> {
        read_manifest(manifest, SIGNATURE, keys, current, platform, BASE)
    }

    #[test]
    fn a_signed_newer_release_is_offered() {
        let offer = read(
            MANIFEST_JSON,
            &[KEY],
            Version::new(0, 3, 0),
            "windows-x86_64",
        )
        .unwrap()
        .unwrap();
        assert_eq!(offer.version, Version::new(0, 4, 0));
        assert_eq!(offer.notes, "Le jeu se met à jour tout seul.");
        // A release that speaks one language only is read in it.
        assert_eq!(offer.notes_in("de"), "Le jeu se met à jour tout seul.");
        let mut spoken = offer.clone();
        spoken.notes_i18n.insert(
            "de".to_string(),
            " Das Spiel aktualisiert sich selbst. ".to_string(),
        );
        assert_eq!(spoken.notes_in("de"), "Das Spiel aktualisiert sich selbst.");
        assert_eq!(spoken.notes_in("en"), "Le jeu se met à jour tout seul.");
        let asset = offer.asset.unwrap();
        assert_eq!(asset.size, 13_067_535);
        assert!(asset.url.ends_with("/windows/rustine-setup-0.4.0.exe"));
        // Any of the build's keys will do: that is how a key is replaced.
        assert!(
            read(
                MANIFEST_JSON,
                &[OTHER_KEY, KEY],
                Version::new(0, 3, 0),
                "windows-x86_64"
            )
            .unwrap()
            .is_some()
        );
        // A platform the release has no file for still learns about it.
        let offer = read(MANIFEST_JSON, &[KEY], Version::new(0, 3, 0), "linux-x86_64")
            .unwrap()
            .unwrap();
        assert_eq!(offer.asset, None);
    }

    #[test]
    fn the_same_or_an_older_release_is_not() {
        // A replayed manifest cannot take the game back.
        for current in [
            Version::new(0, 4, 0),
            Version::new(0, 4, 1),
            Version::new(1, 0, 0),
        ] {
            assert_eq!(
                read(MANIFEST_JSON, &[KEY], current, "windows-x86_64"),
                Ok(None)
            );
        }
    }

    #[test]
    fn an_unsigned_or_altered_manifest_is_refused() {
        let current = Version::new(0, 3, 0);
        assert!(read(MANIFEST_JSON, &[OTHER_KEY], current, "windows-x86_64").is_err());
        assert!(read(MANIFEST_JSON, &[], current, "windows-x86_64").is_err());
        // One character changed: another installer, a higher version.
        let text = String::from_utf8(MANIFEST_JSON.to_vec()).unwrap();
        for altered in [
            text.replace("rustine-setup-0.4.0.exe", "rustine-setup-0.4.1.exe"),
            text.replace("\"0.4.0\"", "\"9.0.0\""),
            text.replace("4b2a7c1e", "5b2a7c1e"),
        ] {
            assert_ne!(altered, text);
            assert!(read(altered.as_bytes(), &[KEY], current, "windows-x86_64").is_err());
        }
        assert!(
            read_manifest(
                MANIFEST_JSON,
                "not a signature",
                &[KEY],
                current,
                "windows-x86_64",
                BASE
            )
            .is_err()
        );
    }

    #[test]
    fn a_file_from_elsewhere_is_refused() {
        // Even signed, the file must come from where the build looks.
        let offer = read_manifest(
            MANIFEST_JSON,
            SIGNATURE,
            &[KEY],
            Version::new(0, 3, 0),
            "windows-x86_64",
            "https://elsewhere.example.net/download",
        );
        assert!(offer.is_err());
    }

    #[test]
    fn a_stuck_update_is_not_retried_at_every_start() {
        let offer = Offer {
            version: Version::new(0, 4, 0),
            notes: String::new(),
            notes_i18n: BTreeMap::new(),
            asset: None,
        };
        let attempt = |version: &str, at: i64| Attempt {
            version: version.to_string(),
            at,
        };
        assert!(install_unasked(&offer, None, 1_000_000));
        assert!(install_unasked(
            &offer,
            Some(&attempt("0.3.9", 999_990)),
            1_000_000
        ));
        assert!(!install_unasked(
            &offer,
            Some(&attempt("0.4.0", 999_990)),
            1_000_000
        ));
        assert!(install_unasked(
            &offer,
            Some(&attempt("0.4.0", 1_000_000 - RETRY_AFTER_S)),
            1_000_000
        ));
    }

    /// Serves `body` once over HTTP on a local port.
    fn serve_once(body: &'static [u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 2 {
                line.clear();
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        });
        base
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rustine-update-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_download_is_kept_only_when_it_is_the_announced_file() {
        const BODY: &[u8] = b"MZ: not really an installer, but bytes all the same";
        let version = Version::new(0, 4, 0);
        let asset = |base: &str, size: u64, sha256: String| Asset {
            url: format!("{base}/setup.exe"),
            size,
            sha256,
        };

        let dir = temp_dir("good");
        let base = serve_once(BODY);
        let seen = Mutex::new(0u64);
        let file = download(
            &base,
            &asset(&base, BODY.len() as u64, sha256_hex(BODY)),
            version,
            &dir,
            |received| *seen.lock().unwrap() = received,
        )
        .unwrap();
        assert_eq!(file.file_name().unwrap(), "rustine-setup-0.4.0.exe");
        assert_eq!(fs::read(&file).unwrap(), BODY);
        assert_eq!(*seen.lock().unwrap(), BODY.len() as u64);
        fs::remove_dir_all(&dir).unwrap();

        // Another content, a longer file, a shorter one: nothing is kept.
        let wrong = [
            (BODY.len() as u64, sha256_hex(b"something else")),
            (BODY.len() as u64 - 1, sha256_hex(&BODY[..BODY.len() - 1])),
            (BODY.len() as u64 + 1, sha256_hex(BODY)),
        ];
        for (n, (size, sha256)) in wrong.into_iter().enumerate() {
            let dir = temp_dir(&format!("bad{n}"));
            let base = serve_once(BODY);
            let result = download(&base, &asset(&base, size, sha256), version, &dir, |_| {});
            assert!(result.is_err(), "case {n}");
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "case {n}");
            fs::remove_dir_all(&dir).unwrap();
        }
    }
}
