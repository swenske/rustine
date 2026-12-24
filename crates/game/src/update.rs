//! The game updating itself.
//!
//! An official build knows where releases are announced
//! (`RUSTINE_UPDATE_URL`, set when it is built) and which keys sign those
//! announcements (`RUSTINE_UPDATE_KEYS`). At start it reads
//! `latest.json` and its minisign signature there, and says so when a
//! newer version exists. Nothing is installed before the player asks:
//! the version is then downloaded, checked against the size and SHA-256
//! the signed manifest gives, and installed by running the installer
//! silently while the game stays open and shows how far both are. The
//! player starts the new game when it is there.
//!
//! The installer cannot write over a game that runs: it moves the running
//! executable aside (`rustine.old.exe`, which Windows allows) and puts
//! the new one in its place. The next game removes what was moved aside.
//!
//! An update can be one the game does not go on without: when the release
//! says so (`min_version` in the manifest), or when the server the player
//! chose asks for a newer game than this one.
//!
//! The signature is what makes this safe: the server the files come from
//! cannot make the game install anything the release key did not sign, and
//! an older release cannot be pushed back, since only a strictly newer
//! version is ever installed. A build without the URL or the keys (a
//! development build, a fork) never updates itself.
//!
//! What the game shell does: start it, follow it every frame, and show its
//! stage (`crates/godot`'s menus, `menus/update.rs` here for their words).

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use minisign_verify::{PublicKey, Signature};
use rustine_net::version::{Version, for_administrators};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tracing::{info, warn};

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
/// What the installer writes how far it is in, next to itself: a number
/// from 0 to 100. Only Windows has an installer to follow; the tests
/// follow a stand-in on the others.
#[cfg_attr(not(windows), allow(dead_code))]
const MARKS: &str = "install.progress";
/// The name the installer gives the executable of a game that runs, to
/// put the new one in its place.
const MOVED_ASIDE: &str = "rustine.old.exe";
/// What else the installer may have moved aside because the game that
/// ran was using it: the library of the game's Rust, NVIDIA's of a game
/// up to 0.26 built with DLSS.
const LIBRARIES_ASIDE: [&str; 3] = [
    "rustine_godot.dll.old",
    "nvngx_dlss.dll.old",
    "nvngx_dlssd.dll.old",
];
/// An installer that says nothing for this long is given up.
#[cfg_attr(not(windows), allow(dead_code))]
const INSTALL_MAX: Duration = Duration::from_secs(180);

/// The asset of the manifest this build can install by itself.
const PLATFORM: &str = if cfg!(all(windows, target_arch = "x86_64")) {
    "windows-x86_64"
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    "linux-x86_64"
} else if cfg!(all(target_os = "android", target_arch = "aarch64")) {
    "android-arm64"
} else if cfg!(all(target_os = "android", target_arch = "x86_64")) {
    // The emulator's: no release has it, a trial may.
    "android-x86_64"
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
    /// What is new at more length, by language: a line a thing, its
    /// emoji first (`release-notes/mail/`, what the server's weekly mail
    /// says too). A release made before 0.81 says none.
    #[serde(default)]
    news: BTreeMap<String, String>,
    /// Games older than this version do not go on without updating.
    #[serde(default)]
    min_version: Option<String>,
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
    /// What is new at more length, by language: a line a thing, its
    /// emoji first; nothing from a release that does not say.
    pub news: BTreeMap<String, String>,
    /// What to install it from, when the release has a file for this
    /// platform.
    pub asset: Option<Asset>,
    /// The release says games as old as this one do not go on without it.
    pub required: bool,
}

impl Offer {
    /// What is new, in this language when the release says it in it.
    pub fn notes_in(&self, lang: &str) -> &str {
        self.notes_i18n
            .get(lang)
            .map_or(self.notes.as_str(), String::as_str)
            .trim()
    }

    /// What is new, a line a thing, in this language when the release
    /// says it in it (French without it): what it says at length, each
    /// line with its emoji, else its short notes, line by line. Never what
    /// is for the administrators of a server alone (a line that starts
    /// with 🛠️, `rustine_net::version::for_administrators`), which a
    /// manifest of 0.90 and before carried.
    pub fn news_in(&self, lang: &str) -> Vec<NewsLine> {
        let said = |lang: &str| {
            self.news
                .get(lang)
                .map(|news| news.trim())
                .filter(|news| !news.is_empty())
        };
        said(lang)
            .or_else(|| said("fr"))
            .unwrap_or_else(|| self.notes_in(lang))
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !for_administrators(line))
            .map(NewsLine::of)
            .collect()
    }
}

/// The mark that asks for an emoji's colour picture, after it.
const COLOUR_PICTURE: char = '\u{fe0f}';

/// A thing a release brings: its emoji, when its line starts with one,
/// and what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewsLine {
    pub emoji: Option<String>,
    pub words: String,
}

