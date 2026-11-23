//! The routes the server shares with its members (`rustine_net::routes`):
//! fetched when a session starts, kept on this computer server by server
//! (`routes/<server>/` in the data directory, beside the rides), and
//! listed with this computer's own routes.
//!
//! What to fetch and what to drop is worked out from the server's list
//! and what is here (`plan`). A file is written beside its place and
//! renamed once it is the one listed, byte for byte, so a route on the
//! disk is always whole. So are the routes' posters (`poster.rs`), beside
//! their files, kept as listed. A route of this computer and one of the
//! server with the same name and length are listed once: this computer's.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use directories::ProjectDirs;
use flate2::read::GzDecoder;
use rustine_net::routes::{Poster, SharedRoute};
use sha2::{Digest, Sha256};
use tracing::{info, warn};

use crate::api::{Client, normalize_server};
use crate::i18n::Lang;
use crate::poster;
use crate::route::Found;

/// How far fetching has gone, as the thread doing it says.
#[derive(Default)]
struct Progress {
    /// Routes to download, and how many of them are done.
    total: usize,
    done: usize,
    /// What is on the disk changed: the list is to be made again.
    changed: bool,
    finished: bool,
    failed: bool,
}

#[derive(Default)]
pub struct Shared {
    /// The session the routes were last asked for: server and token.
    asked: Option<(String, String)>,
    /// The fetching under way.
    job: Option<Arc<Mutex<Progress>>>,
    /// The last fetching did not end well: the page of routes tries again.
    failed: bool,
    /// The server whose routes are listed.
    listed: Option<String>,
}

/// Where all servers' routes are kept.
pub fn root() -> Option<PathBuf> {
    ProjectDirs::from("", "", "Rustine").map(|dirs| dirs.data_local_dir().join("routes"))
}

/// Where a server's routes are kept.
pub fn dir_of(server: &str) -> Option<PathBuf> {
    root().map(|root| root.join(folder(server)))
}

/// A server's address as a directory's name: `rustine.example.org`,
/// `localhost_7425`.
pub fn folder(server: &str) -> String {
    let address = normalize_server(server);
    let host = address
        .split_once("://")
        .map_or(address.as_str(), |(_, rest)| rest)
        .trim_end_matches('/');
    host.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

pub fn file_of(dir: &Path, id: i64) -> PathBuf {
    dir.join(format!("{id}.route.json"))
}

const INDEX: &str = "index.json";

/// What a server's directory holds: the routes as they were listed, those
/// whose file is there.
pub fn kept(dir: &Path) -> Vec<SharedRoute> {
    let index: Vec<SharedRoute> = fs::read(dir.join(INDEX))
        .ok()
        .and_then(|json| serde_json::from_slice(&json).ok())
        .unwrap_or_default();
    index
        .into_iter()
        .filter(|route| file_of(dir, route.id).is_file())
        .collect()
}

pub fn keep(dir: &Path, routes: &[SharedRoute]) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(routes).map_err(|e| e.to_string())?;
    let part = dir.join("index.part");
    fs::write(&part, json)
        .and_then(|()| fs::rename(&part, dir.join(INDEX)))
        .map_err(|e| e.to_string())
}

/// What a fetching does.
#[derive(Debug, PartialEq)]
struct Plan {
    /// Listed, and not here as listed: new, or replaced on the server.
    fetch: Vec<SharedRoute>,
    /// Here, and no longer listed.
    drop: Vec<i64>,
}

fn plan(kept: &[SharedRoute], listed: &[SharedRoute]) -> Plan {
    Plan {
        fetch: listed
            .iter()
            .filter(|route| {
                !kept
                    .iter()
                    .any(|k| k.id == route.id && k.sha256 == route.sha256)
            })
            .cloned()
            .collect(),
        drop: kept
            .iter()
            .filter(|k| !listed.iter().any(|route| route.id == k.id))
            .map(|k| k.id)
            .collect(),
    }
}

/// Lists the routes kept for a server with this computer's, in place of
/// any server's listed before.
pub fn list(found: &mut Vec<Found>, dir: &Path) {
    if let Some(root) = root() {
        found.retain(|found| !found.path.starts_with(&root));
    }
    let shared = kept(dir).into_iter().map(|route| Found {
        path: file_of(dir, route.id),
        name: route.name,
        length_m: route.length_m,
        climb_m: route.climb_m,
        country: route.country,
        // Its file may be there, or not yet: its overview will say.
        unpaved: None,
        author: route.author,
    });
    merge(found, shared);
}

