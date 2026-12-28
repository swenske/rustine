//! A rider's phone as a remote for their game (see `rustine_net::remote`
//! for the contract).
//!
//! The server relays between an account's own game and its own phones,
//! and nothing more: what the game says of its ride goes to that
//! account's phones, what a phone asks goes to that account's game, and
//! nothing of either is kept, logged, or reaches anyone else. An account
//! has one game there, the latest to come, and a few phones; each is told
//! who else of the account is there, whenever that changes.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use futures::{SinkExt, StreamExt};
use rustine_net::api::ErrorCode;
use rustine_net::remote::{PHONES, ROLE_QUERY, Role, STATUS_PER_SECOND, Word};
use serde::Deserialize;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::db::User;
use crate::error::{ApiError, ApiResult};
use crate::extract::{Auth, same_origin};
use crate::state::AppState;

/// Words waiting for an end that reads slowly: beyond, what a game says
/// of its ride is let go (the next says it again), and an end that misses
/// anything else loses its seat.
const OUTBOX: usize = 32;
/// An end that says nothing for this long is gone.
const SILENCE: Duration = Duration::from_secs(30);
/// A word from the server at least this often, so that a quiet end knows
/// its connection lives.
const PING: Duration = Duration::from_secs(15);
/// Words of an end that go by in a second, with some slack; those beyond
/// are let go: a network that stalled gives back at once what was said
/// meanwhile, and games up to 0.102 on Windows said ten seconds of their
/// ride at a time.
const WORDS_PER_SECOND: u32 = STATUS_PER_SECOND * 4 + 8;
/// An end that says this many in a second is not one of ours: it loses
/// its seat.
const FLOOD: u32 = WORDS_PER_SECOND * 20;
const MAX_MESSAGE_BYTES: usize = 4096;

struct Seat {
    id: u64,
    role: Role,
    /// Dropping it is what ends the seat's connection.
    outbox: mpsc::Sender<Word>,
}

#[derive(Default)]
struct Seats {
    next: u64,
    /// The seats of each account, by its number, the oldest first.
    of: HashMap<i64, Vec<Seat>>,
}

/// The games and the phones there, account by account.
#[derive(Default)]
pub struct Remotes {
    seats: Mutex<Seats>,
}

impl Remotes {
    fn seats(&self) -> std::sync::MutexGuard<'_, Seats> {
        self.seats.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A seat for a game or a phone of `user`: its number, and what it is
    /// to hear. A game takes the place of the account's game there; a
    /// phone too many, that of its oldest phone.
    pub fn join(&self, user: i64, role: Role) -> (u64, mpsc::Receiver<Word>) {
        let (outbox, inbox) = mpsc::channel(OUTBOX);
        let mut seats = self.seats();
        seats.next += 1;
        let id = seats.next;
        let own = seats.of.entry(user).or_default();
        let room = match role {
            Role::Game => 1,
            Role::Phone => PHONES,
        };
        while own.iter().filter(|seat| seat.role == role).count() >= room {
            let Some(oldest) = own.iter().position(|seat| seat.role == role) else {
                break;
            };
            own.remove(oldest);
        }
        own.push(Seat { id, role, outbox });
        tell_there(own);
        (id, inbox)
    }

    /// The seat `id` of `user` is gone.
    pub fn leave(&self, user: i64, id: u64) {
        let mut seats = self.seats();
        let Some(own) = seats.of.get_mut(&user) else {
            return;
        };
        let before = own.len();
        own.retain(|seat| seat.id != id);
        if own.len() != before {
            tell_there(own);
        }
        if own.is_empty() {
            seats.of.remove(&user);
        }
    }

    /// What the seat `id` of `user` said: a game's word goes to the
    /// account's phones, a phone's to its game; nothing else goes by.
    pub fn say(&self, user: i64, id: u64, word: Word) {
        let mut seats = self.seats();
        let Some(own) = seats.of.get_mut(&user) else {
            return;
        };
        let Some(from) = own.iter().find(|seat| seat.id == id).map(|seat| seat.role) else {
            return;
        };
        if !word.said_by(from) {
            return;
        }
        let to = match from {
            Role::Game => Role::Phone,
            Role::Phone => Role::Game,
        };
        let again = matches!(word, Word::Status(_));
        let before = own.len();
        own.retain(|seat| {
            if seat.role != to {
                return true;
            }
            match seat.outbox.try_send(word.clone()) {
                Ok(()) => true,
                // Where the ride stands is said again in a moment.
                Err(mpsc::error::TrySendError::Full(_)) => again,
                Err(mpsc::error::TrySendError::Closed(_)) => false,
            }
        });
        if own.len() != before {
            tell_there(own);
        }
    }
}

