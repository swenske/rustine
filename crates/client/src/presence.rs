//! Riding together: the others on the track, as the server relays them
//! (see `rustine_net::ride`).
//!
//! A thread holds the connection for as long as the ride lasts, and tries
//! again when it drops. The game tells it where its rider is, a few times
//! a second, and draws the others where they said they were, a little
//! further: between two messages a rider keeps its speed.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Mutex;
use std::sync::mpsc::{self, TryRecvError};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy_egui::egui::{self, Align2, Color32, FontId};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use rustine_net::api::PREFIX;
use rustine_net::ride::{
    ClientMessage, PATH, Rider as Who, RiderState, STATES_PER_SECOND, ServerMessage,
};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::http::header::AUTHORIZATION;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error as WsError, HandshakeError, Message, WebSocket};

use crate::api::normalize_server;
use crate::config::Config;
use crate::ride::{self, RideOrigin, RideSession};
use crate::rider::{self, Colors, Rig};
use crate::scene::{MainCamera, RiderMaterial};
use crate::velodrome::LAP_M;
use crate::{Args, Screen};

/// How long a rider is drawn riding on after its last word, seconds.
const KEEPS_GOING_S: f64 = 1.5;
/// Further than this from where it says it is, a rider is put there at
/// once rather than brought there, metres.
const SNAP_M: f64 = 25.0;
/// How quickly what is drawn closes in on what was said, 1/s.
const CATCH_UP: f32 = 5.0;
/// Names are shown above the riders closer than this, metres.
const NAMES_WITHIN_M: f32 = 120.0;
/// Where a rider's head is, from the ground between its wheels: up the
/// bike and towards its front, metres.
const HEAD_M: (f32, f32) = (1.5, 0.3);
/// How far above its head a rider's name floats, metres.
const NAME_ABOVE_M: f32 = 0.45;
/// A ride that has not gone further than this is still on the start
/// line: seconds and metres.
const START: (f64, f64) = (5.0, 10.0);
/// Letters of a name shown on the track.
const NAME_CHARS: usize = 24;

/// For reaching the server, and for each of the handshakes that follow.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the thread waits for the server's word before looking at what
/// the game has to say.
const POLL: Duration = Duration::from_millis(40);
/// The server says something every 15 s at least: after this long without
/// a word, the connection is dead.
const SILENCE: Duration = Duration::from_secs(40);
const RETRY_FIRST: Duration = Duration::from_secs(2);
const RETRY_LAST: Duration = Duration::from_secs(20);

/// How the link to the others stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Link {
    /// Riding alone: no account, or the demo.
    #[default]
    Off,
    Connecting,
    Online,
    /// The connection dropped; another try is on its way.
    Lost,
    /// This server relays no rides: it is older than the game.
    Unsupported,
    /// The server no longer knows this session.
    Refused,
}

/// Where a rider is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Drawn {
    distance_m: f64,
    lateral_m: f32,
    heading: f32,
}

impl Drawn {
    fn at(said: &RiderState) -> Self {
        Self {
            distance_m: said.distance_m,
            lateral_m: said.lateral_m,
            heading: said.heading,
        }
    }

    /// A frame later. `said` is the rider's last word, `age_s` old: since
    /// then it rode on at its speed, for a while at least, and what is
    /// drawn closes in on that without a jump.
    fn follow(&mut self, said: &RiderState, age_s: f64, dt: f32) {
        let speed = f64::from(said.speed_mps);
        let target = said.distance_m + speed * age_s.clamp(0.0, KEEPS_GOING_S);
        if (target - self.distance_m).abs() > SNAP_M {
            *self = Self {
                distance_m: target,
                ..Self::at(said)
            };
            return;
        }
        // Without news for too long, it has stopped as far as we know.
        let riding = if age_s < KEEPS_GOING_S { speed } else { 0.0 };
        let k = 1.0 - (-CATCH_UP * dt).exp();
        let rode = self.distance_m + riding * f64::from(dt);
        self.distance_m = rode + (target - rode) * f64::from(k);
        self.lateral_m += (said.lateral_m - self.lateral_m) * k;
        self.heading += (said.heading - self.heading) * k;
    }
}

