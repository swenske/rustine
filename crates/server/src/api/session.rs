//! Creating the administrator, logging in and out: with a token for the
//! game, with a cookie for the website.

use std::net::IpAddr;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rustine_net::api::{AccountState, ErrorCode, LoginRequest, Session, SetupRequest};
use rustine_net::rules;
use rustine_net::security::EventKind;

use super::{display_name, email, password, username, wrong_credentials};
use crate::auth;
use crate::db::{self, NewUser, User};
use crate::error::{ApiError, ApiResult};
use crate::extract::{Auth, ClientIp, Language, asked_language, cookie, same_origin};
use crate::i18n::Lang;
use crate::security::{self, Happened};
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
    Language(lang): Language,
    Json(req): Json<SetupRequest>,
) -> ApiResult<(StatusCode, Json<Session>)> {
    // The code is long, but nobody gets to try it often.
    state.limit("setup", &ip.to_string(), 10, 3600)?;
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
    let username = username(&req.username)?;
    password(&req.password)?;
    // Whoever holds the setup code runs the server: their address is
    // taken at their word.
    let address = match req.email.as_deref().map(str::trim) {
        Some(address) if !address.is_empty() => Some(email(address)?),
        _ => None,
    };
    let display_name = display_name(req.display_name.as_deref(), &username);

    let secret = req.password;
    let phc = state
        .hashing(move || auth::hash_password(&secret))
        .await??;

    // Take the code for good only now, so two concurrent setups cannot both
    // create an administrator.
    let user = {
        let mut code = state.setup_code();
        if code.is_none() {
            return Err(already_set_up());
        }
        let user = db::create_user(
            &state.db(),
            &NewUser {
                username: &username,
                display_name: &display_name,
                password_hash: &phc,
                is_admin: true,
                email: address.as_deref(),
                state: AccountState::Active,
                message: None,
                lang,
            },
        )?;
        *code = None;
        user
    };
    tracing::info!(username = %user.username, %ip, "administrator account created, setup is over");
    Ok((StatusCode::CREATED, Json(state.new_session(&user)?)))
}

/// Why an account with the right password still cannot log in.
fn not_active(state: AccountState) -> ApiError {
    let (code, message) = match state {
        AccountState::Unverified => (
            ErrorCode::EmailUnverified,
            "the e-mail address of this account is not verified yet",
        ),
        AccountState::Pending => (
            ErrorCode::PendingApproval,
            "this account waits for an administrator's approval",
        ),
        AccountState::Rejected => (ErrorCode::Rejected, "this account was not accepted"),
        _ => (ErrorCode::Disabled, "this account is disabled"),
    };
    ApiError::new(StatusCode::FORBIDDEN, code, message)
}

/// Wrong passwords tried on one account within an hour, from wherever,
/// before its owner is told (`FailedLogins`). Nothing is refused for it:
/// user names are no secret, and anyone could otherwise keep an account
/// from logging in.
const ACCOUNT_FAILURES: u32 = 20;
const ACCOUNT_WINDOW_S: i64 = 3600;

/// Checks a user name and its password, whatever the account's state: the
/// state is only told to whoever knows the password.
pub(super) async fn credentials(
    state: &AppState,
    ip: IpAddr,
    name: &str,
    secret: String,
) -> ApiResult<User> {
    state.limit("login", &ip.to_string(), 30, 600)?;
    let username = name.trim().to_lowercase();
    // Only a well-formed name is looked up, and logged: people type all
    // sorts of things in that field, passwords included.
    let well_formed = rules::validate_username(&username).is_ok();
    let found = if well_formed {
        db::find_user(&state.db(), &username)?
    } else {
        None
    };
    let (user, phc) = match found {
        Some((user, phc)) => (Some(user), phc),
        None => (None, state.dummy_hash().to_string()),
    };
    let valid = state
        .hashing(move || auth::verify_password(&secret, &phc))
        .await?;
    match user {
        Some(user) if valid => Ok(user),
        user => {
            if well_formed {
                tracing::warn!(%username, %ip, "failed login");
                // Told once, when the count reaches its bound.
                let within = state.count(
                    "login-account",
                    &username,
                    ACCOUNT_FAILURES,
                    ACCOUNT_WINDOW_S,
                );
                let reached = within
                    && state.exhausted(
                        "login-account",
                        &username,
                        ACCOUNT_FAILURES,
                        ACCOUNT_WINDOW_S,
                    );
                if let Some(user) = user.filter(|_| reached) {
                    let happened = Happened::by_server(EventKind::FailedLogins, Some(ip));
                    security::record(&state.db(), state, &user, happened)?;
                }
            } else {
                tracing::warn!(%ip, "failed login, not a user name");
            }
            state.fail_slowly().await;
            Err(wrong_credentials())
        }
    }
}

/// The same, for an account that may log in.
async fn active_user(state: &AppState, ip: IpAddr, req: LoginRequest) -> ApiResult<User> {
    let user = credentials(state, ip, &req.username, req.password).await?;
    if user.state != AccountState::Active {
        tracing::info!(username = %user.username, %ip, state = ?user.state, "login refused");
        return Err(not_active(user.state));
    }
    tracing::info!(username = %user.username, %ip, "login");
    Ok(user)
}

/// Remembers the language a user's game or browser asks for: the one to
/// write to them in from now on.
fn speaks(state: &AppState, user: &User, lang: Option<Lang>) -> ApiResult<()> {
    if let Some(lang) = lang.filter(|lang| user.lang != Some(*lang)) {
        db::set_lang(&state.db(), user.id, lang)?;
    }
    Ok(())
}

pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Language(lang): Language,
    Json(req): Json<LoginRequest>,
) -> ApiResult<Json<Session>> {
    let user = active_user(&state, ip, req).await?;
    speaks(&state, &user, lang)?;
    Ok(Json(state.new_session(&user)?))
}

pub async fn logout(State(state): State<AppState>, auth: Auth) -> ApiResult<StatusCode> {
    db::delete_session(&state.db(), &auth.token_hash)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The cookie holding a website session, or, with an empty token, the one
/// that removes it. Scripts cannot read it, and browsers only send it with
/// requests made from this site's own pages.
fn session_cookie(state: &AppState, token: &str) -> HeaderValue {
    let age = if token.is_empty() {
        0
    } else {
        db::SESSION_SECONDS
    };
    let secure = if state.https() { "; Secure" } else { "" };
    let cookie = format!(
        "{}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={age}{secure}",
        state.session_cookie()
    );
    HeaderValue::from_str(&cookie).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// Logging in from the website: the session goes into a cookie, and the
/// page only learns who is logged in.
pub async fn web_login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> ApiResult<Response> {
    if !same_origin(&headers, &state) {
        return Err(ApiError::forbidden());
    }
    let user = active_user(&state, ip, req).await?;
    speaks(&state, &user, asked_language(&headers))?;
    let session = state.new_session(&user)?;
    let cookie = session_cookie(&state, &session.token);
    Ok(([(header::SET_COOKIE, cookie)], Json(session.user)).into_response())
}

pub async fn web_logout(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    if !same_origin(&headers, &state) {
        return Err(ApiError::forbidden());
    }
    if let Some(token) = cookie(&headers, state.session_cookie()) {
        db::delete_session(&state.db(), &auth::token_hash(token))?;
    }
    let gone = session_cookie(&state, "");
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, gone)]).into_response())
}