/// Whether two routes are the same one: their names, and their lengths
/// within a few metres.
fn same(name: &str, length_m: f32, other: &str, other_m: f32) -> bool {
    name == other && (length_m - other_m).abs() < 10.0
}

/// The server's copy of a route this computer has too, which is listed
/// in its place: what has the server's poster beside it.
pub fn twin(dir: &Path, name: &str, length_m: f32) -> Option<PathBuf> {
    kept(dir)
        .into_iter()
        .find(|route| same(&route.name, route.length_m, name, length_m))
        .map(|route| file_of(dir, route.id))
}

/// Adds a server's routes to this computer's: one of the same name and
/// length is already there, and says whose track it was if the server's
/// does.
pub fn merge(found: &mut Vec<Found>, shared: impl IntoIterator<Item = Found>) {
    for route in shared {
        let same = |f: &Found| same(&f.name, f.length_m, &route.name, route.length_m);
        match found.iter_mut().find(|f| same(f)) {
            Some(twin) => {
                if twin.author.is_none() {
                    twin.author = route.author;
                }
            }
            None => found.push(route),
        }
    }
}

impl Shared {
    /// At start, what was fetched from the server last used: there is no
    /// need to be online to ride it.
    pub fn list_kept(&mut self, server: Option<&str>, found: &mut Vec<Found>) {
        let Some(server) = server else {
            return;
        };
        if let Some(dir) = dir_of(server) {
            list(found, &dir);
            self.listed = Some(server.to_string());
        }
    }

    /// Fetches the routes when a session starts on a server that shares
    /// some (`shares`: a member logged in on one that does).
    pub fn start(
        &mut self,
        shares: bool,
        server: Option<&str>,
        token: Option<&str>,
        found: &mut Vec<Found>,
    ) {
        if self.job.is_some() || !shares {
            return;
        }
        let (Some(server), Some(token)) = (server.map(str::to_string), token.map(str::to_string))
        else {
            return;
        };
        let session = (server.clone(), token.clone());
        if self.asked.as_ref() == Some(&session) {
            return;
        }
        self.asked = Some(session);
        let Some(dir) = dir_of(&server) else {
            return;
        };
        if self.listed.as_deref() != Some(server.as_str()) {
            // Another server's routes are not this one's.
            list(found, &dir);
            self.listed = Some(server.clone());
        }
        let progress = Arc::new(Mutex::new(Progress::default()));
        self.job = Some(progress.clone());
        std::thread::spawn(move || {
            let result = fetch_all(&server, &token, &dir, &progress);
            if let Err(e) = &result {
                warn!("routes of the server: {e}");
            }
            if let Ok(mut progress) = progress.lock() {
                progress.finished = true;
                progress.failed = result.is_err();
            }
        });
    }

    /// How far fetching went (`fetching`: how many of how many, while it
    /// goes), and what arrived listed.
    pub fn follow(&mut self, found: &mut Vec<Found>, fetching: &mut Option<(usize, usize)>) {
        let Some(job) = self.job.clone() else {
            return;
        };
        let Ok(mut progress) = job.lock() else {
            return;
        };
        *fetching =
            (!progress.finished && progress.total > 0).then_some((progress.done, progress.total));
        if std::mem::take(&mut progress.changed)
            && let Some(dir) = self.listed.as_deref().and_then(dir_of)
        {
            list(found, &dir);
        }
        if progress.finished {
            self.failed = progress.failed;
            drop(progress);
            self.job = None;
        }
    }

    /// A fetching that went wrong is tried again when the routes are
    /// looked at.
    pub fn try_again(&mut self) {
        if self.failed && self.job.is_none() {
            self.failed = false;
            self.asked = None;
        }
    }
}

