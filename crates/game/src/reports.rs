//! Problems the game met, kept until the player says whether the
//! administrators of their server are to hear of them (`menus::feedback`):
//! a panic (the log's hook calls [`panicked`]), a route that would not be
//! read ([`route_failed`]). Each is a file of the data directory
//! (`reports/<id>.json`), so that the one the game died of is offered at
//! the next start; the same problem again is the same report, counted.
//! Nothing here sends anything.

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use directories::{BaseDirs, ProjectDirs};
use serde::{Deserialize, Serialize};

use crate::clock;

/// As many as are kept: what comes after is let go.
const KEPT: usize = 8;
/// The lines of the log that go with one.
pub const LOG_LINES: usize = 300;
/// As much of the end of the log as is read for them.
const LOG_BYTES: u64 = 192 << 10;

/// A problem the game met, not yet sent nor put aside.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pending {
    /// Its file's name.
    pub id: String,
    /// What went wrong, its first line the gist: a panic's message, where
    /// and in which thread; why a route was not read.
    pub what: String,
    /// The stack, for a panic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
    /// The route it happened on, or was getting ready.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// The game's version.
    pub version: String,
    /// When, Unix seconds.
    pub at: i64,
    /// In how many runs of the game it happened before it was sent.
    #[serde(default = "once")]
    pub times: u32,
    /// The end of the log when it happened.
    #[serde(default)]
    pub log: String,
    /// It was a panic: something the game did wrong, not something it
    /// was given.
    #[serde(default)]
    pub panic: bool,
    /// The device it is of, a report the player asked for when the game
    /// found it does not do all (`compat.rs`): never kept as a file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

fn once() -> u32 {
    1
}

impl Pending {
    /// What the administrators read of what went wrong: the problem, how
    /// many times, the stack.
    pub fn problem(&self) -> String {
        let mut text = self.what.clone();
        if self.times > 1 {
            text += &format!("\n({} times)", self.times);
        }
        if let Some(stack) = &self.stack {
            text += "\n\n";
            text += stack;
        }
        text
    }
}

/// The route the game is on, or getting ready: what a panic is said to
/// have happened on.
static ROUTE: Mutex<Option<String>> = Mutex::new(None);

/// Counts what was added or taken away, so that a reader knows when to
/// read the files again: starts at one, never yet read.
static CHANGES: AtomicU64 = AtomicU64::new(1);

/// One writer at a time, and what was kept during this run.
static WRITING: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The route the game is now on or getting ready, none on the track or
/// in the menus.
pub fn on_route(name: Option<&str>) {
    if let Ok(mut route) = ROUTE.lock() {
        *route = name.map(str::to_string);
    }
}

/// How many changes the reports saw: read them again when it moved.
pub fn changes() -> u64 {
    CHANGES.load(Ordering::SeqCst)
}

/// Where they are: `%LOCALAPPDATA%\Rustine\data\reports` on Windows,
/// `~/.local/share/rustine/reports` on Linux.
fn dir() -> Option<PathBuf> {
    ProjectDirs::from("", "", "Rustine").map(|dirs| dirs.data_local_dir().join("reports"))
}

/// The game panicked: `message` at `place`, in the thread `thread`.
/// Called from the panic hook: never panics, never waits.
pub fn panicked(message: &str, place: &str, thread: &str, stack: &str) {
    let route = ROUTE.try_lock().ok().and_then(|route| route.clone());
    keep(Pending {
        id: String::new(),
        what: format!("{message}\n{place}, thread “{thread}”"),
        stack: Some(stack.to_string()),
        route,
        version: env!("CARGO_PKG_VERSION").to_string(),
        at: clock::now(),
        times: 1,
        log: crate::logfile::tail(LOG_LINES, LOG_BYTES)
            .map(|log| private(&log))
            .unwrap_or_default(),
        panic: true,
        device: None,
    });
}

/// A route's file (`file`, its name) was not read: `why`.
pub fn route_failed(file: &str, why: &str) {
    keep(Pending {
        id: String::new(),
        what: format!("{why}\n{file}"),
        stack: None,
        route: Some(file.to_string()),
        version: env!("CARGO_PKG_VERSION").to_string(),
        at: clock::now(),
        times: 1,
        log: crate::logfile::tail(LOG_LINES, LOG_BYTES)
            .map(|log| private(&log))
            .unwrap_or_default(),
        panic: false,
        device: None,
    });
}

/// A report of a device that does not do all the game found it should
/// (`verdict`): what it found, what the device is made of and said, and
/// the end of the log. Nothing is kept: it goes, or is forgotten.
pub fn device(verdict: &crate::compat::Verdict) -> Pending {
    Pending {
        id: "device".to_string(),
        what: verdict.gist(),
        stack: Some(verdict.report.clone()),
        route: None,
        version: env!("CARGO_PKG_VERSION").to_string(),
        at: clock::now(),
        times: 1,
        log: log_now().unwrap_or_default(),
        panic: false,
        device: Some(verdict.name.clone()),
    }
}

