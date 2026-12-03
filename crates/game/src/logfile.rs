//! The game's log, in a file. Release builds have no console on Windows:
//! this file is where a player, or we, can read what went wrong.
//!
//! `rustine.log` holds the current run and `rustine.previous.log` the one
//! before. A panic is written there too, and remembered so that the next
//! start can say so.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use directories::ProjectDirs;
use tracing::warn;

const CURRENT: &str = "rustine.log";
const PREVIOUS: &str = "rustine.previous.log";
/// Left behind by a panic, removed at the next start.
const CRASH_MARK: &str = "crashed";

/// What a dependency may log at most, whatever `RUST_LOG` asks for: at
/// `trace` ureq dumps the bytes it exchanges with a server (the proof of a
/// password, a session's token, a vault's keys), tungstenite the request
/// that opens a ride together (its token). The log goes to the
/// administrators with a report (`reports.rs`): no secret goes into it
/// (`docs/security.md`).
pub const QUIET: &[(&str, tracing::Level)] = &[
    ("ureq_proto", tracing::Level::DEBUG),
    ("tungstenite::handshake", tracing::Level::DEBUG),
];

/// The log file of this run, shared by the logger and the panic hook.
static LOG: OnceLock<Mutex<File>> = OnceLock::new();

/// Until when the game is letting its devices go, as it ends or goes to
/// the notification area: in milliseconds of [`run_ms`]; never before
/// it first does.
static CLOSING_UNTIL: AtomicU64 = AtomicU64::new(0);
/// How long the Bluetooth stack's teardown may go on after its devices
/// are let go: the game waits for it, and it takes a second or two.
const CLOSING_MS: u64 = 10_000;

/// Milliseconds since the first time this was asked.
fn run_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Says the game is letting its devices go (it ends, or goes to the
/// notification area, and takes them up again when it comes back): what
/// the Bluetooth stack's own teardown panics about in the next seconds
/// is logged, and no problem of the game's ([`let_go`]).
pub fn closing() {
    CLOSING_UNTIL.store(run_ms() + CLOSING_MS, Ordering::SeqCst);
}

/// Whether the devices are being let go now.
fn is_closing() -> bool {
    run_ms() < CLOSING_UNTIL.load(Ordering::SeqCst)
}

/// Whether a panic at `place` is one to let go: raised while the game
/// closes, in BlueZ's client (bluez-async), whose streams unsubscribe from
/// a bus that is already gone when their runtime stops ("No match with
/// that id found", on one of its threads). Nothing of a ride is lost by
/// it, and a player is not to be asked to report it at the next start.
fn let_go(closing: bool, place: &str) -> bool {
    closing && place.contains("bluez-async")
}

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
        if let_go(is_closing(), &place) {
            let _ = writeln!(LogWriter, "let go while closing: {info}");
            let _ = LogWriter.flush();
            return;
        }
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

/// What `run` logs on this thread, at every level as `RUST_LOG=trace`
/// asks, with what [`QUIET`] keeps out if `quiet` (as the game shell
/// does), or without.
#[cfg(test)]
pub(crate) fn logged(quiet: bool, run: impl FnOnce()) -> String {
    use tracing_subscriber::filter::{LevelFilter, Targets};
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;

    struct Kept(std::sync::Arc<Mutex<Vec<u8>>>);
    impl Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let text = std::sync::Arc::new(Mutex::new(Vec::new()));
    let into = text.clone();
    let kept_out = if quiet { QUIET } else { &[] };
    let guard = tracing_subscriber::registry()
        .with(
            Targets::new()
                .with_default(LevelFilter::TRACE)
                .with_targets(kept_out.iter().copied()),
        )
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(move || Kept(into.clone())),
        )
        .set_default();
    run();
    drop(guard);
    String::from_utf8_lossy(&text.lock().unwrap()).into_owned()
}

#[cfg(test)]
mod closing {
    #[test]
    fn only_the_bluetooth_stack_s_teardown_is_let_go_and_only_while_closing() {
        let bluez = "/home/u/.cargo/registry/src/x/bluez-async-0.9.0/src/messagestream.rs:40:84";
        assert!(super::let_go(true, bluez));
        // While the game runs, it is a problem like any other.
        assert!(!super::let_go(false, bluez));
        // And the game's own panics are, closing or not.
        assert!(!super::let_go(true, "crates/game/src/route.rs:12:5"));
        assert!(!super::let_go(true, ""));
    }
}

#[cfg(test)]
mod secrets {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    use rustine_net::mfa::SignIn;

    use super::logged;
    use crate::api::Client;

    /// A server that answers every request with a session, its token made
    /// up here.
    fn answering(token: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let body = format!(r#"{{"token":"{token}","username":"lea","is_admin":false}}"#);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(&stream);
                let mut length = 0;
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap_or(0);
                    }
                    line.clear();
                }
                let mut sent = vec![0; length];
                let _ = reader.read_exact(&mut sent);
                let _ = write!(
                    &stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        server
    }

    #[test]
    fn what_the_game_and_a_server_say_never_reaches_its_log() {
        let answered = "a-token-the-server-gave";
        let server = answering(answered);
        let proof = "the-proof-of-a-password";
        let token = "a-session-token-to-send";
        let talk = || {
            let client = Client::new(&server);
            let sign_in = SignIn {
                username: "lea".into(),
                password: String::new(),
                proof: Some(proof.into()),
                migrate: None,
                device: None,
                trusted: None,
                client: None,
            };
            // What it answers is no sign-in's answer: read, all the same.
            let _ = client.sign_in(&sign_in);
            let _ = client.me(token);
        };
        // ureq dumps them at `trace`, in rows of 16 bytes.
        let told = logged(false, talk);
        assert!(told.contains("TRACE ureq_proto"), "{told}");
        let told = logged(true, talk);
        assert!(told.contains("DEBUG ureq"), "its other words stay: {told}");
        assert!(!told.contains("ureq_proto::util"), "{told}");
        for secret in [proof, token, answered, "-proof-", "-token-"] {
            assert!(!told.contains(secret), "{secret} in the log: {told}");
        }
    }
}