/// How far ahead of `mine` (positive) or behind it another rider is on
/// the track, the short way round, metres.
fn gap_m(theirs: f64, mine: f64) -> f32 {
    let lap = f64::from(LAP_M);
    let gap = (theirs - mine).rem_euclid(lap);
    (if gap > lap / 2.0 { gap - lap } else { gap }) as f32
}

/// A name as the track shows it.
fn short(name: &str) -> String {
    if name.chars().count() <= NAME_CHARS {
        return name.to_string();
    }
    let mut cut: String = name.chars().take(NAME_CHARS - 1).collect();
    cut.push('…');
    cut
}

/// Another rider on the track.
struct Remote {
    who: Who,
    entity: Entity,
    /// Its last word, and when it came (the game's clock, seconds).
    said: Option<(RiderState, f64)>,
    drawn: Drawn,
}

/// Another rider, for the list of who is there.
pub struct Other {
    pub name: String,
    /// Ahead (positive) or behind, metres.
    pub gap_m: f32,
    pub speed_kmh: f32,
}

/// The body of a rider that is someone else's.
#[derive(Component)]
struct RemoteRider;

struct Connection {
    outgoing: mpsc::Sender<RiderState>,
    events: Mutex<mpsc::Receiver<Event>>,
}

#[derive(Resource, Default)]
pub struct Presence {
    link: Link,
    /// Dropping it is what ends the thread.
    connection: Option<Connection>,
    riders: HashMap<u64, Remote>,
    /// Seconds since the server was last told where this game's rider is.
    since_told: f32,
}

impl Presence {
    pub fn link(&self) -> Link {
        self.link
    }

    /// The others, the furthest ahead first, for a rider at `mine_m` on
    /// the track.
    pub fn others(&self, mine_m: f64) -> Vec<Other> {
        let mut others: Vec<Other> = self
            .riders
            .values()
            .filter_map(|remote| {
                let (said, _) = remote.said?;
                Some(Other {
                    name: short(&remote.who.display_name),
                    gap_m: gap_m(remote.drawn.distance_m, mine_m),
                    speed_kmh: said.speed_mps * 3.6,
                })
            })
            .collect();
        others.sort_by(|a, b| b.gap_m.total_cmp(&a.gap_m));
        others
    }

    fn connect(&mut self, server: &str, token: String) {
        let Some(url) = track_url(server) else {
            return;
        };
        let (outgoing, from_game) = mpsc::channel();
        let (to_game, events) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("presence".to_string())
            .spawn(move || link(&url, &token, &from_game, &to_game));
        if thread.is_ok() {
            self.connection = Some(Connection {
                outgoing,
                events: Mutex::new(events),
            });
            self.link = Link::Connecting;
        }
    }

    fn add(
        &mut self,
        who: Who,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        material: &Handle<StandardMaterial>,
    ) {
        self.remove(who.id, commands);
        let entity = rider::spawn(commands, meshes, material, &Colors::from(&who.appearance));
        // Out of sight until it says where it is.
        commands
            .entity(entity)
            .insert((RemoteRider, Visibility::Hidden));
        let remote = Remote {
            who,
            entity,
            said: None,
            drawn: Drawn::default(),
        };
        self.riders.insert(remote.who.id, remote);
    }

    fn remove(&mut self, id: u64, commands: &mut Commands) {
        if let Some(remote) = self.riders.remove(&id) {
            commands.entity(remote.entity).despawn();
        }
    }

    fn clear(&mut self, commands: &mut Commands) {
        for (_, remote) in self.riders.drain() {
            commands.entity(remote.entity).despawn();
        }
    }
}

pub struct PresencePlugin;

impl Plugin for PresencePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Presence>()
            .add_systems(OnEnter(Screen::Ride), join.after(crate::route::enter))
            .add_systems(OnExit(Screen::Ride), leave)
            .add_systems(
                Update,
                (hear, tell, place)
                    .chain()
                    .after(ride::advance)
                    .before(rider::animate),
            )
            .add_systems(EguiPrimaryContextPass, names);
    }
}