/// The end of the log as it is now, without the player's folder: what
/// goes with a comment when the player says so.
pub fn log_now() -> Option<String> {
    crate::logfile::tail(LOG_LINES, LOG_BYTES).map(|log| private(&log))
}

/// The reports waiting for the player's word, the oldest first.
pub fn pending() -> Vec<Pending> {
    let Some(dir) = dir() else {
        return Vec::new();
    };
    read_all(&dir)
}

/// Forgets a report: sent, or put aside.
pub fn forget(id: &str) {
    let Some(dir) = dir() else {
        return;
    };
    let _held = WRITING.lock();
    if valid_id(id) {
        let _ = fs::remove_file(dir.join(format!("{id}.json")));
    }
    CHANGES.fetch_add(1, Ordering::SeqCst);
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn read_all(dir: &std::path::Path) -> Vec<Pending> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut all: Vec<Pending> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|e| e == "json"))
        .filter_map(|entry| fs::read_to_string(entry.path()).ok())
        .filter_map(|json| serde_json::from_str::<Pending>(&json).ok())
        .filter(|pending| valid_id(&pending.id))
        .collect();
    all.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(&b.id)));
    all
}

/// Keeps a report: the same problem again counts once more; past
/// [`KEPT`], a new one is let go.
fn keep(pending: Pending) {
    let Some(dir) = dir() else {
        return;
    };
    // A panic while another is written: that one will do.
    let Ok(mut kept) = WRITING.try_lock() else {
        return;
    };
    // Once a run: a problem that comes back every frame is counted by
    // the runs it spoilt, not written every frame.
    if kept.contains(&pending.what) {
        return;
    }
    kept.push(pending.what.clone());
    keep_in(&dir, pending);
    CHANGES.fetch_add(1, Ordering::SeqCst);
}

fn keep_in(dir: &std::path::Path, mut pending: Pending) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let all = read_all(dir);
    let count = all.len();
    if let Some(mut same) = all.into_iter().find(|p| p.what == pending.what) {
        same.times = same.times.saturating_add(1);
        pending = same;
    } else {
        if count >= KEPT {
            return;
        }
        // From what the standard library keys its tables with: no two
        // alike.
        let drawn = RandomState::new().build_hasher().finish();
        pending.id = format!("{}-{:08x}", pending.at, drawn as u32);
    }
    if let Ok(json) = serde_json::to_string_pretty(&pending) {
        let path = dir.join(format!("{}.json", pending.id));
        let part = path.with_extension("part");
        if fs::write(&part, json).is_ok() {
            let _ = fs::rename(&part, &path);
        }
    }
}

/// What the log says, without the name of the player's own folder (which
/// is often theirs): `~` in its place.
pub fn private(log: &str) -> String {
    match BaseDirs::new() {
        Some(dirs) => without_home(log, &dirs.home_dir().to_string_lossy()),
        None => log.to_string(),
    }
}

fn without_home(log: &str, home: &str) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    if home.len() < 3 {
        return log.to_string();
    }
    let mut text = log.replace(home, "~");
    // Windows' paths come with either slash.
    let other = if home.contains('\\') {
        home.replace('\\', "/")
    } else {
        home.replace('/', "\\")
    };
    if other != home {
        text = text.replace(&other, "~");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(what: &str, at: i64) -> Pending {
        Pending {
            id: String::new(),
            what: what.to_string(),
            stack: None,
            route: Some("Tour du lac".to_string()),
            version: "0.49.0".to_string(),
            at,
            times: 1,
            log: "INFO une ligne".to_string(),
            panic: true,
            device: None,
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rustine-reports-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_same_problem_is_one_report_counted() {
        let dir = scratch("same");
        keep_in(&dir, report("index out of bounds\nx.rs:3", 100));
        keep_in(&dir, report("index out of bounds\nx.rs:3", 101));
        keep_in(&dir, report("another\ny.rs:9", 102));
        let all = read_all(&dir);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].times, 2);
        assert_eq!(all[0].at, 100, "the first time is the one kept");
        assert!(all[0].problem().contains("(2 times)"));
        assert_eq!(all[1].times, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_more_than_a_few_are_kept() {
        let dir = scratch("few");
        for k in 0..20 {
            keep_in(&dir, report(&format!("problem {k}"), 100 + k));
        }
        let all = read_all(&dir);
        assert_eq!(all.len(), KEPT);
        assert_eq!(all[0].what, "problem 0");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_players_folder_is_left_out_of_the_log() {
        assert_eq!(
            without_home(
                "reading /home/lea/.config/rustine/routes/x.json",
                "/home/lea"
            ),
            "reading ~/.config/rustine/routes/x.json"
        );
        assert_eq!(
            without_home(
                r"C:\Users\Lea\AppData\Roaming\Rustine and C:/Users/Lea/x",
                r"C:\Users\Lea"
            ),
            r"~\AppData\Roaming\Rustine and ~/x"
        );
        // A home too short to be one leaves the log as it is.
        assert_eq!(without_home("/ is the root", "/"), "/ is the root");
    }
}
