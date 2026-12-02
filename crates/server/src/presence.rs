//! Riding together: who is on the track or on a route, and where (see
//! `rustine_net::ride` for the contract).
//!
//! The server relays and nothing more: every game says where its rider
//! is, and gets back where the others said they were. What is relayed is
//! bounded first, and a rider has one seat: connecting again gives up the
//! earlier one. A seat is on the track, or in a route's room (named by a
//! digest of the route, which tells the server nothing of it): riders
//! hear only those of their own.
//!
//! But the virtual riders (`virtual_riders.rs`), which the server plays
//! back in a room for the games that ask (`?virtual=1`), from the moment
//! the first of them says where its rider is, around them, until the
//! last of them leaves: each rides its outing once and leaves, and
//! another comes in its place.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use axum::Json;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use futures::{SinkExt, StreamExt};
use rustine_net::api::ErrorCode;
use rustine_net::ride::{
    ClientMessage, EMOTE_EVERY_S, Emote, Position, Rider, RiderState, RoomCount, STATES_PER_SECOND,
    ServerMessage, track_room, valid_room,
};
use serde::Deserialize;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::db::{self, User};
use crate::error::{ApiError, ApiResult};
use crate::extract::{Auth, same_origin};
use crate::state::AppState;
use crate::virtual_riders::{self, Dice, Outings, Pack};

/// Riders on the track and the routes at once.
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
    /// The route's room; none on the track.
    room: Option<String>,
    state: Option<RiderState>,
    outbox: mpsc::Sender<ServerMessage>,
    /// When it last sent a sign that went on.
    emoted: Option<Instant>,
    /// Whether its game asked for the virtual riders of its room.
    virtual_riders: bool,
}

#[derive(Default)]
struct Seats {
    last_id: u64,
    taken: HashMap<u64, Seat>,
    closed: bool,
    /// The virtual riders of each room where a game asked for them.
    packs: HashMap<Option<String>, Pack>,
}

impl Seats {
    /// Whether a game of `room` still asks for its virtual riders.
    fn asked_in(&self, room: &Option<String>) -> bool {
        self.taken
            .values()
            .any(|seat| seat.virtual_riders && seat.room == *room)
    }

    /// Tells the games of `room` that asked for its virtual riders; one
    /// that cannot take the message loses its seat.
    fn tell_asking(&mut self, room: &Option<String>, message: &ServerMessage) {
        let gone: Vec<u64> = self
            .taken
            .iter()
            .filter(|(_, seat)| seat.virtual_riders && seat.room == *room)
            .filter(|(_, seat)| seat.outbox.try_send(message.clone()).is_err())
            .map(|(&id, _)| id)
            .collect();
        for id in gone {
            self.vacate(id);
        }
    }

    /// The virtual riders of `room` set off, if they have.
    fn virtual_of(&self, room: &Option<String>) -> Vec<Rider> {
        self.packs
            .get(room)
            .map(|pack| pack.bots.iter().map(|bot| bot.rider.clone()).collect())
            .unwrap_or_default()
    }

    /// Tells every rider of `room` but `except`; one that cannot take the
    /// message loses its seat.
    fn tell(&mut self, room: Option<&str>, message: &ServerMessage, except: Option<u64>) {
        let mut gone = Vec::new();
        for (&id, seat) in &self.taken {
            if Some(id) != except
                && seat.room.as_deref() == room
                && seat.outbox.try_send(message.clone()).is_err()
            {
                gone.push(id);
            }
        }
        for id in gone {
            self.vacate(id);
        }
    }

    /// Empties a seat and tells the others of its room. Dropping its
    /// outbox is what ends the connection that held it. The virtual
    /// riders of its room go with the last game that asked for them.
    fn vacate(&mut self, id: u64) {
        if let Some(seat) = self.taken.remove(&id) {
            self.tell(seat.room.as_deref(), &ServerMessage::Left { id }, None);
            if !self.asked_in(&seat.room) {
                self.packs.remove(&seat.room);
            }
        }
    }
}

/// The track and the routes' rooms: every seat of the server.
#[derive(Default)]
pub struct Room {
    seats: Mutex<Seats>,
}

