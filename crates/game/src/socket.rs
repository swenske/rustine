//! A line to a server that stays open: a WebSocket on a thread of its
//! own, which says what it is given, hands on what it hears, and tries
//! again when the connection drops. What the remote speaks through, at
//! the game's end and at the phone's (`remote.rs`, `crates/companion`);
//! riding together has its own thread (`presence.rs`, which came first
//! and has more to say of what it carries), and opens its connection
//! here too ([`open`]).
//!
//! The token that opens a line never reaches the log: at `trace`
//! tungstenite dumps the request that carries it, which the game's log
//! holds down whatever is asked of it (`logfile::QUIET`).

use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Mutex;
use std::sync::mpsc::{self, TryRecvError};
use std::time::{Duration, Instant};

use rustine_net::api::PREFIX;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::http::header::AUTHORIZATION;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error as WsError, HandshakeError, Message, WebSocket};

use crate::api::normalize_server;

/// A server has this long to answer when a connection is made.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the thread rests when the server says nothing, before it looks
/// again at what it is given to say.
const REST: Duration = Duration::from_millis(10);
/// A server that says nothing for this long is gone (it pings).
const SILENCE: Duration = Duration::from_secs(40);
/// How often the line pings, so that a dead connection is found out.
const PING_EVERY: Duration = Duration::from_secs(5);
const RETRY_FIRST: Duration = Duration::from_secs(2);
const RETRY_LAST: Duration = Duration::from_secs(20);

pub type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

/// Why a connection was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    /// The server could not be reached, or is restarting: worth another
    /// try.
    Lost,
    /// The server does not take this session.
    Refused,
    /// A server that does not know what was asked for (an older one), or
    /// an address that is none.
    Unsupported,
}

/// The address of a live channel of a server: `path` under its API,
/// encrypted when the server is.
pub fn address(server: &str, path: &str) -> Option<String> {
    let base = normalize_server(server);
    let (scheme, rest) = base.split_once("://")?;
    let scheme = match scheme {
        "https" => "wss",
        "http" => "ws",
        _ => return None,
    };
    Some(format!("{scheme}://{rest}{PREFIX}{path}"))
}

/// A read or a write that ran out of time, not a broken connection.
pub fn timed_out(e: &WsError) -> bool {
    matches!(e, WsError::Io(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
}

/// The connection under a channel.
fn stream(socket: &Socket) -> io::Result<&TcpStream> {
    match socket.get_ref() {
        MaybeTlsStream::Plain(stream) => Ok(stream),
        MaybeTlsStream::Rustls(stream) => Ok(&stream.sock),
        _ => Err(io::ErrorKind::Unsupported.into()),
    }
}

/// What the server said, if it said something: a short rest and an error
/// that `timed_out` knows when it did not, so that whoever has something
/// to say goes on saying it.
///
/// Never by a time limit on the reads, set on a second handle on the
/// connection: Windows keeps that limit for each handle, so the reads
/// kept the ten seconds of the handshake, and what a game had to say left
/// all at once when they were over (a server then took it for a flood and
/// hung up).
pub fn look(socket: &mut Socket) -> Result<Message, WsError> {
    stream(socket)?.set_nonblocking(true)?;
    let read = socket.read();
    // What is said is written whole, whatever it takes.
    stream(socket)?.set_nonblocking(false)?;
    if matches!(&read, Err(e) if timed_out(e)) {
        std::thread::sleep(REST);
    }
    read
}

/// Reaches the server and opens the channel at `url` with a session's
/// `token`.
pub fn open(url: &str, token: &str) -> Result<Socket, Failed> {
    // rustls wants its cryptography named once per process (ureq names
    // its own): aws-lc-rs, as everywhere else in the game.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let mut request = url.into_client_request().map_err(|_| Failed::Unsupported)?;
    let bearer = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| Failed::Refused)?;
    request.headers_mut().insert(AUTHORIZATION, bearer);
    let uri = request.uri();
    let encrypted = uri.scheme_str() == Some("wss");
    let host = uri
        .host()
        .ok_or(Failed::Unsupported)?
        .trim_matches(['[', ']'])
        .to_string();
    let port = uri.port_u16().unwrap_or(if encrypted { 443 } else { 80 });
    let stream = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|_| Failed::Lost)?
        .find_map(|address| TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).ok())
        .ok_or(Failed::Lost)?;
    let _ = stream.set_nodelay(true);
    // Neither handshake (TLS, then WebSocket) may hang.
    let timeouts = stream
        .set_read_timeout(Some(CONNECT_TIMEOUT))
        .and_then(|()| stream.set_write_timeout(Some(CONNECT_TIMEOUT)));
    if timeouts.is_err() {
        return Err(Failed::Lost);
    }
    match tungstenite::client_tls(request, stream) {
        Ok((socket, _)) => Ok(socket),
        Err(HandshakeError::Failure(WsError::Http(response))) => {
            Err(match response.status().as_u16() {
                401 | 403 => Failed::Refused,
                // A Rustine server from before this channel.
                404 | 405 => Failed::Unsupported,
                // Restarting, or a proxy without its server: it will come back.
                _ => Failed::Lost,
            })
        }
        Err(_) => Err(Failed::Lost),
    }
}

