//! A server to run requests against in tests, without a network; and the
//! log it writes, which no secret it saw go by may ever be found in.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use axum::Router;
use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{HeaderMap, Request, StatusCode, header};
use http_body_util::BodyExt;
use serde::de::DeserializeOwned;
use tower::ServiceExt;
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::app::app;
use crate::auth::SetupCode;
use crate::db;
use crate::mail::{Mail, Mailer};
use crate::state::{AppState, Settings};

pub struct TestServer {
    app: Router,
    /// The setup code, as the log shows it.
    pub code: String,
    pub state: AppState,
    /// Every mail the server sent.
    pub mails: Arc<Mutex<Vec<Mail>>>,
    /// The secrets it saw go by, looked for in the log.
    watch: Mutex<Watch>,
}

pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Answer {
    /// A header's value, or `""` when it is absent.
    pub fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    }

    pub fn into_parts(self) -> (StatusCode, serde_json::Value) {
        let json = serde_json::from_slice(&self.body).unwrap_or(serde_json::Value::Null);
        (self.status, json)
    }
}

impl TestServer {
    pub fn new() -> Self {
        Self::with(Settings::default())
    }

    /// A fresh server: empty database, no administrator yet, no delay
    /// after failures unless the settings ask for one.
    pub fn with(settings: Settings) -> Self {
        Self::with_keys(settings, crate::keys::Keys::random().unwrap())
    }

    /// The same, with these keys.
    pub fn with_keys(settings: Settings, keys: crate::keys::Keys) -> Self {
        let start = lock(log()).len();
        let code = SetupCode::generate().unwrap();
        let shown = code.display();
        let (mailer, mails) = Mailer::capture();
        let state = AppState::new(
            db::open_in_memory().unwrap(),
            Some(code),
            settings,
            mailer,
            keys,
        )
        .unwrap();
        let peer: SocketAddr = "203.0.113.9:40000".parse().unwrap();
        Self {
            app: app(state.clone()).layer(MockConnectInfo(peer)),
            code: shown,
            state,
            mails,
            watch: Mutex::new(Watch {
                secrets: BTreeMap::new(),
                start,
                read: start,
            }),
        }
    }

    /// Serves this server on a real local port, for what `oneshot` cannot
    /// do: WebSockets. Positions are relayed as in production.
    pub async fn listen(&self) -> SocketAddr {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let service = app(self.state.clone()).into_make_service_with_connect_info::<SocketAddr>();
        tokio::spawn(async move { axum::serve(listener, service).await });
        crate::presence::spawn(self.state.clone());
        addr
    }

    /// The mails sent since the last call.
    pub fn new_mails(&self) -> Vec<Mail> {
        std::mem::take(&mut *self.mails.lock().unwrap())
    }

    pub async fn request(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<serde_json::Value>,
    ) -> Answer {
        let mut req = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            req = req.header(*name, *value);
            self.headers_sent(name, value);
        }
        if let Some(json) = &body {
            self.saw(json, true);
        }
        let req = match body {
            Some(json) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let headers = resp.headers().clone();
        let body = resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec();
        self.answered(&headers, &body);
        self.check(&format!("{method} {path}"));
        Answer {
            status,
            headers,
            body,
        }
    }

    /// An API call with a body sent as it is (a file), and a bearer token.
    pub async fn send(&self, method: &str, path: &str, token: &str, body: Vec<u8>) -> Answer {
        self.headers_sent("authorization", &format!("Bearer {token}"));
        if let Ok(json) = serde_json::from_slice(&body) {
            self.saw(&json, true);
        }
        let req = Request::builder()
            .method(method)
            .uri(format!("{}{path}", rustine_net::api::PREFIX))
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap();
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let headers = resp.headers().clone();
        let body = resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec();
        self.answered(&headers, &body);
        self.check(&format!("{method} {path}"));
        Answer {
            status,
            headers,
            body,
        }
    }

    pub async fn get(&self, path: &str) -> Answer {
        self.request("GET", path, &[], None).await
    }

    /// An API call, with its JSON answer.
    pub async fn call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<serde_json::Value>,
    ) -> (StatusCode, serde_json::Value) {
        let bearer = token.map(|t| format!("Bearer {t}"));
        let headers: Vec<(&str, &str)> = bearer
            .iter()
            .map(|b| ("authorization", b.as_str()))
            .collect();
        let path = format!("{}{path}", rustine_net::api::PREFIX);
        self.request(method, &path, &headers, body)
            .await
            .into_parts()
    }
}

impl Drop for TestServer {
    /// What was logged after the last request: a ride on its way to
    /// Strava, a mail, a rider gone.
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.check("the end of the test");
        }
    }
}