impl NewsLine {
    /// A line of the notes: a first word without a letter nor a figure
    /// is its emoji. What asks a reader for an emoji's colour picture
    /// (U+FE0F after it, as the mail has it) is left out: the game's
    /// fonts draw the one picture they have, and where the font that has
    /// an emoji knows nothing of that mark, it was drawn after it as a
    /// little box.
    fn of(line: &str) -> Self {
        let line = line.replace(COLOUR_PICTURE, "");
        let line = line.as_str();
        match line.split_once(char::is_whitespace) {
            Some((first, rest))
                if !first.chars().any(char::is_alphanumeric)
                    && first.chars().count() <= 8
                    && !rest.trim().is_empty() =>
            {
                Self {
                    emoji: Some(first.to_string()),
                    words: rest.trim().to_string(),
                }
            }
            _ => Self {
                emoji: None,
                words: line.to_string(),
            },
        }
    }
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
    offer_of(manifest, current, platform, base)
}

/// What a manifest whose signature was checked offers a game of version
/// `current`.
fn offer_of(
    manifest: Manifest,
    current: Version,
    platform: &str,
    base: &str,
) -> Result<Option<Offer>, String> {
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
    // A limit this build cannot read is no limit.
    let required = manifest
        .min_version
        .as_deref()
        .and_then(Version::parse)
        .is_some_and(|needed| current < needed);
    Ok(Some(Offer {
        version,
        notes: manifest.notes,
        notes_i18n: manifest.notes_i18n,
        news: manifest.news,
        asset,
        required,
    }))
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

/// Asks `base` whether there is a newer release, and what it has for
/// `platform`.
fn check_for(
    base: &str,
    keys: &[&str],
    current: Version,
    platform: &str,
) -> Result<Option<Offer>, String> {
    let base = base.trim_end_matches('/');
    let agent = agent(base, Duration::from_secs(30));
    let manifest = get_small(&agent, &format!("{base}/{MANIFEST}"), MANIFEST_MAX_BYTES)?;
    let signature = get_small(&agent, &format!("{base}/{MANIFEST}.minisig"), 4096)?;
    let signature = String::from_utf8(signature).map_err(|_| "bad signature".to_string())?;
    read_manifest(&manifest, &signature, keys, current, platform, base)
}

/// Whether this build was told where its releases are announced, and the
/// keys that sign them: without them it never updates itself.
pub fn announced() -> bool {
    UPDATE_URL.is_some() && UPDATE_KEYS.is_some()
}

/// For another program of a release than the game (the companion, a
/// phone's app, `crates/companion`): whether the releases this build was
/// told of have a version newer than `current`, and its file named
/// `platform` among the manifest's, asked now on the caller's thread, and
/// checked as the game's own (signed by a key of this build, the file
/// served from where the releases are). Nothing where this build was
/// told of no releases.
pub fn check_as(platform: &str, current: Version) -> Result<Option<Offer>, String> {
    let (Some(base), Some(keys)) = (UPDATE_URL, UPDATE_KEYS) else {
        return Ok(None);
    };
    let keys: Vec<&str> = keys.split_whitespace().collect();
    check_for(base, &keys, current, platform)
}

/// Downloads the file of such an offer into `dir`, as `name` (never a
/// name from the manifest), and returns it once its size and SHA-256 are
/// the manifest's; nothing is left behind otherwise. `progress` gets the
/// bytes received so far.
pub fn fetch_as(
    offer: &Offer,
    dir: &Path,
    name: &str,
    progress: impl Fn(u64),
) -> Result<PathBuf, String> {
    let (Some(base), Some(asset)) = (UPDATE_URL, &offer.asset) else {
        return Err("nothing to download".to_string());
    };
    download_to(base.trim_end_matches('/'), asset, &dir.join(name), progress)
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
    // The name comes from the version, never from the URL.
    download_to(base, asset, &downloaded(dir, version), progress)
}

/// Downloads an asset to `file`, its folder made where it is not: there
/// once it is the one announced, and nothing left behind otherwise.
fn download_to(
    base: &str,
    asset: &Asset,
    file: &Path,
    progress: impl Fn(u64),
) -> Result<PathBuf, String> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let partial = file.with_extension("part");
    let fetched = fetch(base, asset, &partial, progress)
        .and_then(|()| fs::rename(&partial, file).map_err(|e| e.to_string()));
    if fetched.is_err() {
        let _ = fs::remove_file(&partial);
    }
    fetched.map(|()| file.to_path_buf())
}

/// Where the version downloaded is kept until it is installed: an
/// installer on Windows, the game's package on Android.
fn downloaded(dir: &Path, version: Version) -> PathBuf {
    if cfg!(target_os = "android") {
        dir.join(format!("rustine-{version}.apk"))
    } else {
        dir.join(format!("rustine-setup-{version}.exe"))
    }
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
    crate::folders::data().map(|dir| dir.join("updates"))
}

/// How far an installer says it is: what it last wrote in its marks.
#[cfg_attr(not(windows), allow(dead_code))]
fn mark(marks: &Path) -> Option<u8> {
    let text = fs::read_to_string(marks).ok()?;
    text.trim()
        .parse::<u8>()
        .ok()
        .map(|percent| percent.min(100))
}

