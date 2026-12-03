//! The vault in the menus (`crate::vault`): opened when a session starts,
//! made at the first sign-in that gives the password (its recovery key
//! then shown once, `Screen::RecoveryKey`), asked for its recovery key
//! once a reset locked it (`Screen::VaultLocked`), or for the password
//! again where nothing on this computer opens it (`Screen::Shield`, once a
//! run, which a later sign-in answers). The weight the player sets goes
//! into it a moment after the last change.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustine_vault::Key;
use tracing::{info, warn};
use zeroize::Zeroizing;

use super::{Menus, Reply, Screen};
use crate::api::{ApiError, Client, normalize_server};
use crate::config::Config;
use crate::i18n::t;
use crate::recorder::Recorder;
use crate::vault::{self, Open, Outcome, Unlock};

/// How long after its last change the weight goes to the vault.
const WEIGHT_AFTER: Duration = Duration::from_millis(1500);

/// A recovery key to show, once: its `Debug` says nothing of it.
pub struct Shown(pub Zeroizing<String>);

impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Shown(…)")
    }
}

/// What the menus hold of the vault.
#[derive(Default)]
pub struct Sealed {
    /// Where a sign-in's thread leaves the key its password gave.
    pub(super) slot: Arc<Mutex<Option<Key>>>,
    /// That key, for this session, until the vault is open.
    kek: Option<Arc<Key>>,
    /// The vault, open.
    pub open: Option<Open>,
    /// A recovery key to show once (`Screen::RecoveryKey`).
    pub recovery: Option<Shown>,
    /// The recovery key typed (`Screen::VaultLocked`).
    pub typed: String,
    /// "Start again without my data" asked once: the next asks for good.
    pub start_again_asked: bool,
    /// The password was asked for again this run.
    offered: bool,
    /// A screen of the vault waiting for the menu: another the account
    /// must go through first is up (`Screen::Enrol`).
    waiting: Option<Screen>,
    /// The weight changed: when it goes to the vault.
    weight_due: Option<Instant>,
    weight_busy: bool,
}

/// What a call about the vault answered.
pub enum Answer {
    Opened(Result<Outcome, ApiError>),
    Unlocked(Result<(Open, Option<f32>), Unlock>),
    WeightKept(Result<i64, ApiError>),
    Renewed(Result<Shown, ApiError>),
    /// Rides kept before, sealed now.
    Resealed(Result<usize, ApiError>),
    /// How many best laps of sealed rides it said how they went.
    Traced(Result<usize, ApiError>),
    /// Rides on the velodrome kept sealed before its track had a board,
    /// put on it.
    Placed(Result<usize, ApiError>),
}

impl Menus {
    /// Whether the server keeps vaults.
    fn keeps_vaults(&self) -> bool {
        self.server_info.as_ref().is_some_and(|info| info.vault)
    }

    /// A session started: the vault opens, with the key the password just
    /// gave if it was typed, else with what this computer kept.
    pub(super) fn open_vault(&mut self, config: &Config) {
        let taken = self
            .sealed
            .slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        if let Some(kek) = taken {
            self.sealed.kek = Some(Arc::new(kek));
        }
        self.sealed.open = None;
        let (Some(token), Some(username)) = (config.token.clone(), config.username.clone()) else {
            return;
        };
        if !self.keeps_vaults() {
            return;
        }
        let server = normalize_server(&self.server);
        let kek = self.sealed.kek.clone();
        let local = config.weight_kg;
        self.run_quietly(move || {
            let client = Client::new(&server);
            Reply::Sealed(Answer::Opened(vault::open(
                &client,
                &token,
                &server,
                &username,
                kek.as_deref(),
                local,
            )))
        });
    }

    /// What the vault said.
    pub(super) fn sealed_answer(
        &mut self,
        answer: Answer,
        config: &mut Config,
        recorder: &Recorder,
    ) {
        let was_open = self.sealed.open.is_some();
        self.sealed_said(answer, config);
        // Open now: rides go sealed, and those kept before are sealed.
        if let Ok(mut sealing) = recorder.sealing.lock() {
            sealing.clone_from(&self.sealed.open);
        }
        if !was_open {
            self.reseal_old(config);
        }
    }

