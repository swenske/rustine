//! The pictures the Accueil shows before anyone is in: those of the home
//! page of the server the game goes to (`GET /home/shots`,
//! `rustine_net::home::Shown`), kept for each server so that the next
//! start shows them at once. Only paths of that server's own pictures are
//! taken ([`accepted`]), never an address elsewhere; a server that keeps
//! none, or older than the list (404), leaves the game showing its own
//! (`crates/godot`'s `assets/splash/`), and so does a game offline before
//! it has ever reached one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use rustine_net::home::{MAX_SHOT_BYTES, MAX_SHOTS, Shown};
use tracing::{debug, info};

use crate::api::{Client, normalize_server};

/// One of them, as the Accueil gets it: its file's bytes (a WebP or a
/// JPEG), and what it shows by language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Where the server serves it: the same picture is the same key.
    pub src: String,
    pub bytes: Vec<u8>,
    pub alts: BTreeMap<String, String>,
}

impl Picture {
    /// What it shows, in a language: none where it was not said.
    pub fn alt(&self, language: &str) -> Option<&str> {
        self.alts
            .get(language)
            .map(|alt| alt.trim())
            .filter(|alt| !alt.is_empty())
    }
}

/// The pictures of a server: those kept at the start, those that arrive.
pub struct HomeShots {
    /// The server's address, as the game reaches it; empty for none.
    server: String,
    arriving: Option<Receiver<Picture>>,
}

impl HomeShots {
    /// No server: the game's own pictures.
    pub fn none() -> Self {
        Self {
            server: String::new(),
            arriving: None,
        }
    }

    /// The pictures kept for `server`, at once, and its list asked for
    /// again on a thread: what comes new is taken by [`Self::arrived`].
    pub fn start(server: &str) -> (Self, Vec<Picture>) {
        let server = if server.trim().is_empty() {
            String::new()
        } else {
            normalize_server(server)
        };
        let Some(dir) = Some(&server)
            .filter(|server| !server.is_empty())
            .and_then(|server| kept_dir(server))
        else {
            return (Self::none(), Vec::new());
        };
        let kept = read_kept(&dir);
        let (sender, arriving) = channel();
        let asked = server.clone();
        let started = std::thread::Builder::new()
            .name("home pictures".into())
            .spawn(move || fetch(&asked, &dir, &sender));
        if let Err(e) = started {
            info!(%e, "home pictures: no thread to ask for them");
        }
        let shots = Self {
            server,
            arriving: Some(arriving),
        };
        (shots, kept)
    }

    /// The server whose pictures these are, as the game reaches it.
    pub fn server(&self) -> &str {
        &self.server
    }

    /// Those that came since last asked: new to this computer.
    pub fn arrived(&mut self) -> Vec<Picture> {
        let Some(arriving) = &self.arriving else {
            return Vec::new();
        };
        let mut arrived = Vec::new();
        loop {
            match arriving.try_recv() {
                Ok(picture) => arrived.push(picture),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.arriving = None;
                    break;
                }
            }
        }
        arrived
    }
}

/// Whether `src` is a path of the server's own pictures: under `/img/`,
/// in plain letters, digits and `._-`, no step up nor a query; never an
/// address, which a server could point anywhere.
pub fn accepted(src: &str) -> bool {
    let Some(rest) = src.strip_prefix("/img/") else {
        return false;
    };
    src.len() <= 200
        && rest
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
}

/// The file a picture is kept in: its path, flat (`img_shots_12.webp`).
fn file_name(src: &str) -> String {
    src.trim_start_matches('/').replace('/', "_")
}

/// Whether `bytes` are a picture the Accueil shows: a WebP or a JPEG.
pub fn is_picture(bytes: &[u8]) -> bool {
    let webp = bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP";
    let jpeg = bytes.starts_with(&[0xff, 0xd8, 0xff]);
    webp || jpeg
}