/// Brings a server's routes here: what it lists, as it lists it.
fn fetch_all(
    server: &str,
    token: &str,
    dir: &Path,
    progress: &Mutex<Progress>,
) -> Result<(), String> {
    let report = |change: &dyn Fn(&mut Progress)| {
        if let Ok(mut progress) = progress.lock() {
            change(&mut progress);
        }
    };
    let listed = Client::new(server)
        .shared_routes(token)
        .map_err(|e| e.message())?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut here = kept(dir);
    let plan = plan(&here, &listed);
    if !plan.drop.is_empty() {
        for id in &plan.drop {
            let file = file_of(dir, *id);
            for lang in Lang::ALL {
                if let Some(poster) = poster::beside(&file, lang) {
                    let _ = fs::remove_file(poster);
                }
            }
            let _ = fs::remove_file(file);
        }
        here.retain(|route| !plan.drop.contains(&route.id));
        keep(dir, &here)?;
        report(&|p| p.changed = true);
    }
    report(&|p| p.total = plan.fetch.len());
    let client = Client::downloading(server);
    let mut failed = 0;
    for route in plan.fetch {
        match fetch(&client, token, dir, &route) {
            Ok(()) => {
                info!("route of the server: {} ({} bytes)", route.name, route.size);
                here.retain(|r| r.id != route.id);
                here.push(route);
                keep(dir, &here)?;
                report(&|p| p.changed = true);
            }
            Err(e) => {
                warn!("route of the server {}: {e}", route.name);
                failed += 1;
            }
        }
        report(&|p| p.done += 1);
    }
    // The posters of the routes here, as listed: one not here as listed
    // comes, one no longer listed goes. One that does not come waits for
    // the next session; its route is ridden all the same.
    let mut posters_changed = false;
    for route in &mut here {
        let Some(listed) = listed.iter().find(|l| l.id == route.id) else {
            continue;
        };
        let file = file_of(dir, route.id);
        let mut kept = Vec::new();
        for lang in Lang::ALL {
            let Some(path) = poster::beside(&file, lang) else {
                continue;
            };
            match listed.posters.iter().find(|p| p.lang == lang.code()) {
                None => {
                    let _ = fs::remove_file(&path);
                }
                Some(poster) if is_listed(&path, poster) => kept.push(poster.clone()),
                Some(poster) => match fetch_poster(&client, token, &path, route.id, poster) {
                    Ok(()) => {
                        info!("poster of {} in {}", route.name, poster.lang);
                        kept.push(poster.clone());
                    }
                    Err(e) => warn!("poster of {} in {}: {e}", route.name, poster.lang),
                },
            }
        }
        if route.posters != kept {
            route.posters = kept;
            posters_changed = true;
        }
    }
    if posters_changed {
        keep(dir, &here)?;
    }
    if failed > 0 {
        return Err(format!("{failed} route(s) not fetched"));
    }
    Ok(())
}

/// Whether the picture at `path` is the poster listed, byte for byte.
fn is_listed(path: &Path, poster: &Poster) -> bool {
    fs::read(path).is_ok_and(|bytes| {
        bytes.len() as u64 == poster.size && fingerprint(&bytes) == poster.sha256
    })
}