/// Together only from the menu of a logged-in player: a try without an
/// account and the demo ride alone.
fn join(
    args: Res<Args>,
    origin: Res<RideOrigin>,
    config: Res<Config>,
    course: Res<crate::route::Course>,
    mut presence: ResMut<Presence>,
) {
    // A route is ridden alone for now: the track the server knows is the
    // velodrome's.
    if args.demo || origin.0 != Screen::Menu || course.route.is_some() {
        return;
    }
    if let (Some(server), Some(token)) = (config.server.as_deref(), config.token.clone()) {
        presence.connect(server, token);
    }
}

fn leave(mut commands: Commands, mut presence: ResMut<Presence>) {
    presence.clear(&mut commands);
    presence.connection = None;
    presence.link = Link::Off;
}

/// Takes what the server said: who is there, who came, who left, where
/// they are.
fn hear(
    mut commands: Commands,
    real: Res<Time<Real>>,
    mut presence: ResMut<Presence>,
    mut session: ResMut<RideSession>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Res<RiderMaterial>,
) {
    let Some(connection) = presence.connection.as_ref() else {
        return;
    };
    let events: Vec<Event> = match connection.events.lock() {
        Ok(events) => events.try_iter().collect(),
        Err(_) => return,
    };
    if events.is_empty() {
        return;
    }
    let now = real.elapsed_secs_f64();
    let presence = &mut *presence;
    let before = presence.link;
    for event in events {
        match event {
            Event::Lost => {
                // Who is still there will be said again.
                presence.clear(&mut commands);
                presence.link = Link::Lost;
            }
            Event::Ended(link) => {
                presence.clear(&mut commands);
                presence.connection = None;
                presence.link = link;
            }
            Event::Message(ServerMessage::Welcome { riders, .. }) => {
                presence.clear(&mut commands);
                presence.link = Link::Online;
                // Still on the start line: next to those already there.
                if session.motion.elapsed_s < START.0 && session.motion.distance_m < START.1 {
                    session.lateral_m = ride::start_line(riders.len());
                }
                for who in riders {
                    presence.add(who, &mut commands, &mut meshes, &material.0);
                }
            }
            Event::Message(ServerMessage::Joined { rider }) => {
                info!("track: {} is here", rider.username);
                presence.add(rider, &mut commands, &mut meshes, &material.0);
            }
            Event::Message(ServerMessage::Left { id }) => presence.remove(id, &mut commands),
            Event::Message(ServerMessage::States { riders }) => {
                for position in riders {
                    if let Some(remote) = presence.riders.get_mut(&position.id) {
                        // Never taken at a stranger's word, whatever relayed it.
                        let state = position.state.bounded();
                        if remote.said.is_none() {
                            remote.drawn = Drawn::at(&state);
                        }
                        remote.said = Some((state, now));
                    }
                }
            }
            Event::Message(ServerMessage::Unknown) => {}
        }
    }
    if presence.link != before {
        info!(
            "track: {:?}, {} other(s)",
            presence.link,
            presence.riders.len()
        );
    }
}

/// Tells the server where this game's rider is, a few times a second.
fn tell(time: Res<Time<Real>>, session: Res<RideSession>, mut presence: ResMut<Presence>) {
    if presence.connection.is_none() {
        return;
    }
    let presence = &mut *presence;
    presence.since_told += time.delta_secs();
    if presence.since_told < 1.0 / STATES_PER_SECOND as f32 {
        return;
    }
    presence.since_told = 0.0;
    if let Some(connection) = &presence.connection {
        let _ = connection.outgoing.send(session.state());
    }
}