/// What a line tells whoever holds it.
#[derive(Debug, Clone, PartialEq)]
pub enum Event<In> {
    /// The connection is made.
    Open,
    Word(In),
    /// The connection dropped, or could not be made; another try follows.
    Lost,
    /// No more tries, and why.
    Ended(Failed),
}

/// A line: what `Out` says goes to the server, what the server says is
/// read as `In` (what does not read is skipped: the other end may be
/// newer). Dropping it ends its thread.
pub struct Line<Out, In> {
    outgoing: mpsc::Sender<Out>,
    events: Mutex<mpsc::Receiver<Event<In>>>,
}

impl<Out, In> Line<Out, In>
where
    Out: Serialize + Send + 'static,
    In: DeserializeOwned + Send + 'static,
{
    /// Opens the line to `url` (see [`address`]) with a session's
    /// `token`, on a thread of its own named `name`.
    pub fn open(name: &str, url: String, token: String) -> Option<Self> {
        let (outgoing, from_holder) = mpsc::channel();
        let (to_holder, events) = mpsc::channel();
        std::thread::Builder::new()
            .name(name.to_string())
            .spawn(move || link(&url, &token, &from_holder, &to_holder))
            .ok()?;
        Some(Self {
            outgoing,
            events: Mutex::new(events),
        })
    }

    /// Says a word, at once; a word said while the connection is down is
    /// let go.
    pub fn say(&self, word: Out) {
        let _ = self.outgoing.send(word);
    }

    /// What came since the last look, without waiting.
    pub fn heard(&self) -> Vec<Event<In>> {
        let Ok(events) = self.events.lock() else {
            return Vec::new();
        };
        let mut heard = Vec::new();
        loop {
            match events.try_recv() {
                Ok(event) => heard.push(event),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return heard,
            }
        }
    }

    /// The next thing that comes, waited for `at_most`.
    pub fn wait(&self, at_most: Duration) -> Option<Event<In>> {
        let events = self.events.lock().ok()?;
        events.recv_timeout(at_most).ok()
    }
}

/// How a connection ended.
enum End {
    /// Whoever held the line let it go.
    Left,
    Lost,
}