/// Follows an installer to its end: `progress` gets what it writes in
/// `marks` as it goes. An installer that fails, or never ends, is an
/// error.
#[cfg_attr(not(windows), allow(dead_code))]
fn watch(mut installer: Child, marks: &Path, progress: impl Fn(u8)) -> Result<(), String> {
    let started = Instant::now();
    let mut last = None;
    loop {
        let now = mark(marks);
        if now.is_some() && now != last {
            last = now;
            progress(now.unwrap_or(0));
        }
        match installer.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("the installer ended with {status}")),
            Ok(None) => {}
            Err(e) => return Err(e.to_string()),
        }
        if started.elapsed() > INSTALL_MAX {
            let _ = installer.kill();
            return Err("the installer did not end".to_string());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Runs the installer silently over the running game (`/STAY`: it moves
/// the game's executable aside rather than wait for the game to close,
/// says how far it is, and starts nothing when it is done).
#[cfg(windows)]
fn run_installer(installer: &Path, progress: impl Fn(u8)) -> Result<(), String> {
    let marks = installer.with_file_name(MARKS);
    let _ = fs::remove_file(&marks);
    let child = crate::instance::program(installer)
        .args(["/S", "/UPDATE", "/STAY"])
        .spawn()
        .map_err(|e| e.to_string())?;
    watch(child, &marks, progress)
}

/// Android installs it, once the game has handed it over
/// (`Updater::to_hand_over`) and the player says yes: nothing to run.
#[cfg(target_os = "android")]
fn run_installer(_installer: &Path, _progress: impl Fn(u8)) -> Result<(), String> {
    Ok(())
}

#[cfg(not(any(windows, target_os = "android")))]
fn run_installer(_installer: &Path, _progress: impl Fn(u8)) -> Result<(), String> {
    Err("this platform has no installer".to_string())
}

/// The game to start once an update is installed, for a game that runs
/// from `own`: itself when the installer replaced it (it then left the
/// old one aside), else the one in the place installers put it by
/// themselves, when there is one.
fn installed_game(own: &Path, usual: Option<PathBuf>) -> PathBuf {
    if own.with_file_name(MOVED_ASIDE).exists() {
        return own.to_path_buf();
    }
    usual
        .filter(|game| game.exists())
        .unwrap_or_else(|| own.to_path_buf())
}

/// Puts back the game an installer moved aside and left there, with
/// nothing in its place: one that was stopped half-way.
fn put_back(own: &Path) {
    let old = own.with_file_name(MOVED_ASIDE);
    if !own.exists() && old.exists() {
        let _ = fs::rename(old, own);
    }
}

/// Where the installer puts the game when nobody chose otherwise.
fn usual_place() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local).join("Programs/Rustine/rustine.exe"))
}