    fn sealed_said(&mut self, answer: Answer, config: &mut Config) {
        match answer {
            Answer::Resealed(Ok(0)) => {}
            Answer::Resealed(Ok(sealed)) => info!(sealed, "vault: rides kept before sealed"),
            Answer::Resealed(Err(e)) => warn!("vault: rides not sealed ({})", e.message()),
            Answer::Traced(Ok(0)) => {}
            Answer::Traced(Ok(traced)) => info!(traced, "vault: best laps of sealed rides traced"),
            Answer::Traced(Err(e)) => warn!("vault: best laps not traced ({})", e.message()),
            Answer::Placed(Ok(0)) => {}
            Answer::Placed(Ok(placed)) => {
                info!(placed, "vault: rides on the velodrome put on its board");
                // The track's board, again.
                self.boards.forget();
            }
            Answer::Placed(Err(e)) => {
                warn!("vault: rides on the velodrome not timed ({})", e.message())
            }
            Answer::Opened(Ok(outcome)) => {
                info!(?outcome, "vault");
                self.vault_outcome(outcome, config);
            }
            Answer::Opened(Err(e)) => warn!("vault: not opened ({})", e.message()),
            Answer::Unlocked(Ok((open, weight))) => {
                self.sealed.typed.clear();
                self.opened_vault(open, weight, config);
                if self.screen == Screen::VaultLocked {
                    self.screen = Screen::Menu;
                }
            }
            Answer::Unlocked(Err(Unlock::WrongKey)) => {
                self.error = Some(t("vault.wrong_key").to_string());
            }
            Answer::Unlocked(Err(Unlock::Failed(e))) => self.error = Some(e.message()),
            Answer::WeightKept(Ok(revision)) => {
                self.sealed.weight_busy = false;
                if let Some(open) = &mut self.sealed.open {
                    open.profile_revision = revision;
                }
            }
            Answer::WeightKept(Err(e)) => {
                self.sealed.weight_busy = false;
                warn!("vault: the weight not kept ({})", e.message());
            }
            Answer::Renewed(Ok(shown)) => {
                self.sealed.recovery = Some(shown);
                self.screen = Screen::RecoveryKey;
            }
            Answer::Renewed(Err(e)) => self.error = Some(e.message()),
        }
    }

    fn vault_outcome(&mut self, outcome: Outcome, config: &mut Config) {
        match outcome {
            Outcome::Opened(open, weight) => {
                self.opened_vault(open, weight, config);
                self.sealed.waiting = None;
                if matches!(self.screen, Screen::VaultLocked | Screen::Shield) {
                    self.screen = Screen::Menu;
                }
            }
            Outcome::Created(open, recovery) => {
                self.opened_vault(open, None, config);
                self.sealed.recovery = Some(Shown(recovery));
                self.sealed.waiting = Some(Screen::RecoveryKey);
            }
            Outcome::Locked => self.sealed.waiting = Some(Screen::VaultLocked),
            Outcome::NeedsPassword => {
                if !self.sealed.offered {
                    self.sealed.offered = true;
                    self.sealed.waiting = Some(Screen::Shield);
                }
            }
            Outcome::Nothing => {}
        }
        self.vault_screen();
    }

    /// Every frame: a screen of the vault that waits comes up once the
    /// menu is (or one of its own, which it replaces; or a first start's
    /// way round, which goes on after it).
    pub(super) fn vault_screen(&mut self) {
        let free = matches!(
            self.screen,
            Screen::Menu | Screen::Welcome | Screen::VaultLocked | Screen::Shield
        );
        if free && let Some(screen) = self.sealed.waiting.take() {
            self.error = None;
            self.screen = screen;
        }
    }

    fn opened_vault(&mut self, open: Open, weight: Option<f32>, config: &mut Config) {
        self.sealed.open = Some(open);
        // The key the password gave has done its work.
        self.sealed.kek = None;
        self.sealed.start_again_asked = false;
        if let Some(kg) = weight.filter(|kg| config.weight_kg != Some(*kg)) {
            config.weight_kg = Some(kg);
            let _ = config.save();
        }
    }

    /// The recovery key was noted: on to the menu, the key forgotten.
    pub fn recovery_noted(&mut self) {
        self.sealed.recovery = None;
        self.screen = Screen::Menu;
    }

    /// The recovery key typed opens the vault again.
    pub fn unlock_vault(&mut self, config: &Config) {
        let (Some(token), Some(username), Some(kek)) = (
            config.token.clone(),
            config.username.clone(),
            self.sealed.kek.clone(),
        ) else {
            // The password is to be given first.
            self.screen = Screen::Shield;
            return;
        };
        let server = normalize_server(&self.server);
        let typed = Zeroizing::new(self.sealed.typed.clone());
        let local = config.weight_kg;
        self.error = None;
        self.run(move || {
            let client = Client::new(&server);
            Reply::Sealed(Answer::Unlocked(vault::unlock(
                &client, &token, &server, &username, &typed, &kek, local,
            )))
        });
    }

