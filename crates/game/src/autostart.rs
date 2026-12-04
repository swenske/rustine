//! The game started with the computer, in the notification area
//! (`--tray`), where the settings say so (`config::Tray::at_login`): on
//! Windows a value of the user's `Run` key, which `reg.exe` writes (the
//! uninstaller takes it away); on Linux a desktop entry in the user's
//! `autostart` folder (freedesktop's Desktop Application Autostart). Both
//! name the game that last started with the box ticked. At a start,
//! what the settings say is made true again: ticked, the start is
//! written again, naming this game (gone, it is there again; written by
//! a game moved since, or by another copy of it, it names this one);
//! unticked, it goes.

use std::path::Path;
#[cfg(not(windows))]
use std::path::PathBuf;

use tracing::{info, warn};

/// What the game is started with, to go straight to the notification
/// area.
pub const OPTION: &str = "--tray";

/// The game starts with the computer, or no longer does.
pub fn set(on: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let done = if on { register(&exe) } else { unregister() };
    match &done {
        Ok(()) => info!(on, "autostart: {}", exe.display()),
        Err(e) => warn!(on, "autostart: {e}"),
    }
    done
}

/// At a start: what the settings say made true, on a thread of its own.
pub fn keep(on: bool) {
    std::thread::spawn(move || {
        if let Some(on) = to_keep(on, registered) {
            let _ = set(on);
        }
    });
}

/// What a start does of the start with the computer: ticked, write it
/// again, whatever is there (what `reg.exe` says of it is in the
/// console's code page, which a path need not survive); unticked, take
/// it away if it is there, else nothing.
fn to_keep(on: bool, registered: impl FnOnce() -> bool) -> Option<bool> {
    if on {
        Some(true)
    } else {
        registered().then_some(false)
    }
}

/// What the start says, the game's path quoted for whoever reads it.
pub fn command_line(exe: &Path) -> String {
    format!("\"{}\" {OPTION}", exe.display())
}

#[cfg(windows)]
const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const VALUE: &str = "Rustine";

/// `reg.exe`, without a console window flashing by.
#[cfg(windows)]
fn reg(args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = crate::instance::program("reg")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("reg: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("reg {}: {status}", args.first().unwrap_or(&"")))
    }
}

#[cfg(windows)]
fn register(exe: &Path) -> Result<(), String> {
    let line = command_line(exe);
    reg(&["add", RUN, "/v", VALUE, "/t", "REG_SZ", "/d", &line, "/f"])
}

#[cfg(windows)]
fn unregister() -> Result<(), String> {
    if !registered() {
        return Ok(());
    }
    reg(&["delete", RUN, "/v", VALUE, "/f"])
}

#[cfg(windows)]
fn registered() -> bool {
    reg(&["query", RUN, "/v", VALUE]).is_ok()
}

/// The user's desktop entry that starts the game with the session.
#[cfg(not(windows))]
fn entry() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config.join("autostart").join("rustine.desktop"))
}

#[cfg(not(windows))]
fn register(exe: &Path) -> Result<(), String> {
    let path = entry().ok_or("no folder for the session's start")?;
    write_entry(&path, exe)
}

/// The desktop entry at `path` made to start `exe`: left alone where it
/// already says so.
#[cfg(not(windows))]
fn write_entry(path: &Path, exe: &Path) -> Result<(), String> {
    let icon = exe.with_file_name("rustine.png");
    let text = desktop_entry(exe, icon.exists().then_some(icon.as_path()));
    if std::fs::read_to_string(path).is_ok_and(|was| was == text) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(not(windows))]
fn unregister() -> Result<(), String> {
    match entry() {
        Some(path) if path.exists() => {
            std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(not(windows))]
fn registered() -> bool {
    entry().is_some_and(|path| path.exists())
}

/// The desktop entry that starts `exe` in the notification area.
pub fn desktop_entry(exe: &Path, icon: Option<&Path>) -> String {
    let mut text = format!(
        "[Desktop Entry]\nType=Application\nName=Rustine\nExec={} {OPTION}\nTerminal=false\n",
        exec_quoted(&exe.to_string_lossy())
    );
    if let Some(icon) = icon {
        text += &format!("Icon={}\n", icon.display());
    }
    text += "X-GNOME-Autostart-enabled=true\n";
    text
}

/// A path as the Exec key reads it: in double quotes, what they would
/// end or the shell would read escaped (`"`, `` ` ``, `$`, `\`), and
/// `%` doubled (the key's own fields).
fn exec_quoted(path: &str) -> String {
    let mut quoted = String::from("\"");
    for c in path.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                quoted.push('\\');
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    // A backslash is itself escaped once more in the file's strings.
    quoted.replace('\\', "\\\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_names_the_game_and_the_notification_area() {
        let exe = Path::new(r"C:\Users\Léa\AppData\Local\Programs\Rustine\rustine.exe");
        assert_eq!(
            command_line(exe),
            r#""C:\Users\Léa\AppData\Local\Programs\Rustine\rustine.exe" --tray"#
        );
        let entry = desktop_entry(
            Path::new("/home/léa/jeux/rustine/rustine"),
            Some(Path::new("/home/léa/jeux/rustine/rustine.png")),
        );
        assert!(entry.starts_with("[Desktop Entry]\nType=Application\nName=Rustine\n"));
        assert!(entry.contains("\nExec=\"/home/léa/jeux/rustine/rustine\" --tray\n"));
        assert!(entry.contains("\nIcon=/home/léa/jeux/rustine/rustine.png\n"));
        assert!(!desktop_entry(Path::new("/opt/rustine"), None).contains("Icon="));
    }

    #[test]
    fn ticked_the_start_names_this_game_whatever_was_there() {
        // Ticked: written again, without asking what is there (another
        // copy of the game may have written it).
        assert_eq!(to_keep(true, || unreachable!()), Some(true));
        assert_eq!(to_keep(false, || true), Some(false));
        assert_eq!(to_keep(false, || false), None);
    }

    #[cfg(not(windows))]
    #[test]
    fn an_entry_written_by_a_game_moved_since_names_this_one() {
        let dir = std::env::temp_dir().join(format!("rustine-autostart-{}", std::process::id()));
        let path = dir.join("autostart").join("rustine.desktop");
        write_entry(&path, Path::new("/old/place/rustine")).unwrap();
        write_entry(&path, Path::new("/new/place/rustine")).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\nExec=\"/new/place/rustine\" --tray\n"));
        assert!(!text.contains("/old/place"));
        // Said already: left alone.
        write_entry(&path, Path::new("/new/place/rustine")).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_path_is_quoted_as_the_exec_key_reads_it() {
        assert_eq!(exec_quoted("/opt/rustine"), "\"/opt/rustine\"");
        assert_eq!(exec_quoted("/a b/100%"), "\"/a b/100%%\"");
        // `$` and `"` escaped by a backslash, which the file's strings
        // escape again.
        assert_eq!(exec_quoted("/x$y\"z"), r#""/x\\$y\\"z""#);
    }
}
