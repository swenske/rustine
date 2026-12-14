//! Where the game keeps what it keeps: its settings, its data and its
//! cache. On Linux and Windows the system's usual folders say it
//! (`~/.config/rustine`, `~/.local/share/rustine`, `~/.cache/rustine`;
//! `AppData\Roaming\Rustine\config`, `AppData\Local\Rustine\data` and
//! `…\cache`). Android has none of them: the system gives each game a
//! folder of its own, and one for its cache, which the shell says once,
//! before anything is read (`given`).

use std::path::PathBuf;
use std::sync::OnceLock;

use directories::ProjectDirs;

/// The folders the system gave the game, where it gives some.
struct Given {
    files: PathBuf,
    cache: PathBuf,
}

static GIVEN: OnceLock<Given> = OnceLock::new();

/// The system gives the game `files` for what it keeps and `cache` for
/// what it may lose: what the game keeps goes there from now on. Said
/// once, at the start; said again, it changes nothing.
pub fn given(files: PathBuf, cache: PathBuf) {
    let _ = GIVEN.set(Given { files, cache });
}

fn usual() -> Option<ProjectDirs> {
    ProjectDirs::from("", "", "Rustine")
}

/// The game's settings, and what goes with them (its routes, its secrets
/// where the system keeps none).
pub fn config() -> Option<PathBuf> {
    match GIVEN.get() {
        Some(given) => Some(given.files.join("config")),
        None => usual().map(|dirs| dirs.config_dir().to_path_buf()),
    }
}

/// What the game keeps that is not a setting: its rides, its log, what it
/// made or downloaded.
pub fn data() -> Option<PathBuf> {
    match GIVEN.get() {
        Some(given) => Some(given.files.join("data")),
        None => usual().map(|dirs| dirs.data_local_dir().to_path_buf()),
    }
}

/// What the game may lose: it fetches it again.
pub fn cache() -> Option<PathBuf> {
    match GIVEN.get() {
        Some(given) => Some(given.cache.clone()),
        None => usual().map(|dirs| dirs.cache_dir().to_path_buf()),
    }
}

/// A file's place as its player reads it. On Android the system's window
/// gives a document's address (`content://…/document/primary%3ADocuments%2Fkey.txt`):
/// its folder and name, as the tablet's files show them
/// (`Documents/key.txt`).
pub fn shown(path: &std::path::Path) -> String {
    let whole = path.display().to_string();
    let Some(document) = whole
        .strip_prefix("content://")
        .and_then(|rest| rest.rsplit('/').next())
    else {
        return whole;
    };
    let decoded = percent_decoded(document);
    match decoded.split_once(':') {
        Some((_, place)) if !place.is_empty() => place.to_string(),
        _ => decoded,
    }
}

/// `%XX` made the byte it stands for, as UTF-8.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_is_shown_as_its_folder_and_name() {
        let path = std::path::Path::new(
            "content://com.android.externalstorage.documents/document/primary%3ADocuments%2Frustine-recovery-key%20(1).txt",
        );
        assert_eq!(shown(path), "Documents/rustine-recovery-key (1).txt");
        assert_eq!(
            shown(std::path::Path::new("/home/léa/Documents/clé.txt")),
            "/home/léa/Documents/clé.txt"
        );
        assert_eq!(
            shown(std::path::Path::new(
                "content://downloads/document/caf%C3%A9.txt"
            )),
            "café.txt"
        );
        assert_eq!(
            shown(std::path::Path::new("content://x/document/50%")),
            "50%"
        );
    }

    /// The game's tests run with the system's folders: none is given
    /// there, and they are the usual ones.
    #[test]
    fn the_usual_folders_where_none_is_given() {
        let Some(dirs) = usual() else {
            return;
        };
        assert_eq!(config().as_deref(), Some(dirs.config_dir()));
        assert_eq!(data().as_deref(), Some(dirs.data_local_dir()));
        assert_eq!(cache().as_deref(), Some(dirs.cache_dir()));
    }
}
