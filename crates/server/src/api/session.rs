//! Creating the administrator, logging in and out: with a token for the
//! game, with a cookie for the website.

use std::net::IpAddr;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rustine_net::api::{AccountState, ErrorCode, LoginRequest, Session, SetupRequest, UserInfo};
use rustine_net::mfa::{
    BROWSER_TRUST_DAYS, Challenge, Code, DEVICE_NAME_CHARS, DeviceGrant, DeviceKind, Enrol,
    GAME_TRUST_DAYS, Method, SignIn, SignedIn,
};
use rustine_net::proof::{Costs, Kdf, KdfAsk, NewPassword, SALT_LEN};
use rustine_net::rules;
use rustine_net::security::EventKind;
use serde::Serialize;

use super::{display_name, email, password, username, wrong_credentials};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;

use crate::auth::{self, Checked, Secret};
use crate::db::{self, Credentials, NewUser, User};
use crate::error::{ApiError, ApiResult};
use crate::extract::{
    ClientIp, Enrolling, Language, asked_language, cookie, same_origin, version_said,
};
use crate::i18n::Lang;
use crate::mfa;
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
    // The password itself (a game before proofs), or its keys.
    if req.new_password.is_none() {
        password(&req.password)?;
    }
    // Whoever holds the setup code runs the server: their address is
    // taken at their word.
    let address = match req.email.as_deref().map(str::trim) {
        Some(address) if !address.is_empty() => Some(email(address)?),
        _ => None,
    };
    let display_name = display_name(req.display_name.as_deref(), &username);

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
        if let Some(moving) = &moving {
            moving.keep(&state.db(), user.id)?;
        }
        *code = None;
        user
    };
    tracing::info!(username = %user.username, %ip, "administrator account created, setup is over");
    Ok((StatusCode::CREATED, Json(state.new_session(&user, None)?)))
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

