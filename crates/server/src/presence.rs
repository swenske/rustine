//! Riding together: who is on the track, and where (see
//! `rustine_net::ride` for the contract).
//!
//! The server relays and nothing more: every game says where its rider
//! is, and gets back where the others said they were. What is relayed is
//! bounded first, and a rider has one seat: connecting again gives up the
//! earlier one.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::Response;
use futures::{SinkExt, StreamExt};
use rustine_net::ride::{
    ClientMessage, Position, Rider, RiderState, STATES_PER_SECOND, ServerMessage,
};
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::db::User;
use crate::error::{ApiError, ApiResult};
use crate::extract::{Auth, same_origin};
use crate::state::AppState;

/// Riders on the track at once.
const MAX_RIDERS: usize = 64;
/// Messages waiting for a game that reads slowly; beyond, it loses its
/// seat rather than hold everyone's memory.
const OUTBOX: usize = 64;
/// A game that says nothing for this long is gone.
const SILENCE: Duration = Duration::from_secs(30);
/// A word from the server at least this often, so that a game alone on
/// the track knows its connection lives.
const PING: Duration = Duration::from_secs(15);
/// Messages a game may send per second, with some slack.
const MESSAGES_PER_SECOND: u32 = STATES_PER_SECOND * 4;
const MAX_MESSAGE_BYTES: usize = 4096;

struct Seat {
    rider: Rider,
    user_id: i64,
    state: Option<RiderState>,
    outbox: mpsc::Sender<ServerMessage>,
}

#[derive(Default)]
struct Seats {
    last_id: u64,
    taken: HashMap<u64, Seat>,
    closed: bool,
}

impl Seats {
    /// Tells every rider but `except`; one that cannot take the message
    /// loses its seat.
    fn tell(&mut self, message: &ServerMessage, except: Option<u64>) {
        let mut gone = Vec::new();
        for (&id, seat) in &self.taken {
            if Some(id) != except && seat.outbox.try_send(message.clone()).is_err() {
                gone.push(id);
            }
        }
        for id in gone {
            self.vacate(id);
        }
    }

    /// Empties a seat and tells the others. Dropping its outbox is what
    /// ends the connection that held it.
    fn vacate(&mut self, id: u64) {
        if self.taken.remove(&id).is_some() {
            self.tell(&ServerMessage::Left { id }, None);
        }
    }
}

/// The track: one room for everyone, for now.
#[derive(Default)]
pub struct Room {
    seats: Mutex<Seats>,
}

impl Room {
    fn seats(&self) -> std::sync::MutexGuard<'_, Seats> {
        self.seats.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Seats a rider: its id and where its messages will come from, or
    /// nothing when the track is full or the server stops. The account's
    /// earlier seat, if any, is given up.
    pub fn join(&self, user: &User) -> Option<(u64, mpsc::Receiver<ServerMessage>)> {
        let mut seats = self.seats();
        if seats.closed {
            return None;
        }
        let earlier: Vec<u64> = seats
            .taken
            .iter()
            .filter(|(_, seat)| seat.user_id == user.id)
            .map(|(&id, _)| id)
            .collect();
        for id in earlier {
            seats.vacate(id);
        }
        if seats.taken.len() >= MAX_RIDERS {
            return None;
        }
        seats.last_id += 1;
        let id = seats.last_id;
        let rider = Rider {
            id,
            username: user.username.clone(),
            display_name: user.display_name.clone(),
            appearance: user.appearance.unwrap_or_default(),
            country: user.country.clone(),
        };
        let (outbox, inbox) = mpsc::channel(OUTBOX);
        let welcome = ServerMessage::Welcome {
            you: id,
            riders: seats
                .taken
                .values()
                .map(|seat| seat.rider.clone())
                .collect(),
        };
        // An empty outbox takes its first message.
        let _ = outbox.try_send(welcome);
        seats.tell(
            &ServerMessage::Joined {
                rider: rider.clone(),
            },
            None,
        );
        seats.taken.insert(
            id,
            Seat {
                rider,
                user_id: user.id,
                state: None,
                outbox,
            },
        );
        Some((id, inbox))
    }

    pub fn leave(&self, id: u64) {
        self.seats().vacate(id);
    }