/// Moves the others: where they said they were, carried to now.
fn place(
    time: Res<Time>,
    real: Res<Time<Real>>,
    mut presence: ResMut<Presence>,
    mut bodies: Query<(&mut Transform, &mut Rig, &mut Visibility), With<RemoteRider>>,
) {
    if presence.riders.is_empty() {
        return;
    }
    let dt = time.delta_secs().min(0.1);
    let now = real.elapsed_secs_f64();
    for remote in presence.riders.values_mut() {
        let Some((said, at)) = remote.said else {
            continue;
        };
        let Ok((mut transform, mut rig, mut visibility)) = bodies.get_mut(remote.entity) else {
            continue;
        };
        let age = now - at;
        remote.drawn.follow(&said, age, dt);
        let drawn = remote.drawn;
        let (position, rotation, _) =
            ride::on_track(drawn.distance_m, drawn.lateral_m, drawn.heading);
        let (speed, cadence) = if age < KEEPS_GOING_S {
            (said.speed_mps, said.cadence_rpm)
        } else {
            (0.0, 0.0)
        };
        // Stopped, they too have a foot on the ground.
        rig.stand = rider::ease_stand(rig.stand, speed < rider::STANDS_BELOW_MPS, dt);
        transform.translation = position;
        transform.rotation = rider::leaning(rotation, rig.stand);
        rig.crank_angle = (rig.crank_angle + cadence / 60.0 * TAU * dt) % TAU;
        rig.wheel_angle = (rig.wheel_angle - speed / rider::WHEEL_RADIUS * dt) % TAU;
        if *visibility == Visibility::Hidden {
            *visibility = Visibility::Inherited;
        }
    }
}

/// Each rider's name, above it.
fn names(
    mut contexts: EguiContexts,
    screen: Res<State<Screen>>,
    presence: Res<Presence>,
    camera: Query<(&Camera, &Transform), With<MainCamera>>,
    bodies: Query<&Transform, With<RemoteRider>>,
) -> Result {
    if *screen.get() != Screen::Ride || presence.riders.is_empty() {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    let Ok((camera, eye)) = camera.single() else {
        return Ok(());
    };
    let view = GlobalTransform::from(*eye);
    let painter = ctx.layer_painter(egui::LayerId::background());
    for remote in presence.riders.values() {
        if remote.said.is_none() {
            continue;
        }
        let Ok(body) = bodies.get(remote.entity) else {
            continue;
        };
        // Straight above the head, however the track leans the rider.
        let head = body.translation + body.up() * HEAD_M.0 + body.forward() * HEAD_M.1;
        let above = head + Vec3::Y * NAME_ABOVE_M;
        if eye.translation.distance(above) > NAMES_WITHIN_M {
            continue;
        }
        // Behind the camera: no name.
        let Ok(at) = camera.world_to_viewport(&view, above) else {
            continue;
        };
        let galley = painter.layout_no_wrap(
            short(&remote.who.display_name),
            FontId::proportional(14.0),
            Color32::WHITE,
        );
        let margin = egui::vec2(8.0, 3.0);
        let rect = Align2::CENTER_BOTTOM
            .anchor_size(egui::pos2(at.x, at.y), galley.size())
            .expand2(margin);
        painter.rect_filled(
            rect,
            9,
            Color32::from_rgba_unmultiplied(0x2b, 0x2d, 0x42, 190),
        );
        painter.galley(rect.min + margin, galley, Color32::WHITE);
    }
    Ok(())
}

// The connection, in its thread.

/// What the thread tells the game.
enum Event {
    Message(ServerMessage),
    /// The connection dropped, or could not be made; another try follows.
    Lost,
    /// No more tries, and why.
    Ended(Link),
}

/// How a connection ended.
enum End {
    /// The game left the ride.
    Left,
    Lost,
    Ended(Link),
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

/// The address of a server's track: encrypted when the server is.
fn track_url(server: &str) -> Option<String> {
    let base = normalize_server(server);
    let (scheme, rest) = base.split_once("://")?;
    let scheme = match scheme {
        "https" => "wss",
        "http" => "ws",
        _ => return None,
    };
    Some(format!("{scheme}://{rest}{PREFIX}{PATH}"))
}

/// A read or a write that ran out of time, not a broken connection.
fn timed_out(e: &WsError) -> bool {
    matches!(e, WsError::Io(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
}

/// Reaches the server and gets on its track. Also returns a second handle
/// on the connection, to set how long reads may wait.
fn open(url: &str, token: &str) -> Result<(Socket, TcpStream), End> {
    let mut request = url
        .into_client_request()
        .map_err(|_| End::Ended(Link::Unsupported))?;
    let bearer =
        HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| End::Ended(Link::Refused))?;
    request.headers_mut().insert(AUTHORIZATION, bearer);
    let uri = request.uri();
    let encrypted = uri.scheme_str() == Some("wss");
    let host = uri
        .host()
        .ok_or(End::Ended(Link::Unsupported))?
        .trim_matches(['[', ']'])
        .to_string();
    let port = uri.port_u16().unwrap_or(if encrypted { 443 } else { 80 });
    let stream = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|_| End::Lost)?
        .find_map(|address| TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).ok())
        .ok_or(End::Lost)?;
    let _ = stream.set_nodelay(true);
    // Neither handshake (TLS, then WebSocket) may hang.
    let timeouts = stream
        .set_read_timeout(Some(CONNECT_TIMEOUT))
        .and_then(|()| stream.set_write_timeout(Some(CONNECT_TIMEOUT)));
    let control = stream.try_clone();
    let (Ok(()), Ok(control)) = (timeouts, control) else {
        return Err(End::Lost);
    };
    match tungstenite::client_tls(request, stream) {
        Ok((socket, _)) => Ok((socket, control)),
        Err(HandshakeError::Failure(WsError::Http(response))) => {
            Err(match response.status().as_u16() {
                401 | 403 => End::Ended(Link::Refused),
                // A Rustine server from before riders met.
                404 | 405 => End::Ended(Link::Unsupported),
                // Restarting, or a proxy without its server: it will come back.
                _ => End::Lost,
            })
        }
        Err(_) => Err(End::Lost),
    }
}

/// Says the game's word and listens to the server's, until one of them
/// is gone.
fn converse(
    mut socket: Socket,
    control: &TcpStream,
    from_game: &mpsc::Receiver<RiderState>,
    to_game: &mpsc::Sender<Event>,
) -> End {
    // Short waits for the server, so that the game's word leaves in time.
    if control.set_read_timeout(Some(POLL)).is_err() {
        return End::Lost;
    }
    let mut heard = Instant::now();
    loop {
        // Only the latest state matters.
        let mut latest = None;
        loop {
            match from_game.try_recv() {
                Ok(state) => latest = Some(state),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    let _ = socket.close(None);
                    let _ = socket.flush();
                    return End::Left;
                }
            }
        }
        if let Some(state) = latest {
            if let Ok(json) = serde_json::to_string(&ClientMessage::State(state)) {
                if socket.send(Message::text(json)).is_err() {
                    return End::Lost;
                }
            }
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                heard = Instant::now();
                // What this build cannot read is skipped: the server may
                // be newer.
                if let Ok(message) = serde_json::from_str::<ServerMessage>(text.as_str()) {
                    if to_game.send(Event::Message(message)).is_err() {
                        return End::Left;
                    }
                }
            }
            Ok(Message::Close(_)) => return End::Lost,
            // Pings: the library answers them.
            Ok(_) => heard = Instant::now(),
            Err(e) if timed_out(&e) => {}
            Err(_) => return End::Lost,
        }
        if heard.elapsed() > SILENCE {
            return End::Lost;
        }
    }
}