/// Checks a user name and its password (or its proof), whatever the
/// account's state: the state is only told to whoever knows the password.
pub(super) async fn credentials(
    state: &AppState,
    ip: IpAddr,
    name: &str,
    secret: Secret,
) -> ApiResult<(User, Credentials)> {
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
    let (user, creds) = match found {
        Some((user, creds)) => (Some(user), creds),
        // A name that is no account takes as long as one that is.
        None => (
            None,
            Credentials {
                phc: state.dummy_hash().to_string(),
                kdf: None,
                verifier: None,
            },
        ),
    };
    let checking = creds.clone();
    let checked = state
        .hashing(move || auth::check(&secret, &checking.phc, checking.verifier.as_deref()))
        .await?;
    match (user, checked) {
        (Some(user), Checked::Right) => Ok((user, creds)),
        (Some(_), Checked::OlderGame) => Err(update_required(
            "this account no longer takes its password this way: update your game",
        )),
        (user, _) => {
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
async fn active_user(
    state: &AppState,
    ip: IpAddr,
    name: &str,
    secret: Secret,
) -> ApiResult<(User, Credentials)> {
    let (user, creds) = credentials(state, ip, name, secret).await?;
    if user.state != AccountState::Active {
        tracing::info!(username = %user.username, %ip, state = ?user.state, "login refused");
        return Err(not_active(user.state));
    }
    tracing::info!(username = %user.username, %ip, "password checked");
    Ok((user, creds))
}

/// What the server keeps of a password set as its keys: how it is
/// stretched, and the hash of its proof. Refused when it is not one.
pub(super) async fn kept(state: &AppState, new: &NewPassword) -> ApiResult<(String, String)> {
    if !new.well_formed() {
        return Err(ApiError::bad_request(
            ErrorCode::InvalidPassword,
            "not a password's keys: costs too low, or a salt or a proof that is none",
        ));
    }
    let kdf = serde_json::to_string(&Kdf {
        costs: new.costs,
        salt: new.salt.clone(),
        legacy: false,
    })
    .map_err(anyhow::Error::from)?;
    let proof = new.proof.clone();
    let verifier = state.hashing(move || auth::hash_password(&proof)).await??;
    Ok((kdf, verifier))
}

/// What an account keeps once it takes proofs: how its password is
/// stretched, the hash of its proof, and a hash nothing matches in place
/// of its password's. Hashes only: it may wait in a sign-in.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Moving {
    kdf: String,
    verifier: String,
    scrambled: String,
}

impl Moving {
    /// Refused when `new` is not a password's keys.
    pub(super) async fn of(state: &AppState, new: &NewPassword) -> ApiResult<Self> {
        let (kdf, verifier) = kept(state, new).await?;
        let scrambled = state.hashing(auth::scrambled).await??;
        Ok(Self {
            kdf,
            verifier,
            scrambled,
        })
    }

    /// A hash nothing matches, for the account's password.
    pub(super) fn scrambled(&self) -> &str {
        &self.scrambled
    }

    /// Keeps them for an account made with them.
    pub(super) fn keep(&self, conn: &rusqlite::Connection, user_id: i64) -> ApiResult<()> {
        db::set_proof(conn, user_id, &self.kdf, &self.verifier, &self.scrambled)?;
        Ok(())
    }

    /// The account takes these keys from now on: every session it had
    /// ends but `keep` (the games too old for proofs among them, which are
    /// told to update).
    pub(super) fn take(
        &self,
        conn: &rusqlite::Connection,
        state: &AppState,
        user: &User,
        keep: Option<&str>,
        happened: Happened,
    ) -> ApiResult<()> {
        self.keep(conn, user.id)?;
        db::delete_sessions(conn, user.id, keep)?;
        security::record(conn, state, user, happened)?;
        tracing::info!(username = %user.username, "the account's password is proven from now on");
        Ok(())
    }
}

/// How an account's password is stretched, for a game or a page to make
/// its proof. A name that is no account, or an account that still takes
/// its password, gets a salt of its own all the same, the same every time.
pub async fn kdf(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<KdfAsk>,
) -> ApiResult<Json<Kdf>> {
    state.limit("kdf", &ip.to_string(), 60, 600)?;
    let username = req.username.trim().to_lowercase();
    let found = if rules::validate_username(&username).is_ok() {
        db::find_user(&state.db(), &username)?
    } else {
        None
    };
    let kept = found
        .as_ref()
        .and_then(|(_, creds)| creds.kdf.as_deref())
        .and_then(|kdf| serde_json::from_str::<Kdf>(kdf).ok());
    Ok(Json(kept.unwrap_or_else(|| {
        let tag = state.keys().fake_salt().tag(username.as_bytes());
        Kdf {
            costs: Costs::V1,
            salt: URL_SAFE_NO_PAD.encode(&tag[..SALT_LEN]),
            legacy: found.is_some(),
        }
    })))
}

/// Remembers the language a user's game or browser asks for, where the
/// account has none yet: the one to write to them in, and the one their
/// games speak. One it has (asked at sign-up, or chosen since) changes
/// only by their choice (`PUT /me/profile`: the game's language, their
/// profile, their account's page): a device in another language never
/// changes it (a tablet in English had a French rider's mails written
/// in English).
pub(super) fn speaks(state: &AppState, user: &mut User, lang: Option<Lang>) -> ApiResult<()> {
    if let Some(lang) = lang.filter(|_| user.lang.is_none()) {
        db::set_lang(&state.db(), user.id, lang)?;
        user.lang = Some(lang);
    }
    Ok(())
}

/// How long a sign-in waits for its second factor.
const SECOND_STEP_S: i64 = 5 * 60;
/// Codes tried on one sign-in before it is over: the password again.
const CODE_ATTEMPTS: u32 = 5;
/// Wrong second factors on one account within an hour before it takes no
/// more for the rest of the hour, and its owner is told. Only whoever
/// knows the password gets this far.
const ACCOUNT_CODE_FAILURES: u32 = 10;

/// Where a sign-in comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Through {
    Game,
    Web,
}

impl Through {
    fn code(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Web => "web",
        }
    }

    fn device(self) -> DeviceKind {
        match self {
            Self::Game => DeviceKind::Game,
            Self::Web => DeviceKind::Browser,
        }
    }

    fn trust_days(self) -> i64 {
        match self {
            Self::Game => GAME_TRUST_DAYS,
            Self::Web => BROWSER_TRUST_DAYS,
        }
    }
}

/// After the password: a session, through the trusted device it may come
/// from, or a second factor to ask for.
enum Step {
    Session {
        user: Box<User>,
        device: Option<i64>,
    },
    Challenge(Challenge),
}

