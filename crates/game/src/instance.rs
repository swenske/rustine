//! One game at a time on a computer. The game that starts first holds a
//! lock (`instance.lock`, beside the logs); a game started while it runs
//! asks it to show itself (`instance.ask`) and ends at once, before it
//! opens its log or tries a graphics card: it is the player's way back to
//! a game they put away in the notification area. The installer asks the
//! same way for the game to quit before it replaces it, or uninstalls it
//! (`installer/windows/rustine.nsi`).
//!
//! Two games do run one after the other, and for a moment together:
//!
//! - a game whose settings name a graphics card starts itself again on it
//!   and waits for that one to end (`gpu.rs`): the one it starts runs
//!   under its lock, which it is told by the word only that game knows,
//!   in [`CHILD`] ([`Instance::adopt`]);
//! - a game that starts the updated game, or itself on another card, and
//!   ends: the new one waits for it to let go of the lock ([`TAKES_OVER`],
//!   [`taking_over`]).
//!
//! What either says is for those games only: every program the game
//! starts goes through [`program`], which passes neither on (a test reads
//! the game's sources for any other way to start one).
//!
//! The lock is the system's own (`File::try_lock`): a game that ends, in
//! whatever way, lets go of it. Asks are files written whole and then
//! renamed, and taken by renaming them too: none is read half-written,
//! none is lost between two games.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use directories::ProjectDirs;

/// In a game this one starts and waits for: the word that says it runs
/// under this one's lock.
pub const CHILD: &str = "RUSTINE_INSTANCE";
/// In a game started to take this one's place: it waits for the lock.
pub const TAKES_OVER: &str = "RUSTINE_TAKES_OVER";
/// What [`TAKES_OVER`] says where who rides goes on.
const SAME_RIDER: &str = "same-rider";
/// How long a game that takes another's place waits for it to end: the
/// devices let go as it ends take a few seconds.
pub const TAKE_OVER_WAIT: Duration = Duration::from_secs(20);

const LOCK: &str = "instance.lock";
/// The word of the game that holds the lock, and its process.
const OWNER: &str = "instance.owner";
/// What is asked of the game there.
const ASK: &str = "instance.ask";
/// An ask as the game takes it.
const TAKEN: &str = "instance.ask.taken";

/// What a game asks of the one there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// To the front: a game started while this one runs, or put away.
    Show,
    /// To end: the installer is about to replace it, or take it away.
    Quit,
}

impl Ask {
    fn word(self) -> &'static str {
        match self {
            Self::Show => "show",
            Self::Quit => "quit",
        }
    }

    /// An ask's words read back: their first word; what this game does
    /// not know is none (a newer program's, which may say more after it).
    fn of(said: &str) -> Option<Self> {
        match said.split_whitespace().next()? {
            "show" => Some(Self::Show),
            "quit" => Some(Self::Quit),
            _ => None,
        }
    }
}

/// The game that runs, as others see it: where it hears them.
#[derive(Debug)]
pub struct Instance {
    dir: PathBuf,
    /// Held as long as the game runs; none in a game that runs under its
    /// starter's lock.
    lock: Option<File>,
    /// The word a game this one starts and waits for is told.
    word: String,
}

/// How a game starts, others considered.
#[derive(Debug)]
pub enum Start {
    /// It is the one: it holds the lock, or runs under the lock of the
    /// game that started it, and hears what others ask.
    Alone(Instance),
    /// Another game is there, and was asked to show itself: this one
    /// ends.
    Another,
    /// There is no lock to take here (no folder for it, a file system
    /// without locks): the game goes on as games did before, and hears
    /// nobody.
    Unknown(String),
}

/// Where the lock is: beside the logs, `%LOCALAPPDATA%\Rustine\data` on
/// Windows, `~/.local/share/rustine` on Linux (where the installer writes
/// what it asks).
pub fn dir() -> Option<PathBuf> {
    ProjectDirs::from("", "", "Rustine").map(|dirs| dirs.data_local_dir().to_path_buf())
}

/// How this game starts, from what its starter told it; `show`, whether
/// a game already there is asked to come to the front (not by a game the
/// computer starts in the notification area, `--tray`).
pub fn start(show: bool) -> Start {
    let Some(dir) = dir() else {
        return Start::Unknown("no folder for the game's lock".to_string());
    };
    let child = std::env::var(CHILD).ok();
    let wait = std::env::var_os(TAKES_OVER)
        .is_some()
        .then_some(TAKE_OVER_WAIT);
    if show {
        start_in(&dir, child.as_deref(), wait)
    } else {
        take(&dir, child.as_deref(), wait)
    }
}

/// How a game starts with its lock in `dir`: `child`, the word its
/// starter told it, if any; `wait`, how long it waits for the game whose
/// place it takes. A game already there is asked to come to the front.
pub fn start_in(dir: &Path, child: Option<&str>, wait: Option<Duration>) -> Start {
    let start = take(dir, child, wait);
    if matches!(start, Start::Another) {
        ask_in(dir, Ask::Show);
    }
    start
}