/// The thread: one connection after another, until the game leaves the
/// ride or the server says there is no point.
fn link(
    url: &str,
    token: &str,
    from_game: &mpsc::Receiver<RiderState>,
    to_game: &mpsc::Sender<Event>,
) {
    // rustls wants its cryptography named once per process (ureq names
    // its own): ring, as everywhere else in the game.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut wait = RETRY_FIRST;
    loop {
        let end = match open(url, token) {
            Ok((socket, control)) => {
                wait = RETRY_FIRST;
                converse(socket, &control, from_game, to_game)
            }
            Err(end) => end,
        };
        match end {
            End::Left => return,
            End::Ended(link) => {
                let _ = to_game.send(Event::Ended(link));
                return;
            }
            End::Lost => {
                if to_game.send(Event::Lost).is_err() {
                    return;
                }
            }
        }
        // Another try in a moment, unless the game left meanwhile.
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if matches!(from_game.try_recv(), Err(TryRecvError::Disconnected)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        wait = (wait * 2).min(RETRY_LAST);
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpListener};

    use tungstenite::handshake::server::{Request, Response};

    use super::*;

    /// Runs the thread against `address`, as the game does.
    fn linked(
        address: SocketAddr,
    ) -> (
        mpsc::Sender<RiderState>,
        mpsc::Receiver<Event>,
        std::thread::JoinHandle<()>,
    ) {
        let (outgoing, from_game) = mpsc::channel();
        let (to_game, events) = mpsc::channel();
        let url = format!("ws://{address}{PREFIX}{PATH}");
        let thread = std::thread::spawn(move || link(&url, "TOKEN", &from_game, &to_game));
        (outgoing, events, thread)
    }

    /// A server that answers its first caller with this status, and no
    /// track.
    fn answering(status: &'static str) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                let answer = format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\n\r\n");
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        address
    }

    // The handshake callback's error type is the library's.
    #[allow(clippy::result_large_err)]
    #[test]
    fn the_thread_gets_on_the_track_and_leaves_with_the_game() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut bearer = None;
            let mut socket =
                tungstenite::accept_hdr(stream, |request: &Request, response: Response| {
                    bearer = request
                        .headers()
                        .get(AUTHORIZATION)
                        .and_then(|value| value.to_str().ok())
                        .map(str::to_string);
                    Ok(response)
                })
                .unwrap();
            socket
                .send(Message::text(r#"{"type":"welcome","you":1,"riders":[]}"#))
                .unwrap();
            socket
                .send(Message::text(r#"{"type":"fireworks"}"#))
                .unwrap();
            // The game's word, until its goodbye.
            let mut states = Vec::new();
            loop {
                match socket.read() {
                    Ok(Message::Text(text)) => states.push(text.as_str().to_string()),
                    Ok(Message::Close(_)) | Err(_) => break,
                    Ok(_) => {}
                }
            }
            (bearer, states)
        });

        let (outgoing, events, thread) = linked(address);
        let welcome = events.recv_timeout(Duration::from_secs(5));
        assert!(matches!(
            welcome,
            Ok(Event::Message(ServerMessage::Welcome { you: 1, .. }))
        ));
        // What a newer server says and this game does not know is handed
        // over as such, not as an end.
        assert!(matches!(
            events.recv_timeout(Duration::from_secs(5)),
            Ok(Event::Message(ServerMessage::Unknown))
        ));
        outgoing.send(said(10.0, 9.0)).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        // The ride is over: the thread says goodbye and ends.
        drop(outgoing);
        thread.join().unwrap();
        let (bearer, states) = server.join().unwrap();
        assert_eq!(bearer.as_deref(), Some("Bearer TOKEN"));
        assert_eq!(states.len(), 1, "{states:?}");
        assert!(
            states[0].starts_with(r#"{"type":"state","distance_m":10.0"#),
            "{states:?}"
        );
    }

    #[test]
    fn a_refusal_ends_the_tries() {
        // The session is no longer known; the server is from before
        // riders met.
        for (status, why) in [
            ("401 Unauthorized", Link::Refused),
            ("404 Not Found", Link::Unsupported),
        ] {
            let (_outgoing, events, thread) = linked(answering(status));
            let Ok(Event::Ended(link)) = events.recv_timeout(Duration::from_secs(5)) else {
                panic!("{status}: not an end");
            };
            assert_eq!(link, why);
            thread.join().unwrap();
        }
    }

    /// The encrypted way, which nothing local exercises: against a real
    /// HTTPS server that has no track, the handshake must succeed and the
    /// refusal be read as an end, not as a lost connection.
    /// `RUSTINE_TEST_TLS_SERVER=www.example.org cargo test -p rustine-client encrypted -- --ignored`
    #[test]
    #[ignore = "needs the network, and a server to name"]
    fn an_encrypted_server_without_a_track_is_told_apart() {
        let server = std::env::var("RUSTINE_TEST_TLS_SERVER").expect("RUSTINE_TEST_TLS_SERVER");
        let url = track_url(&server).unwrap();
        assert!(url.starts_with("wss://"), "{url}");
        let (_outgoing, from_game) = mpsc::channel();
        let (to_game, events) = mpsc::channel();
        let thread = std::thread::spawn(move || link(&url, "TOKEN", &from_game, &to_game));
        match events.recv_timeout(Duration::from_secs(30)) {
            Ok(Event::Ended(link)) => assert!(matches!(link, Link::Unsupported | Link::Refused)),
            Ok(Event::Lost) => panic!("the connection or its handshake failed"),
            Ok(Event::Message(_)) => panic!("a track, there?"),
            Err(_) => panic!("no answer in time"),
        }
        thread.join().unwrap();
    }

    #[test]
    fn an_absent_server_is_tried_again_until_the_game_leaves() {
        // Nothing listens there: the port was only just given back.
        let address = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let (outgoing, events, thread) = linked(address);
        assert!(matches!(
            events.recv_timeout(Duration::from_secs(5)),
            Ok(Event::Lost)
        ));
        drop(outgoing);
        thread.join().unwrap();
    }

    fn said(distance_m: f64, speed_mps: f32) -> RiderState {
        RiderState {
            distance_m,
            lateral_m: 1.5,
            heading: 0.0,
            speed_mps,
            power_w: 220.0,
            cadence_rpm: 88.0,
        }
    }

    #[test]
    fn the_track_is_where_the_server_is() {
        assert_eq!(
            track_url("rustine.example.org").as_deref(),
            Some("wss://rustine.example.org/api/v1/ride/ws")
        );
        assert_eq!(
            track_url("192.0.2.10:7425").as_deref(),
            Some("ws://192.0.2.10:7425/api/v1/ride/ws")
        );
        assert_eq!(
            track_url("https://rustine.example.org/").as_deref(),
            Some("wss://rustine.example.org/api/v1/ride/ws")
        );
        assert_eq!(track_url("ftp://rustine.example.org"), None);
    }

    #[test]
    fn gaps_go_the_short_way_round() {
        let lap = f64::from(LAP_M);
        assert_eq!(gap_m(130.0, 100.0), 30.0);
        assert_eq!(gap_m(100.0, 130.0), -30.0);
        // Laps ridden do not count: only where each is on the track.
        assert_eq!(gap_m(100.0 + 3.0 * lap, 130.0), -30.0);
        // Just behind, across the line.
        assert!((gap_m(lap - 5.0, 5.0) + 10.0).abs() < 1e-3);
    }

    #[test]
    fn long_names_are_cut() {
        assert_eq!(short("Léa"), "Léa");
        let cut = short("Un nom vraiment beaucoup trop long pour la piste");
        assert_eq!(cut.chars().count(), NAME_CHARS);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn a_rider_is_drawn_riding_between_its_words() {
        // 10 m/s, a word every 200 ms, sixty frames a second.
        let dt = 1.0 / 60.0;
        let mut last = said(100.0, 10.0);
        let mut drawn = Drawn::at(&last);
        let (mut age, mut previous) = (0.0, drawn.distance_m);
        for frame in 1..=600u32 {
            let t = f64::from(frame) * f64::from(dt);
            age += f64::from(dt);
            if frame % 12 == 0 {
                last = said(100.0 + 10.0 * t, 10.0);
                age = 0.0;
            }
            drawn.follow(&last, age, dt);
            // Never backwards, never far from where it really is.
            assert!(drawn.distance_m >= previous, "frame {frame}");
            assert!(
                (drawn.distance_m - (100.0 + 10.0 * t)).abs() < 0.5,
                "frame {frame}"
            );
            previous = drawn.distance_m;
        }
    }

    #[test]
    fn a_silent_rider_stops_and_a_far_one_is_put_in_place() {
        let dt = 1.0 / 60.0;
        let word = said(100.0, 10.0);
        let mut drawn = Drawn::at(&word);
        for frame in 1..=600u32 {
            drawn.follow(&word, f64::from(frame) * f64::from(dt), dt);
        }
        // It rode on for a moment, then waits there.
        let stopped = 100.0 + 10.0 * KEEPS_GOING_S;
        assert!(
            (drawn.distance_m - stopped).abs() < 0.05,
            "{}",
            drawn.distance_m
        );

        // Its next word comes from half a lap away: no ride across the track.
        let far = RiderState {
            lateral_m: 3.0,
            ..said(240.0, 10.0)
        };
        drawn.follow(&far, 0.0, dt);
        assert_eq!(drawn.distance_m, 240.0);
        assert_eq!(drawn.lateral_m, 3.0);
        // A line change is followed smoothly.
        let higher = RiderState {
            lateral_m: 5.0,
            ..said(240.0, 10.0)
        };
        drawn.follow(&higher, 0.0, dt);
        assert!(drawn.lateral_m > 3.0 && drawn.lateral_m < 3.3);
    }
}
