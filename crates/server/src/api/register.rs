//! Asking for an account, proving one's e-mail address, and getting back in
//! after forgetting a password.
//!
//! Nothing here tells a stranger whether an address has an account: asking
//! for an account with a known address, or for a reset with an unknown one,
//! answers exactly like the ordinary case, and the address's owner gets a
//! mail instead.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use rustine_net::api::{
    AccountState, AccountStatus, ErrorCode, ForgotRequest, MAX_NAME_CHARS, RegisterRequest,
    Registration, ResendRequest, ResetRequest, TokenRequest, short_name,
};
use rustine_net::rules;
use rustine_net::security::EventKind;

use super::session::{Moving, credentials};
use super::{clean, display_name, email, password, username};
use crate::auth::{self, Secret};
use crate::db::{self, NewUser, Purpose};
use crate::error::{ApiError, ApiResult};
use crate::extract::{ClientIp, Language};
use crate::security::{self, Happened};
use crate::state::AppState;

/// A verification link works for two days, a reset link for an hour.
pub const VERIFY_SECONDS: i64 = 48 * 3600;
pub const RESET_SECONDS: i64 = 3600;
/// Requests never verified are forgotten after a week.
pub const UNVERIFIED_SECONDS: i64 = 7 * 24 * 3600;
/// Accounts waiting for a verification or an approval, at most: beyond
/// that, nobody could review them anyway.
const MAX_WAITING: i64 = 200;

pub async fn register(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Language(lang): Language,
    Json(req): Json<RegisterRequest>,
) -> ApiResult<(StatusCode, Json<AccountStatus>)> {
    if state.settings().registration != Registration::Approval {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            ErrorCode::RegistrationClosed,
            "this server takes no new accounts",
        ));
    }
    if !db::has_admin(&state.db())? {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::NotSetUp,
            "this server has no administrator yet",
        ));
    }
    state.limit("register", &ip.to_string(), 5, 3600)?;
    let username = username(&req.username)?;
    // The password itself (a game before proofs), or its keys.
    if req.new_password.is_none() {
        password(&req.password)?;
    }
    let address = email(&req.email)?;
    // Names said: the name others see is made of them, unless one is
    // given; a game before 0.50 says none.
    let names = match (req.first_name.as_deref(), req.last_name.as_deref()) {
        (None, None) => None,
        (first, last) => Some(
            clean(first, MAX_NAME_CHARS)
                .zip(clean(last, MAX_NAME_CHARS))
                .ok_or_else(|| {
                    ApiError::bad_request(ErrorCode::InvalidProfile, "a first and a last name")
                })?,
        ),
    };
    let display_name = match (&names, clean(req.display_name.as_deref(), MAX_NAME_CHARS)) {
        (_, Some(given)) => given,
        (Some((first, last)), None) => short_name(first, last),
        (None, None) => display_name(None, &username),
    };
    let message = clean(req.message.as_deref(), rules::MESSAGE_MAX_CHARS);

    // Hashed whatever comes next, so that every answer takes as long.
    let moving = match &req.new_password {
        Some(new) => Some(Moving::of(&state, new).await?),
        None => None,
    };
    let phc = match &moving {
        Some(moving) => moving.scrambled().to_string(),
        None => {
            let secret = req.password;
            state
                .hashing(move || auth::hash_password(&secret))
                .await??
        }
    };

    let created = {
        let conn = state.db();
        // User names are public: saying one is taken gives nothing away.
        if rules::is_reserved_username(&username) || db::find_user(&conn, &username)?.is_some() {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                ErrorCode::UsernameTaken,
                "this user name is taken",
            ));
        }
        if db::waiting_accounts(&conn)? >= MAX_WAITING {
            return Err(ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                ErrorCode::RateLimited,
                "too many accounts are waiting for approval, try again later",
            ));
        }
        // A banned address first: its account, if it is still there, is
        // switched off for good.
        if db::is_banned(&conn, &address)? {
            Err(Unmade::Banned)
        } else if db::user_by_email(&conn, &address)?.is_some() {
            Err(Unmade::Taken)
        } else {
            let user = db::create_user(
                &conn,
                &NewUser {
                    username: &username,
                    display_name: &display_name,
                    password_hash: &phc,
                    is_admin: false,
                    email: Some(&address),
                    state: AccountState::Unverified,
                    message: message.as_deref(),
                    lang,
                },
            )?;
            if let Some(moving) = &moving {
                moving.keep(&conn, user.id)?;
            }
            if let Some((first, last)) = &names {
                db::set_names(&conn, user.id, first, last)?;
            }
            // What the player lets their game tell, from the start.
            if let Some(consent) = req.telemetry.filter(|consent| consent.any()) {
                db::set_consent(&conn, user.id, consent)?;
            }
            let token = auth::new_token()?;
            db::put_token(
                &conn,
                &auth::token_hash(&token),
                user.id,
                Purpose::Verify,
                &address,
                VERIFY_SECONDS,
            )?;
            Ok((user, token))
        }
    };
    let texts = state.texts().speaking(lang);
    let mail = match &created {
        Ok((user, token)) => {
            tracing::info!(username = %user.username, %ip, "account asked for");
            texts.verify(&address, &user.display_name, token)
        }
        Err(Unmade::Taken) => {
            tracing::info!(%ip, "account asked for with an address that has one");
            texts.already_registered(&address)
        }
        Err(Unmade::Banned) => {
            tracing::info!(%ip, "account asked for with a banned address");
            texts.banned_address(&address)
        }
    };
    state.mailer().send(mail, db::now());
    Ok((
        StatusCode::CREATED,
        Json(AccountStatus {
            state: AccountState::Unverified,
        }),
    ))
}