/// Everything the tests' servers log, at every level, what their
/// dependencies log too (through `log` as well): what a server saw of a
/// secret must never be found in it (`docs/security.md`). The log is
/// looked at after every request a test makes, and at its end.
fn log() -> &'static Mutex<String> {
    static LOG: OnceLock<Arc<Mutex<String>>> = OnceLock::new();
    LOG.get_or_init(|| {
        let text = Arc::new(Mutex::new(String::new()));
        let into = text.clone();
        // As a server logs with `RUST_LOG=trace`, but for the tests' own
        // WebSocket client: a server answers WebSockets through axum.
        let tests_own = Targets::new()
            .with_default(LevelFilter::TRACE)
            .with_target("tungstenite::handshake::client", LevelFilter::OFF);
        tracing_subscriber::registry()
            .with(crate::quiet())
            .with(tests_own)
            .with(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_writer(move || Appended(into.clone())),
            )
            .try_init()
            .expect("the tests' log is theirs alone");
        text
    })
}

struct Appended(Arc<Mutex<String>>);

impl std::io::Write for Appended {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        lock(&self.0).push_str(&String::from_utf8_lossy(bytes));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A lock that a test which failed holding it does not take from the
/// others.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a server of a test saw of secrets, and how much of the log it
/// looked at.
struct Watch {
    /// Each secret, what it is, and whether all the log since the server
    /// started was looked at for it.
    secrets: BTreeMap<String, (&'static str, bool)>,
    /// Where the log stood when the server started, and how far it was
    /// read.
    start: usize,
    read: usize,
}

/// The fields of what goes to a server or comes from it that hold a
/// secret, or what is sealed: whatever they hold is one. (`code` and
/// `state` only in what is sent: an answer's `code` is an error's.)
const SECRET_FIELDS: &[&str] = &[
    "password",
    // A phone's subscription to notifications: where to send them, and
    // its secret (`rustine_net::push`).
    "endpoint",
    "auth",
    "current_password",
    "new_password",
    "proof",
    "current_proof",
    "migrate",
    "token",
    // An API key, when it is made (`rustine_net::keys::MadeKey`).
    "api_key",
    "challenge",
    "secret",
    "codes",
    "by_password",
    "by_recovery",
    "envelope",
    "sealed",
    "seal",
    "access_token",
    "refresh_token",
    "weight_kg",
];

/// Secrets no server hands out, which the tests make up and their servers
/// meet: Strava's tokens, from the tests' Strava.
static MADE_UP: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A secret a test made up, which no server's log may hold.
pub fn secret(value: &str) {
    lock(&MADE_UP).push(value.to_string());
}

impl TestServer {
    fn watch_for(&self, secret: &str, what: &'static str) {
        // A long seal is known by its start.
        let secret = match secret.char_indices().nth(4096) {
            Some(_) => secret.chars().take(64).collect(),
            None => secret.to_string(),
        };
        lock(&self.watch)
            .secrets
            .entry(secret)
            .or_insert((what, false));
    }

    /// The secrets in what was sent (`asked`) or answered.
    fn saw(&self, json: &serde_json::Value, asked: bool) {
        let mut found = Vec::new();
        secrets_in(json, asked, None, &mut found);
        for (secret, what) in found {
            self.watch_for(&secret, what);
        }
    }

    fn headers_sent(&self, name: &str, value: &str) {
        if name.eq_ignore_ascii_case("authorization") {
            if let Some(token) = value.strip_prefix("Bearer ") {
                self.watch_for(token, "a session's token");
            }
        } else if name.eq_ignore_ascii_case("cookie") {
            for (_, value) in value.split(';').filter_map(|c| c.split_once('=')) {
                self.watch_for(value.trim(), "a cookie");
            }
        }
    }

    fn answered(&self, headers: &HeaderMap, body: &[u8]) {
        for cookie in headers.get_all(header::SET_COOKIE) {
            let cookie = cookie.to_str().unwrap_or_default();
            let pair = cookie.split(';').next().unwrap_or_default();
            if let Some((_, value)) = pair.split_once('=') {
                self.watch_for(value, "a cookie");
            }
        }
        if let Ok(json) = serde_json::from_slice(body) {
            self.saw(&json, false);
        }
    }

