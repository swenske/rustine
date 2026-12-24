//! Talking to a Rustine server (blocking calls, run off the game thread).

use std::time::{Duration, Instant};

use rustine_net::activity::{
    ActivityDetail, ActivitySummary, ForExport, NewActivity, Resealed, Samples,
};
use rustine_net::api::{
    AccountState, AccountStatus, AdminWaiting, ErrorBody, ErrorCode, LoginRequest, PREFIX, Profile,
    RegisterRequest, ResendRequest, ServerInfo, Session, SetupRequest, UserInfo,
};
use rustine_net::connections::{ConnectionSettings, Connections, Export, LinkStart};
use rustine_net::directory::{self, Instance};
use rustine_net::feedback::{NewReport, Sent, picture_type};
use rustine_net::fitness::{Decline, Fitness, SetFitness};
use rustine_net::identity::{InstanceProof, SignedDirectory};
use rustine_net::meetups::{Answer, Answered, Meetup, NewMeetup};
use rustine_net::mfa::{BrowserApproval, Code, SignIn, SignedIn, ToBrowser, Wait};
use rustine_net::proof::{Kdf, KdfAsk};
use rustine_net::push::{Gone, NewSubscription, PushChange, PushSettings};
use rustine_net::routes::{Board, NewProposal, Proposal, Rating, RatingChange, SharedRoute};
use rustine_net::social::{
    Bravos, Circle, FeedRide, Found, MailChange, MailSettings, Notices, RidingNow,
};
use rustine_net::telemetry::{Consent, Report as TelemetryReport};
use rustine_net::vault::{Item, NewRecovery, NewVault, PutItem, Rewrapped, Vault};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::{info, warn};

use crate::i18n::{language, t};
use crate::tr;

/// Why a call failed, worded for the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// The server could not be reached.
    Network(String),
    /// Something answered, but not the way a Rustine server does.
    NotRustine,
    /// The game did not send what it was asked for, and says why (the key
    /// of a text): a server asking for a password in a way that would
    /// give it away.
    Withheld(&'static str),
    /// The server answered with an error.
    Refused {
        status: u16,
        /// Absent from servers older than 0.2.
        code: Option<ErrorCode>,
        message: String,
    },
}

impl ApiError {
    pub fn is_unauthorized(&self) -> bool {
        matches!(self, Self::Refused { status: 401, .. })
    }