/// Why no account was made for an address: what its owner is told.
enum Unmade {
    /// It has one.
    Taken,
    /// An administrator banned it.
    Banned,
}

/// The link of a verification mail was opened, and its button pressed.
pub async fn verify(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<TokenRequest>,
) -> ApiResult<Json<AccountStatus>> {
    state.limit("token", &ip.to_string(), 30, 600)?;
    let texts = state.texts();
    let (state_now, notices) = {
        let conn = state.db();
        let hash = auth::token_hash(req.token.trim());
        let (user_id, address) =
            db::take_token(&conn, &hash, Purpose::Verify)?.ok_or_else(ApiError::invalid_token)?;
        let user = db::user_by_id(&conn, user_id)?.ok_or_else(ApiError::invalid_token)?;
        if user.state == AccountState::Unverified {
            // A new account: its administrators now have something to do.
            db::set_state(&conn, user.id, AccountState::Pending)?;
            tracing::info!(username = %user.username, %ip, "address verified, account waits for approval");
            let request = db::admin_user(&conn, user.id)?;
            let message = request.as_ref().and_then(|r| r.message.as_deref());
            let notices = db::admin_mailboxes(&conn)?
                .iter()
                .map(|(_, to, lang)| {
                    texts
                        .speaking(*lang)
                        .waiting(to, &user.username, &address, message)
                })
                .collect();
            (AccountState::Pending, notices)
        } else {
            // A new address for an existing account, unless someone else
            // took it meanwhile.
            let taken = db::user_by_email(&conn, &address)?
                .is_some_and(|other| other.id != user.id)
                || db::is_banned(&conn, &address)?;
            if taken {
                return Err(ApiError::invalid_token());
            }
            db::set_email(&conn, user.id, &address)?;
            tracing::info!(username = %user.username, %ip, "new address verified");
            // Said to the address it replaces.
            let happened =
                Happened::by_owner(EventKind::EmailChanged, Some(ip)).with_detail(&address);
            security::record(&conn, &state, &user, happened)?;
            (user.state, Vec::new())
        }
    };
    for mail in notices {
        state.mailer().send(mail, db::now());
    }
    Ok(Json(AccountStatus { state: state_now }))
}