/// The lock taken, if it is free: what `start_in` does, asking nothing.
fn take(dir: &Path, child: Option<&str>, wait: Option<Duration>) -> Start {
    if let Err(e) = fs::create_dir_all(dir) {
        return Start::Unknown(format!("{}: {e}", dir.display()));
    }
    let file = match OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK))
    {
        Ok(file) => file,
        Err(e) => return Start::Unknown(format!("{}: {e}", dir.join(LOCK).display())),
    };
    let until = Instant::now() + wait.unwrap_or_default();
    loop {
        match file.try_lock() {
            Ok(()) => return Start::Alone(Instance::holding(dir, file)),
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(e)) => {
                return Start::Unknown(format!("{}: {e}", dir.join(LOCK).display()));
            }
        }
        // Started by the game that holds it, to run in its place.
        if let Some(word) = child
            && owner(dir).is_some_and(|(owner, _)| owner == word)
        {
            return Start::Alone(Instance {
                dir: dir.to_path_buf(),
                lock: None,
                word: word.to_string(),
            });
        }
        if Instant::now() >= until {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Start::Another
}

/// The word and the process of the game that holds the lock, as it said.
fn owner(dir: &Path) -> Option<(String, u32)> {
    let said = fs::read_to_string(dir.join(OWNER)).ok()?;
    let mut lines = said.lines();
    let word = lines.next()?.trim().to_string();
    let process = lines.next()?.trim().parse().ok()?;
    (!word.is_empty()).then_some((word, process))
}

/// The process of the game there, which a game asks to show itself.
pub fn owner_process() -> Option<u32> {
    owner(&dir()?).map(|(_, process)| process)
}

/// Asks the game there for `ask`. Nobody hears it if no game is there:
/// the next one lets it go as it starts.
pub fn ask_in(dir: &Path, ask: Ask) {
    let new = dir.join(format!("{ASK}.{}", std::process::id()));
    if fs::write(&new, ask.word()).is_ok() && fs::rename(&new, dir.join(ASK)).is_err() {
        let _ = fs::remove_file(new);
    }
}

impl Instance {
    /// The game that has just taken the lock: it says who it is, and lets
    /// go of what was asked before it (of no game, or of one now gone).
    fn holding(dir: &Path, lock: File) -> Self {
        let word = new_word();
        let _ = fs::write(dir.join(OWNER), format!("{word}\n{}\n", std::process::id()));
        let _ = fs::remove_file(dir.join(ASK));
        let _ = fs::remove_file(dir.join(TAKEN));
        Self {
            dir: dir.to_path_buf(),
            lock: Some(lock),
            word,
        }
    }

    /// Whether this game holds the lock (else it runs under its starter's).
    pub fn holds(&self) -> bool {
        self.lock.is_some()
    }

    /// What was asked of this game since it last looked, if anything.
    pub fn asked(&self) -> Option<Ask> {
        let taken = self.dir.join(TAKEN);
        fs::rename(self.dir.join(ASK), &taken).ok()?;
        let said = fs::read_to_string(&taken).ok();
        let _ = fs::remove_file(&taken);
        Ask::of(&said?)
    }

    /// `command`, the game this one starts and waits for (on a graphics
    /// card): it runs under this one's lock.
    pub fn adopt<'a>(&self, command: &'a mut Command) -> &'a mut Command {
        command.env(CHILD, &self.word).env_remove(TAKES_OVER)
    }
}

