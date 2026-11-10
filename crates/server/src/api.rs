//! HTTP API handlers (see `rustine_net::api` for the contract).

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{Result, anyhow};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::Connection;
use rustine_net::rules;
use rustine_net::api::{
    ErrorBody, LoginRequest, PREFIX, ServerInfo, Session, SetupRequest, UserInfo,
};

use crate::auth::{self, SetupCode};
use crate::db::{self, User};

#[derive(Clone)]
pub struct AppState {
    inner: Arc<Inner>,
}

struct Inner {
    db: Mutex<Connection>,
    /// Present until the administrator account exists.
    setup: Mutex<Option<SetupCode>>,
    name: String,
    /// Slows down wrong passwords and setup codes.
    failure_delay: Duration,
    /// Verified against when the user does not exist, so that answering
    /// takes as long either way.
    dummy_hash: String,
}

impl AppState {
    pub fn new(
        conn: Connection,
        setup: Option<SetupCode>,
        name: String,
        failure_delay: Duration,
    ) -> Result<Self> {
        Ok(Self {
            inner: Arc::new(Inner {
                db: Mutex::new(conn),
                setup: Mutex::new(setup),
                name,
                failure_delay,
                dummy_hash: auth::hash_password(&auth::new_token()?)?,
            }),
        })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.inner.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn setup_code(&self) -> MutexGuard<'_, Option<SetupCode>> {
        self.inner.setup.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn new_session(&self, user: &User) -> Result<Session> {
        let token = auth::new_token()?;
        db::create_session(&self.db(), &auth::token_hash(&token), user.id)?;
        Ok(Session {
            token,
            expires_at: db::now() + db::SESSION_SECONDS,
            user: user_info(user),
        })
    }

    async fn fail_slowly(&self) {
        tokio::time::sleep(self.inner.failure_delay).await;
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route(&format!("{PREFIX}/server"), get(server_info))
        .route(&format!("{PREFIX}/setup"), post(setup))
        .route(&format!("{PREFIX}/login"), post(login))
        .route(&format!("{PREFIX}/me"), get(me))
        .route(&format!("{PREFIX}/logout"), post(logout))
        .with_state(state)
}

/// An error answered as `{"error": "…"}`.
pub struct ApiError(StatusCode, String);

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self(status, message.into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(ErrorBody { error: self.1 })).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        tracing::error!("{e:#}");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal error")
    }
}

type ApiResult<T> = Result<T, ApiError>;

fn user_info(user: &User) -> UserInfo {
    UserInfo {
        username: user.username.clone(),
        display_name: user.display_name.clone(),
        is_admin: user.is_admin,
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| anyhow!("worker failed: {e}"))
}

async fn server_info(State(state): State<AppState>) -> ApiResult<Json<ServerInfo>> {
    let initialized = db::has_admin(&state.db())?;
    Ok(Json(ServerInfo {
        name: state.inner.name.clone(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        initialized,
    }))
}

async fn setup(
    State(state): State<AppState>,
    Json(req): Json<SetupRequest>,
) -> ApiResult<(StatusCode, Json<Session>)> {
    let code_ok = match state.setup_code().as_ref() {
        None => {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "this server already has its administrator",
            ));
        }
        Some(code) => code.matches(&req.code),
    };
    if !code_ok {
        tracing::warn!("setup attempted with a wrong code");
        state.fail_slowly().await;
        return Err(ApiError::new(StatusCode::FORBIDDEN, "wrong setup code"));
    }
    let username = req.username.trim().to_string();
    rules::validate_username(&username)
        .map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, e.to_string()))?;
    rules::validate_password(&req.password)
        .map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, e.to_string()))?;
    let display_name = display_name(req.display_name.as_deref(), &username);

    let password = req.password;
    let phc = blocking(move || auth::hash_password(&password)).await??;

    // Take the code for good only now, so two concurrent setups cannot both
    // create an administrator.
    let user = {
        let mut code = state.setup_code();
        if code.is_none() {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "this server already has its administrator",
            ));
        }
        let user = db::create_user(&state.db(), &username, &display_name, &phc, true)?;
        *code = None;
        user
    };
    tracing::info!(username = %user.username, "administrator account created, setup is over");
    Ok((StatusCode::CREATED, Json(state.new_session(&user)?)))
}

fn display_name(requested: Option<&str>, username: &str) -> String {
    match requested.map(str::trim) {
        Some(name) if !name.is_empty() => name.chars().take(64).collect(),
        _ => username.to_string(),
    }
}