/// Removes the game an update moved aside, and the libraries it ran. It
/// may still be closing: a few tries, then the next start will do.
fn remove_moved_aside(own: &Path) {
    let mut old: Vec<PathBuf> = std::iter::once(MOVED_ASIDE)
        .chain(LIBRARIES_ASIDE)
        .map(|name| own.with_file_name(name))
        .filter(|file| file.exists())
        .collect();
    if old.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for _ in 0..20 {
            old.retain(|file| fs::remove_file(file).is_err() && file.exists());
            if old.is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

/// Where the update is, for the menus.
#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    /// Nothing to show: no update, not asked yet, or not this build's
    /// business.
    Idle,
    /// A newer version exists, and nothing is on the screen about it but
    /// a line in the menus: this build cannot install it by itself, or
    /// the player put it off.
    Available(Offer),
    /// A newer version exists: the player is asked.
    Offered(Offer),
    Downloading {
        offer: Offer,
        received: u64,
    },
    /// The installer is running, and is this far, 0 to 100.
    Installing {
        offer: Offer,
        percent: u8,
    },
    /// Installed: the game that runs is the old one until it is started
    /// again.
    Ready(Offer),
    /// It did not work: the player chooses.
    Failed {
        offer: Offer,
        reason: String,
    },
}

enum Event {
    Checked(Result<Option<Offer>, String>),
    Progress(u64),
    /// The file is here and is the announced one: the installer starts.
    Downloaded,
    Installing(u8),
    Installed,
    /// What did not work, in the player's words, and why for the log.
    Failed(&'static str, String),
}

pub struct Updater {
    pub stage: Stage,
    events: Option<Mutex<mpsc::Receiver<Event>>>,
    base: Option<&'static str>,
    /// The game that runs, as it was started.
    own: Option<PathBuf>,
    /// The version the server the player chose asks for, when it is newer
    /// than this game.
    needed_by_server: Option<Version>,
    /// Updates are installed and the game started again without asking:
    /// for machines nobody sits at, and for the test of all this.
    unattended: bool,
    /// This run asks for newer versions (not a demo, nor a capture).
    checks: bool,
    /// Android: the version downloaded is to be handed to the system,
    /// which installs it (`to_hand_over`).
    hand: bool,
    /// Android: the system said Rustine may not install apps yet.
    sources: bool,
}

impl Updater {
    /// Whether the update has the screen: the menus wait.
    pub fn busy(&self) -> bool {
        !matches!(self.stage, Stage::Idle | Stage::Available(_))
    }

    /// Whether the player may go on without the offered version: not when
    /// the release says games as old as this one stop here.
    pub fn may_wait(&self) -> bool {
        match &self.stage {
            Stage::Offered(offer) | Stage::Failed { offer, .. } | Stage::Ready(offer) => {
                !offer.required
            }
            _ => true,
        }
    }

    /// The version the chosen server asks for, when that is why the offer
    /// is on the screen.
    pub fn needed_by_server(&self) -> Option<Version> {
        self.needed_by_server
    }

    /// Whether this build can install an offer by itself (on Android,
    /// with the system, which asks the player).
    pub fn installs(&self, offer: &Offer) -> bool {
        (cfg!(windows) || cfg!(target_os = "android"))
            && self.base.is_some()
            && offer.asset.is_some()
    }

    /// Android: the version downloaded and checked, to hand to the
    /// system once (then again at the player's word, `hand_again`).
    pub fn to_hand_over(&mut self) -> Option<PathBuf> {
        let Stage::Ready(offer) = &self.stage else {
            return None;
        };
        if !std::mem::take(&mut self.hand) {
            return None;
        }
        self.sources = false;
        Some(downloaded(&updates_dir()?, offer.version))
    }

    /// Android: the player asks again for the version downloaded.
    pub fn hand_again(&mut self) {
        self.hand = matches!(self.stage, Stage::Ready(_));
    }

    /// Android: the system says Rustine may not install apps yet (it
    /// showed the player where to allow it).
    pub fn asks_sources(&self) -> bool {
        self.sources
    }

    /// Android: the version downloaded was not handed over, because the
    /// system lets Rustine install no app yet (`sources`), or for `why`.
    pub fn not_handed(&mut self, sources: bool, why: &str) {
        if sources {
            info!("update: Rustine may not install apps yet");
            self.sources = true;
        } else {
            self.system_said(&format!("failed {why}"));
        }
    }

    /// Android: what the system said of the version handed to it. The
    /// player who said no can ask again; a game signed with another key
    /// (a trial's) is never installed over.
    pub fn system_said(&mut self, said: &str) {
        let Stage::Ready(offer) = self.stage.clone() else {
            return;
        };
        let reason = match said {
            "aborted" | "done" => return,
            "conflict" => "update.conflict",
            _ => "update.install_failed",
        };
        warn!(
            "update: the system did not install version {}: {said}",
            offer.version
        );
        self.stage = Stage::Failed {
            offer,
            reason: t(reason).to_string(),
        };
    }

    /// Puts the offer off: the menus keep a line about it. On Android, a
    /// version downloaded too, which the system has not installed: the
    /// line offers it again.
    pub fn later(&mut self) {
        if let Stage::Offered(offer) | Stage::Failed { offer, .. } = &self.stage {
            self.stage = Stage::Available(offer.clone());
            self.events = None;
        } else if let Stage::Ready(offer) = &self.stage
            && cfg!(target_os = "android")
        {
            self.hand = false;
            self.stage = Stage::Available(offer.clone());
            self.events = None;
        }
    }

    /// Brings back an offer that was put off.
    pub fn offer_again(&mut self) {
        if let Stage::Available(offer) = &self.stage
            && self.installs(offer)
        {
            self.stage = Stage::Offered(offer.clone());
        }
    }

    /// The server the player chose asks for a newer game: the offer that
    /// was put off, if it is new enough, comes back.
    pub fn require(&mut self, needed: Version) {
        self.needed_by_server = Some(needed);
        if matches!(&self.stage, Stage::Available(offer) if offer.version >= needed) {
            self.offer_again();
        }
    }

    /// Downloads and installs the offered version.
    pub fn install(&mut self, offer: Offer) {
        let (Some(base), Some(asset), Some(dir)) = (self.base, offer.asset.clone(), updates_dir())
        else {
            self.stage = Stage::Available(offer);
            return;
        };
        let (tx, rx) = mpsc::channel();
        let version = offer.version;
        info!("downloading version {version}");
        let own = self.own.clone();
        std::thread::spawn(move || {
            let progress = tx.clone();
            let downloaded = download(base, &asset, version, &dir, move |received| {
                let _ = progress.send(Event::Progress(received));
            });
            let installer = match downloaded {
                Ok(installer) => installer,
                Err(why) => {
                    let _ = tx.send(Event::Failed("update.download_failed", why));
                    return;
                }
            };
            let _ = tx.send(Event::Downloaded);
            let marks = tx.clone();
            let installed = run_installer(&installer, move |percent| {
                let _ = marks.send(Event::Installing(percent));
            });
            if let (Err(_), Some(own)) = (&installed, &own) {
                put_back(own);
            }
            let _ = tx.send(match installed {
                Ok(()) => Event::Installed,
                Err(why) => Event::Failed("update.install_failed", why),
            });
        });
        self.events = Some(Mutex::new(rx));
        self.stage = Stage::Downloading { offer, received: 0 };
    }

    /// Starts the game that was just installed, with what this one was
    /// started with: `same_rider`, as the account this one's player went
    /// on as (`instance::taking_over`). The caller then closes this one.
    pub fn restart(&mut self, same_rider: bool) -> bool {
        let Stage::Ready(offer) = self.stage.clone() else {
            return false;
        };
        let started = self
            .own
            .as_deref()
            .ok_or_else(|| "this game does not know where it is".to_string())
            .and_then(|own| {
                let game = installed_game(own, usual_place());
                info!("starting {}", game.display());
                // It takes this one's place as this one ends.
                crate::instance::taking_over(&mut crate::instance::program(game), same_rider)
                    .args(std::env::args_os().skip(1))
                    .spawn()
                    .map_err(|e| e.to_string())
            });
        match started {
            Ok(_) => true,
            Err(why) => {
                warn!("the updated game did not start: {why}");
                self.stage = Stage::Failed {
                    offer,
                    reason: t("update.restart_failed").to_string(),
                };
                false
            }
        }
    }
}

impl Updater {
    /// An updater for the game that runs: nothing checked yet.
    pub fn new() -> Self {
        Self {
            stage: Stage::Idle,
            events: None,
            base: UPDATE_URL,
            own: std::env::current_exe().ok(),
            needed_by_server: None,
            unattended: false,
            checks: false,
            hand: false,
            sources: false,
        }
    }

    /// At start: tidies what a past update left, and asks for a newer
    /// version on a thread of its own, if this build has where to ask and
    /// the run is to `check` (not a demo, nor a capture, nor told not to).
    /// `unattended`: installed and started again without asking.
    pub fn start(&mut self, check: bool, unattended: bool) {
        // The game an update moved aside to take its place has closed, or
        // is about to.
        if let Some(own) = &self.own {
            remove_moved_aside(own);
        }
        let (Some(base), Some(keys)) = (UPDATE_URL, UPDATE_KEYS) else {
            return;
        };
        if !check {
            return;
        }
        self.unattended = unattended;
        self.checks = true;
        // Installers of past updates have done their job.
        if let Some(dir) = updates_dir() {
            let _ = fs::remove_dir_all(dir);
        }
        self.ask(base, keys);
    }

    /// Asks again for a newer version, as at the start, where none is
    /// known yet: the game may wait in the notification area for days.
    pub fn check_again(&mut self) {
        let (Some(base), Some(keys)) = (UPDATE_URL, UPDATE_KEYS) else {
            return;
        };
        if self.checks && matches!(self.stage, Stage::Idle) && self.events.is_none() {
            self.ask(base, keys);
        }
    }

    /// Asks for a newer version, on a thread of its own.
    fn ask(&mut self, base: &'static str, keys: &'static str) {
        let current = current_version();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let keys: Vec<&str> = keys.split_whitespace().collect();
            let _ = tx.send(Event::Checked(check_for(base, &keys, current, PLATFORM)));
        });
        self.events = Some(Mutex::new(rx));
    }

    /// Takes in what the threads said: whether the game is to close now,
    /// an unattended update having started the new one.
    pub fn follow(&mut self) -> bool {
        let events: Vec<Event> = match &self.events {
            Some(rx) => rx
                .lock()
                .map(|rx| rx.try_iter().collect())
                .unwrap_or_default(),
            None => return false,
        };
        let mut close = false;
        for event in events {
            match event {
                Event::Checked(Ok(None)) => self.events = None,
                Event::Checked(Err(e)) => {
                    // Not the player's problem: the game works without it.
                    warn!("update check: {e}");
                    self.events = None;
                }
                Event::Checked(Ok(Some(offer))) => {
                    info!("version {} is available", offer.version);
                    self.events = None;
                    if !self.installs(&offer) {
                        self.stage = Stage::Available(offer);
                    } else if self.unattended {
                        self.install(offer);
                    } else {
                        // The player is asked: nothing happens behind their back.
                        self.stage = Stage::Offered(offer);
                    }
                }
                Event::Progress(bytes) => {
                    if let Stage::Downloading { received, .. } = &mut self.stage {
                        *received = bytes;
                    }
                }
                Event::Downloaded => {
                    if let Stage::Downloading { offer, .. } = self.stage.clone() {
                        info!("installing version {}", offer.version);
                        self.stage = Stage::Installing { offer, percent: 0 };
                    }
                }
                Event::Installing(now) => {
                    if let Stage::Installing { percent, .. } = &mut self.stage {
                        *percent = now;
                    }
                }
                Event::Installed => {
                    self.events = None;
                    if let Stage::Installing { offer, .. } = self.stage.clone() {
                        info!(
                            "version {} is {}",
                            offer.version,
                            if cfg!(target_os = "android") {
                                "downloaded, for the system to install"
                            } else {
                                "installed"
                            }
                        );
                        self.stage = Stage::Ready(offer);
                        self.hand = cfg!(target_os = "android");
                        // Nobody there to say who rides: the account kept.
                        if self.unattended && self.restart(true) {
                            close = true;
                        }
                    }
                }
                Event::Failed(reason, why) => {
                    self.events = None;
                    let (Stage::Downloading { offer, .. } | Stage::Installing { offer, .. }) =
                        self.stage.clone()
                    else {
                        continue;
                    };
                    warn!("update to {}: {why}", offer.version);
                    self.stage = Stage::Failed {
                        offer,
                        reason: t(reason).to_string(),
                    };
                }
            }
        }
        close
    }
}

