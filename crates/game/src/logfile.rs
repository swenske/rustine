//! The game's log, in a file. Release builds have no console on Windows:
//! this file is where a player, or we, can read what went wrong.
//!
//! `rustine.log` holds the current run and `rustine.previous.log` the one
//! before. A panic is written there too, and remembered so that the next
//! start can say so.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use directories::ProjectDirs;
use tracing::warn;

const CURRENT: &str = "rustine.log";
const PREVIOUS: &str = "rustine.previous.log";
/// Left behind by a panic, removed at the next start.
const CRASH_MARK: &str = "crashed";

/// The log file of this run, shared by the logger and the panic hook.
static LOG: OnceLock<Mutex<File>> = OnceLock::new();

/// Writes to the shared log file, one locked write at a time: what the
/// game shell's logger writes through.
pub struct LogWriter;

impl Write for LogWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        match LOG.get() {
            // A poisoned lock still holds a usable file.
            Some(file) => file.lock().unwrap_or_else(|e| e.into_inner()).write(bytes),
            None => Ok(bytes.len()),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match LOG.get() {
            Some(file) => file.lock().unwrap_or_else(|e| e.into_inner()).flush(),
            None => Ok(()),
        }
    }
}

/// Where the logs are: `%LOCALAPPDATA%\Rustine\data\logs` on Windows,
/// `~/.local/share/rustine/logs` on Linux.
pub fn dir() -> Option<PathBuf> {
    ProjectDirs::from("", "", "Rustine").map(|dirs| dirs.data_local_dir().join("logs"))
}

/// Starts this run's log file and says whether the previous run ended in
/// a panic. To call once, at start.
pub fn start() -> bool {
    let Some(dir) = dir() else {
        return false;
    };
    if fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let crashed = fs::remove_file(dir.join(CRASH_MARK)).is_ok();
    let _ = fs::rename(dir.join(CURRENT), dir.join(PREVIOUS));
    if let Ok(file) = File::create(dir.join(CURRENT)) {
        let _ = LOG.set(Mutex::new(file));
    }
    install_panic_hook();
    crashed
}

/// Whether this run has its log file.
pub fn is_open() -> bool {
    LOG.get().is_some()
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let trace = std::backtrace::Backtrace::force_capture();
        // Kept for the player to send, with the log as it was until now.
        let payload = info.payload();
        let message = payload
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "panic".to_string());
        let place = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        let thread = std::thread::current();
        crate::reports::panicked(
            &message,
            &place,
            thread.name().unwrap_or("?"),
            &trace.to_string(),
        );
        let _ = writeln!(LogWriter, "PANIC: {info}\n{trace}");
        let _ = LogWriter.flush();
        if let Some(dir) = dir() {
            let _ = OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join(CRASH_MARK));
        }
        previous(info);
    }));
}

/// The last `lines` lines of this run's log, from its last `bytes` at
/// most; none without a log.
pub fn tail(lines: usize, bytes: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = File::open(dir()?.join(CURRENT)).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(bytes)))
        .ok()?;
    let mut end = Vec::new();
    file.take(bytes).read_to_end(&mut end).ok()?;
    let text = String::from_utf8_lossy(&end);
    let all: Vec<&str> = text.lines().collect();
    // The first line read may be cut: left out when there is more.
    let from = all
        .len()
        .saturating_sub(lines)
        .max(usize::from(length > bytes));
    Some(all.get(from..).unwrap_or_default().join("\n"))
}

/// Shows the log directory in the system's file manager.
pub fn open_dir() {
    if let Some(dir) = dir() {
        show(&dir);
    }
}

/// Shows a file in the system's file manager: selected in its folder on
/// Windows, its folder elsewhere.
pub fn point_at(file: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Explorer wants `/select,"path"` as it is, quotes inside.
        let select = format!("/select,\"{}\"", file.display());
        if let Err(e) = std::process::Command::new("explorer")
            .raw_arg(select)
            .spawn()
        {
            warn!("cannot show {}: {e}", file.display());
        }
    }
    #[cfg(not(windows))]
    if let Some(dir) = file.parent() {
        show(dir);
    }
}

/// Shows a directory in the system's file manager.
pub fn show(dir: &std::path::Path) {
    let program = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    if let Err(e) = std::process::Command::new(program).arg(dir).spawn() {
        warn!("cannot open {}: {e}", dir.display());
    }
}