impl Room {
    fn seats(&self) -> std::sync::MutexGuard<'_, Seats> {
        self.seats.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Seats a rider on the track, or in a route's `room`: its id and
    /// where its messages will come from, or nothing when the seats are
    /// all taken or the server stops. The account's earlier seat, if any,
    /// is given up.
    pub fn join(
        &self,
        user: &User,
        room: Option<String>,
    ) -> Option<(u64, mpsc::Receiver<ServerMessage>)> {
        self.seat(user, room, None)
    }

    /// As [`Room::join`], for a game that asks for the virtual riders of
    /// its room: those already riding there are welcomed with the others;
    /// where there are none, they are made of `outings` (the room's,
    /// [`outings_of`]), to set off once the rider says where it is.
    pub fn join_asking(
        &self,
        user: &User,
        room: Option<String>,
        outings: Outings,
    ) -> Option<(u64, mpsc::Receiver<ServerMessage>)> {
        self.seat(user, room, Some(outings))
    }

    /// Whether `room` has its virtual riders already: none to make.
    fn has_pack(&self, room: &Option<String>) -> bool {
        self.seats().packs.contains_key(room)
    }

    fn seat(
        &self,
        user: &User,
        room: Option<String>,
        outings: Option<Outings>,
    ) -> Option<(u64, mpsc::Receiver<ServerMessage>)> {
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
            virtual_rider: false,
        };
        let asks = outings.is_some();
        if let Some(outings) = outings
            && !seats.packs.contains_key(&room)
            && let Some(pack) = Pack::new(
                outings,
                room.is_none(),
                std::time::Instant::now(),
                Dice::fresh(),
            )
        {
            seats.packs.insert(room.clone(), pack);
        }
        let (outbox, inbox) = mpsc::channel(OUTBOX);
        let mut riders: Vec<Rider> = seats
            .taken
            .values()
            .filter(|seat| seat.room == room)
            .map(|seat| seat.rider.clone())
            .collect();
        if asks {
            riders.extend(seats.virtual_of(&room));
        }
        let welcome = ServerMessage::Welcome { you: id, riders };
        // An empty outbox takes its first message.
        let _ = outbox.try_send(welcome);
        seats.tell(
            room.as_deref(),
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
                room,
                state: None,
                outbox,
                emoted: None,
                virtual_riders: asks,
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

    /// Who rides now and said where: each by their user name, the room
    /// of their route (none on the track) and their last word. What
    /// those who follow them are told (`api/social.rs`' `riding`).
    pub fn riding(&self) -> Vec<(String, Option<String>, RiderState)> {
        self.seats()
            .taken
            .values()
            .filter_map(|seat| Some((seat.rider.username.clone(), seat.room.clone(), seat.state?)))
            .collect()
    }

    /// Records where a rider says it is. The first word of a game that
    /// asks for its room's virtual riders sets them off around it, and
    /// tells every game that asks of them.
    pub fn update(&self, id: u64, state: RiderState) {
        let mut seats = self.seats();
        let Some(seat) = seats.taken.get_mut(&id) else {
            return;
        };
        let state = state.bounded();
        seat.state = Some(state);
        let (room, asks) = (seat.room.clone(), seat.virtual_riders);
        let Seats { last_id, packs, .. } = &mut *seats;
        let Some(pack) = packs
            .get_mut(&room)
            .filter(|pack| asks && !pack.set_off_yet())
        else {
            return;
        };
        let came = pack.set_off(state.distance_m, std::time::Instant::now(), last_id);
        tracing::info!(
            riders = came.len(),
            on_a_route = room.is_some(),
            "virtual riders off"
        );
        for rider in came {
            seats.tell_asking(&room, &ServerMessage::Joined { rider });
        }
    }

    /// How many ride each room now, and the virtual riders with them:
    /// every room someone rides, the track's by its board's name.
    pub fn rooms(&self) -> Vec<RoomCount> {
        let seats = self.seats();
        let mut counts: HashMap<Option<String>, u32> = HashMap::new();
        for seat in seats.taken.values() {
            *counts.entry(seat.room.clone()).or_default() += 1;
        }
        let mut rooms: Vec<RoomCount> = counts
            .into_iter()
            .map(|(room, riders)| RoomCount {
                virtual_riders: seats.packs.get(&room).map_or(0, |p| p.bots.len() as u32),
                room: room.unwrap_or_else(track_room),
                riders,
            })
            .collect();
        rooms.sort_by(|a, b| a.room.cmp(&b.room));
        rooms
    }

    /// A rider's sign, to the others of their room: one every
    /// [`EMOTE_EVERY_S`] at most, the rest let go.
    pub fn emote(&self, id: u64, emote: Emote) {
        let mut seats = self.seats();
        let Some(seat) = seats.taken.get_mut(&id) else {
            return;
        };
        if seat
            .emoted
            .is_some_and(|at| at.elapsed() < Duration::from_secs_f32(EMOTE_EVERY_S))
        {
            return;
        }
        seat.emoted = Some(Instant::now());
        let room = seat.room.clone();
        for (&other, seat) in &seats.taken {
            if other != id && seat.room == room {
                // A full outbox loses the sign, not the seat.
                let _ = seat.outbox.try_send(ServerMessage::Emote { id, emote });
            }
        }
    }

    /// Tells every rider where the others of their room are (and its
    /// virtual riders, to the games that asked, who first hear of those
    /// whose outing is over and leave, and of those who come instead).
    pub fn relay(&self) {
        self.relay_at(std::time::Instant::now());
    }

    fn relay_at(&self, now: std::time::Instant) {
        let mut seats = self.seats();
        let mut turned = Vec::new();
        {
            let Seats {
                taken,
                packs,
                last_id,
                ..
            } = &mut *seats;
            for (room, pack) in packs.iter_mut().filter(|(_, pack)| pack.set_off_yet()) {
                let riders_m: Vec<f64> = taken
                    .values()
                    .filter(|seat| seat.room == *room)
                    .filter_map(|seat| seat.state.map(|state| state.distance_m))
                    .collect();
                let (left, came) = pack.turnover(now, last_id, &riders_m);
                if !left.is_empty() || !came.is_empty() {
                    turned.push((room.clone(), left, came));
                }
            }
        }
        for (room, left, came) in turned {
            for id in left {
                seats.tell_asking(&room, &ServerMessage::Left { id });
            }
            for rider in came {
                seats.tell_asking(&room, &ServerMessage::Joined { rider });
            }
        }
        let ridden: HashMap<Option<String>, Vec<Position>> = seats
            .packs
            .iter()
            .filter(|(_, pack)| pack.set_off_yet())
            .map(|(room, pack)| (room.clone(), pack.states(now)))
            .collect();
        let positions: Vec<(Option<&str>, Position)> = seats
            .taken
            .iter()
            .filter_map(|(&id, seat)| {
                seat.state
                    .map(|state| (seat.room.as_deref(), Position { id, state }))
            })
            .collect();
        if positions.is_empty() && ridden.is_empty() {
            return;
        }
        let mut gone = Vec::new();
        for (&id, seat) in &seats.taken {
            let mut others: Vec<Position> = positions
                .iter()
                .filter(|(room, p)| p.id != id && *room == seat.room.as_deref())
                .map(|(_, p)| *p)
                .collect();
            if seat.virtual_riders
                && let Some(theirs) = ridden.get(&seat.room)
            {
                others.extend_from_slice(theirs);
            }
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
        seats.packs.clear();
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

#[derive(Deserialize)]
pub struct Where {
    /// A route's room (`rustine_net::ride::route_room`); none, the track.
    route: Option<String>,
    /// `1`: the game asks for the room's virtual riders.
    #[serde(rename = "virtual")]
    virtual_riders: Option<String>,
}

/// What a room's virtual riders are made of: the whole rides of its
/// board (the track's, `room` none) kept as they came, and its laps, that
/// ride on; none where they do not read. Read under the database's lock,
/// opened after it.
fn outings_of(state: &AppState, room: Option<&str>) -> Outings {
    let board = room.map_or_else(track_room, str::to_string);
    let kept = {
        let db = state.db();
        db::virtual_laps(&db, &board, virtual_riders::LAPS_LOOKED_AT).and_then(|laps| {
            let rides = db::virtual_rides(
                &db,
                &board,
                virtual_riders::SHORTEST_RIDE_S,
                virtual_riders::RIDES_LOOKED_AT,
            )?;
            Ok((laps, rides))
        })
    };
    let (laps, rides) = match kept {
        Ok(kept) => kept,
        Err(e) => {
            tracing::warn!("the outings of a room do not read: {e:#}");
            return Outings::default();
        }
    };
    let traces = laps
        .iter()
        .filter_map(|data| crate::api::expand_trace(data).ok())
        .collect();
    let rides = rides
        .iter()
        .filter_map(|(from_m, data)| {
            let samples = crate::api::expand_samples(data).ok()?;
            virtual_riders::ride(*from_m, &samples.distance_dm)
        })
        .map(std::sync::Arc::new)
        .collect();
    Outings {
        rides,
        laps: virtual_riders::usable(traces),
    }
}

/// `GET /ride/rooms`: how many ride each room now, and the virtual riders
/// with them (`rustine_net::ride::RoomCount`), for a member.
pub async fn rooms(State(state): State<AppState>, _auth: Auth) -> Json<Vec<RoomCount>> {
    Json(state.room().rooms())
}

/// `GET /ride/ws`: the upgrade to the live channel, for a logged-in rider,
/// on the track or in the room of a route (`?route=`).
pub async fn connect(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    headers: HeaderMap,
    auth: Auth,
    Query(place): Query<Where>,
) -> ApiResult<Response> {
    // A browser sends its cookie with a WebSocket whatever page opens it:
    // with a cookie, only this site's own pages get on the track.
    if auth.by_cookie && !same_origin(&headers, &state) {
        return Err(ApiError::forbidden());
    }
    let room = place.route;
    if room.as_deref().is_some_and(|room| !valid_room(room)) {
        return Err(ApiError::bad_request(
            ErrorCode::WrongState,
            "not the room of a route",
        ));
    }
    let asks = place.virtual_riders.as_deref() == Some("1");
    Ok(ws
        .max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| ride(socket, state, auth.user, room, asks)))
}

async fn ride(socket: WebSocket, state: AppState, user: User, room: Option<String>, asks: bool) {
    let on_a_route = room.is_some();
    let joined = if asks {
        // Read away from the server's threads, and only for a room
        // without them yet.
        let outings = if state.room().has_pack(&room) {
            Outings::default()
        } else {
            let (state, room) = (state.clone(), room.clone());
            tokio::task::spawn_blocking(move || outings_of(&state, room.as_deref()))
                .await
                .unwrap_or_default()
        };
        state.room().join_asking(&user, room, outings)
    } else {
        state.room().join(&user, room)
    };
    let Some((id, mut inbox)) = joined else {
        tracing::warn!(username = %user.username, "no seat to ride on");
        return;
    };
    tracing::info!(username = %user.username, id, on_a_route, "rider on");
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
                        match serde_json::from_str(text.as_str()) {
                            Ok(ClientMessage::State(rider)) => state.room().update(id, rider),
                            Ok(ClientMessage::Emote { emote }) => state.room().emote(id, emote),
                            Err(_) => {}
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
    tracing::info!(username = %user.username, id, "rider off");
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
            first_name: None,
            last_name: None,
            named_at: None,
            region: None,
            strava_url: None,
            avatar: None,
            birth_year: None,
            sex: None,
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
            at_s: None,
        }
    }

    fn next(inbox: &mut mpsc::Receiver<ServerMessage>) -> Option<ServerMessage> {
        inbox.try_recv().ok()
    }

    #[test]
    fn riders_come_see_each_other_and_go() {
        let room = Room::default();
        let (lea, mut lea_inbox) = room.join(&user(1, "lea"), None).unwrap();
        assert_eq!(
            next(&mut lea_inbox),
            Some(ServerMessage::Welcome {
                you: lea,
                riders: vec![]
            })
        );
        let (tom, mut tom_inbox) = room.join(&user(2, "tom"), None).unwrap();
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
    fn a_sign_goes_to_the_others_of_the_room_and_not_too_often() {
        let room = Room::default();
        let lac = Some("a".repeat(64));
        let (lea, mut lea_inbox) = room.join(&user(1, "lea"), lac.clone()).unwrap();
        let (_, mut tom_inbox) = room.join(&user(2, "tom"), lac).unwrap();
        let (_, mut max_inbox) = room.join(&user(3, "max"), None).unwrap();
        while next(&mut lea_inbox).is_some() {}
        while next(&mut tom_inbox).is_some() {}
        while next(&mut max_inbox).is_some() {}
        room.emote(lea, Emote::Wave);
        assert_eq!(
            next(&mut tom_inbox),
            Some(ServerMessage::Emote {
                id: lea,
                emote: Emote::Wave
            })
        );
        // Not back to its sender, nor to another room.
        assert_eq!(next(&mut lea_inbox), None);
        assert_eq!(next(&mut max_inbox), None);
        // Another at once is let go.
        room.emote(lea, Emote::Fire);
        assert_eq!(next(&mut tom_inbox), None);
        // A rider who is not there sends nothing.
        room.emote(999, Emote::Fire);
        assert_eq!(next(&mut tom_inbox), None);
    }

    #[test]
    fn riders_meet_only_those_of_their_room() {
        let room = Room::default();
        let lac = Some("a".repeat(64));
        let col = Some("b".repeat(64));
        let (lea, mut lea_inbox) = room.join(&user(1, "lea"), lac.clone()).unwrap();
        let (_, mut tom_inbox) = room.join(&user(2, "tom"), None).unwrap();
        let (max, mut max_inbox) = room.join(&user(3, "max"), col).unwrap();
        // Each alone in their room: nobody to welcome, nobody told.
        for inbox in [&mut lea_inbox, &mut tom_inbox, &mut max_inbox] {
            let Some(ServerMessage::Welcome { riders, .. }) = next(inbox) else {
                panic!("no welcome");
            };
            assert!(riders.is_empty());
            assert_eq!(next(inbox), None);
        }
        // Inès rides Léa's route: they meet, and only they.
        let (ines, mut ines_inbox) = room.join(&user(4, "ines"), lac).unwrap();
        let Some(ServerMessage::Welcome { riders, .. }) = next(&mut ines_inbox) else {
            panic!("no welcome");
        };
        assert_eq!(riders.len(), 1);
        assert_eq!(riders[0].id, lea);
        assert!(matches!(
            next(&mut lea_inbox),
            Some(ServerMessage::Joined { .. })
        ));
        assert_eq!(next(&mut tom_inbox), None);
        assert_eq!(next(&mut max_inbox), None);
        for (id, at_m) in [(lea, 100.0), (ines, 120.0), (max, 5000.0)] {
            room.update(id, at(at_m));
        }
        room.relay();
        let Some(ServerMessage::States { riders }) = next(&mut ines_inbox) else {
            panic!("no states for ines");
        };
        assert_eq!((riders.len(), riders[0].id), (1, lea));
        // Max is alone on his route; Tom said nothing and hears nothing.
        assert_eq!(next(&mut max_inbox), None);
        assert_eq!(next(&mut tom_inbox), None);
        room.leave(lea);
        assert_eq!(next(&mut ines_inbox), Some(ServerMessage::Left { id: lea }));
        assert_eq!(next(&mut tom_inbox), None);
    }

    /// Laps of a route 8 km long at 30 km/h, from its line.
    fn laps() -> Outings {
        let lap: Vec<u32> = (0..=960).map(|s| (s * 250 / 3).min(80_000)).collect();
        Outings {
            rides: Vec::new(),
            laps: virtual_riders::usable(vec![lap]),
        }
    }

    #[test]
    fn virtual_riders_ride_for_those_who_ask_while_they_ride() {
        let room = Room::default();
        let lac = Some("a".repeat(64));
        let (lea, mut lea_inbox) = room
            .join_asking(&user(1, "lea"), lac.clone(), laps())
            .unwrap();
        // Nobody yet: they set off once Léa says where she is.
        assert_eq!(
            next(&mut lea_inbox),
            Some(ServerMessage::Welcome {
                you: lea,
                riders: vec![]
            })
        );
        assert_eq!(room.rooms()[0].virtual_riders, 0);
        room.update(lea, at(2_000.0));
        let mut came = Vec::new();
        while let Some(ServerMessage::Joined { rider }) = next(&mut lea_inbox) {
            assert!(rider.virtual_rider);
            came.push(rider.id);
        }
        assert_eq!(came.len(), 3);
        // Tom rides it too, without them; Max with them, at once.
        let (tom, mut tom_inbox) = room.join(&user(2, "tom"), lac.clone()).unwrap();
        let Some(ServerMessage::Welcome { riders, .. }) = next(&mut tom_inbox) else {
            panic!("no welcome");
        };
        assert_eq!(riders.len(), 1);
        let (max, mut max_inbox) = room
            .join_asking(&user(3, "max"), lac.clone(), laps())
            .unwrap();
        let Some(ServerMessage::Welcome { riders, .. }) = next(&mut max_inbox) else {
            panic!("no welcome");
        };
        assert_eq!(riders.len(), 5, "Léa, Tom and three virtual riders");
        while next(&mut lea_inbox).is_some() {}
        while next(&mut tom_inbox).is_some() {}
        room.update(tom, at(2_100.0));
        room.update(max, at(2_200.0));
        room.relay();
        let Some(ServerMessage::States { riders }) = next(&mut lea_inbox) else {
            panic!("no states for Léa");
        };
        assert_eq!(riders.len(), 2 + 3);
        let Some(ServerMessage::States { riders }) = next(&mut tom_inbox) else {
            panic!("no states for Tom");
        };
        assert_eq!(riders.len(), 2, "none of them for Tom");
        assert_eq!(
            room.rooms(),
            vec![RoomCount {
                room: "a".repeat(64),
                riders: 3,
                virtual_riders: 3
            }]
        );
        // They stay while Max rides, and go with him.
        room.leave(lea);
        assert_eq!(room.rooms()[0].virtual_riders, 3);
        room.leave(max);
        assert_eq!(room.rooms()[0].virtual_riders, 0);
        // None on the track, where there are no laps.
        let (ines, _inbox) = room
            .join_asking(&user(4, "ines"), None, Outings::default())
            .unwrap();
        room.update(ines, at(10.0));
        assert!(room.rooms().iter().all(|count| count.virtual_riders == 0));
        assert!(room.rooms().iter().any(|count| count.room == track_room()));
    }

    #[test]
    fn a_virtual_rider_leaves_once_its_outing_is_over_and_another_comes() {
        let room = Room::default();
        let lac = Some("a".repeat(64));
        let (lea, mut lea_inbox) = room
            .join_asking(&user(1, "lea"), lac.clone(), laps())
            .unwrap();
        let (tom, mut tom_inbox) = room.join(&user(2, "tom"), lac.clone()).unwrap();
        room.update(lea, at(2_000.0));
        room.update(tom, at(2_100.0));
        let mut first = Vec::new();
        while let Some(message) = next(&mut lea_inbox) {
            if let ServerMessage::Joined { rider } = message
                && rider.virtual_rider
            {
                first.push(rider.id);
            }
        }
        assert_eq!(first.len(), 3);
        while next(&mut tom_inbox).is_some() {}
        // A lap of 8 km at 30 km/h takes 16 minutes: by then each has
        // ridden its own and left, once.
        let start = std::time::Instant::now();
        room.relay_at(start + Duration::from_secs(1_000));
        let mut left = Vec::new();
        while let Some(message) = next(&mut lea_inbox) {
            if let ServerMessage::Left { id } = message {
                left.push(id);
            }
        }
        left.sort_unstable();
        first.sort_unstable();
        assert_eq!(left, first);
        assert!(room.rooms()[0].virtual_riders < 3);
        // Others come in their place, a little later, new.
        room.relay_at(start + Duration::from_secs(1_100));
        let mut came = Vec::new();
        while let Some(message) = next(&mut lea_inbox) {
            if let ServerMessage::Joined { rider } = message {
                assert!(rider.virtual_rider && !first.contains(&rider.id));
                came.push(rider.id);
            }
        }
        assert_eq!(came.len(), 3);
        assert_eq!(room.rooms()[0].virtual_riders, 3);
        // Tom, who did not ask for them, heard of none of it.
        while let Some(message) = next(&mut tom_inbox) {
            assert!(
                !matches!(
                    message,
                    ServerMessage::Joined { .. } | ServerMessage::Left { .. }
                ),
                "{message:?}"
            );
        }
    }

    #[test]
    fn one_seat_per_account() {
        let room = Room::default();
        let (first, mut first_inbox) = room.join(&user(1, "lea"), None).unwrap();
        let (_tom, mut tom_inbox) = room.join(&user(2, "tom"), None).unwrap();
        next(&mut tom_inbox);
        // Léa connects again, from another computer.
        let (second, mut second_inbox) = room.join(&user(1, "lea"), None).unwrap();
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
            inboxes.push(room.join(&user(n, &format!("rider{n}")), None).unwrap());
        }
        assert!(room.join(&user(1000, "late"), None).is_none());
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
        assert!(room.join(&user(1, "lea"), None).is_none());
    }
}