fn fingerprint(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn fetch_poster(
    client: &Client,
    token: &str,
    path: &Path,
    id: i64,
    poster: &Poster,
) -> Result<(), String> {
    let bytes = client
        .shared_poster(token, id, &poster.lang)
        .map_err(|e| e.message())?;
    if bytes.len() as u64 != poster.size || fingerprint(&bytes) != poster.sha256 {
        return Err("not the poster the server lists".to_string());
    }
    let part = path.with_extension("part");
    let written = fs::write(&part, &bytes).and_then(|()| fs::rename(&part, path));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written.map_err(|e| e.to_string())
}

fn fetch(client: &Client, token: &str, dir: &Path, route: &SharedRoute) -> Result<(), String> {
    let gz = client
        .shared_route(token, route.id)
        .map_err(|e| e.message())?;
    let json = unpack(&gz, route)?;
    let file = file_of(dir, route.id);
    let part = file.with_extension("part");
    let written = fs::write(&part, &json).and_then(|()| fs::rename(&part, &file));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written.map_err(|e| e.to_string())
}

/// The file a server sent, if it is the one it lists.
pub fn unpack(gz: &[u8], route: &SharedRoute) -> Result<Vec<u8>, String> {
    let mut json = Vec::new();
    // One byte more than listed shows as a wrong size.
    GzDecoder::new(gz)
        .take(route.size + 1)
        .read_to_end(&mut json)
        .map_err(|e| e.to_string())?;
    let sha256: String = Sha256::digest(&json)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if json.len() as u64 != route.size || sha256 != route.sha256 {
        return Err("not the file the server lists".to_string());
    }
    Ok(json)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::*;

    fn shared(id: i64, sha256: &str) -> SharedRoute {
        SharedRoute {
            id,
            name: format!("Route {id}"),
            country: Some("FR".into()),
            length_m: 12_000.0,
            climb_m: 150.0,
            sha256: sha256.into(),
            size: 10,
            updated_at: 1_770_000_000,
            author: None,
            posters: Vec::new(),
        }
    }

    #[test]
    fn what_is_new_or_replaced_is_fetched_what_went_is_dropped() {
        let kept = [shared(1, "aa"), shared(2, "bb"), shared(3, "cc")];
        let listed = [shared(1, "aa"), shared(2, "b2"), shared(4, "dd")];
        assert_eq!(
            plan(&kept, &listed),
            Plan {
                fetch: vec![shared(2, "b2"), shared(4, "dd")],
                drop: vec![3],
            }
        );
        let nothing = Plan {
            fetch: vec![],
            drop: vec![],
        };
        assert_eq!(plan(&listed, &listed), nothing);
    }

    #[test]
    fn a_server_is_a_folder() {
        assert_eq!(folder("rustine.example.org"), "rustine.example.org");
        assert_eq!(
            folder("https://Rustine.Example.org/"),
            "rustine.example.org"
        );
        assert_eq!(folder("localhost:7425"), "localhost_7425");
        assert_eq!(folder("http://192.0.2.7:7425"), "192.0.2.7_7425");
    }

    #[test]
    fn this_computers_route_is_listed_rather_than_the_servers() {
        let found = |path: &str, name: &str, length_m: f32| Found {
            path: PathBuf::from(path),
            name: name.into(),
            length_m,
            climb_m: 100.0,
            country: None,
            unpaved: None,
            author: None,
        };
        let mut list = vec![found("mine/a.json", "Col", 8000.0)];
        // The server's says whose track it was: this computer's twin too.
        let community = Found {
            author: Some("Léa".to_string()),
            ..found("server/1.route.json", "Col", 8004.0)
        };
        merge(
            &mut list,
            [
                community,
                found("server/2.route.json", "Col", 9500.0),
                found("server/3.route.json", "Vallée", 20_000.0),
            ],
        );
        let paths: Vec<_> = list.iter().map(|f| f.path.to_str().unwrap()).collect();
        assert_eq!(
            paths,
            ["mine/a.json", "server/2.route.json", "server/3.route.json"]
        );
        assert_eq!(list[0].author.as_deref(), Some("Léa"));
    }

    #[test]
    fn only_the_file_listed_is_taken() {
        let json = br#"{"format":1}"#.to_vec();
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&json).unwrap();
        let gz = gz.finish().unwrap();
        let sha256: String = Sha256::digest(&json)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let mut route = shared(1, &sha256);
        route.size = json.len() as u64;
        assert_eq!(unpack(&gz, &route).unwrap(), json);
        route.size -= 1;
        assert!(unpack(&gz, &route).is_err());
        route.size += 1;
        route.sha256 = "00".repeat(32);
        assert!(unpack(&gz, &route).is_err());
        assert!(unpack(b"not gzip", &route).is_err());
    }

    #[test]
    fn a_poster_is_kept_only_as_listed() {
        let dir = std::env::temp_dir().join(format!("rustine-posters-kept-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("1.poster.fr.webp");
        let listed = Poster {
            lang: "fr".into(),
            sha256: fingerprint(b"picture"),
            size: 7,
        };
        assert!(!is_listed(&path, &listed), "not there");
        fs::write(&path, b"picture").unwrap();
        assert!(is_listed(&path, &listed));
        fs::write(&path, b"another").unwrap();
        assert!(!is_listed(&path, &listed), "another picture");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_route_of_this_computer_has_the_poster_of_its_twin_on_the_server() {
        let dir = std::env::temp_dir().join(format!("rustine-twin-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(file_of(&dir, 4), "{}").unwrap();
        keep(&dir, &[shared(4, "aa")]).unwrap();
        // The same name, a length a few metres off: the server's copy.
        assert_eq!(twin(&dir, "Route 4", 12_004.0), Some(file_of(&dir, 4)));
        assert_eq!(twin(&dir, "Route 4", 13_000.0), None);
        assert_eq!(twin(&dir, "Route 5", 12_000.0), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_index_keeps_only_what_is_on_the_disk() {
        let dir = std::env::temp_dir().join(format!("rustine-shared-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(file_of(&dir, 1), "{}").unwrap();
        keep(&dir, &[shared(1, "aa"), shared(2, "bb")]).unwrap();
        assert_eq!(kept(&dir), vec![shared(1, "aa")]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