    /// The state of an account that has the right password but may not
    /// log in, when that is why the server refused.
    pub fn account_state(&self) -> Option<AccountState> {
        match self {
            Self::Refused {
                code: Some(code), ..
            } => match code {
                ErrorCode::EmailUnverified => Some(AccountState::Unverified),
                ErrorCode::PendingApproval => Some(AccountState::Pending),
                ErrorCode::Rejected => Some(AccountState::Rejected),
                ErrorCode::Disabled => Some(AccountState::Disabled),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Network(e) => tr!("error.network", detail = e),
            Self::NotRustine => t("error.not_rustine").to_string(),
            Self::Withheld(key) => t(key).to_string(),
            // Worded from the code; from the status for servers that send
            // none.
            Self::Refused {
                status,
                code,
                message,
            } => match (code, status) {
                (Some(ErrorCode::WrongCredentials), _) | (None, 401) => {
                    t("error.wrong_credentials").to_string()
                }
                (Some(ErrorCode::WrongSetupCode), _) | (None, 403) => {
                    t("error.wrong_setup_code").to_string()
                }
                (Some(ErrorCode::AlreadySetUp), _) | (None, 409) => {
                    t("error.already_set_up").to_string()
                }
                (Some(ErrorCode::NotLoggedIn), _) => t("error.not_logged_in").to_string(),
                (Some(ErrorCode::InvalidUsername), _) => t("error.invalid_username").to_string(),
                (Some(ErrorCode::InvalidPassword), _) => t("error.invalid_password").to_string(),
                (Some(ErrorCode::Internal), _) => t("error.internal").to_string(),
                (Some(ErrorCode::InvalidEmail), _) => t("error.email").to_string(),
                (Some(ErrorCode::UsernameTaken), _) => t("error.username_taken").to_string(),
                (Some(ErrorCode::RegistrationClosed), _) => {
                    t("error.registration_closed").to_string()
                }
                (Some(ErrorCode::NotSetUp), _) => t("error.not_set_up").to_string(),
                (Some(ErrorCode::EmailUnverified), _) => t("error.email_unverified").to_string(),
                (Some(ErrorCode::PendingApproval), _) => t("error.pending_approval").to_string(),
                (Some(ErrorCode::Rejected), _) => t("error.rejected").to_string(),
                (Some(ErrorCode::Disabled), _) => t("error.disabled").to_string(),
                (Some(ErrorCode::RateLimited), _) => t("error.rate_limited").to_string(),
                (Some(ErrorCode::WrongState), _) => t("error.wrong_state").to_string(),
                (Some(ErrorCode::InvalidActivity), _) => t("error.invalid_activity").to_string(),
                (Some(ErrorCode::TooManyActivities), _) => {
                    t("error.too_many_activities").to_string()
                }
                (Some(ErrorCode::StravaUnavailable), _) => {
                    t("error.strava_unavailable").to_string()
                }
                (Some(ErrorCode::StravaRefused), _) => t("error.strava_refused").to_string(),
                (Some(ErrorCode::StravaFull), _) => t("error.strava_full").to_string(),
                (Some(ErrorCode::MissingPermission), _) => {
                    t("error.missing_permission").to_string()
                }
                (Some(ErrorCode::NotLinked), _) => t("error.not_linked").to_string(),
                (Some(ErrorCode::InvalidProfile), _) => t("error.invalid_profile").to_string(),
                (Some(ErrorCode::TooSoon), _) => t("error.too_soon").to_string(),
                (Some(ErrorCode::InvalidAvatar), _) => t("error.invalid_avatar").to_string(),
                (Some(ErrorCode::InvalidFitness), _) => t("error.invalid_fitness").to_string(),
                (Some(ErrorCode::InvalidPlan), _) => t("error.invalid_plan").to_string(),
                (Some(ErrorCode::UpdateRequired), _) => t("error.update_required").to_string(),
                (Some(ErrorCode::WrongCode), _) => t("error.wrong_code").to_string(),
                (Some(ErrorCode::MfaRequired), _) => t("error.mfa_required").to_string(),
                (Some(ErrorCode::InvalidToken), _) => t("error.invalid_token").to_string(),
                (Some(ErrorCode::NotFound), _) | (None, 404) => Self::NotRustine.message(),
                _ => tr!("error.refused", message = message),
            },
        }
    }
}

/// The URL of a server from what the player typed. A name alone is a
/// public server, reached over HTTPS: `rustine.example.org` becomes
/// `https://rustine.example.org`. A name or address with a port is a server
/// on the local network, without encryption: `192.0.2.10:7425` becomes
/// `http://192.0.2.10:7425`. An address with a scheme is kept as given.
pub fn normalize_server(input: &str) -> String {
    let input = input.trim().trim_end_matches('/');
    if input.contains("://") {
        return input.to_string();
    }
    let host_has_port = input
        .rsplit_once(':')
        .is_some_and(|(_, port)| port.parse::<u16>().is_ok());
    if host_has_port {
        format!("http://{input}")
    } else {
        format!("https://{input}")
    }
}

/// Whether what is sent to this server, passwords included, travels in
/// clear.
pub fn is_unencrypted(server: &str) -> bool {
    normalize_server(server).starts_with("http://")
}

/// What the game says it is to a server: its name and its version.
pub const USER_AGENT: &str = concat!("Rustine/", env!("CARGO_PKG_VERSION"));

/// What another program of Rustine's says it is instead, once it said so.
static NAMED: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Another program than the game talks to servers from now on (the
/// companion, `crates/companion`), under `program` and this version: a
/// server's administrators see the version of the game an account last
/// played with, which that program is not. Said once, at its start.
pub fn named(program: &str) {
    let _ = NAMED.set(format!("{program}/{}", env!("CARGO_PKG_VERSION")));
}

/// Who asks, as a server reads it.
fn agent() -> &'static str {
    NAMED.get().map_or(USER_AGENT, String::as_str)
}

/// The variables of the environment that send calls through a proxy,
/// those set, by their names only: their values may hold a password.
fn proxies() -> Vec<&'static str> {
    [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
        "NO_PROXY",
        "no_proxy",
    ]
    .into_iter()
    .filter(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
    .collect()
}

pub struct Client {
    base: String,
    agent: ureq::Agent,
}

impl Client {
    pub fn new(server: &str) -> Self {
        Self::within(server, Duration::from_secs(10))
    }

    /// For what nobody waits in front of: a long ride on a slow line
    /// takes more than the few seconds a menu may.
    pub fn patient(server: &str) -> Self {
        Self::within(server, Duration::from_secs(90))
    }

    fn within(server: &str, timeout: Duration) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(timeout))
            // Which game asks: a server's administrators see the version
            // each account last played with.
            .user_agent(agent())
            .build()
            .into();
        Self {
            base: normalize_server(server),
            agent,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{PREFIX}{path}", self.base)
    }

    fn answer<T: DeserializeOwned>(
        mut resp: ureq::http::Response<ureq::Body>,
    ) -> Result<T, ApiError> {
        let status = resp.status().as_u16();
        let kind = resp
            .headers()
            .get("content-type")
            .and_then(|kind| kind.to_str().ok())
            .unwrap_or("")
            .chars()
            .take(60)
            .collect::<String>();
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if (200..300).contains(&status) {
            // A web site that is not a Rustine server answers with a page
            // (a network's own, before it lets anyone out), and a server
            // newer than the game may answer what it cannot read. Said in
            // the log, but never the answer itself: it may hold a token.
            serde_json::from_str(&text).map_err(|e| {
                warn!(
                    status,
                    kind,
                    bytes = text.len(),
                    page = text.trim_start().starts_with('<'),
                    error = ?e.classify(),
                    line = e.line(),
                    column = e.column(),
                    "an answer the game does not understand"
                );
                ApiError::NotRustine
            })
        } else {
            let (code, message) = match serde_json::from_str::<ErrorBody>(&text) {
                Ok(body) => (body.code, body.error),
                Err(_) => (None, String::new()),
            };
            Err(ApiError::Refused {
                status,
                code,
                message,
            })
        }
    }

    fn get<T: DeserializeOwned>(&self, path: &str, token: Option<&str>) -> Result<T, ApiError> {
        let mut req = self
            .agent
            .get(&self.url(path))
            .header("Accept-Language", language().code());
        if let Some(token) = token {
            req = req.header("Authorization", &format!("Bearer {token}"));
        }
        Self::answer(req.call().map_err(|e| ApiError::Network(e.to_string()))?)
    }