/// A word no other game has: who holds the lock, for the game it starts.
fn new_word() -> String {
    let mut bytes = [0u8; 8];
    if getrandom::fill(&mut bytes).is_err() {
        // A word all the same: the process and the time.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos() as u64);
        bytes = (nanos ^ u64::from(std::process::id())).to_le_bytes();
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A program the game starts: a file manager, the installer, the game
/// again. Nothing of how this game was started is passed on: what a game
/// it starts is to make of it, [`Instance::adopt`] and [`taking_over`]
/// say.
pub fn program(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    command.env_remove(CHILD).env_remove(TAKES_OVER);
    command
}

/// `command`, a game started to take this one's place as it ends (the
/// updated game, the game again on another card): it waits for this one
/// to let go of the lock. `same_rider`: this one's player had gone on as
/// the account kept, and that game goes on as them, asking nobody who
/// rides.
pub fn taking_over(command: &mut Command, same_rider: bool) -> &mut Command {
    let said = if same_rider { SAME_RIDER } else { "1" };
    command.env_remove(CHILD).env(TAKES_OVER, said)
}

/// Whether this game takes the place of one whose player had gone on as
/// the account kept.
pub fn same_rider() -> bool {
    std::env::var(TAKES_OVER).is_ok_and(|said| said == SAME_RIDER)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rustine-instance-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn alone(start: Start) -> Instance {
        match start {
            Start::Alone(instance) => instance,
            other => panic!("not alone: {other:?}"),
        }
    }

    #[test]
    fn a_second_game_asks_the_first_to_show_itself_and_ends() {
        let dir = temp_dir("second");
        let first = alone(start_in(&dir, None, None));
        assert!(first.holds());
        assert_eq!(first.asked(), None);
        assert!(matches!(start_in(&dir, None, None), Start::Another));
        assert_eq!(first.asked(), Some(Ask::Show));
        // Heard once.
        assert_eq!(first.asked(), None);
        // A game the computer starts in the notification area asks
        // nothing of the one there.
        assert!(matches!(take(&dir, None, None), Start::Another));
        assert_eq!(first.asked(), None);
        // Gone, the next game is the one.
        drop(first);
        let next = alone(start_in(&dir, None, None));
        assert!(next.holds());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_was_asked_before_a_game_took_the_lock_is_not_for_it() {
        let dir = temp_dir("stale");
        fs::create_dir_all(&dir).unwrap();
        // The installer asked a game to quit, and none was there.
        fs::write(dir.join(ASK), "quit").unwrap();
        let game = alone(start_in(&dir, None, None));
        assert_eq!(game.asked(), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_installer_asks_the_game_to_quit() {
        let dir = temp_dir("quit");
        let game = alone(start_in(&dir, None, None));
        // As the installer writes it: the word alone, or with a line's end.
        fs::write(dir.join(ASK), "quit\r\n").unwrap();
        assert_eq!(game.asked(), Some(Ask::Quit));
        // What this game does not know is let go.
        ask_words(&dir, "dance");
        assert_eq!(game.asked(), None);
        assert!(!dir.join(ASK).exists());
        // A newer program's, which says more after a word it knows.
        ask_words(&dir, "show community");
        assert_eq!(game.asked(), Some(Ask::Show));
        fs::remove_dir_all(&dir).unwrap();
    }

    fn ask_words(dir: &Path, words: &str) {
        fs::write(dir.join(ASK), words).unwrap();
    }

    #[test]
    fn the_game_started_on_a_card_runs_under_its_starters_lock() {
        let dir = temp_dir("child");
        let starter = alone(start_in(&dir, None, None));
        let mut command = program("rustine");
        starter.adopt(&mut command);
        let word = command
            .get_envs()
            .find(|(key, _)| *key == CHILD)
            .and_then(|(_, value)| value)
            .and_then(OsStr::to_str)
            .unwrap()
            .to_string();
        let child = alone(start_in(&dir, Some(&word), None));
        assert!(!child.holds());
        // It hears what is asked: its starter only waits for it.
        assert!(matches!(start_in(&dir, None, None), Start::Another));
        assert_eq!(child.asked(), Some(Ask::Show));
        // Another word is no child of this game's.
        assert!(matches!(
            start_in(&dir, Some("0123456789abcdef"), None),
            Start::Another
        ));
        drop(starter);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_game_taking_anothers_place_waits_for_it_to_end() {
        let dir = temp_dir("takes-over");
        let old = alone(start_in(&dir, None, None));
        let ends = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(old);
        });
        let new = alone(start_in(&dir, None, Some(Duration::from_secs(5))));
        assert!(new.holds());
        ends.join().unwrap();
        // One that never ends: the new game shows it, after a while.
        let started = Instant::now();
        assert!(matches!(
            start_in(&dir, None, Some(Duration::from_millis(300))),
            Start::Another
        ));
        assert!(started.elapsed() >= Duration::from_millis(300));
        assert_eq!(new.asked(), Some(Ask::Show));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_program_the_game_starts_is_told_nothing_of_how_it_started() {
        let told = |command: &Command| -> Vec<(String, Option<String>)> {
            command
                .get_envs()
                .map(|(key, value)| {
                    (
                        key.to_string_lossy().into_owned(),
                        value.map(|value| value.to_string_lossy().into_owned()),
                    )
                })
                .collect()
        };
        let mut command = program("explorer");
        let said = told(&command);
        assert!(said.contains(&(CHILD.to_string(), None)));
        assert!(said.contains(&(TAKES_OVER.to_string(), None)));
        taking_over(&mut command, false);
        let said = told(&command);
        assert!(said.contains(&(CHILD.to_string(), None)));
        assert!(said.contains(&(TAKES_OVER.to_string(), Some("1".to_string()))));
        taking_over(&mut command, true);
        let said = told(&command);
        assert!(said.contains(&(TAKES_OVER.to_string(), Some(SAME_RIDER.to_string()))));
    }

    /// Every program the game starts goes through [`program`]: a game that
    /// passed on what it was told would start one that runs under no lock,
    /// or waits for nothing.
    #[test]
    fn the_game_starts_no_program_another_way() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut found = Vec::new();
        for dir in ["game/src", "godot/src"] {
            sources(&crates.join(dir), &mut found);
        }
        assert!(found.len() > 50, "{} sources", found.len());
        let mut other_ways = Vec::new();
        for file in found {
            if file.ends_with("instance.rs") {
                continue;
            }
            let text = fs::read_to_string(&file).unwrap();
            // Tests start what they like.
            let code = text.split("#[cfg(test)]\nmod tests").next().unwrap();
            if code.contains("Command::new(") {
                other_ways.push(file.display().to_string());
            }
        }
        assert!(other_ways.is_empty(), "{other_ways:?}");
    }

    fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                found.push(path);
            }
        }
    }
}