async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> ApiResult<Json<Session>> {
    let username = req.username.trim().to_lowercase();
    let found = db::find_user(&state.db(), &username)?;
    let (user, phc) = match found {
        Some((user, phc)) => (Some(user), phc),
        None => (None, state.inner.dummy_hash.clone()),
    };
    let password = req.password;
    let valid = blocking(move || auth::verify_password(&password, &phc)).await?;
    match user.filter(|_| valid) {
        Some(user) => {
            tracing::info!(username = %user.username, "login");
            Ok(Json(state.new_session(&user)?))
        }
        None => {
            tracing::warn!(%username, "failed login");
            state.fail_slowly().await;
            Err(ApiError::new(
                StatusCode::UNAUTHORIZED,
                "wrong user name or password",
            ))
        }
    }
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
}

fn authenticated(state: &AppState, headers: &HeaderMap) -> ApiResult<(User, String)> {
    let unauthorized = || ApiError::new(StatusCode::UNAUTHORIZED, "not logged in");
    let token = bearer(headers).ok_or_else(unauthorized)?;
    let hash = auth::token_hash(token);
    let user = db::session_user(&state.db(), &hash)?.ok_or_else(unauthorized)?;
    Ok((user, hash))
}

async fn me(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Json<UserInfo>> {
    let (user, _) = authenticated(&state, &headers)?;
    Ok(Json(user_info(&user)))
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<StatusCode> {
    let (_, hash) = authenticated(&state, &headers)?;
    db::delete_session(&state.db(), &hash)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use serde::de::DeserializeOwned;
    use tower::ServiceExt;

    struct TestServer {
        app: Router,
        code: String,
    }

    impl TestServer {
        fn new() -> Self {
            let code = SetupCode::generate().unwrap();
            let shown = code.display();
            let state = AppState::new(
                db::open_in_memory().unwrap(),
                Some(code),
                "Test".to_string(),
                Duration::ZERO,
            )
            .unwrap();
            Self {
                app: router(state),
                code: shown,
            }
        }

        async fn call(
            &self,
            method: &str,
            path: &str,
            token: Option<&str>,
            body: Option<serde_json::Value>,
        ) -> (StatusCode, serde_json::Value) {
            let mut req = Request::builder()
                .method(method)
                .uri(format!("{PREFIX}{path}"));
            if let Some(token) = token {
                req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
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
            let bytes = resp.into_body().collect().await.unwrap().to_bytes();
            let json = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
            (status, json)
        }
    }

    fn parse<T: DeserializeOwned>(v: serde_json::Value) -> T {
        serde_json::from_value(v).unwrap()
    }

    #[tokio::test]
    async fn setup_then_login_then_logout() {
        let server = TestServer::new();
        let (status, info) = server.call("GET", "/server", None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert!(!parse::<ServerInfo>(info).initialized);

        let setup = |code: &str, username: &str| serde_json::json!({ "code": code, "username": username, "password": "a long password" });
        let (status, _) = server
            .call("POST", "/setup", None, Some(setup("AAAA-AAAA-AAAA", "seb")))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = server
            .call(
                "POST",
                "/setup",
                None,
                Some(setup(&server.code, "Bad Name")),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, session) = server
            .call(
                "POST",
                "/setup",
                None,
                Some(setup(&server.code.to_lowercase(), "seb")),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let session: Session = parse(session);
        assert!(session.user.is_admin);
        assert_eq!(session.user.display_name, "seb");

        let (status, _) = server
            .call("POST", "/setup", None, Some(setup(&server.code, "other")))
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        let (_, info) = server.call("GET", "/server", None, None).await;
        assert!(parse::<ServerInfo>(info).initialized);

        let (status, me) = server.call("GET", "/me", Some(&session.token), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(parse::<UserInfo>(me).username, "seb");
        let (status, _) = server.call("GET", "/me", None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let login = |password: &str| serde_json::json!({ "username": "Seb", "password": password });
        let (status, _) = server
            .call("POST", "/login", None, Some(login("wrong password")))
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, other) = server
            .call("POST", "/login", None, Some(login("a long password")))
            .await;
        assert_eq!(status, StatusCode::OK);
        let other: Session = parse(other);
        assert_ne!(other.token, session.token);

        let (status, _) = server
            .call("POST", "/logout", Some(&other.token), None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = server.call("GET", "/me", Some(&other.token), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = server.call("GET", "/me", Some(&session.token), None).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn unknown_user_is_refused_like_a_wrong_password() {
        let server = TestServer::new();
        let body = serde_json::json!({ "username": "nobody", "password": "whatever123" });
        let (status, err) = server.call("POST", "/login", None, Some(body)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(parse::<ErrorBody>(err).error, "wrong user name or password");
    }

    #[test]
    fn display_names() {
        assert_eq!(display_name(None, "seb"), "seb");
        assert_eq!(display_name(Some("  "), "seb"), "seb");
        assert_eq!(display_name(Some(" Séb "), "seb"), "Séb");
    }
}