    fn post<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, ApiError> {
        let json = serde_json::to_string(body).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .post(&self.url(path))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// Says in the log how a call `what` made at `started` ended, one of
    /// those that reach a server and sign in: where to, how long it took,
    /// and why it failed; never what went nor what came back
    /// (`logfile.rs`' tests), so that a player who cannot connect can
    /// show why.
    fn told<T>(
        &self,
        what: &str,
        started: Instant,
        result: Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        match &result {
            Ok(_) => info!(
                server = %self.base,
                ms = started.elapsed().as_millis() as u64,
                "{what}: answered"
            ),
            Err(e) => self.failed(what, started, e),
        }
        result
    }

    /// The same, for a call that failed.
    fn failed(&self, what: &str, started: Instant, e: &ApiError) {
        let (server, ms) = (&self.base, started.elapsed().as_millis() as u64);
        match e {
            ApiError::Network(error) => warn!(
                %server,
                ms,
                %error,
                proxies = ?proxies(),
                "{what}: the server was not reached"
            ),
            ApiError::NotRustine => warn!(%server, ms, "{what}: not a Rustine server's answer"),
            ApiError::Withheld(why) => warn!(%server, why, "{what}: not sent"),
            ApiError::Refused {
                status,
                code,
                message,
            } => info!(%server, ms, status, ?code, %message, "{what}: refused"),
        }
    }

    pub fn server_info(&self) -> Result<ServerInfo, ApiError> {
        let started = Instant::now();
        let info = self.told("server", started, self.get::<ServerInfo>("/server", None));
        if let Ok(info) = &info {
            info!(
                name = %info.name,
                version = %info.version,
                initialized = info.initialized,
                min_client = ?info.min_client,
                registration = ?info.registration,
                sign_in = info.sign_in,
                "server: what it says of itself"
            );
        }
        info
    }

    /// For what takes minutes: the files of routes, on a slow line.
    pub fn downloading(server: &str) -> Self {
        Self::within(server, Duration::from_secs(900))
    }

    /// The routes the server shares with its members.
    pub fn shared_routes(&self, token: &str) -> Result<Vec<SharedRoute>, ApiError> {
        self.get("/routes", Some(token))
    }

    /// A shared route's file, as the server keeps it: gzipped.
    pub fn shared_route(&self, token: &str, id: i64) -> Result<Vec<u8>, ApiError> {
        self.bytes(&format!("/routes/{id}"), token, 64 << 20)
    }

    /// A shared route's poster in a language: a WebP picture.
    pub fn shared_poster(&self, token: &str, id: i64, lang: &str) -> Result<Vec<u8>, ApiError> {
        self.bytes(
            &format!("/routes/{id}/poster?lang={lang}"),
            token,
            rustine_net::routes::MAX_POSTER_BYTES as u64,
        )
    }

    /// The home page's pictures, which the Accueil shows before anyone is
    /// in (`crate::home_shots`): a 404 from a server older than them.
    pub fn home_shots(&self) -> Result<Vec<rustine_net::home::Shown>, ApiError> {
        self.get("/home/shots", None)
    }

    /// One of the website's own pictures, at `path` of the server (not of
    /// its API): only a path `home_shots::accepted` takes, up to the size
    /// of one of the home page's.
    pub fn website_picture(&self, path: &str) -> Result<Vec<u8>, ApiError> {
        if !crate::home_shots::accepted(path) {
            return Err(ApiError::NotRustine);
        }
        let mut resp = self
            .agent
            .get(&format!("{}{path}", self.base))
            .call()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(ApiError::Refused {
                status,
                code: None,
                message: String::new(),
            });
        }
        resp.body_mut()
            .with_config()
            .limit(rustine_net::home::MAX_SHOT_BYTES as u64)
            .read_to_vec()
            .map_err(|e| ApiError::Network(e.to_string()))
    }

