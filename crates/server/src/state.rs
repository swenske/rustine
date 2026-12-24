//! What every request handler shares.

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{Result, anyhow};
use rusqlite::Connection;
use rustine_net::api::{Registration, Session};
use rustine_net::version::Version;
use tokio::sync::{Notify, Semaphore};

use crate::auth::{self, SetupCode};
use crate::db::{self, User};
use crate::error::{ApiError, ApiResult};
use crate::keys::Keys;
use crate::mail::{Mailer, Texts};
use crate::presence::Room;
use crate::ratelimit::Limiter;
use crate::remote::Remotes;

/// Argon2 runs at once: each one takes about 19 MiB and a core.
const HASHING_AT_ONCE: usize = 4;

/// How this server was started.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    /// Name shown to players when they connect.
    pub name: String,
    /// Reverse proxies whose `X-Forwarded-For` is believed.
    pub trusted_proxies: Vec<IpAddr>,
    /// Files that replace or add to the built-in website.
    pub web_dir: Option<PathBuf>,
    /// Files served under `/download/`.
    pub download_dir: Option<PathBuf>,
    /// Oldest client version accepted.
    pub min_client: Option<Version>,
    /// Slows down wrong passwords and setup codes.
    pub failure_delay: Duration,
    /// Where players reach this server, e.g. `https://rustine.example.org`,
    /// without a trailing slash: the start of every link sent by mail, and
    /// where the website's own requests come from.
    pub public_url: Option<String>,
    /// Whether accounts can be asked for.
    pub registration: Registration,
    /// The short name of this instance, as in `lea@rustine`.
    pub handle: Option<String>,
    /// Whether this server keeps a directory of instances.
    pub directory: bool,
    /// This server's application at Strava, when it has one: its players
    /// can then link their account there.
    pub strava: Option<crate::strava::App>,
    /// Where the files of the routes shared with the members are; none
    /// shares no route.
    pub routes_dir: Option<PathBuf>,
    /// Where the pictures an administrator gives the home page are; none
    /// keeps the game's own.
    pub home_dir: Option<PathBuf>,
    /// What is asked of the accounts without a second factor.
    pub mfa: crate::mfa::Settings,
    /// Who answers for the notifications this server pushes to its
    /// riders' phones, as the push services are told (a `mailto:` or an
    /// `https:` address): none pushes nothing (`crate::push`).
    pub push_contact: Option<String>,
    /// Where notifications go instead of the phones' own push services:
    /// only ever something in tests.
    pub push_via: Option<String>,
}

#[derive(Clone)]
pub struct AppState {
    inner: Arc<Inner>,
}

struct Inner {
    db: Mutex<Connection>,
    /// Present until the administrator account exists.
    setup: Mutex<Option<SetupCode>>,
    settings: Settings,
    /// Verified against when the user does not exist, so that answering
    /// takes as long either way.
    dummy_hash: String,
    hashing: Semaphore,
    mailer: Mailer,
    limiter: Limiter,
    room: Room,
    remotes: Remotes,
    /// Who was riding when the notifications last looked (`crate::push`).
    push_riding: Mutex<crate::push::Riding>,
    /// Wakes what sends rides on when one is put on its way.
    exports: Notify,
    /// The server's own secret key.
    keys: Keys,
    /// Security keys and passkeys, where browsers allow them.
    passkeys: Option<crate::passkeys::Passkeys>,
}

impl AppState {
    pub fn new(
        conn: Connection,
        setup: Option<SetupCode>,
        settings: Settings,
        mailer: Mailer,
        keys: Keys,
    ) -> Result<Self> {
        let passkeys =
            crate::passkeys::Passkeys::new(settings.public_url.as_deref(), &settings.name);
        Ok(Self {
            inner: Arc::new(Inner {
                db: Mutex::new(conn),
                setup: Mutex::new(setup),
                settings,
                dummy_hash: auth::hash_password(&auth::new_token()?)?,
                hashing: Semaphore::new(HASHING_AT_ONCE),
                mailer,
                limiter: Limiter::default(),
                room: Room::default(),
                remotes: Remotes::default(),
                push_riding: Mutex::default(),
                exports: Notify::new(),
                keys,
                passkeys,
            }),
        })
    }

    /// The riders on the track.
    pub fn room(&self) -> &Room {
        &self.inner.room
    }

    /// The games and the phones that are each other's remote.
    pub fn remotes(&self) -> &Remotes {
        &self.inner.remotes
    }

    /// Who was riding when the notifications last looked.
    pub fn push_riding(&self) -> &Mutex<crate::push::Riding> {
        &self.inner.push_riding
    }

    /// Told when a ride is put on its way to a training site.
    pub fn exports(&self) -> &Notify {
        &self.inner.exports
    }