    /// The recovery key is lost too: once to be told what goes, twice to
    /// start again with an empty vault (the weight of this computer in it).
    pub fn start_vault_again(&mut self, config: &Config) {
        if !self.sealed.start_again_asked {
            self.sealed.start_again_asked = true;
            return;
        }
        let (Some(token), Some(username), Some(kek)) = (
            config.token.clone(),
            config.username.clone(),
            self.sealed.kek.clone(),
        ) else {
            self.screen = Screen::Shield;
            return;
        };
        let server = normalize_server(&self.server);
        let local = config.weight_kg;
        self.error = None;
        self.run(move || {
            let client = Client::new(&server);
            Reply::Sealed(Answer::Opened(vault::start_again(
                &client, &token, &server, &username, &kek, local,
            )))
        });
    }

    /// Not now: to the menu; the vault waits.
    pub fn vault_later(&mut self) {
        self.sealed.start_again_asked = false;
        self.error = None;
        self.screen = Screen::Menu;
    }

    /// The password given again, for the vault: signs in again with it.
    pub fn shield(&mut self, config: &Config) {
        if let Some(username) = config.username.clone() {
            self.username = username;
            self.login();
        }
    }

    /// A new recovery key for the open vault, shown once.
    pub fn renew_recovery(&mut self, config: &Config) {
        let (Some(token), Some(open)) = (config.token.clone(), self.sealed.open.clone()) else {
            return;
        };
        let server = normalize_server(&self.server);
        self.error = None;
        self.run(move || {
            let client = Client::new(&server);
            Reply::Sealed(Answer::Renewed(
                vault::renew_recovery(&client, &token, &open).map(Shown),
            ))
        });
    }

    /// The weight changed: it goes to the vault a moment after the last
    /// change.
    pub fn weight_changed(&mut self) {
        if self.sealed.open.is_some() {
            self.sealed.weight_due = Some(Instant::now() + WEIGHT_AFTER);
        }
    }

    /// Every frame: the weight goes once it stopped changing.
    pub(super) fn keep_weight(&mut self, config: &Config) {
        let due = self
            .sealed
            .weight_due
            .is_some_and(|due| Instant::now() >= due);
        if !due || self.sealed.weight_busy {
            return;
        }
        self.sealed.weight_due = None;
        let (Some(token), Some(open)) = (config.token.clone(), self.sealed.open.clone()) else {
            return;
        };
        self.sealed.weight_busy = true;
        let server = normalize_server(&self.server);
        let weight = config.weight_kg;
        self.run_quietly(move || {
            let client = Client::new(&server);
            Reply::Sealed(Answer::WeightKept(vault::put_weight(
                &client, &token, &open, weight,
            )))
        });
    }

    /// Rides the server kept as they came, sealed by the game once the
    /// vault is open; how the best laps of those it keeps sealed went,
    /// which it cannot read; and the laps of those on the velodrome kept
    /// before its track had a board, which it cannot time.
    fn reseal_old(&mut self, config: &Config) {
        let (Some(token), Some(open)) = (config.token.clone(), self.sealed.open.clone()) else {
            return;
        };
        let server = normalize_server(&self.server);
        if self.takes_boards() {
            let (server, token, open) = (server.clone(), token.clone(), open.clone());
            self.run_quietly(move || {
                let client = Client::new(&server);
                Reply::Sealed(Answer::Placed(vault::place_old_track(
                    &client, &token, &open,
                )))
            });
        }
        let ghosts = self.server_info.as_ref().is_some_and(|info| info.ghosts);
        if ghosts {
            let (server, token, open) = (server.clone(), token.clone(), open.clone());
            self.run_quietly(move || {
                let client = Client::new(&server);
                Reply::Sealed(Answer::Traced(vault::trace_old(&client, &token, &open)))
            });
        }
        self.run_quietly(move || {
            let client = Client::new(&server);
            Reply::Sealed(Answer::Resealed(vault::reseal_old(&client, &token, &open)))
        });
    }

    /// The player logs out: this computer forgets the vault's key.
    pub(super) fn close_vault(&mut self, config: &Config, recorder: &Recorder) {
        self.shut_vault(recorder);
        if let Some(username) = config.username.clone() {
            let server = normalize_server(&self.server);
            std::thread::spawn(move || vault::forget(&server, &username));
        }
    }

    /// The vault shut for now, its key kept on this computer: who stepped
    /// aside for another rider opens it again without a word
    /// (`riders.rs`).
    pub(super) fn shut_vault(&mut self, recorder: &Recorder) {
        if let Ok(mut sealing) = recorder.sealing.lock() {
            *sealing = None;
        }
        self.sealed = Sealed::default();
    }
}