/// The first step of signing in: the password, then whether a second
/// factor is needed. A device trusted by the account skips it.
#[allow(clippy::too_many_arguments)]
async fn first_step(
    state: &AppState,
    ip: IpAddr,
    name: &str,
    secret: Secret,
    migrate: Option<&NewPassword>,
    device: Option<String>,
    trusted: Option<&str>,
    through: Through,
) -> ApiResult<Step> {
    let (user, creds) = active_user(state, ip, name, secret).await?;
    // A game that knows proofs gave the password one last time: its keys
    // are taken once the sign-in is over, the second factor given too.
    let moving = match migrate.filter(|_| !creds.proves()) {
        Some(new) => Some(Moving::of(state, new).await?),
        None => None,
    };
    let shielded = || Happened::by_owner(EventKind::PasswordShielded, Some(ip));
    let now = db::now();
    let conn = state.db();
    if !db::has_second_factor(&conn, user.id)? {
        if let Some(moving) = &moving {
            moving.take(&conn, state, &user, None, shielded())?;
        }
        return Ok(Step::Session {
            user: Box::new(user),
            device: None,
        });
    }
    let known = match trusted {
        Some(token) => db::trusted_device(&conn, &auth::token_hash(token.trim()), user.id, now)?,
        None => None,
    };
    if let Some(device) = known {
        tracing::info!(username = %user.username, %ip, device, "trusted device, no second factor");
        if let Some(moving) = &moving {
            moving.take(&conn, state, &user, None, shielded())?;
        }
        return Ok(Step::Session {
            user: Box::new(user),
            device: Some(device),
        });
    }
    let challenge = auth::new_token()?;
    let expires_at = now + SECOND_STEP_S;
    let moving = moving
        .map(|moving| serde_json::to_string(&moving))
        .transpose()
        .map_err(anyhow::Error::from)?;
    db::create_sign_in(
        &conn,
        &auth::token_hash(&challenge),
        user.id,
        through.code(),
        device.as_deref(),
        moving.as_deref(),
        now,
        expires_at,
    )?;
    Ok(Step::Challenge(Challenge {
        challenge,
        methods: methods(state, &conn, user.id)?,
        expires_at,
    }))
}

/// The second factors an account may give: its app's codes if it has
/// one, a recovery code, a passkey if it has one and they are used here.
fn methods(state: &AppState, conn: &rusqlite::Connection, user_id: i64) -> ApiResult<Vec<Method>> {
    let mut methods = Vec::new();
    if db::has_app(conn, user_id)? {
        methods.push(Method::Totp);
    }
    methods.push(Method::Recovery);
    if state.passkeys().is_some() && !db::passkeys(conn, user_id)?.is_empty() {
        methods.push(Method::Passkey);
    }
    Ok(methods)
}

/// What a second step gives: the account, and the device it trusts from
/// now on, if it was asked to.
pub(super) struct Passed {
    pub(super) user: User,
    pub(super) trusted: Option<(i64, DeviceGrant)>,
}

/// The second step: a code for a sign-in that waits for one.
async fn second_step(
    state: &AppState,
    ip: IpAddr,
    code: &Code,
    through: Through,
) -> ApiResult<Passed> {
    state.limit("second-factor", &ip.to_string(), 30, 600)?;
    let now = db::now();
    let hash = auth::token_hash(code.challenge.trim());
    let outcome = {
        let conn = state.db();
        let (waiting, user) = waiting(state, &conn, &hash, through, now)?;
        match mfa::use_code(&conn, state.keys(), user.id, &code.code, now)? {
            Some(method) => passed(
                state,
                &conn,
                &hash,
                user,
                waiting.device,
                method,
                code.remember,
                ip,
                through,
            ),
            None => Err(failed(state, &conn, &user, ip)?),
        }
    };
    if outcome.is_err() {
        state.fail_slowly().await;
    }
    outcome
}

/// The sign-in of `hash`, waiting for its second factor through `through`,
/// and its account; an attempt at it counted. Refused when it is no more,
/// tried too often, or its account takes no more second factors for now.
pub(super) fn waiting(
    state: &AppState,
    conn: &rusqlite::Connection,
    hash: &str,
    through: Through,
    now: i64,
) -> ApiResult<(db::WaitingSignIn, User)> {
    let waiting = db::attempt_sign_in(conn, hash, now)?
        .filter(|waiting| waiting.kind == through.code())
        .ok_or_else(ApiError::invalid_token)?;
    let user = db::user_by_id(conn, waiting.user_id)?
        .filter(|user| user.state == AccountState::Active)
        .ok_or_else(ApiError::invalid_token)?;
    if waiting.attempts > CODE_ATTEMPTS {
        db::delete_sign_in(conn, hash)?;
        return Err(ApiError::invalid_token());
    }
    if state.exhausted(
        "second-factor-account",
        &user.username,
        ACCOUNT_CODE_FAILURES,
        3600,
    ) {
        return Err(ApiError::rate_limited());
    }
    Ok((waiting, user))
}

