//! A server to run requests against in tests, without a network.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{HeaderMap, Request, StatusCode, header};
use http_body_util::BodyExt;
use serde::de::DeserializeOwned;
use tower::ServiceExt;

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
        Answer {
            status,
            headers,
            body,
        }
    }

    /// An API call with a body sent as it is (a file), and a bearer token.
    pub async fn send(&self, method: &str, path: &str, token: &str, body: Vec<u8>) -> Answer {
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
