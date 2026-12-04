//! What the game asks the server while it waits in the notification
//! area (`crate::away` says what of it is told): who of those followed
//! rides now, what the player is told of, and for an administrator what
//! waits for them, each now and then, as answers that come counted
//! ([`Came`]). Nothing is shown, nor marked seen, meanwhile.

use super::{Menus, Reply};
use crate::api::Client;
use crate::config::Config;

/// Seconds between two looks while away: at who rides, at what the
/// player is told of, at what waits for an administrator.
const RIDING_S: f64 = 60.0;
const NOTICES_S: f64 = 120.0;
const WAITING_S: f64 = 300.0;

/// When to look again, seconds of the clock `look_while_away` is given:
/// at once at first.
#[derive(Debug, Default)]
pub(super) struct Looks {
    riding: f64,
    notices: f64,
    waiting: f64,
}

/// The answers that came, counted: the shell tells what is new of each
/// one once.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Came {
    pub riding: u64,
    pub notices: u64,
    pub waiting: u64,
}

impl Menus {
    /// Every frame while the game is away (`now`: seconds of the
    /// computer's clock, from any moment): what is due is asked, for the
    /// player logged in.
    pub fn look_while_away(&mut self, config: &Config, now: f64) {
        let Some(token) = config.token.clone().filter(|_| self.user.is_some()) else {
            return;
        };
        if self.tells_riding() && now >= self.away_looks.riding {
            self.away_looks.riding = now + RIDING_S;
            self.fetch_riding(token.clone());
        }
        if self.social() && now >= self.away_looks.notices {
            self.away_looks.notices = now + NOTICES_S;
            self.ask_notices(token.clone(), false);
        }
        if self.tells_waiting() && now >= self.away_looks.waiting {
            self.away_looks.waiting = now + WAITING_S;
            let server = self.server.clone();
            self.run_quietly(move || Reply::Waiting(Client::new(&server).admin_waiting(&token)));
        }
    }

    /// The game is back: once it is away again, it looks at once.
    pub fn back_from_away(&mut self) {
        self.away = false;
        self.away_looks = Looks::default();
    }

    /// Whether the server tells this administrator what waits for them.
    pub fn tells_waiting(&self) -> bool {
        self.user.as_ref().is_some_and(|user| user.is_admin)
            && self
                .server_info
                .as_ref()
                .is_some_and(|info| info.admin_waiting)
    }
}
