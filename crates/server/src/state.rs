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
use crate::mail::{Mailer, Texts};
use crate::presence::Room;
use crate::ratelimit::Limiter;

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
    /// Wakes what sends rides on when one is put on its way.
    exports: Notify,
}

impl AppState {
    pub fn new(
        conn: Connection,
        setup: Option<SetupCode>,
        settings: Settings,
        mailer: Mailer,
    ) -> Result<Self> {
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
                exports: Notify::new(),
            }),
        })
    }

    /// The riders on the track.
    pub fn room(&self) -> &Room {
        &self.inner.room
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

    pub fn new_session(&self, user: &User) -> Result<Session> {
        let token = auth::new_token()?;
        db::create_session(&self.db(), &auth::token_hash(&token), user.id)?;
        Ok(Session {
            token,
            expires_at: db::now() + db::SESSION_SECONDS,
            user: user.info(),
        })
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
