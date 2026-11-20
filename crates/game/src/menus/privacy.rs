//! What the player lets the game tell the administrators of their server
//! (`rustine_net::telemetry`), kind by kind: chosen on the settings'
//! Privacy page, or when asking for an account; nothing at first. The
//! server keeps the choice with the account; the game asks for it when a
//! session starts, and tells then, and at the end of each ride, what it
//! is let (`telemetry.rs`, the shell building the report).

use rustine_net::telemetry::{Consent, Report};

use super::{Menus, Reply};
use crate::api::{ApiError, Client};

/// The three kinds the player chooses between.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Devices,
    Usage,
    System,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Devices, Kind::Usage, Kind::System];

    /// Whether `consent` lets this kind be told.
    pub fn of(self, consent: Consent) -> bool {
        match self {
            Kind::Devices => consent.devices,
            Kind::Usage => consent.usage,
            Kind::System => consent.system,
        }
    }

    /// `consent`, with this kind told or not.
    pub fn set(self, consent: Consent, on: bool) -> Consent {
        match self {
            Kind::Devices => Consent {
                devices: on,
                ..consent
            },
            Kind::Usage => Consent {
                usage: on,
                ..consent
            },
            Kind::System => Consent {
                system: on,
                ..consent
            },
        }
    }
}

/// What the menus know of it.
#[derive(Debug, Default)]
pub struct Privacy {
    /// As the server says, once it did.
    pub consent: Option<Consent>,
    /// What is ticked on the form to ask for an account.
    pub asked: Consent,
    /// The consent came for this session: the game is to tell now.
    pub due: bool,
}

impl Menus {
    /// Whether this server takes what games tell, from a player logged in.
    pub fn takes_telemetry(&self) -> bool {
        self.server_info.as_ref().is_some_and(|i| i.telemetry)
    }

    /// What the player lets the game tell now: nothing until the server
    /// said.
    pub fn consent(&self) -> Consent {
        self.privacy
            .consent
            .filter(|_| self.user.is_some())
            .unwrap_or_default()
    }

    /// Asks the server what the player lets the game tell.
    pub(super) fn fetch_consent(&mut self, token: String) {
        let server = self.server.clone();
        self.run_quietly(move || Reply::Consent(Client::new(&server).consent(&token), true));
    }

    /// The player ticks a kind, or not.
    pub fn set_consent(&mut self, token: Option<String>, kind: Kind, on: bool) {
        let Some(token) = token else {
            return;
        };
        let consent = kind.set(self.consent(), on);
        // Shown at once; the server's word follows.
        self.privacy.consent = Some(consent);
        let server = self.server.clone();
        self.run_quietly(move || {
            Reply::Consent(Client::new(&server).set_consent(&token, &consent), false)
        });
    }

    /// What the server said of the consent: `first`, when the session
    /// starts, after which the game tells what it is let.
    pub(super) fn consent_came(&mut self, answer: Result<Consent, ApiError>, first: bool) {
        match answer {
            Ok(consent) => {
                self.privacy.consent = Some(consent);
                if first && consent.any() {
                    self.privacy.due = true;
                }
            }
            Err(e) => tracing::warn!("telemetry consent: {}", e.message()),
        }
    }

    /// Tells the server what the game is let, as `report` says it.
    pub fn tell(&mut self, token: Option<String>, report: Report) {
        let Some(token) = token else {
            return;
        };
        let server = self.server.clone();
        self.run_quietly(move || Reply::Told(Client::new(&server).tell(&token, &report)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_ticked_alone() {
        let mut consent = Consent::default();
        for kind in Kind::ALL {
            assert!(!kind.of(consent));
            consent = kind.set(consent, true);
            assert!(kind.of(consent));
        }
        assert_eq!(consent.bits(), 7);
        assert_eq!(Kind::Usage.set(consent, false).bits(), 5);
    }

    #[test]
    fn the_consent_of_a_session_says_when_to_tell() {
        let mut m = Menus::default();
        m.consent_came(Ok(Consent::default()), true);
        assert!(!m.privacy.due, "nothing to tell");
        m.consent_came(
            Ok(Consent {
                usage: true,
                ..Consent::default()
            }),
            true,
        );
        assert!(m.privacy.due);
        // Without a session, nothing is let.
        assert!(!m.consent().any());
    }
}
