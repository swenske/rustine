//! Creating the administrator, logging in and out.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use rustine_net::api::{ErrorCode, LoginRequest, Session, SetupRequest, UserInfo};
use rustine_net::rules;

use crate::auth;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::{Auth, ClientIp};
use crate::state::AppState;

fn already_set_up() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorCode::AlreadySetUp,
        "this server already has its administrator",
    )
}

pub async fn setup(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<SetupRequest>,
) -> ApiResult<(StatusCode, Json<Session>)> {
    let code_ok = match state.setup_code().as_ref() {
        None => return Err(already_set_up()),
        Some(code) => code.matches(&req.code),
    };
    if !code_ok {
        tracing::warn!(%ip, "setup attempted with a wrong code");
        state.fail_slowly().await;
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            ErrorCode::WrongSetupCode,
            "wrong setup code",
        ));
    }
    let username = req.username.trim().to_string();
    rules::validate_username(&username).map_err(|e| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidUsername,
            e.to_string(),
        )
    })?;
    rules::validate_password(&req.password).map_err(|e| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidPassword,
            e.to_string(),
        )
    })?;
    let display_name = display_name(req.display_name.as_deref(), &username);

    let password = req.password;
    let phc = state
        .hashing(move || auth::hash_password(&password))
        .await??;

    // Take the code for good only now, so two concurrent setups cannot both
    // create an administrator.
    let user = {
        let mut code = state.setup_code();
        if code.is_none() {
            return Err(already_set_up());
        }
        let user = db::create_user(&state.db(), &username, &display_name, &phc, true)?;
        *code = None;
        user
    };
    tracing::info!(username = %user.username, %ip, "administrator account created, setup is over");
    Ok((StatusCode::CREATED, Json(state.new_session(&user)?)))
}

/// The name shown to other players: what was asked for, without control
/// characters and cut to 64 characters, or else the user name.
fn display_name(requested: Option<&str>, username: &str) -> String {
    let cleaned: String = requested
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    match cleaned.trim() {
        "" => username.to_string(),
        name => name.chars().take(64).collect(),
    }
}

pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<LoginRequest>,
) -> ApiResult<Json<Session>> {
    let username = req.username.trim().to_lowercase();
    // Only a well-formed name is looked up, and logged: people type all
    // sorts of things in that field, passwords included.
    let found = match rules::validate_username(&username) {
        Ok(()) => db::find_user(&state.db(), &username)?,
        Err(_) => None,
    };
    let (user, phc) = match found {
        Some((user, phc)) => (Some(user), phc),
        None => (None, state.dummy_hash().to_string()),
    };
    let password = req.password;
    let valid = state
        .hashing(move || auth::verify_password(&password, &phc))
        .await?;
    match user.filter(|_| valid) {
        Some(user) => {
            tracing::info!(username = %user.username, %ip, "login");
            Ok(Json(state.new_session(&user)?))
        }
        None => {
            match rules::validate_username(&username) {
                Ok(()) => tracing::warn!(%username, %ip, "failed login"),
                Err(_) => tracing::warn!(%ip, "failed login, not a user name"),
            }
            state.fail_slowly().await;
            Err(ApiError::new(
                StatusCode::UNAUTHORIZED,
                ErrorCode::WrongCredentials,
                "wrong user name or password",
            ))
        }
    }
}

pub async fn me(auth: Auth) -> Json<UserInfo> {
    Json(auth.user.info())
}

pub async fn logout(State(state): State<AppState>, auth: Auth) -> ApiResult<StatusCode> {
    db::delete_session(&state.db(), &auth.token_hash)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use rustine_net::api::{ErrorBody, ServerInfo};

    use super::*;
    use crate::testutil::{TestServer, parse};

    #[tokio::test]
    async fn setup_then_login_then_logout() {
        let server = TestServer::new();
        let (status, info) = server.call("GET", "/server", None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert!(!parse::<ServerInfo>(info).initialized);

        let setup = |code: &str, username: &str| serde_json::json!({ "code": code, "username": username, "password": "a long password" });
        let (status, err) = server
            .call("POST", "/setup", None, Some(setup("AAAA-AAAA-AAAA", "seb")))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(
            parse::<ErrorBody>(err).code,
            Some(ErrorCode::WrongSetupCode)
        );
        let (status, err) = server
            .call(
                "POST",
                "/setup",
                None,
                Some(setup(&server.code, "Bad Name")),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            parse::<ErrorBody>(err).code,
            Some(ErrorCode::InvalidUsername)
        );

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

        let (status, err) = server
            .call("POST", "/setup", None, Some(setup(&server.code, "other")))
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(parse::<ErrorBody>(err).code, Some(ErrorCode::AlreadySetUp));
        let (_, info) = server.call("GET", "/server", None, None).await;
        assert!(parse::<ServerInfo>(info).initialized);

        let (status, me) = server.call("GET", "/me", Some(&session.token), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(parse::<UserInfo>(me).username, "seb");
        let (status, err) = server.call("GET", "/me", None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(parse::<ErrorBody>(err).code, Some(ErrorCode::NotLoggedIn));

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
        for username in ["nobody", "not a user name\nat all"] {
            let body = serde_json::json!({ "username": username, "password": "whatever123" });
            let (status, err) = server.call("POST", "/login", None, Some(body)).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);
            let err: ErrorBody = parse(err);
            assert_eq!(err.error, "wrong user name or password");
            assert_eq!(err.code, Some(ErrorCode::WrongCredentials));
        }
    }

    #[test]
    fn display_names() {
        assert_eq!(display_name(None, "seb"), "seb");
        assert_eq!(display_name(Some("  "), "seb"), "seb");
        assert_eq!(display_name(Some(" Séb "), "seb"), "Séb");
        assert_eq!(display_name(Some("Sé\u{0007}b\n"), "seb"), "Séb");
        assert_eq!(display_name(Some(&"x".repeat(80)), "seb").len(), 64);
    }
}