    /// Takes an account off the track: disabled, deleted.
    pub fn remove_user(&self, user_id: i64) {
        let mut seats = self.seats();
        let theirs: Vec<u64> = seats
            .taken
            .iter()
            .filter(|(_, seat)| seat.user_id == user_id)
            .map(|(&id, _)| id)
            .collect();
        for id in theirs {
            seats.vacate(id);
        }
    }

    /// Records where a rider says it is.
    pub fn update(&self, id: u64, state: RiderState) {
        if let Some(seat) = self.seats().taken.get_mut(&id) {
            seat.state = Some(state.bounded());
        }
    }

    /// Tells every rider where the others are.
    pub fn relay(&self) {
        let mut seats = self.seats();
        let positions: Vec<Position> = seats
            .taken
            .iter()
            .filter_map(|(&id, seat)| seat.state.map(|state| Position { id, state }))
            .collect();
        if positions.is_empty() {
            return;
        }
        let mut gone = Vec::new();
        for (&id, seat) in &seats.taken {
            let others: Vec<Position> = positions.iter().filter(|p| p.id != id).copied().collect();
            if others.is_empty() {
                continue;
            }
            // A full outbox: this round is lost for that game, not its seat;
            // a closed one is a connection that is gone.
            if let Err(mpsc::error::TrySendError::Closed(_)) = seat
                .outbox
                .try_send(ServerMessage::States { riders: others })
            {
                gone.push(id);
            }
        }
        for id in gone {
            seats.vacate(id);
        }
    }

    /// Empties the track for good: the server is stopping.
    pub fn close(&self) {
        let mut seats = self.seats();
        seats.closed = true;
        seats.taken.clear();
    }

    #[cfg(test)]
    pub fn riders(&self) -> usize {
        self.seats().taken.len()
    }
}

/// Relays positions for as long as the server lives.
pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        let period = Duration::from_millis(1000 / u64::from(STATES_PER_SECOND));
        let mut tick = tokio::time::interval(period);
        loop {
            tick.tick().await;
            state.room().relay();
        }
    });
}

/// `GET /ride/ws`: the upgrade to the live channel, for a logged-in rider.
pub async fn connect(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    headers: HeaderMap,
    auth: Auth,
) -> ApiResult<Response> {
    // A browser sends its cookie with a WebSocket whatever page opens it:
    // with a cookie, only this site's own pages get on the track.
    if auth.by_cookie && !same_origin(&headers, &state) {
        return Err(ApiError::forbidden());
    }
    Ok(ws
        .max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| ride(socket, state, auth.user)))
}

async fn ride(socket: WebSocket, state: AppState, user: User) {
    let Some((id, mut inbox)) = state.room().join(&user) else {
        tracing::warn!(username = %user.username, "no seat on the track");
        return;
    };
    tracing::info!(username = %user.username, id, "rider on the track");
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
            message = inbox.recv() => {
                // No more messages: the seat was taken away.
                let Some(message) = message else { break };
                let Ok(json) = serde_json::to_string(&message) else { continue };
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
                        if second.1 > MESSAGES_PER_SECOND {
                            tracing::warn!(username = %user.username, "rider sends too much");
                            break;
                        }
                        // What does not read as a message is skipped: a
                        // newer game may say things this server ignores.
                        if let Ok(ClientMessage::State(rider)) = serde_json::from_str(text.as_str()) {
                            state.room().update(id, rider);
                        }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
            () = tokio::time::sleep_until(heard + SILENCE) => break,
        }
    }
    state.room().leave(id);
    let _ = sink.close().await;
    tracing::info!(username = %user.username, id, "rider off the track");
}

#[cfg(test)]
mod tests {
    use rustine_net::api::AccountState;

    use super::*;

    fn user(id: i64, name: &str) -> User {
        User {
            id,
            username: name.to_string(),
            display_name: name.to_uppercase(),
            is_admin: false,
            email: None,
            state: AccountState::Active,
            appearance: None,
            lang: None,
            country: None,
        }
    }

    fn at(distance_m: f64) -> RiderState {
        RiderState {
            distance_m,
            lateral_m: 1.0,
            heading: 0.0,
            speed_mps: 10.0,
            power_w: 200.0,
            cadence_rpm: 90.0,
        }
    }

    fn next(inbox: &mut mpsc::Receiver<ServerMessage>) -> Option<ServerMessage> {
        inbox.try_recv().ok()
    }