/// Where a server's pictures are kept: a folder of its own, named after
/// its address.
fn kept_dir(server: &str) -> Option<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", "Rustine")?;
    Some(dirs.data_local_dir().join("home").join(folder(server)))
}

/// A server's address as a folder's name: what is neither a letter, a
/// digit, a dot nor a dash becomes `_`.
fn folder(server: &str) -> String {
    let bare = server.split_once("://").map_or(server, |(_, rest)| rest);
    bare.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

const LIST: &str = "list.json";

/// The pictures kept in `dir`, in the order the server last gave them.
fn read_kept(dir: &Path) -> Vec<Picture> {
    let Ok(list) = std::fs::read(dir.join(LIST)) else {
        return Vec::new();
    };
    let list: Vec<Shown> = serde_json::from_slice(&list).unwrap_or_default();
    list.into_iter()
        .filter(|shot| accepted(&shot.src))
        .filter_map(|shot| {
            let bytes = std::fs::read(dir.join(file_name(&shot.src))).ok()?;
            is_picture(&bytes).then_some(Picture {
                src: shot.src,
                bytes,
                alts: shot.alts,
            })
        })
        .collect()
}

/// Asks `server` for its list, and the pictures not kept yet.
fn fetch(server: &str, dir: &Path, sender: &Sender<Picture>) {
    let client = Client::new(server);
    let list = match client.home_shots() {
        Ok(list) => list,
        Err(e) => {
            info!(%server, error = ?e, "home pictures: no list");
            return;
        }
    };
    let new = refresh(dir, list, |src| match client.website_picture(src) {
        Ok(bytes) => Some(bytes),
        Err(e) => {
            debug!(%src, error = ?e, "home pictures: one did not come");
            None
        }
    });
    info!(%server, new = new.len(), "home pictures: up to date");
    for picture in new {
        if sender.send(picture).is_err() {
            break;
        }
    }
}

/// Keeps in `dir` what the server's `list` names, each fetched once by
/// `fetch`, and lets go of what it names no more; says which pictures
/// are new to the folder.
fn refresh(
    dir: &Path,
    list: Vec<Shown>,
    mut fetch: impl FnMut(&str) -> Option<Vec<u8>>,
) -> Vec<Picture> {
    let list: Vec<Shown> = list
        .into_iter()
        .filter(|shot| accepted(&shot.src))
        .take(MAX_SHOTS)
        .collect();
    if std::fs::create_dir_all(dir).is_err() {
        return Vec::new();
    }
    let mut new = Vec::new();
    let mut kept = Vec::new();
    for shot in list {
        let file = dir.join(file_name(&shot.src));
        if !file.exists() {
            let Some(bytes) =
                fetch(&shot.src).filter(|bytes| bytes.len() <= MAX_SHOT_BYTES && is_picture(bytes))
            else {
                continue;
            };
            let written = file.with_extension("part");
            if std::fs::write(&written, &bytes).is_err()
                || std::fs::rename(&written, &file).is_err()
            {
                continue;
            }
            new.push(Picture {
                src: shot.src.clone(),
                bytes,
                alts: shot.alts.clone(),
            });
        }
        kept.push(shot);
    }
    if let Ok(json) = serde_json::to_vec(&kept) {
        let written = dir.join("list.part");
        if std::fs::write(&written, json).is_ok() {
            let _ = std::fs::rename(&written, dir.join(LIST));
        }
    }
    // What the server names no more.
    let named: Vec<String> = kept.iter().map(|shot| file_name(&shot.src)).collect();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("img_") && !named.contains(&name) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEBP: &[u8] = b"RIFF\x10\0\0\0WEBPVP8 tiny";
    const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 0, 0x10];

    fn shown(src: &str, fr: &str) -> Shown {
        Shown {
            src: src.into(),
            large: None,
            alts: [("fr".to_string(), fr.to_string())].into(),
        }
    }

    #[test]
    fn only_the_server_s_own_pictures_are_taken() {
        for src in [
            "/img/shots/12.webp",
            "/img/opening.webp",
            "/img/shots/3-2x.jpg",
        ] {
            assert!(accepted(src), "{src}");
        }
        for src in [
            "https://elsewhere.example/img/a.webp",
            "//elsewhere.example/img/a.webp",
            "/img/../api/v1/me",
            "/img/./a.webp",
            "/img//a.webp",
            "/img/",
            "/img/a.webp?x=1",
            "/img/a b.webp",
            "/api/v1/me",
            "img/a.webp",
            "/img/é.webp",
        ] {
            assert!(!accepted(src), "{src}");
        }
        assert!(!accepted(&format!("/img/{}.webp", "a".repeat(200))));
    }

    #[test]
    fn a_server_s_folder_is_named_after_its_address() {
        assert_eq!(folder("https://rustine.example.org"), "rustine.example.org");
        assert_eq!(folder("http://192.168.1.4:7425"), "192.168.1.4_7425");
        assert_eq!(
            folder("https://Club.Example/rustine"),
            "club.example_rustine"
        );
        assert_eq!(file_name("/img/shots/12.webp"), "img_shots_12.webp");
    }

    #[test]
    fn a_picture_is_a_webp_or_a_jpeg() {
        assert!(is_picture(WEBP) && is_picture(JPEG));
        assert!(
            !is_picture(b"<svg/>") && !is_picture(b"\x89PNG\r\n\x1a\n0000") && !is_picture(b"")
        );
    }

    #[test]
    fn what_a_server_shows_is_kept_and_fetched_once() {
        let dir = std::env::temp_dir().join(format!("rustine-home-shots-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut asked = Vec::new();
        let list = vec![
            shown("/img/shots/1.webp", "Un col"),
            shown("https://elsewhere.example/img/2.webp", "Ailleurs"),
            shown("/img/shots/3.jpg", "Un lac"),
            shown("/img/shots/4.webp", "Pas une image"),
        ];
        let new = refresh(&dir, list.clone(), |src| {
            asked.push(src.to_string());
            Some(match src {
                "/img/shots/1.webp" => WEBP.to_vec(),
                "/img/shots/3.jpg" => JPEG.to_vec(),
                _ => b"<html>".to_vec(),
            })
        });
        // Never the address elsewhere; what is no picture is let go.
        assert_eq!(
            asked,
            ["/img/shots/1.webp", "/img/shots/3.jpg", "/img/shots/4.webp"]
        );
        let srcs =
            |pictures: &[Picture]| pictures.iter().map(|p| p.src.clone()).collect::<Vec<_>>();
        assert_eq!(srcs(&new), ["/img/shots/1.webp", "/img/shots/3.jpg"]);
        assert_eq!(new[0].alt("fr"), Some("Un col"));
        assert_eq!(new[0].alt("de"), None);

        // At the next start, at once, in the server's order.
        let kept = read_kept(&dir);
        assert_eq!(kept, new);

        // Asked again: only what is new is fetched; what the server names
        // no more leaves the folder.
        let mut asked = Vec::new();
        let list = vec![
            shown("/img/shots/5.webp", "Un village"),
            shown("/img/shots/3.jpg", "Un lac"),
        ];
        let new = refresh(&dir, list, |src| {
            asked.push(src.to_string());
            Some(WEBP.to_vec())
        });
        assert_eq!(asked, ["/img/shots/5.webp"]);
        assert_eq!(srcs(&new), ["/img/shots/5.webp"]);
        assert_eq!(
            srcs(&read_kept(&dir)),
            ["/img/shots/5.webp", "/img/shots/3.jpg"]
        );
        assert!(!dir.join("img_shots_1.webp").exists());

        // A server that keeps none any more: none kept.
        assert!(refresh(&dir, Vec::new(), |_| None).is_empty());
        assert!(read_kept(&dir).is_empty());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_server_no_pictures() {
        let (mut shots, kept) = HomeShots::start("  ");
        assert!(kept.is_empty() && shots.server().is_empty());
        assert!(shots.arrived().is_empty());
    }
}