    /// What a path of the API answers, as it is, up to `limit` bytes.
    fn bytes(&self, path: &str, token: &str, limit: u64) -> Result<Vec<u8>, ApiError> {
        let mut resp = self
            .agent
            .get(&self.url(path))
            .header("Authorization", &format!("Bearer {token}"))
            .call()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(ApiError::Refused {
                status,
                code: None,
                message: String::new(),
            });
        }
        resp.body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| ApiError::Network(e.to_string()))
    }

    pub fn setup(&self, req: &SetupRequest) -> Result<Session, ApiError> {
        self.told("setup", Instant::now(), self.post("/setup", req))
    }

    pub fn login(&self, req: &LoginRequest) -> Result<Session, ApiError> {
        self.told("login", Instant::now(), self.post("/login", req))
    }

    /// Signing in, on a server that says `sign_in`: the password, then
    /// a session or a second factor to give.
    pub fn sign_in(&self, req: &SignIn) -> Result<SignedIn, ApiError> {
        self.told("sign-in", Instant::now(), self.post("/sign-in", req))
    }

    /// How an account's password is stretched (`rustine_net::proof`).
    pub fn kdf(&self, req: &KdfAsk) -> Result<Kdf, ApiError> {
        self.told(
            "sign-in: the password's costs",
            Instant::now(),
            self.post("/sign-in/kdf", req),
        )
    }

    /// Sends `body` as the logged-in player, with `method`.
    fn send_as<B: Serialize>(
        &self,
        method: &str,
        path: &str,
        token: &str,
        body: Option<&B>,
    ) -> Result<ureq::http::Response<ureq::Body>, ApiError> {
        let url = self.url(path);
        let bearer = format!("Bearer {token}");
        let json = body
            .map(serde_json::to_string)
            .transpose()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        let sent = match (method, json) {
            ("POST", Some(json)) => self
                .agent
                .post(&url)
                .header("Authorization", &bearer)
                .header("Content-Type", "application/json")
                .send(json),
            ("PUT", Some(json)) => self
                .agent
                .put(&url)
                .header("Authorization", &bearer)
                .header("Content-Type", "application/json")
                .send(json),
            ("DELETE", _) => self
                .agent
                .delete(&url)
                .header("Authorization", &bearer)
                .call(),
            _ => self.agent.get(&url).header("Authorization", &bearer).call(),
        };
        sent.map_err(|e| ApiError::Network(e.to_string()))
    }

    /// An answer that says nothing but that it was done.
    fn done(resp: ureq::http::Response<ureq::Body>) -> Result<(), ApiError> {
        if (200..300).contains(&resp.status().as_u16()) {
            Ok(())
        } else {
            Self::answer::<serde_json::Value>(resp).map(|_| ())
        }
    }

    /// The player's vault (`rustine_net::vault`), if they have one.
    pub fn vault(&self, token: &str) -> Result<Option<Vault>, ApiError> {
        match self.get("/me/vault", Some(token)) {
            Ok(vault) => Ok(Some(vault)),
            Err(ApiError::Refused { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn create_vault(&self, token: &str, req: &NewVault) -> Result<Vault, ApiError> {
        Self::answer(self.send_as("POST", "/me/vault", token, Some(req))?)
    }

    pub fn recover_vault(&self, token: &str, req: &Rewrapped) -> Result<(), ApiError> {
        Self::done(self.send_as("POST", "/me/vault/recover", token, Some(req))?)
    }

    pub fn renew_recovery(&self, token: &str, req: &NewRecovery) -> Result<(), ApiError> {
        Self::done(self.send_as("PUT", "/me/vault/recovery", token, Some(req))?)
    }

    pub fn delete_vault(&self, token: &str) -> Result<(), ApiError> {
        Self::done(self.send_as::<()>("DELETE", "/me/vault", token, None)?)
    }

    pub fn vault_items(&self, token: &str) -> Result<Vec<Item>, ApiError> {
        self.get("/me/vault/items", Some(token))
    }

    pub fn put_item(&self, token: &str, kind: &str, req: &PutItem) -> Result<Item, ApiError> {
        let path = format!("/me/vault/items/{kind}");
        Self::answer(self.send_as("PUT", &path, token, Some(req))?)
    }

    /// The second factor of a sign-in.
    pub fn sign_in_code(&self, req: &Code) -> Result<SignedIn, ApiError> {
        self.told(
            "sign-in: second factor",
            Instant::now(),
            self.post("/sign-in/code", req),
        )
    }

    /// A security key, in a browser: the page to open and the code it
    /// asks for.
    pub fn sign_in_browser(&self, req: &ToBrowser) -> Result<BrowserApproval, ApiError> {
        self.told(
            "sign-in: in a browser",
            Instant::now(),
            self.post("/sign-in/browser", req),
        )
    }

    /// Whether the browser approved the sign-in yet: asked every few
    /// seconds, said in the log only when it fails.
    pub fn sign_in_wait(&self, req: &Wait) -> Result<SignedIn, ApiError> {
        let started = Instant::now();
        self.post("/sign-in/wait", req)
            .inspect_err(|e| self.failed("sign-in: the browser's answer", started, e))
    }

    /// "Not now": the server asks no more for a month.
    pub fn mfa_later(&self, token: &str) -> Result<(), ApiError> {
        let resp = self
            .agent
            .post(&self.url("/me/mfa/later"))
            .header("Authorization", &format!("Bearer {token}"))
            .send_empty()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        match resp.status().as_u16() {
            200..300 => Ok(()),
            status => Err(ApiError::Refused {
                status,
                code: None,
                message: String::new(),
            }),
        }
    }

    pub fn me(&self, token: &str) -> Result<UserInfo, ApiError> {
        self.told("the account", Instant::now(), self.get("/me", Some(token)))
    }

    /// Asks for an account.
    pub fn register(&self, req: &RegisterRequest) -> Result<AccountStatus, ApiError> {
        self.told("registering", Instant::now(), self.post("/register", req))
    }

    /// Asks for the verification mail again.
    pub fn resend(&self, req: &ResendRequest) -> Result<(), ApiError> {
        let json = serde_json::to_string(req).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .post(&self.url("/email/resend"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if resp.status().is_success() {
            Ok(())
        } else {
            // An error always has a body: let it speak.
            Self::answer::<AccountStatus>(resp).map(|_| ())
        }
    }

    /// Changes how others see the player.
    pub fn update_profile(&self, token: &str, profile: &Profile) -> Result<UserInfo, ApiError> {
        let json = serde_json::to_string(profile).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .put(&self.url("/me/profile"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// The player's picture, a PNG the game made: who they are now.
    pub fn put_avatar(&self, token: &str, png: Vec<u8>) -> Result<UserInfo, ApiError> {
        let resp = self
            .agent
            .put(&self.url("/me/avatar"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "image/png")
            .header("Accept-Language", language().code())
            .send(&png[..])
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// The player no longer has a picture.
    pub fn delete_avatar(&self, token: &str) -> Result<UserInfo, ApiError> {
        let resp = self
            .agent
            .delete(&self.url("/me/avatar"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Accept-Language", language().code())
            .call()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// A rider's picture: none when they have none.
    pub fn avatar(&self, token: &str, username: &str) -> Result<Option<Vec<u8>>, ApiError> {
        let mut resp = self
            .agent
            .get(&self.url(&format!("/riders/{username}/avatar")))
            .header("Authorization", &format!("Bearer {token}"))
            .call()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        match resp.status().as_u16() {
            404 => Ok(None),
            status if (200..300).contains(&status) => resp
                .body_mut()
                .with_config()
                .limit(rustine_net::api::MAX_AVATAR_BYTES as u64)
                .read_to_vec()
                .map(Some)
                .map_err(|e| ApiError::Network(e.to_string())),
            status => Err(ApiError::Refused {
                status,
                code: None,
                message: String::new(),
            }),
        }
    }

    /// A rider as members see them on their card.
    pub fn rider_card(
        &self,
        token: &str,
        username: &str,
    ) -> Result<rustine_net::social::RiderCard, ApiError> {
        self.get(&format!("/riders/{username}"), Some(token))
    }

    /// The instances this server's directory lists, if it keeps one.
    pub fn directory(&self) -> Result<Vec<Instance>, ApiError> {
        let url = format!("{}{}/instances", self.base, directory::PREFIX);
        Self::answer(
            self.agent
                .get(&url)
                .call()
                .map_err(|e| ApiError::Network(e.to_string()))?,
        )
    }

    /// The directory's list as it signed it.
    pub fn signed_directory(&self) -> Result<SignedDirectory, ApiError> {
        let url = format!("{}{}/signed", self.base, directory::PREFIX);
        Self::answer(
            self.agent
                .get(&url)
                .call()
                .map_err(|e| ApiError::Network(e.to_string()))?,
        )
    }

    /// The server's proof of who it is, for `challenge`.
    pub fn identity(&self, challenge: &[u8]) -> Result<InstanceProof, ApiError> {
        use base64::Engine;
        let asked = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(challenge);
        self.get(&format!("/identity?challenge={asked}"), None)
    }

    /// Has the server keep a ride. Sent twice, it is kept once.
    pub fn keep_activity(
        &self,
        token: &str,
        ride: &NewActivity,
    ) -> Result<ActivitySummary, ApiError> {
        let json = serde_json::to_string(ride).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .post(&self.url("/activities"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// Tells the administrators of the server what the player says, or a
    /// problem the game met.
    pub fn report(&self, token: &str, report: &NewReport) -> Result<(), ApiError> {
        let json = serde_json::to_string(report).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .post(&self.url("/feedback"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Self::answer::<serde::de::IgnoredAny>(resp).map(|_| ())
        }
    }

    /// Tells the administrators of the server what the player saw wrong
    /// on a route, then sends the picture they saw it in
    /// (`rustine_net::feedback::Sent` says which report it goes to).
    pub fn report_route(
        &self,
        token: &str,
        report: &NewReport,
        picture: &[u8],
    ) -> Result<(), ApiError> {
        let json = serde_json::to_string(report).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .post(&self.url("/feedback"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        let sent: Sent = Self::answer(resp)?;
        let media_type = picture_type(picture).unwrap_or("application/octet-stream");
        let resp = self
            .agent
            .put(&self.url(&format!("/feedback/{}/picture", sent.id)))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", media_type)
            .header("Accept-Language", language().code())
            .send(picture)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Self::answer::<serde::de::IgnoredAny>(resp).map(|_| ())
        }
    }

    /// A route's best times and stars, by its room.
    pub fn board(&self, token: &str, room: &str) -> Result<Board, ApiError> {
        self.get(&format!("/routes/board?route={room}"), Some(token))
    }

    /// How many ride each room now, and the virtual riders with them.
    pub fn rooms(&self, token: &str) -> Result<Vec<rustine_net::ride::RoomCount>, ApiError> {
        self.get(rustine_net::ride::ROOMS_PATH, Some(token))
    }

    /// A rider's fastest lap of a route as it went, by its room: over the
    /// last 90 days (`recent`) or since the beginning.
    pub fn ghost(
        &self,
        token: &str,
        room: &str,
        rider: &str,
        recent: bool,
    ) -> Result<rustine_net::routes::Ghost, ApiError> {
        self.get(
            &format!(
                "/routes/ghost?route={room}&rider={rider}&recent={}",
                u8::from(recent)
            ),
            Some(token),
        )
    }

    /// The player's rides whose best lap the server cannot trace.
    pub fn untraced(&self, token: &str) -> Result<Vec<rustine_net::routes::Untraced>, ApiError> {
        self.get("/activities/untraced", Some(token))
    }

    /// How a ride's best lap went, as this game opened it.
    pub fn put_lap(
        &self,
        token: &str,
        id: i64,
        lap: &rustine_net::routes::LapTrace,
    ) -> Result<(), ApiError> {
        let path = format!("/activities/{id}/lap");
        Self::done(self.send_as("PUT", &path, token, Some(lap))?)
    }

    /// The player's rides on the velodrome the server keeps sealed and on
    /// no board, which it cannot time.
    pub fn unplaced(&self, token: &str) -> Result<Vec<i64>, ApiError> {
        self.get("/activities/unplaced", Some(token))
    }

    /// The seconds of such a ride, as this game opened it, for the server
    /// to time its laps.
    pub fn put_placed(
        &self,
        token: &str,
        id: i64,
        given: &rustine_net::activity::ForExport,
    ) -> Result<(), ApiError> {
        let path = format!("/activities/{id}/placed");
        Self::done(self.send_as("PUT", &path, token, Some(given))?)
    }

    /// What all the server's members rode, added up.
    pub fn stats(&self, token: &str) -> Result<rustine_net::api::ServerStats, ApiError> {
        self.get("/stats", Some(token))
    }

    /// The stars the player gives a route: what its riders think of it
    /// now.
    pub fn rate(&self, token: &str, change: &RatingChange) -> Result<Rating, ApiError> {
        let json = serde_json::to_string(change).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .put(&self.url("/routes/rating"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// The rider's fitness: what they took, what their rides say.
    pub fn fitness(&self, token: &str) -> Result<Fitness, ApiError> {
        self.get("/me/fitness", Some(token))
    }

    /// What the rider achieves, measured now.
    pub fn achievements(&self, token: &str) -> Result<rustine_net::achievements::Mine, ApiError> {
        self.get("/me/achievements", Some(token))
    }

    /// What the rider shows on their card, and who sees the rest.
    pub fn choose_achievements(
        &self,
        token: &str,
        choice: &rustine_net::achievements::Choice,
    ) -> Result<rustine_net::achievements::Mine, ApiError> {
        let json = serde_json::to_string(choice).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .put(&self.url("/me/achievements"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// Another rider's, as they let them be seen.
    pub fn rider_achievements(
        &self,
        token: &str,
        username: &str,
    ) -> Result<rustine_net::achievements::Shown, ApiError> {
        self.get(&format!("/riders/{username}/achievements"), Some(token))
    }

    /// The rider takes an FTP, a highest heart rate, or both.
    pub fn set_fitness(&self, token: &str, set: &SetFitness) -> Result<Fitness, ApiError> {
        let json = serde_json::to_string(set).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .put(&self.url("/me/fitness"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// The training plan the rider follows, and those they finished.
    pub fn training(&self, token: &str) -> Result<rustine_net::training::Training, ApiError> {
        self.get("/me/training", Some(token))
    }

    /// The rider follows a plan, or changes the days and the reminder of
    /// the one they follow.
    pub fn enrol(
        &self,
        token: &str,
        enrol: &rustine_net::training::Enrol,
    ) -> Result<rustine_net::training::Training, ApiError> {
        let json = serde_json::to_string(enrol).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .put(&self.url("/me/training/plan"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// The rider follows no plan any more.
    pub fn leave_plan(&self, token: &str) -> Result<rustine_net::training::Training, ApiError> {
        let resp = self
            .agent
            .delete(&self.url("/me/training/plan"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Accept-Language", language().code())
            .call()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// The rider says no to what their rides offer.
    pub fn decline_fitness(&self, token: &str, decline: &Decline) -> Result<(), ApiError> {
        let json = serde_json::to_string(decline).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .post(&self.url("/me/fitness/decline"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Self::answer::<serde::de::IgnoredAny>(resp).map(|_| ())
        }
    }

    /// The tracks the player proposed for routes, the latest first.
    pub fn my_proposals(&self, token: &str) -> Result<Vec<Proposal>, ApiError> {
        self.get("/routes/proposals/mine", Some(token))
    }

    /// Proposes a track for a route.
    pub fn propose(&self, token: &str, proposal: &NewProposal) -> Result<Proposal, ApiError> {
        let json = serde_json::to_string(proposal).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .post(&self.url("/routes/proposals"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// What the player lets the game tell.
    pub fn consent(&self, token: &str) -> Result<Consent, ApiError> {
        self.get("/me/telemetry", Some(token))
    }

    /// What the player now lets the game tell.
    pub fn set_consent(&self, token: &str, consent: &Consent) -> Result<Consent, ApiError> {
        let json = serde_json::to_string(consent).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .put(&self.url("/me/telemetry"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// Tells the server what the game is let.
    pub fn tell(&self, token: &str, report: &TelemetryReport) -> Result<(), ApiError> {
        let json = serde_json::to_string(report).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .post(&self.url("/telemetry"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Self::answer::<serde::de::IgnoredAny>(resp).map(|_| ())
        }
    }

    /// The rider's latest rides, the most recent first.
    pub fn activities(&self, token: &str, limit: usize) -> Result<Vec<ActivitySummary>, ApiError> {
        self.get(&format!("/activities?limit={limit}"), Some(token))
    }

    /// The rides started before `before`, the latest first.
    pub fn activities_before(
        &self,
        token: &str,
        limit: usize,
        before: Option<i64>,
    ) -> Result<Vec<ActivitySummary>, ApiError> {
        match before {
            Some(before) => self.get(
                &format!("/activities?limit={limit}&before={before}"),
                Some(token),
            ),
            None => self.activities(token, limit),
        }
    }

    /// One ride, second by second.
    /// A ride, its samples sealed if they are kept so (an older server
    /// gives them as they are).
    pub fn activity(&self, token: &str, id: i64) -> Result<ActivityDetail, ApiError> {
        self.get(&format!("/activities/{id}?sealed=1"), Some(token))
    }

    /// Asks, as the logged-in player, for something to be taken away.
    fn delete(&self, path: &str, token: &str) -> Result<(), ApiError> {
        let resp = self
            .agent
            .delete(&self.url(path))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Accept-Language", language().code())
            .call()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if resp.status().is_success() {
            Ok(())
        } else {
            // An error always has a body: let it speak.
            Self::answer::<serde::de::IgnoredAny>(resp).map(|_| ())
        }
    }

    /// Asks, as the logged-in player, for something that takes no word
    /// more than its address.
    fn ask<T: DeserializeOwned>(&self, path: &str, token: &str) -> Result<T, ApiError> {
        let resp = self
            .agent
            .post(&self.url(path))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Accept-Language", language().code())
            .send_empty()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// Puts something in place (`on`), or takes it away, as the logged-in
    /// player, with no word more than its address: the answer says what
    /// it changed.
    fn mark<T: DeserializeOwned>(&self, path: &str, token: &str, on: bool) -> Result<T, ApiError> {
        let url = self.url(path);
        let bearer = format!("Bearer {token}");
        let resp = if on {
            self.agent
                .put(&url)
                .header("Authorization", &bearer)
                .header("Accept-Language", language().code())
                .send_empty()
        } else {
            self.agent
                .delete(&url)
                .header("Authorization", &bearer)
                .header("Accept-Language", language().code())
                .call()
        }
        .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// Who the player follows and who follows them.
    pub fn circle(&self, token: &str) -> Result<Circle, ApiError> {
        self.get("/social", Some(token))
    }

    /// The riders of the server whose name holds what was typed.
    pub fn search_riders(&self, token: &str, typed: &str) -> Result<Vec<Found>, ApiError> {
        let resp = self
            .agent
            .get(&self.url("/social/riders"))
            .query("q", typed)
            .header("Authorization", &format!("Bearer {token}"))
            .header("Accept-Language", language().code())
            .call()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// Asks to follow a rider (`on`), or no longer follows them.
    pub fn follow(&self, token: &str, username: &str, on: bool) -> Result<Circle, ApiError> {
        self.mark(&format!("/social/following/{username}"), token, on)
    }

    /// Lets a rider who asked follow the player (`on`), or no longer;
    /// a yes may follow them back at once (`back`, on a server that says
    /// `follow_back`).
    pub fn let_follow(
        &self,
        token: &str,
        username: &str,
        on: bool,
        back: bool,
    ) -> Result<Circle, ApiError> {
        let query = if on && back { "?follow_back=true" } else { "" };
        self.mark(&format!("/social/followers/{username}{query}"), token, on)
    }

    /// The latest rides of those the player follows.
    pub fn feed(&self, token: &str, limit: usize) -> Result<Vec<FeedRide>, ApiError> {
        self.get(&format!("/social/feed?limit={limit}"), Some(token))
    }

    /// Who of those followed rides now, on a server that says
    /// `riding_now`.
    pub fn riding(&self, token: &str) -> Result<Vec<RidingNow>, ApiError> {
        self.get("/social/riding", Some(token))
    }

    /// Gives a bravo to a ride (`on`), or takes it back.
    pub fn bravo(&self, token: &str, id: i64, on: bool) -> Result<Bravos, ApiError> {
        self.mark(&format!("/activities/{id}/bravo"), token, on)
    }

    /// What the player is told of, the latest first.
    pub fn notices(&self, token: &str) -> Result<Notices, ApiError> {
        self.get("/social/notices", Some(token))
    }

    /// All of it is seen.
    pub fn notices_seen(&self, token: &str) -> Result<Notices, ApiError> {
        self.ask("/social/notices/seen", token)
    }

    /// What waits for an administrator, counted, on a server that says
    /// `admin_waiting`.
    pub fn admin_waiting(&self, token: &str) -> Result<AdminWaiting, ApiError> {
        self.get("/admin/waiting", Some(token))
    }

    /// The rides with friends the player hosts or is asked along to
    /// (`rustine_net::meetups`), the soonest first.
    pub fn meetups(&self, token: &str) -> Result<Vec<Meetup>, ApiError> {
        self.get("/meetups", Some(token))
    }

    /// Hosts one.
    pub fn new_meetup(&self, token: &str, new: &NewMeetup) -> Result<Meetup, ApiError> {
        Self::answer(self.send_as("POST", "/meetups", token, Some(new))?)
    }

    /// Says whether the player comes to one they are asked along to.
    pub fn answer_meetup(&self, token: &str, id: i64, yes: bool) -> Result<Meetup, ApiError> {
        let answer = if yes { Answer::Yes } else { Answer::No };
        let path = format!("/meetups/{id}/answer");
        Self::answer(self.send_as("PUT", &path, token, Some(&Answered { answer }))?)
    }

    /// Calls one of the player's own off.
    pub fn call_off_meetup(&self, token: &str, id: i64) -> Result<(), ApiError> {
        Self::done(self.send_as::<()>("DELETE", &format!("/meetups/{id}"), token, None)?)
    }

    /// Of what the player's phones are told by notifications
    /// (`rustine_net::push`; the companion's).
    pub fn push_settings(&self, token: &str) -> Result<PushSettings, ApiError> {
        self.get("/me/push", Some(token))
    }

    pub fn set_push_settings(
        &self,
        token: &str,
        change: &PushChange,
    ) -> Result<PushSettings, ApiError> {
        let json = serde_json::to_string(change).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .put(&self.url("/me/push"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// A phone subscribes to its rider's notifications.
    pub fn push_subscribe(&self, token: &str, new: &NewSubscription) -> Result<(), ApiError> {
        let json = serde_json::to_string(new).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .put(&self.url("/me/push/subscription"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::done(resp)
    }

    /// It subscribes no more.
    pub fn push_unsubscribe(&self, token: &str, gone: &Gone) -> Result<(), ApiError> {
        let json = serde_json::to_string(gone).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .post(&self.url("/me/push/unsubscribe"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::done(resp)
    }

    /// Of what the player is told by mail.
    pub fn mails(&self, token: &str) -> Result<MailSettings, ApiError> {
        self.get("/me/mails", Some(token))
    }

    pub fn set_mails(&self, token: &str, change: &MailChange) -> Result<MailSettings, ApiError> {
        let json = serde_json::to_string(change).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .put(&self.url("/me/mails"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// Who gave a bravo to one of the player's rides.
    pub fn bravos(&self, token: &str, id: i64) -> Result<Bravos, ApiError> {
        self.get(&format!("/activities/{id}/bravos"), Some(token))
    }

    /// Has the server forget a ride.
    pub fn delete_activity(&self, token: &str, id: i64) -> Result<(), ApiError> {
        self.delete(&format!("/activities/{id}"), token)
    }

    /// Where the player's rides go on to, and how.
    pub fn connections(&self, token: &str) -> Result<Connections, ApiError> {
        self.get("/connections", Some(token))
    }

    pub fn set_connections(
        &self,
        token: &str,
        settings: &ConnectionSettings,
    ) -> Result<Connections, ApiError> {
        let json = serde_json::to_string(settings).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .put(&self.url("/connections"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .header("Accept-Language", language().code())
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    /// The way to Strava, to link the player's account there.
    pub fn strava_link(&self, token: &str) -> Result<LinkStart, ApiError> {
        self.ask("/connections/strava/link", token)
    }

    pub fn strava_unlink(&self, token: &str) -> Result<(), ApiError> {
        self.delete("/connections/strava", token)
    }

    /// Sends a ride on to Strava: a sealed one with its samples, which the
    /// server keeps until Strava has them.
    pub fn export_to_strava(
        &self,
        token: &str,
        id: i64,
        samples: Option<&Samples>,
    ) -> Result<Export, ApiError> {
        let path = format!("/activities/{id}/exports/strava");
        match samples {
            Some(samples) => {
                let body = ForExport {
                    samples: samples.clone(),
                };
                Self::answer(self.send_as("POST", &path, token, Some(&body))?)
            }
            None => self.ask(&path, token),
        }
    }

    /// A ride kept as it came, sealed now.
    pub fn reseal(&self, token: &str, id: i64, req: &Resealed) -> Result<(), ApiError> {
        let path = format!("/activities/{id}/sealed");
        Self::done(self.send_as("PUT", &path, token, Some(req))?)
    }

    /// Where a ride sent on to Strava stands.
    pub fn export_state(&self, token: &str, id: i64) -> Result<Export, ApiError> {
        self.get(&format!("/activities/{id}/exports/strava"), Some(token))
    }

    pub fn logout(&self, token: &str) -> Result<(), ApiError> {
        let resp = self
            .agent
            .post(&self.url("/logout"))
            .header("Authorization", &format!("Bearer {token}"))
            .send_empty()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        match resp.status().as_u16() {
            200..300 | 401 => Ok(()),
            status => Err(ApiError::Refused {
                status,
                code: None,
                message: String::new(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_addresses() {
        assert_eq!(
            normalize_server("rustine.example.org"),
            "https://rustine.example.org"
        );
        assert_eq!(
            normalize_server(" 192.0.2.10:8000/ "),
            "http://192.0.2.10:8000"
        );
        assert_eq!(
            normalize_server("box.example.net:7425"),
            "http://box.example.net:7425"
        );
        assert_eq!(
            normalize_server("https://rustine.example.org/"),
            "https://rustine.example.org"
        );
        assert_eq!(
            normalize_server("http://rustine.example.org"),
            "http://rustine.example.org"
        );
        assert!(is_unencrypted("192.0.2.10:7425"));
        assert!(!is_unencrypted("rustine.example.org"));
    }

    fn refused(status: u16, code: Option<ErrorCode>) -> ApiError {
        ApiError::Refused {
            status,
            code,
            message: "in English".into(),
        }
    }

    #[test]
    fn errors_read_well() {
        // From the code, whatever the status.
        assert_eq!(
            refused(403, Some(ErrorCode::WrongSetupCode)).message(),
            t("error.wrong_setup_code")
        );
        assert_eq!(
            refused(401, Some(ErrorCode::NotLoggedIn)).message(),
            t("error.not_logged_in")
        );
        // From the status with a server that sends no code.
        assert_eq!(refused(403, None).message(), t("error.wrong_setup_code"));
        assert_eq!(refused(401, None).message(), t("error.wrong_credentials"));
        // A code this build does not know never borrows another's wording.
        assert_eq!(
            refused(403, Some(ErrorCode::Unknown)).message(),
            "Le serveur a refusé : in English"
        );
        assert_eq!(refused(404, None).message(), t("error.not_rustine"));
        assert!(refused(401, None).is_unauthorized());
        assert!(!refused(403, None).is_unauthorized());
    }

    #[test]
    fn a_refused_login_may_tell_where_the_account_stands() {
        assert_eq!(
            refused(403, Some(ErrorCode::PendingApproval)).account_state(),
            Some(AccountState::Pending)
        );
        assert_eq!(
            refused(403, Some(ErrorCode::EmailUnverified)).account_state(),
            Some(AccountState::Unverified)
        );
        assert_eq!(
            refused(403, Some(ErrorCode::WrongSetupCode)).account_state(),
            None
        );
        assert_eq!(refused(403, None).account_state(), None);
        assert_eq!(ApiError::NotRustine.account_state(), None);
        // Each of these states has its own words.
        assert!(
            refused(403, Some(ErrorCode::PendingApproval))
                .message()
                .contains("validation")
        );
        assert!(
            refused(409, Some(ErrorCode::UsernameTaken))
                .message()
                .contains("déjà pris")
        );
    }
}
