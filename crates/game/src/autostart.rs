//! The game started with the computer, in the notification area
//! (`--tray`), where the settings say so (`config::Tray::at_login`): on
//! Windows a value of the user's `Run` key, which `reg.exe` writes (the
//! uninstaller takes it away); on Linux a desktop entry in the user's
//! `autostart` folder (freedesktop's Desktop Application Autostart). Both
//! name the game that was running when the box was ticked. At a start,
//! what the settings say is made true again: ticked and gone (the game
//! installed again), it is there again; unticked, it goes.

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
        if registered() != on {
            let _ = set(on);
        }
    });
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
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let icon = exe.with_file_name("rustine.png");
    let text = desktop_entry(exe, icon.exists().then_some(icon.as_path()));
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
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
    fn a_path_is_quoted_as_the_exec_key_reads_it() {
        assert_eq!(exec_quoted("/opt/rustine"), "\"/opt/rustine\"");
        assert_eq!(exec_quoted("/a b/100%"), "\"/a b/100%%\"");
        // `$` and `"` escaped by a backslash, which the file's strings
        // escape again.
        assert_eq!(exec_quoted("/x$y\"z"), r#""/x\\$y\\"z""#);
    }
}