    /// Whether the log written since the server started holds a secret it
    /// saw (`after` says when it is looked at): the test fails if it does.
    pub fn check(&self, after: &str) {
        for mail in lock(&self.mails).iter() {
            for token in fragments(&mail.body) {
                self.watch_for(&token, "a mailed link's token");
            }
        }
        for made_up in lock(&MADE_UP).iter() {
            self.watch_for(made_up, "a secret a test made up");
        }
        let mut watch = lock(&self.watch);
        let log = lock(log());
        let (start, read, end) = (watch.start, watch.read, log.len());
        let mut leak = None;
        for (secret, (what, all)) in watch.secrets.iter_mut() {
            let from = if *all { read } else { start };
            *all = true;
            if leak.is_some() {
                continue;
            }
            if let Some(at) = found(&log[from..end], secret) {
                let text = &log[from..end];
                let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
                let line_end = text[at..].find('\n').map_or(text.len(), |i| at + i);
                leak = Some(format!(
                    "{what} was found in the log, after {after}:\n{}",
                    &text[line_start..line_end]
                ));
            }
        }
        watch.read = end;
        drop(log);
        drop(watch);
        if let Some(leak) = leak {
            panic!("{leak}");
        }
    }
}

/// The secrets in `json`: what the fields of `SECRET_FIELDS` hold, and
/// what follows a link's `#`.
fn secrets_in(
    json: &serde_json::Value,
    asked: bool,
    under: Option<&'static str>,
    found: &mut Vec<(String, &'static str)>,
) {
    use serde_json::Value;
    match json {
        Value::Object(fields) => {
            for (name, value) in fields {
                let sent_only = ["code", "state"].into_iter().find(|f| asked && *f == name);
                let secret = under
                    .or_else(|| SECRET_FIELDS.iter().find(|f| **f == name).copied())
                    .or(sent_only);
                secrets_in(value, asked, secret, found);
            }
        }
        Value::Array(items) => {
            for item in items {
                secrets_in(item, asked, under, found);
            }
        }
        Value::String(text) => match under {
            Some(field) => found.push((text.clone(), field)),
            None if text.contains("://") => {
                for token in fragments(text) {
                    found.push((token, "a link's token"));
                }
            }
            None => {}
        },
        Value::Number(n) if under == Some("weight_kg") => found.push((n.to_string(), "a weight")),
        _ => {}
    }
}

/// The values a link's fragment says (`#token=…&…`).
fn fragments(text: &str) -> Vec<String> {
    text.split('#')
        .skip(1)
        .flat_map(|after| {
            let fragment = after
                .split(|c: char| c.is_whitespace() || matches!(c, '"' | '<' | '>' | ')'))
                .next()
                .unwrap_or_default();
            fragment
                .split('&')
                .filter_map(|pair| pair.split_once('=').map(|(_, value)| value.to_string()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Where `secret` is in `text`: a number only on its own (a code, a
/// weight), as long as it says enough not to be met by chance; anything
/// else of 8 characters or more, anywhere.
fn found(text: &str, secret: &str) -> Option<usize> {
    let number = secret.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if number {
        if secret.len() < 4 || (!secret.contains('.') && secret.len() < 6) {
            return None;
        }
        let alone = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphanumeric() && c != '.');
        text.match_indices(secret).map(|(at, _)| at).find(|&at| {
            alone(text[..at].chars().next_back()) && alone(text[at + secret.len()..].chars().next())
        })
    } else if secret.chars().count() >= 8 {
        text.find(secret)
    } else {
        None
    }
}

pub fn parse<T: DeserializeOwned>(v: serde_json::Value) -> T {
    serde_json::from_value(v).unwrap()
}

/// A new empty directory for one test.
pub fn temp_dir(name: &str) -> PathBuf {
    let token = crate::auth::new_token().unwrap();
    let dir = std::env::temp_dir().join(format!("rustine-test-{name}-{}", &token[..12]));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// An active account named `name`, straight into the database; its id.
pub fn user(conn: &rusqlite::Connection, name: &str) -> i64 {
    let email = format!("{name}@example.org");
    crate::db::create_user(
        conn,
        &crate::db::NewUser {
            username: name,
            display_name: name,
            password_hash: "",
            is_admin: false,
            email: Some(&email),
            state: rustine_net::api::AccountState::Active,
            message: None,
            lang: None,
        },
    )
    .unwrap()
    .id
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a test sends is watched, and found in the log it fails.
    #[tokio::test]
    async fn a_secret_in_the_log_fails_the_test() {
        let server = TestServer::new();
        let password = "not to be told, ever";
        let body = serde_json::json!({ "username": "nobody", "password": password });
        server.call("POST", "/login", None, Some(body)).await;
        tracing::debug!("something says {password}");
        let told =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| server.check("a test")));
        let told = told.expect_err("the password was found");
        let said = told.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(said.starts_with("password was found in the log"), "{said}");
        // A code only where it stands alone.
        assert_eq!(found("ms=1234567 at=1795419209", "123456"), None);
        assert_eq!(found("code 123456 given", "123456"), Some(5));
        assert_eq!(found("ms=1234567.", "123456"), None);
        assert_eq!(found("weight_kg=71.5", "71.5"), Some(10));
        assert_eq!(found("weight_kg=71.55", "71.5"), None);
        assert_eq!(
            fragments("https://x/reset#token=abc&x=yz rest"),
            ["abc", "yz"]
        );
    }
}