/// Sends the verification mail again, to a corrected address if one is
/// given. Needs the password: the account has no other proof of who asks.
pub async fn resend(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<ResendRequest>,
) -> ApiResult<StatusCode> {
    state.limit("resend", &ip.to_string(), 5, 3600)?;
    let corrected = match req.email.as_deref().map(str::trim) {
        Some(address) if !address.is_empty() => Some(email(address)?),
        _ => None,
    };
    let secret = Secret::of(req.password, req.proof);
    let (user, _) = credentials(&state, ip, &req.username, secret).await?;
    if user.state != AccountState::Unverified {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::WrongState,
            "this account's address is already verified",
        ));
    }
    let texts = state.texts().speaking(user.lang);
    let mail = {
        let conn = state.db();
        let current = user.email.clone().unwrap_or_default();
        let address = corrected.unwrap_or_else(|| current.clone());
        let taken = db::user_by_email(&conn, &address)?.is_some_and(|other| other.id != user.id);
        if db::is_banned(&conn, &address)? {
            // A banned address: its owner is told, the account keeps its own.
            texts.banned_address(&address)
        } else if taken {
            // Someone else's address: the same.
            texts.already_registered(&address)
        } else {
            if address != current {
                db::set_email(&conn, user.id, &address)?;
            }
            let token = auth::new_token()?;
            db::put_token(
                &conn,
                &auth::token_hash(&token),
                user.id,
                Purpose::Verify,
                &address,
                VERIFY_SECONDS,
            )?;
            texts.verify(&address, &user.display_name, &token)
        }
    };
    state.mailer().send(mail, db::now());
    Ok(StatusCode::NO_CONTENT)
}

/// "I forgot my password": always the same answer, and a mail if the
/// address has an account that can log in.
pub async fn forgot(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<ForgotRequest>,
) -> ApiResult<StatusCode> {
    state.limit("forgot", &ip.to_string(), 5, 3600)?;
    let address = req.email.trim();
    if rules::validate_email(address).is_err() {
        return Ok(StatusCode::NO_CONTENT);
    }
    // One mailbox does not get more than a few of these an hour, whoever
    // asks.
    if state
        .limit("forgot-address", &rules::email_key(address), 3, 3600)
        .is_err()
    {
        return Ok(StatusCode::NO_CONTENT);
    }
    let mail = {
        let conn = state.db();
        match db::user_by_email(&conn, address)? {
            Some(user) if user.state == AccountState::Active => {
                let token = auth::new_token()?;
                let to = user.email.clone().unwrap_or_else(|| address.to_string());
                db::put_token(
                    &conn,
                    &auth::token_hash(&token),
                    user.id,
                    Purpose::Reset,
                    &to,
                    RESET_SECONDS,
                )?;
                tracing::info!(username = %user.username, %ip, "password reset asked for");
                Some(
                    state
                        .texts()
                        .speaking(user.lang)
                        .reset(&to, &user.display_name, &token),
                )
            }
            _ => None,
        }
    };
    if let Some(mail) = mail {
        state.mailer().send(mail, db::now());
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The link of a reset mail was opened and a new password chosen.
pub async fn reset(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<ResetRequest>,
) -> ApiResult<StatusCode> {
    state.limit("token", &ip.to_string(), 30, 600)?;
    // The new password as its keys; the password itself from a page
    // loaded before proofs, which makes the account take its password
    // again.
    let moving = match &req.new_password {
        Some(new) => Some(Moving::of(&state, new).await?),
        None => {
            password(&req.password)?;
            None
        }
    };
    let phc = match &moving {
        Some(_) => None,
        None => {
            let secret = req.password;
            Some(
                state
                    .hashing(move || auth::hash_password(&secret))
                    .await??,
            )
        }
    };
    let conn = state.db();
    let hash = auth::token_hash(req.token.trim());
    let (user_id, _) =
        db::take_token(&conn, &hash, Purpose::Reset)?.ok_or_else(ApiError::invalid_token)?;
    let Some(user) = db::user_by_id(&conn, user_id)? else {
        return Err(ApiError::invalid_token());
    };
    let happened = Happened::by_owner(EventKind::PasswordReset, Some(ip));
    match (&moving, &phc) {
        // Whoever was logged in with the old password is not any more.
        (Some(moving), _) => moving.take(&conn, &state, &user, None, happened)?,
        (None, Some(phc)) => {
            db::set_password(&conn, user_id, phc)?;
            db::delete_sessions(&conn, user_id, None)?;
            security::record(&conn, &state, &user, happened)?;
        }
        (None, None) => unreachable!("a password or its keys"),
    }
    // The new password knows nothing of the vault's key: it waits for the
    // recovery key, or a computer that still holds it.
    super::vault::follow_password(&conn, &state, &user, None, Some(ip))?;
    Ok(StatusCode::NO_CONTENT)
}