/// Tells each seat of an account who of it is there.
fn tell_there(own: &[Seat]) {
    let game = own.iter().any(|seat| seat.role == Role::Game);
    let phones = own.iter().filter(|seat| seat.role == Role::Phone).count() as u32;
    for seat in own {
        let _ = seat.outbox.try_send(Word::There { game, phones });
    }
}

/// Which end connects.
#[derive(Debug, Deserialize)]
pub struct Which {
    #[serde(rename = "as")]
    role: Option<String>,
}

/// `GET /remote/ws?as=game|phone`: the upgrade to the remote's channel,
/// for a session.
pub async fn connect(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    headers: HeaderMap,
    auth: Auth,
    Query(which): Query<Which>,
) -> ApiResult<Response> {
    // A browser sends its cookie with a WebSocket whatever page opens it:
    // with a cookie, only this site's own pages may.
    if auth.by_cookie && !same_origin(&headers, &state) {
        return Err(ApiError::forbidden());
    }
    let Some(role) = which.role.as_deref().and_then(Role::from_key) else {
        return Err(ApiError::bad_request(
            ErrorCode::WrongState,
            format!("{ROLE_QUERY}: game or phone"),
        ));
    };
    Ok(ws
        .max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| relay(socket, state, auth.user, role)))
}

async fn relay(socket: WebSocket, state: AppState, user: User, role: Role) {
    let (id, mut inbox) = state.remotes().join(user.id, role);
    tracing::info!(username = %user.username, id, role = role.key(), "remote on");
    let (mut sink, mut stream) = socket.split();
    let mut heard = Instant::now();
    let mut second = (Instant::now(), 0u32);
    let mut ping = tokio::time::interval_at(Instant::now() + PING, PING);
    loop {
        tokio::select! {
            _ = ping.tick() => {
                if sink.send(Message::Ping(Default::default())).await.is_err() {
                    break;
                }
            }
            word = inbox.recv() => {
                // No more words: the seat was taken away.
                let Some(word) = word else { break };
                let Ok(json) = serde_json::to_string(&word) else { continue };
                if sink.send(Message::Text(json.into())).await.is_err() {
                    break;
                }
            }
            frame = stream.next() => {
                let Some(Ok(frame)) = frame else { break };
                heard = Instant::now();
                match frame {
                    Message::Text(text) => {
                        if second.0.elapsed() >= Duration::from_secs(1) {
                            second = (Instant::now(), 0);
                        }
                        second.1 += 1;
                        if second.1 > FLOOD {
                            tracing::warn!(username = %user.username, "a remote says too much");
                            break;
                        }
                        if second.1 > WORDS_PER_SECOND {
                            continue;
                        }
                        // What does not read as a word is skipped: the
                        // other end may be newer.
                        if let Ok(word) = serde_json::from_str::<Word>(text.as_str()) {
                            state.remotes().say(user.id, id, word);
                        }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
            () = tokio::time::sleep_until(heard + SILENCE) => break,
        }
    }
    state.remotes().leave(user.id, id);
    let _ = sink.close().await;
    tracing::info!(username = %user.username, id, role = role.key(), "remote off");
}

#[cfg(test)]
mod tests {
    use rustine_net::remote::{Command, Done, Status};

    use super::*;

    fn next(inbox: &mut mpsc::Receiver<Word>) -> Option<Word> {
        inbox.try_recv().ok()
    }

    fn there(game: bool, phones: u32) -> Option<Word> {
        Some(Word::There { game, phones })
    }

    fn status(power_w: u16) -> Word {
        Word::Status(Box::new(Status {
            riding: true,
            power_w: Some(power_w),
            ..Status::default()
        }))
    }

    #[test]
    fn a_game_and_its_phone_hear_each_other_and_nobody_else() {
        let remotes = Remotes::default();
        let (lea, tom) = (1, 2);
        let (game, mut game_inbox) = remotes.join(lea, Role::Game);
        assert_eq!(next(&mut game_inbox), there(true, 0));
        let (phone, mut phone_inbox) = remotes.join(lea, Role::Phone);
        assert_eq!(next(&mut game_inbox), there(true, 1));
        assert_eq!(next(&mut phone_inbox), there(true, 1));
        // Another account's phone: nothing of Léa's reaches it.
        let (other, mut other_inbox) = remotes.join(tom, Role::Phone);
        assert_eq!(next(&mut other_inbox), there(false, 1));

        remotes.say(lea, game, status(210));
        assert_eq!(next(&mut phone_inbox), Some(status(210)));
        assert_eq!(next(&mut game_inbox), None);
        assert_eq!(next(&mut other_inbox), None);

        remotes.say(lea, phone, Word::Command(Command::Shift { by: 1 }));
        assert_eq!(
            next(&mut game_inbox),
            Some(Word::Command(Command::Shift { by: 1 }))
        );
        assert_eq!(next(&mut phone_inbox), None);
        // Tom's phone asks: there is no game of his to hear it, and Léa's
        // does not.
        remotes.say(tom, other, Word::Command(Command::End));
        assert_eq!(next(&mut game_inbox), None);

        remotes.say(
            lea,
            game,
            Word::Done {
                done: Done::PhotoKept,
            },
        );
        assert_eq!(
            next(&mut phone_inbox),
            Some(Word::Done {
                done: Done::PhotoKept
            })
        );
        // The game goes: its phone is told.
        remotes.leave(lea, game);
        assert_eq!(next(&mut phone_inbox), there(false, 1));
    }

    #[test]
    fn each_end_says_only_its_own_and_a_seat_only_its_accounts() {
        let remotes = Remotes::default();
        let (game, mut game_inbox) = remotes.join(1, Role::Game);
        let (phone, mut phone_inbox) = remotes.join(1, Role::Phone);
        next(&mut game_inbox);
        next(&mut game_inbox);
        next(&mut phone_inbox);
        // A phone that says where a ride stands, a game that asks, either
        // saying who is there: let go.
        remotes.say(1, phone, status(999));
        remotes.say(1, game, Word::Command(Command::End));
        remotes.say(
            1,
            phone,
            Word::There {
                game: false,
                phones: 9,
            },
        );
        remotes.say(1, phone, Word::Command(Command::Unknown));
        assert_eq!(next(&mut game_inbox), None);
        assert_eq!(next(&mut phone_inbox), None);
        // A seat's number under another account's says nothing there.
        let (_, mut other_inbox) = remotes.join(2, Role::Game);
        next(&mut other_inbox);
        remotes.say(2, phone, Word::Command(Command::End));
        assert_eq!(next(&mut other_inbox), None);
        assert_eq!(next(&mut game_inbox), None);
    }

    #[test]
    fn an_account_has_one_game_and_a_few_phones() {
        let remotes = Remotes::default();
        let (_, mut first_inbox) = remotes.join(1, Role::Game);
        let (second, mut second_inbox) = remotes.join(1, Role::Game);
        // The game that came first lost its seat: its channel is closed
        // once what it was told is read.
        while let Ok(_word) = first_inbox.try_recv() {}
        assert!(matches!(
            first_inbox.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
        assert_eq!(next(&mut second_inbox), there(true, 0));

        let mut phones: Vec<_> = (0..PHONES + 1)
            .map(|_| remotes.join(1, Role::Phone))
            .collect();
        // The oldest phone gave its seat to the one too many.
        let (_, oldest) = &mut phones[0];
        while let Ok(_word) = oldest.try_recv() {}
        assert!(matches!(
            oldest.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
        let (_, newest) = phones.last_mut().unwrap();
        assert_eq!(next(newest), there(true, PHONES as u32));
        // The game's word reaches every phone seated.
        remotes.say(1, second, status(180));
        for (_, inbox) in phones.iter_mut().skip(1) {
            while let Some(word) = next(inbox) {
                if word == status(180) {
                    break;
                }
            }
        }
    }

    #[test]
    fn a_phone_that_reads_slowly_misses_statuses_not_its_seat() {
        let remotes = Remotes::default();
        let (game, _game_inbox) = remotes.join(1, Role::Game);
        let (_, mut phone_inbox) = remotes.join(1, Role::Phone);
        for k in 0..(OUTBOX as u16 * 2) {
            remotes.say(1, game, status(k));
        }
        // Still seated: the next word goes through once it read.
        while next(&mut phone_inbox).is_some() {}
        remotes.say(1, game, status(250));
        assert_eq!(next(&mut phone_inbox), Some(status(250)));
    }
}