impl Default for Updater {
    fn default() -> Self {
        Self::new()
    }
}

pub fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0))
}

/// The update screens without a release to install, to look at them.
#[cfg(debug_assertions)]
pub fn preview(screen: &str) -> Option<Stage> {
    let mut version = current_version();
    version.minor += 1;
    let offer = Offer {
        version,
        notes: String::new(),
        notes_i18n: BTreeMap::new(),
        // What the release in the making says is new.
        news: [
            ("fr", include_str!("../../../release-notes/mail/fr.txt")),
            ("en", include_str!("../../../release-notes/mail/en.txt")),
            ("de", include_str!("../../../release-notes/mail/de.txt")),
        ]
        .into_iter()
        .map(|(lang, news)| (lang.to_string(), news.to_string()))
        .collect(),
        asset: Some(Asset {
            url: String::new(),
            size: 43_000_000,
            sha256: String::new(),
        }),
        required: screen == "update-required",
    };
    Some(match screen {
        "update" | "update-required" => Stage::Offered(offer),
        "update-download" => Stage::Downloading {
            offer,
            received: 17_200_000,
        },
        "update-install" => Stage::Installing { offer, percent: 70 },
        "update-ready" => Stage::Ready(offer),
        "update-failed" => Stage::Failed {
            offer,
            reason: t("update.download_failed").to_string(),
        },
        _ => return None,
    })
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
        // A release that says nothing at length: its notes, line by line.
        assert_eq!(
            spoken.news_in("de"),
            [NewsLine {
                emoji: None,
                words: "Das Spiel aktualisiert sich selbst.".to_string()
            }]
        );
        // One that does: a line a thing, its emoji apart; in French for
        // a language it does not speak.
        spoken.news.insert(
            "fr".to_string(),
            "🗺️ Un nouveau parcours.\n\n⚙️ Un réglage : le vent.\n🛠️ Pour les administrateurs.\n🔧 Corrigé : 2 plantages.\n"
                .to_string(),
        );
        // What is for the administrators of a server alone is not the
        // players'.
        let lines = spoken.news_in("de");
        assert_eq!(lines.len(), 3);
        assert!(
            lines
                .iter()
                .all(|line| !line.words.contains("administrateurs"))
        );
        // An emoji as the game's fonts draw it: without the mark that
        // asks for its colour picture, in its words either.
        assert_eq!(lines[0].emoji.as_deref(), Some("\u{1f5fa}"));
        assert_eq!(lines[0].words, "Un nouveau parcours.");
        assert_eq!(lines[1].emoji.as_deref(), Some("\u{2699}"));
        assert_eq!(lines[2].emoji.as_deref(), Some("🔧"));
        assert_eq!(
            NewsLine::of("\u{2709}\u{fe0f} Ce mail : \u{1f5a5}\u{fe0f} l'image.").words,
            "Ce mail : \u{1f5a5} l'image."
        );
        // A line that starts with a word, or a figure, has no emoji.
        assert_eq!(NewsLine::of("3 parcours de plus.").emoji, None);
        assert_eq!(NewsLine::of("— Rien d'autre.").emoji.as_deref(), Some("—"));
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
    fn a_release_can_be_one_old_games_do_not_go_on_without() {
        // What a signed manifest says, its signature apart.
        let offered = |min_version: Option<&str>, current: Version| {
            let mut manifest: Manifest = serde_json::from_slice(MANIFEST_JSON).unwrap();
            manifest.min_version = min_version.map(str::to_string);
            offer_of(manifest, current, "windows-x86_64", BASE)
                .unwrap()
                .unwrap()
        };
        let old = Version::new(0, 3, 0);
        // Nothing said: an update like any other.
        assert!(!offered(None, old).required);
        // Games before 0.3.5 stop here; this one is 0.3.0.
        assert!(offered(Some("0.3.5"), old).required);
        assert!(offered(Some("0.4.0"), old).required);
        // A game that is new enough may put the update off.
        assert!(!offered(Some("0.3.0"), old).required);
        assert!(!offered(Some("0.3.5"), Version::new(0, 3, 9)).required);
        // A limit this build cannot read is no limit.
        assert!(!offered(Some("soon"), old).required);
    }

    fn offer(version: Version, required: bool) -> Offer {
        Offer {
            version,
            notes: String::new(),
            notes_i18n: BTreeMap::new(),
            news: BTreeMap::new(),
            asset: Some(Asset {
                url: format!("{BASE}/windows/setup.exe"),
                size: 1,
                sha256: "0".repeat(64),
            }),
            required,
        }
    }

    fn updater(stage: Stage) -> Updater {
        Updater {
            stage,
            events: None,
            base: Some(BASE),
            own: None,
            needed_by_server: None,
            unattended: false,
            checks: false,
            hand: false,
            sources: false,
        }
    }

    #[test]
    fn nothing_is_installed_before_the_player_asks() {
        let newer = offer(Version::new(0, 4, 0), false);
        // An offer has the screen, and can be put off.
        let mut asked = updater(Stage::Offered(newer.clone()));
        assert!(asked.busy() && asked.may_wait());
        asked.later();
        assert_eq!(asked.stage, Stage::Available(newer.clone()));
        assert!(!asked.busy());
        // One the release says old games stop at cannot.
        let needed = offer(Version::new(0, 4, 0), true);
        assert!(!updater(Stage::Offered(needed.clone())).may_wait());
        let failed = Stage::Failed {
            offer: needed,
            reason: String::new(),
        };
        assert!(!updater(failed).may_wait());
        // Every step of an update has the screen, down to the restart.
        for stage in [
            Stage::Downloading {
                offer: newer.clone(),
                received: 0,
            },
            Stage::Installing {
                offer: newer.clone(),
                percent: 40,
            },
            Stage::Ready(newer.clone()),
        ] {
            assert!(updater(stage).busy());
        }
        assert!(!updater(Stage::Idle).busy());
        // Without a game to restart, "ready" says it could not.
        let mut ready = updater(Stage::Ready(newer));
        assert!(!ready.restart(false));
        assert!(matches!(ready.stage, Stage::Failed { .. }));
    }

    #[test]
    fn a_server_that_asks_for_a_newer_game_brings_the_offer_back() {
        let newer = offer(Version::new(0, 4, 0), false);
        let mut put_off = updater(Stage::Available(newer.clone()));
        // The offered version is not enough for that server: no use
        // offering it.
        put_off.require(Version::new(0, 5, 0));
        assert_eq!(put_off.stage, Stage::Available(newer.clone()));
        assert_eq!(put_off.needed_by_server(), Some(Version::new(0, 5, 0)));
        put_off.require(Version::new(0, 4, 0));
        // Only a build that installs by itself asks: the others keep
        // their line in the menus.
        if cfg!(windows) {
            assert_eq!(put_off.stage, Stage::Offered(newer));
        } else {
            assert_eq!(put_off.stage, Stage::Available(newer));
        }
    }

    #[test]
    fn the_game_to_start_is_the_one_just_installed() {
        let dir = temp_dir("restart");
        fs::create_dir_all(dir.join("usual")).unwrap();
        let own = dir.join("rustine.exe");
        let usual = dir.join("usual/rustine.exe");
        fs::write(&own, b"new").unwrap();
        // Run from somewhere of its own, and nothing in the usual place.
        assert_eq!(installed_game(&own, Some(usual.clone())), own);
        assert_eq!(installed_game(&own, None), own);
        // The installer put the game in the usual place.
        fs::write(&usual, b"new").unwrap();
        assert_eq!(installed_game(&own, Some(usual.clone())), usual);
        // It replaced the game that runs: the old one is aside, the new
        // one where the old was.
        fs::write(dir.join(MOVED_ASIDE), b"old").unwrap();
        assert_eq!(installed_game(&own, Some(usual)), own);
        // An installer stopped half-way left the old game aside and none
        // in its place: it goes back. One that did its work is left alone.
        put_back(&own);
        assert_eq!(fs::read(&own).unwrap(), b"new");
        fs::remove_file(&own).unwrap();
        put_back(&own);
        assert_eq!(fs::read(&own).unwrap(), b"old");
        assert!(!dir.join(MOVED_ASIDE).exists());
        // The next game removes what was moved aside: the old game and the
        // libraries it ran.
        let aside: Vec<PathBuf> = std::iter::once(MOVED_ASIDE)
            .chain(LIBRARIES_ASIDE)
            .map(|name| dir.join(name))
            .collect();
        for file in &aside {
            fs::write(file, b"old").unwrap();
        }
        remove_moved_aside(&own);
        for _ in 0..50 {
            if aside.iter().all(|file| !file.exists()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        for file in &aside {
            assert!(!file.exists(), "{}", file.display());
        }
        assert!(own.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn an_installer_is_followed_to_its_end() {
        let dir = temp_dir("install");
        fs::create_dir_all(&dir).unwrap();
        let marks = dir.join(MARKS);
        let run = |script: String| {
            std::process::Command::new("sh")
                .args(["-c", &script])
                .spawn()
                .unwrap()
        };
        // One that says how far it is, then ends well.
        let at = marks.display();
        let steps = format!(
            "echo 15 > {at}; sleep 0.3; echo 70 > {at}; sleep 0.3; echo 100 > {at}; sleep 0.2"
        );
        let seen = Mutex::new(Vec::new());
        let done = watch(run(steps), &marks, |percent| {
            seen.lock().unwrap().push(percent)
        });
        assert_eq!(done, Ok(()));
        assert_eq!(*seen.lock().unwrap(), [15, 70, 100]);
        // One that fails: said, whatever it wrote.
        let failed = watch(run(format!("echo 40 > {at}; exit 2")), &marks, |_| {});
        assert!(failed.is_err());
        // Marks that are not a number say nothing.
        fs::write(&marks, "soon").unwrap();
        assert_eq!(mark(&marks), None);
        fs::write(&marks, "-3\n").unwrap();
        assert_eq!(mark(&marks), None);
        // More than done is done.
        fs::write(&marks, " 250\n").unwrap();
        assert_eq!(mark(&marks), Some(100));
        fs::write(&marks, " 85\r\n").unwrap();
        assert_eq!(mark(&marks), Some(85));
        fs::remove_dir_all(&dir).unwrap();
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
    fn another_program_of_a_release_has_its_own_file() {
        // The companion, a phone's app: its file among the manifest's,
        // held to what the game's own is held to.
        let release = |assets: serde_json::Value| -> Manifest {
            let mut manifest: Manifest = serde_json::from_slice(MANIFEST_JSON).unwrap();
            manifest.assets = serde_json::from_value(assets).unwrap();
            manifest
        };
        let file = |url: &str| serde_json::json!({ "url": url, "size": 7_000_000, "sha256": "ab".repeat(32) });
        let both = serde_json::json!({
            "android-arm64": file("https://rustine.example.org/download/android/rustine-android-0.4.0.apk"),
            "companion-android-arm64":
                file("https://rustine.example.org/download/android/rustine-companion-0.4.0.apk"),
        });
        let current = Version::new(0, 3, 0);
        let offer = offer_of(
            release(both.clone()),
            current,
            "companion-android-arm64",
            BASE,
        )
        .unwrap()
        .unwrap();
        assert!(
            offer
                .asset
                .unwrap()
                .url
                .ends_with("/rustine-companion-0.4.0.apk")
        );
        // Never the game's in its place, on a release without it: a
        // newer version, and nothing to install it from.
        let game_only = serde_json::json!({ "android-arm64": both["android-arm64"] });
        let offer = offer_of(release(game_only), current, "companion-android-arm64", BASE)
            .unwrap()
            .unwrap();
        assert_eq!(offer.asset, None);
        // Nor one from elsewhere.
        let elsewhere = serde_json::json!({
            "companion-android-arm64": file("https://example.net/rustine-companion-0.4.0.apk"),
        });
        assert!(offer_of(release(elsewhere), current, "companion-android-arm64", BASE).is_err());
        // Downloaded under the name its program gives, wherever it came
        // from, and only when it is the file announced.
        const BODY: &[u8] = b"PK: not really a package, but bytes all the same";
        let dir = temp_dir("companion");
        let base = serve_once(BODY);
        let asset = Asset {
            url: format!("{base}/android/rustine-companion-0.4.0.apk"),
            size: BODY.len() as u64,
            sha256: sha256_hex(BODY),
        };
        let to = dir.join("updates").join("rustine-companion.apk");
        let kept = download_to(&base, &asset, &to, |_| {}).unwrap();
        assert_eq!(kept, to);
        assert_eq!(fs::read(&to).unwrap(), BODY);
        let base = serve_once(BODY);
        let other = Asset {
            sha256: sha256_hex(b"something else"),
            url: format!("{base}/android/rustine-companion-0.4.0.apk"),
            ..asset
        };
        let again = dir.join("updates").join("again.apk");
        assert!(download_to(&base, &other, &again, |_| {}).is_err());
        assert_eq!(fs::read_dir(dir.join("updates")).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
        // A build told of no releases asks nothing.
        if !announced() {
            assert_eq!(check_as("companion-android-arm64", current), Ok(None));
        }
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

    #[test]
    fn what_the_system_says_of_a_version_handed_over() {
        let newer = offer(Version::new(0, 5, 0), false);
        // Only a version downloaded and checked is handed, once, then
        // again at the player's word.
        let mut offered = updater(Stage::Offered(newer.clone()));
        offered.hand = true;
        assert_eq!(offered.to_hand_over(), None);
        offered.hand_again();
        assert!(!offered.hand);
        let mut ready = updater(Stage::Ready(newer.clone()));
        ready.hand = true;
        ready.sources = true;
        if ready.to_hand_over().is_some() {
            assert!(!ready.sources);
        }
        assert_eq!(ready.to_hand_over(), None);
        ready.hand_again();
        assert!(ready.hand);

        // Not allowed to install apps yet: the player is told where.
        ready.not_handed(true, "sources");
        assert!(ready.asks_sources());
        assert!(matches!(ready.stage, Stage::Ready(_)));

        // The player said no: the version waits for their word again.
        ready.system_said("aborted");
        assert!(matches!(ready.stage, Stage::Ready(_)));

        // Another key signed the game installed: said as such.
        ready.system_said("conflict");
        let Stage::Failed { reason, .. } = &ready.stage else {
            panic!("{:?}", ready.stage);
        };
        assert_eq!(reason, t("update.conflict"));

        let mut ready = updater(Stage::Ready(newer.clone()));
        ready.system_said("failed 6 no room");
        let Stage::Failed { reason, .. } = &ready.stage else {
            panic!("{:?}", ready.stage);
        };
        assert_eq!(reason, t("update.install_failed"));
        let mut ready = updater(Stage::Ready(newer));
        ready.not_handed(false, "no activity");
        assert!(matches!(ready.stage, Stage::Failed { .. }));
    }
}