/// Says the holder's words and listens to the server's, until one of
/// them is gone.
fn converse<Out: Serialize, In: DeserializeOwned>(
    mut socket: Socket,
    from_holder: &mpsc::Receiver<Out>,
    to_holder: &mpsc::Sender<Event<In>>,
) -> End {
    let mut heard = Instant::now();
    let mut pinged = Instant::now();
    loop {
        if pinged.elapsed() >= PING_EVERY {
            pinged = Instant::now();
            if socket.send(Message::Ping(Default::default())).is_err() {
                return End::Lost;
            }
        }
        loop {
            match from_holder.try_recv() {
                Ok(word) => {
                    if let Ok(json) = serde_json::to_string(&word)
                        && socket.send(Message::text(json)).is_err()
                    {
                        return End::Lost;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    let _ = socket.close(None);
                    let _ = socket.flush();
                    return End::Left;
                }
            }
        }
        match look(&mut socket) {
            Ok(Message::Text(text)) => {
                heard = Instant::now();
                if let Ok(word) = serde_json::from_str::<In>(text.as_str())
                    && to_holder.send(Event::Word(word)).is_err()
                {
                    return End::Left;
                }
            }
            Ok(Message::Close(_)) => return End::Lost,
            // Pings and their answers: the connection lives.
            Ok(_) => heard = Instant::now(),
            Err(e) if timed_out(&e) => {}
            Err(_) => return End::Lost,
        }
        if heard.elapsed() > SILENCE {
            return End::Lost;
        }
    }
}

/// The thread: one connection after another, until the holder lets the
/// line go or the server says there is no point.
fn link<Out: Serialize, In: DeserializeOwned>(
    url: &str,
    token: &str,
    from_holder: &mpsc::Receiver<Out>,
    to_holder: &mpsc::Sender<Event<In>>,
) {
    let mut wait = RETRY_FIRST;
    loop {
        let end = match open(url, token) {
            Ok(socket) => {
                wait = RETRY_FIRST;
                if to_holder.send(Event::Open).is_err() {
                    return;
                }
                converse(socket, from_holder, to_holder)
            }
            Err(Failed::Lost) => End::Lost,
            Err(failed) => {
                let _ = to_holder.send(Event::Ended(failed));
                return;
            }
        };
        match end {
            End::Left => return,
            End::Lost => {
                if to_holder.send(Event::Lost).is_err() {
                    return;
                }
            }
        }
        // Another try in a moment, unless the holder let go meanwhile
        // (what it says while the line is down is not kept for later: a
        // word of a moment ago is no longer what it would say).
        let until = Instant::now() + wait;
        while Instant::now() < until {
            loop {
                match from_holder.try_recv() {
                    Ok(_) => {}
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        wait = (wait * 2).min(RETRY_LAST);
    }
}

#[cfg(test)]
mod tests {
    use std::net::{SocketAddr, TcpListener};

    use serde_json::{Value, json};

    use super::*;

    /// A server of one connection, which says hello, then says again
    /// whatever it hears, until it hears "bye".
    fn echoing() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut socket = tungstenite::accept(stream).unwrap();
            socket
                .send(Message::text(json!({ "hello": true }).to_string()))
                .unwrap();
            while let Ok(message) = socket.read() {
                if let Message::Text(text) = message {
                    if text.as_str().contains("bye") {
                        break;
                    }
                    socket.send(Message::text("not json")).unwrap();
                    socket.send(Message::Text(text)).unwrap();
                }
            }
        });
        addr
    }

    fn next(line: &Line<Value, Value>) -> Event<Value> {
        line.wait(Duration::from_secs(5)).expect("an event in time")
    }

    #[test]
    fn addresses() {
        assert_eq!(
            address("rustine.example.org", "/remote/ws?as=game").as_deref(),
            Some("wss://rustine.example.org/api/v1/remote/ws?as=game")
        );
        assert_eq!(
            address("http://10.0.0.2:7425/", "/ride/ws").as_deref(),
            Some("ws://10.0.0.2:7425/api/v1/ride/ws")
        );
    }

    #[test]
    fn a_line_says_hears_and_ends_with_its_holder() {
        let addr = echoing();
        let line: Line<Value, Value> =
            Line::open("test-line", format!("ws://{addr}/"), "token".into()).unwrap();
        assert_eq!(next(&line), Event::Open);
        assert_eq!(next(&line), Event::Word(json!({ "hello": true })));
        line.say(json!({ "n": 1 }));
        // What does not read is skipped.
        assert_eq!(next(&line), Event::Word(json!({ "n": 1 })));
        assert!(line.heard().is_empty());
        drop(line);
    }

    #[test]
    fn a_word_leaves_at_once_while_the_server_says_nothing() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (heard, hears) = mpsc::channel();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut socket = tungstenite::accept(stream).unwrap();
            while let Ok(message) = socket.read() {
                if matches!(message, Message::Text(_)) && heard.send(Instant::now()).is_err() {
                    break;
                }
            }
        });
        let line: Line<Value, Value> =
            Line::open("test-line", format!("ws://{addr}/"), "token".into()).unwrap();
        assert_eq!(next(&line), Event::Open);
        for n in 0..5 {
            std::thread::sleep(Duration::from_millis(100));
            let said = Instant::now();
            line.say(json!({ "n": n }));
            let came = hears.recv_timeout(Duration::from_secs(20)).unwrap();
            assert!(came - said < Duration::from_secs(1), "{:?}", came - said);
        }
    }

    #[test]
    fn a_server_that_refuses_ends_the_tries() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = [0u8; 2048];
            let _ = stream.read(&mut asked);
            let _ = stream.write_all(b"HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\n\r\n");
        });
        let line: Line<Value, Value> =
            Line::open("test-line", format!("ws://{addr}/"), "token".into()).unwrap();
        assert_eq!(next(&line), Event::Ended(Failed::Refused));
    }
}