    #[test]
    fn riders_come_see_each_other_and_go() {
        let room = Room::default();
        let (lea, mut lea_inbox) = room.join(&user(1, "lea")).unwrap();
        assert_eq!(
            next(&mut lea_inbox),
            Some(ServerMessage::Welcome {
                you: lea,
                riders: vec![]
            })
        );
        let (tom, mut tom_inbox) = room.join(&user(2, "tom")).unwrap();
        let Some(ServerMessage::Welcome { you, riders }) = next(&mut tom_inbox) else {
            panic!("no welcome");
        };
        assert_eq!(you, tom);
        assert_eq!(riders.len(), 1);
        assert_eq!(riders[0].display_name, "LEA");
        let Some(ServerMessage::Joined { rider }) = next(&mut lea_inbox) else {
            panic!("lea was not told");
        };
        assert_eq!((rider.id, rider.username.as_str()), (tom, "tom"));

        // Nobody has said where they are: nothing to relay.
        room.relay();
        assert_eq!(next(&mut lea_inbox), None);
        // Each learns where the other is, never where they are themselves.
        room.update(lea, at(100.0));
        room.update(
            tom,
            RiderState {
                speed_mps: 900.0,
                ..at(250.0)
            },
        );
        room.relay();
        let Some(ServerMessage::States { riders }) = next(&mut lea_inbox) else {
            panic!("no states for lea");
        };
        assert_eq!(riders.len(), 1);
        assert_eq!(riders[0].id, tom);
        // What is relayed is what a bike can do.
        assert_eq!(riders[0].state.speed_mps, 40.0);
        let Some(ServerMessage::States { riders }) = next(&mut tom_inbox) else {
            panic!("no states for tom");
        };
        assert_eq!((riders[0].id, riders[0].state.distance_m), (lea, 100.0));

        room.leave(tom);
        assert_eq!(next(&mut lea_inbox), Some(ServerMessage::Left { id: tom }));
        // Its inbox ends: that is what closes its connection.
        assert_eq!(
            tom_inbox.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        );
        assert_eq!(room.riders(), 1);
    }

    #[test]
    fn one_seat_per_account() {
        let room = Room::default();
        let (first, mut first_inbox) = room.join(&user(1, "lea")).unwrap();
        let (_tom, mut tom_inbox) = room.join(&user(2, "tom")).unwrap();
        next(&mut tom_inbox);
        // Léa connects again, from another computer.
        let (second, mut second_inbox) = room.join(&user(1, "lea")).unwrap();
        assert_ne!(first, second);
        assert_eq!(room.riders(), 2);
        // The earlier connection is over; Tom saw one leave and one come.
        next(&mut first_inbox);
        next(&mut first_inbox);
        assert_eq!(
            first_inbox.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        );
        assert_eq!(
            next(&mut tom_inbox),
            Some(ServerMessage::Left { id: first })
        );
        assert!(matches!(
            next(&mut tom_inbox),
            Some(ServerMessage::Joined { .. })
        ));
        let Some(ServerMessage::Welcome { riders, .. }) = next(&mut second_inbox) else {
            panic!("no welcome");
        };
        assert_eq!(riders.len(), 1);

        // Taken off the track by an administrator.
        room.remove_user(1);
        assert_eq!(room.riders(), 1);
        assert_eq!(
            next(&mut tom_inbox),
            Some(ServerMessage::Left { id: second })
        );
    }

    #[test]
    fn the_track_has_a_size_and_an_end() {
        let room = Room::default();
        let mut inboxes = Vec::new();
        for n in 0..MAX_RIDERS as i64 {
            inboxes.push(room.join(&user(n, &format!("rider{n}"))).unwrap());
        }
        assert!(room.join(&user(1000, "late")).is_none());
        // A game that stopped reading loses its seat, the others stay.
        for _ in 0..OUTBOX * 2 {
            room.update(inboxes[1].0, at(1.0));
            room.relay();
        }
        // (Relayed states that do not fit are skipped; the roster's
        // messages are what a full outbox cannot miss.)
        room.leave(inboxes[2].0);
        assert!(room.riders() < MAX_RIDERS - 1);

        room.close();
        assert_eq!(room.riders(), 0);
        assert!(room.join(&user(1, "lea")).is_none());
    }
}