    pub fn mailer(&self) -> &Mailer {
        &self.inner.mailer
    }

    /// The words and links of this instance's mails; `speaking` gives
    /// them their reader's language.
    pub fn texts(&self) -> Texts<'_> {
        Texts {
            instance: &self.inner.settings.name,
            site: self
                .inner
                .settings
                .public_url
                .as_deref()
                .unwrap_or_default(),
            lang: crate::i18n::fallback(),
        }
    }

    /// Counts an attempt of `kind` by `who`, and refuses it beyond `max`
    /// every `window` seconds.
    pub fn limit(&self, kind: &'static str, who: &str, max: u32, window: i64) -> ApiResult<()> {
        if self.inner.limiter.allow(kind, who, max, window, db::now()) {
            Ok(())
        } else {
            tracing::warn!(kind, who, "too many attempts");
            Err(ApiError::rate_limited())
        }
    }

    /// Whether `who` already made `max` attempts of `kind` in the current
    /// window of `window` seconds; counts nothing.
    pub fn exhausted(&self, kind: &'static str, who: &str, max: u32, window: i64) -> bool {
        self.inner
            .limiter
            .exhausted(kind, who, max, window, db::now())
    }

    /// Counts an attempt of `kind` by `who`, and says whether it was
    /// still within `max` every `window` seconds; refuses nothing.
    pub fn count(&self, kind: &'static str, who: &str, max: u32, window: i64) -> bool {
        self.inner.limiter.allow(kind, who, max, window, db::now())
    }

    /// The cookie the website's session lives in. Over HTTPS its name
    /// makes browsers refuse it from anywhere but this very host.
    pub fn session_cookie(&self) -> &'static str {
        if self.https() {
            "__Host-rustine_session"
        } else {
            "rustine_session"
        }
    }

    pub fn https(&self) -> bool {
        self.inner
            .settings
            .public_url
            .as_deref()
            .is_some_and(|url| url.starts_with("https://"))
    }

    /// The database. The guard cannot be held across an `.await`.
    pub fn db(&self) -> MutexGuard<'_, Connection> {
        self.inner.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn setup_code(&self) -> MutexGuard<'_, Option<SetupCode>> {
        self.inner.setup.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn settings(&self) -> &Settings {
        &self.inner.settings
    }

    pub fn dummy_hash(&self) -> &str {
        &self.inner.dummy_hash
    }

    pub fn keys(&self) -> &Keys {
        &self.inner.keys
    }

    /// Security keys and passkeys, where browsers allow them here.
    pub fn passkeys(&self) -> Option<&crate::passkeys::Passkeys> {
        self.inner.passkeys.as_ref()
    }

    /// What is asked of the accounts without a second factor.
    pub fn mfa(&self) -> &crate::mfa::Settings {
        &self.inner.settings.mfa
    }

    /// A new session of `user`, opened through the trusted `device` if
    /// one; it says what is asked of the account at sign-in.
    pub fn new_session(&self, user: &User, device: Option<i64>) -> Result<Session> {
        let token = auth::new_token()?;
        let now = db::now();
        let enrol = {
            let conn = self.db();
            db::create_session(&conn, &auth::token_hash(&token), user.id, device)?;
            // Signing in is using the account.
            db::seen(&conn, user.id, None, now)?;
            let has_factor = db::has_second_factor(&conn, user.id)?;
            let prompted = db::mfa_prompted_at(&conn, user.id)?;
            self.mfa().prompt(has_factor, prompted, now)
        };
        Ok(Session {
            token,
            expires_at: now + db::SESSION_SECONDS,
            user: user.info(),
            trusted: None,
            enrol,
        })
    }

    /// What is asked of `user` now: their own `/me` says it.
    pub fn enrol_of(
        &self,
        conn: &Connection,
        user: &User,
    ) -> Result<Option<rustine_net::mfa::Enrol>> {
        let has_factor = db::has_second_factor(conn, user.id)?;
        Ok(self.mfa().enrol(has_factor, db::now()))
    }

    /// The cookie of a trusted browser: like the session's, its name keeps
    /// it to this very host over HTTPS.
    pub fn trusted_cookie(&self) -> &'static str {
        if self.https() {
            "__Host-rustine_trusted"
        } else {
            "rustine_trusted"
        }
    }

    pub async fn fail_slowly(&self) {
        tokio::time::sleep(self.inner.settings.failure_delay).await;
    }

    /// Runs password hashing off the async threads, a few at a time.
    pub async fn hashing<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T> {
        let _permit = self
            .inner
            .hashing
            .acquire()
            .await
            .map_err(|_| anyhow!("the server is stopping"))?;
        tokio::task::spawn_blocking(work)
            .await
            .map_err(|e| anyhow!("worker failed: {e}"))
    }
}