/// A second factor that did not serve: counted against the account, its
/// owner told when they reach their bound. The refusal to answer.
pub(super) fn failed(
    state: &AppState,
    conn: &rusqlite::Connection,
    user: &User,
    ip: IpAddr,
) -> ApiResult<ApiError> {
    tracing::warn!(username = %user.username, %ip, "wrong second factor");
    let within = state.count(
        "second-factor-account",
        &user.username,
        ACCOUNT_CODE_FAILURES,
        3600,
    );
    let reached = within
        && state.exhausted(
            "second-factor-account",
            &user.username,
            ACCOUNT_CODE_FAILURES,
            3600,
        );
    if reached {
        let happened = Happened::by_server(EventKind::SecondFactorFailures, Some(ip));
        security::record(conn, state, user, happened)?;
    }
    Ok(wrong_code())
}

/// A second factor served the sign-in of `hash`: it is over; whatever
/// whoever runs the server asked of the account's factors is off; a
/// recovery code used is said; the device is trusted if asked.
#[allow(clippy::too_many_arguments)]
pub(super) fn passed(
    state: &AppState,
    conn: &rusqlite::Connection,
    hash: &str,
    user: User,
    device: Option<String>,
    method: Method,
    remember: bool,
    ip: IpAddr,
    through: Through,
) -> ApiResult<Passed> {
    let now = db::now();
    let by_owner = |kind| Happened::by_owner(kind, Some(ip));
    let moving = db::sign_in_moving(conn, hash)?
        .and_then(|moving| serde_json::from_str::<Moving>(&moving).ok());
    db::delete_sign_in(conn, hash)?;
    if let Some(moving) = moving {
        moving.take(
            conn,
            state,
            &user,
            None,
            by_owner(EventKind::PasswordShielded),
        )?;
    }
    if db::keep_second_factors(conn, user.id)? {
        security::record(conn, state, &user, by_owner(EventKind::MfaResetKept))?;
    }
    if method == Method::Recovery {
        security::record(conn, state, &user, by_owner(EventKind::RecoveryCodeUsed))?;
    }
    let trusted = if remember {
        let token = auth::new_token()?;
        let expires_at = now + through.trust_days() * 24 * 3600;
        let name = device.unwrap_or_default();
        let id = db::trust_device(
            conn,
            user.id,
            through.device(),
            &name,
            &auth::token_hash(&token),
            now,
            expires_at,
        )?;
        let happened = by_owner(EventKind::DeviceTrusted).with_detail(&name);
        security::record(conn, state, &user, happened)?;
        Some((id, DeviceGrant { token, expires_at }))
    } else {
        None
    };
    tracing::info!(username = %user.username, %ip, ?method, "second factor");
    Ok(Passed { user, trusted })
}

fn wrong_code() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        ErrorCode::WrongCode,
        "not a code of this account's second factor",
    )
}

fn update_required(what: &str) -> ApiError {
    ApiError::new(StatusCode::FORBIDDEN, ErrorCode::UpdateRequired, what)
}

/// Logging in, as games before two-step verification do: refused to an
/// account with a second factor, or that needs one now, which they could
/// not give.
pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Language(lang): Language,
    Json(req): Json<LoginRequest>,
) -> ApiResult<Json<Session>> {
    let (mut user, _) =
        active_user(&state, ip, &req.username, Secret::Password(req.password)).await?;
    let has_factor = db::has_second_factor(&state.db(), user.id)?;
    if has_factor {
        return Err(update_required(
            "this account uses two-step verification: update your game to log in",
        ));
    }
    if state.mfa().restricting(db::now()) {
        return Err(update_required(
            "this server requires two-step verification: update your game to log in",
        ));
    }
    speaks(&state, &mut user, lang)?;
    Ok(Json(state.new_session(&user, None)?))
}

