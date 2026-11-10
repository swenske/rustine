//! What every request handler shares.

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{Result, anyhow};
use rusqlite::Connection;
use rustine_net::api::Session;
use rustine_net::version::Version;
use tokio::sync::Semaphore;

use crate::auth::{self, SetupCode};
use crate::db::{self, User};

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
}

impl AppState {
    pub fn new(conn: Connection, setup: Option<SetupCode>, settings: Settings) -> Result<Self> {
        Ok(Self {
            inner: Arc::new(Inner {
                db: Mutex::new(conn),
                setup: Mutex::new(setup),
                settings,
                dummy_hash: auth::hash_password(&auth::new_token()?)?,
                hashing: Semaphore::new(HASHING_AT_ONCE),
            }),
        })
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
