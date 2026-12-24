//! The roads a phone can name by their rooms (`rustine_net::ride`): the
//! server's shared routes and Listenbourg's own (`views::places`). Read
//! from the server every ten minutes at most, and kept in the app's
//! cache too, for a notification that says where someone rides, which
//! is worded without asking the server anything.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rustine_game::api::Client;
use rustine_game::folders;
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::{session, views};

/// How long what was read is good.
const AGAIN_AFTER: Duration = Duration::from_secs(600);

/// The rooms as they were last read: when, of which server.
struct Known {
    at: Instant,
    server: String,
    rooms: Vec<(String, String)>,
}

/// What is kept of them in the app's cache.
#[derive(Serialize, Deserialize)]
struct Kept {
    server: String,
    rooms: Vec<(String, String)>,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

fn path() -> Option<PathBuf> {
    Some(folders::cache()?.join("places.json"))
}

fn server() -> String {
    session::with(|session| session.kept.server.clone()).unwrap_or_default()
}

/// The rooms of the roads the phone can name, read from the server where
/// what it has is too old.
pub fn of(client: &Client, token: &str) -> Vec<(String, String)> {
    let server = server();
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(known) = known.as_ref()
        && known.server == server
        && known.at.elapsed() < AGAIN_AFTER
    {
        return known.rooms.clone();
    }
    let shares = session::with(|s| s.info.as_ref().is_some_and(|info| info.routes));
    let shared = if shares {
        client
            .shared_routes(token)
            .map_err(|e| warn!("routes: {}", e.message()))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let rooms = views::places(&shared);
    if !cfg!(test)
        && let (Some(path), Ok(json)) = (
            path(),
            serde_json::to_vec(&Kept {
                server: server.clone(),
                rooms: rooms.clone(),
            }),
        )
    {
        let _ = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, json));
    }
    *known = Some(Known {
        at: Instant::now(),
        server,
        rooms: rooms.clone(),
    });
    rooms
}

/// The same without asking the server: what was read last, in this run
/// or an earlier one, else Listenbourg's own roads alone.
pub fn kept() -> Vec<(String, String)> {
    let server = server();
    if let Some(known) = KNOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|known| known.server == server)
    {
        return known.rooms.clone();
    }
    path()
        .filter(|_| !cfg!(test))
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<Kept>(&bytes).ok())
        .filter(|kept| kept.server == server)
        .map_or_else(|| views::places(&[]), |kept| kept.rooms)
}