/// Signing in from the game, first step.
pub async fn sign_in(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Language(lang): Language,
    Json(req): Json<SignIn>,
) -> ApiResult<Json<SignedIn>> {
    let device = super::clean(req.device.as_deref(), DEVICE_NAME_CHARS);
    let step = first_step(
        &state,
        ip,
        &req.username,
        Secret::of(req.password, req.proof),
        req.migrate.as_ref(),
        device,
        req.trusted.as_deref(),
        Through::Game,
    )
    .await?;
    Ok(Json(match step {
        Step::Session { mut user, device } => {
            speaks(&state, &mut user, lang)?;
            // The version a game says when it signs in, which those
            // before 0.81 say nowhere else.
            let game = req.client.as_deref().and_then(version_said);
            db::seen(&state.db(), user.id, game.as_deref(), db::now())?;
            SignedIn::Session(Box::new(state.new_session(&user, device)?))
        }
        Step::Challenge(challenge) => SignedIn::SecondFactor(challenge),
    }))
}

/// Signing in from the game, second step.
pub async fn sign_in_code(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Language(lang): Language,
    Json(code): Json<Code>,
) -> ApiResult<Json<SignedIn>> {
    let mut passed = second_step(&state, ip, &code, Through::Game).await?;
    speaks(&state, &mut passed.user, lang)?;
    let mut session = state.new_session(&passed.user, passed.trusted.as_ref().map(|t| t.0))?;
    session.trusted = passed.trusted.map(|t| t.1);
    Ok(Json(SignedIn::Session(Box::new(session))))
}

pub async fn logout(
    State(state): State<AppState>,
    Enrolling(auth): Enrolling,
) -> ApiResult<StatusCode> {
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
    cookie_of(state, state.session_cookie(), token, age)
}

/// The cookie of a trusted browser: what it skips the second factor with.
fn trusted_cookie(state: &AppState, grant: &DeviceGrant) -> HeaderValue {
    let age = BROWSER_TRUST_DAYS * 24 * 3600;
    cookie_of(state, state.trusted_cookie(), &grant.token, age)
}

fn cookie_of(state: &AppState, name: &str, value: &str, age: i64) -> HeaderValue {
    let secure = if state.https() { "; Secure" } else { "" };
    let cookie =
        format!("{name}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={age}{secure}");
    HeaderValue::from_str(&cookie).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// What the website learns of a sign-in: never a token, which goes into a
/// cookie.
#[derive(Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
enum WebSignedIn {
    Session {
        user: Box<UserInfo>,
        #[serde(skip_serializing_if = "Option::is_none")]
        enrol: Option<Enrol>,
    },
    SecondFactor(Challenge),
}

/// The session of a sign-in done on the website, in its cookie.
pub(super) fn web_session(
    state: &AppState,
    user: &User,
    device: Option<i64>,
    trusted: Option<&DeviceGrant>,
) -> ApiResult<Response> {
    let session = state.new_session(user, device)?;
    let mut headers = HeaderMap::new();
    headers.append(header::SET_COOKIE, session_cookie(state, &session.token));
    if let Some(grant) = trusted {
        headers.append(header::SET_COOKIE, trusted_cookie(state, grant));
    }
    let body = WebSignedIn::Session {
        user: Box::new(session.user),
        enrol: session.enrol,
    };
    Ok((headers, Json(body)).into_response())
}

/// Logging in from the website: the password, then, for an account with a
/// second factor, its code (`web_login_code`), unless this browser is
/// trusted. The session goes into a cookie, and the page only learns who
/// is logged in.
pub async fn web_login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> ApiResult<Response> {
    if !same_origin(&headers, &state) {
        return Err(ApiError::forbidden());
    }
    let browser = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(mfa::browser_name);
    let trusted = cookie(&headers, state.trusted_cookie());
    let step = first_step(
        &state,
        ip,
        &req.username,
        Secret::of(req.password, req.proof),
        None,
        browser,
        trusted,
        Through::Web,
    )
    .await?;
    match step {
        Step::Session { mut user, device } => {
            speaks(&state, &mut user, asked_language(&headers))?;
            web_session(&state, &user, device, None)
        }
        Step::Challenge(challenge) => {
            Ok(Json(WebSignedIn::SecondFactor(challenge)).into_response())
        }
    }
}

/// The website's second step.
pub async fn web_login_code(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(code): Json<Code>,
) -> ApiResult<Response> {
    if !same_origin(&headers, &state) {
        return Err(ApiError::forbidden());
    }
    let mut passed = second_step(&state, ip, &code, Through::Web).await?;
    speaks(&state, &mut passed.user, asked_language(&headers))?;
    let (device, grant) = match &passed.trusted {
        Some((id, grant)) => (Some(*id), Some(grant)),
        None => (None, None),
    };
    web_session(&state, &passed.user, device, grant)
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
