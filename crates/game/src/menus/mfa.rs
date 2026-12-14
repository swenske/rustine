//! Signing in with a second factor (`rustine_net::mfa`), on a server that
//! says `sign_in`: the password, then a code of the account's
//! authenticator app or one of its recovery codes (`Screen::SecondFactor`).
//! The computer may be trusted from then on: the server gives it a token,
//! kept with the system's secrets (`crate::secrets`), with which the
//! password is enough. What the server asks of an account without a second
//! factor shows once signed in (`Screen::Enrol`): one is added on the
//! website's account page, which the game opens.

use rustine_net::mfa::{BrowserApproval, Enrol, Method, Policy, ToBrowser, Wait};

use super::{Menus, Reply};
use crate::api::{Client, normalize_server};
use crate::i18n::t;
use crate::tr;

/// How often a game asks whether the browser approved its sign-in.
const LOOK_EVERY_S: f64 = 2.0;

/// A sign-in waiting for its second factor.
#[derive(Debug, Clone, PartialEq)]
pub struct SecondStep {
    /// What names it for the server.
    pub challenge: String,
    /// The account it is for: whose this computer's token is.
    pub username: String,
    /// What the account may give.
    pub methods: Vec<Method>,
    /// What is typed.
    pub code: String,
    /// Trust this computer from now on: ticked at first.
    pub trust: bool,
    /// A security key, in the browser: the page opened, the code shown.
    pub browser: Option<Browser>,
}

/// A sign-in a browser is to approve with a security key.
#[derive(Debug, Clone, PartialEq)]
pub struct Browser {
    /// What the page asks for, shown by the game.
    pub code: String,
    /// The page to open, until it is.
    url: Option<String>,
    next_look: f64,
    /// A look is on its way.
    looking: bool,
}

impl SecondStep {
    pub fn new(challenge: String, username: String) -> Self {
        Self {
            challenge,
            username,
            methods: vec![Method::Totp, Method::Recovery],
            code: String::new(),
            trust: true,
            browser: None,
        }
    }

    /// Whether the account may give a security key.
    pub fn takes_keys(&self) -> bool {
        self.methods.contains(&Method::Passkey)
    }

    /// Whether what is typed may be a code: six digits, or a recovery
    /// code's twelve symbols.
    pub fn ready(&self) -> bool {
        let symbols = self
            .code
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .count();
        symbols == 6 || symbols == 12
    }
}

impl Menus {
    /// The second step with a security key: the browser is to approve it,
    /// on a page of the server's own website.
    pub fn use_key(&mut self) {
        let Some(step) = self.second.as_ref() else {
            return;
        };
        let server = self.server.clone();
        let req = ToBrowser {
            challenge: step.challenge.clone(),
            remember: step.trust,
        };
        self.run(move || Reply::ToBrowser(Client::new(&server).sign_in_browser(&req)));
    }

    /// The page to approve the sign-in on, and its code, as the server
    /// gave them: opened only if it is the server's own.
    pub(super) fn approve_in_browser(&mut self, approval: BrowserApproval) {
        let own = format!("{}/", normalize_server(&self.server));
        let Some(step) = self.second.as_mut() else {
            return;
        };
        if approval.url.starts_with(&own) {
            step.browser = Some(Browser {
                code: approval.code,
                url: Some(approval.url),
                next_look: 0.0,
                looking: false,
            });
        } else {
            self.error = Some(t("second.odd_page").to_string());
        }
    }

    /// Each frame of the second step: the page to open, once; then, every
    /// two seconds, whether it approved the sign-in.
    pub fn follow_sign_in(&mut self, now: f64) -> Option<String> {
        let server = self.server.clone();
        let step = self.second.as_mut()?;
        let username = step.username.clone();
        let challenge = step.challenge.clone();
        let browser = step.browser.as_mut()?;
        let opened = browser.url.take();
        if browser.looking || now < browser.next_look {
            return opened;
        }
        browser.looking = true;
        browser.next_look = now + LOOK_EVERY_S;
        self.run_quietly(move || {
            let answer = Client::new(&server).sign_in_wait(&Wait { challenge });
            Reply::SignedIn(username, answer)
        });
        opened
    }

    /// Not waiting for the browser any more.
    pub fn stop_key(&mut self) {
        if let Some(step) = self.second.as_mut() {
            step.browser = None;
        }
    }

    /// The browser has not approved yet: ask again later.
    pub(super) fn still_waiting(&mut self) {
        if let Some(browser) = self.second.as_mut().and_then(|s| s.browser.as_mut()) {
            browser.looking = false;
        }
    }
}

/// What the screen says of what the server asks.
pub fn asked(enrol: &Enrol) -> String {
    if enrol.restricted {
        t("enrol.required_now").to_string()
    } else if let (Policy::Required, Some(deadline)) = (enrol.policy, enrol.deadline) {
        tr!(
            "enrol.required_by",
            date = super::rides::day_of(deadline, None)
        )
    } else {
        t("enrol.recommended").to_string()
    }
}

/// The name Android gives the tablet, which has no host name: said by
/// the game's Java as the game starts (`crates/godot`'s `android.rs`).
static TABLET: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Android names the tablet `name` (its owner's name for it, else its
/// maker's and its model's).
pub fn tablet_named(name: &str) {
    let _ = TABLET.set(name.to_string());
}

/// The name this computer gives itself, for its owner to know it again
/// among the devices their account trusts: its host name and its system.
pub fn computer_name() -> Option<String> {
    let host = if cfg!(target_os = "android") {
        TABLET.get().cloned()
    } else if cfg!(windows) {
        std::env::var("COMPUTERNAME").ok()
    } else {
        std::fs::read_to_string("/etc/hostname")
            .ok()
            .or_else(|| std::env::var("HOSTNAME").ok())
    };
    let host = host
        .map(|host| host.trim().to_string())
        .filter(|host| !host.is_empty())?;
    let system = if cfg!(target_os = "android") {
        "Android"
    } else if cfg!(windows) {
        "Windows"
    } else {
        "Linux"
    };
    Some(format!("{host} ({system})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_six_digits_or_a_recovery_code() {
        let mut step = SecondStep::new("c".into(), "lea".into());
        assert!(step.trust && !step.ready());
        for code in ["123456", "123 456", "ABCD-EFGH-JKMN", "abcd efgh jkmn"] {
            step.code = code.to_string();
            assert!(step.ready(), "{code}");
        }
        for code in ["12345", "1234567", "ABCD-EFGH"] {
            step.code = code.to_string();
            assert!(!step.ready(), "{code}");
        }
    }

    #[test]
    fn what_is_asked_is_said() {
        let enrol = |policy, deadline, restricted| Enrol {
            policy,
            deadline,
            restricted,
        };
        assert_eq!(
            asked(&enrol(Policy::Recommended, None, false)),
            t("enrol.recommended")
        );
        assert_eq!(
            asked(&enrol(Policy::Required, Some(1_801_353_600), true)),
            t("enrol.required_now")
        );
        let by = asked(&enrol(Policy::Required, Some(1_801_353_600), false));
        assert!(by.contains("31"), "{by}");
    }

    use rustine_net::api::{ErrorCode, Session, UserInfo};
    use rustine_net::mfa::{BrowserApproval, Challenge, DeviceGrant, Method, SignedIn};

    use super::super::{Menus, Reply, Screen};
    use crate::api::ApiError;
    use crate::config::Config;
    use crate::recorder::Recorder;
    use crate::secrets;
    use crate::update::Updater;

    const SERVER: &str = "https://mfa.example.org";

    fn lea(enrol: Option<Enrol>) -> UserInfo {
        let mut user: UserInfo =
            serde_json::from_str(r#"{"username":"lea","display_name":"Léa","is_admin":false}"#)
                .unwrap();
        user.enrol = enrol;
        user
    }

    /// The menus, given `reply` as if the server answered it.
    fn answered(m: &mut Menus, config: &mut Config, reply: Reply) {
        m.answer(reply, config, &Recorder::default(), &mut Updater::default());
    }

    #[test]
    fn the_password_then_a_code_then_this_computer_is_trusted() {
        let (mut m, mut config) = (Menus::default(), Config::default());
        m.server = SERVER.into();
        m.screen = Screen::Login;
        m.password = "a long password".into();
        let challenge = Challenge {
            challenge: "ch".into(),
            methods: vec![Method::Totp, Method::Recovery],
            expires_at: 1,
        };
        let step = SignedIn::SecondFactor(challenge);
        answered(&mut m, &mut config, Reply::SignedIn("lea".into(), Ok(step)));
        assert_eq!(m.screen, Screen::SecondFactor);
        assert!(m.password.is_empty(), "the password is forgotten");
        let second = m.second.clone().unwrap();
        assert_eq!(
            (second.challenge.as_str(), second.username.as_str()),
            ("ch", "lea")
        );

        // A wrong code: said, the field emptied, still there.
        m.second.as_mut().unwrap().code = "123456".into();
        let wrong = ApiError::Refused {
            status: 401,
            code: Some(ErrorCode::WrongCode),
            message: String::new(),
        };
        answered(
            &mut m,
            &mut config,
            Reply::SignedIn("lea".into(), Err(wrong)),
        );
        assert_eq!(m.screen, Screen::SecondFactor);
        assert_eq!(m.error.as_deref(), Some(t("error.wrong_code")));
        assert!(m.second.as_ref().unwrap().code.is_empty());

        // The right one: signed in, this computer's token kept apart.
        let session = Session {
            token: "session".into(),
            expires_at: 1,
            user: lea(None),
            trusted: Some(DeviceGrant {
                token: "device-token".into(),
                expires_at: 2,
            }),
            enrol: None,
        };
        let signed = SignedIn::Session(Box::new(session));
        answered(
            &mut m,
            &mut config,
            Reply::SignedIn("lea".into(), Ok(signed)),
        );
        assert_eq!(m.screen, Screen::Menu);
        assert!(m.second.is_none());
        assert_eq!(config.token.as_deref(), Some("session"));
        let key = secrets::device_key(SERVER, "lea");
        let kept = (0..200).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            secrets::get(&key)
        });
        assert_eq!(kept.as_deref(), Some("device-token"));
        assert!(
            !serde_json::to_string(&config)
                .unwrap()
                .contains("device-token")
        );
    }

    #[test]
    fn a_sign_in_too_old_starts_again_from_the_password() {
        let (mut m, mut config) = (Menus::default(), Config::default());
        m.screen = Screen::SecondFactor;
        m.second = Some(SecondStep::new("ch".into(), "lea".into()));
        let expired = ApiError::Refused {
            status: 400,
            code: Some(ErrorCode::InvalidToken),
            message: String::new(),
        };
        answered(
            &mut m,
            &mut config,
            Reply::SignedIn("lea".into(), Err(expired)),
        );
        assert_eq!(m.screen, Screen::Login);
        assert!(m.second.is_none());
        assert_eq!(m.error.as_deref(), Some(t("second.expired")));
    }

    #[test]
    fn what_the_server_asks_shows_once_signed_in() {
        let (mut m, mut config) = (Menus::default(), Config::default());
        let enrol = Enrol {
            policy: Policy::Recommended,
            deadline: None,
            restricted: false,
        };
        let session = Session {
            token: "s".into(),
            expires_at: 1,
            user: lea(None),
            trusted: None,
            enrol: Some(enrol),
        };
        let signed = SignedIn::Session(Box::new(session));
        answered(
            &mut m,
            &mut config,
            Reply::SignedIn("lea".into(), Ok(signed)),
        );
        assert_eq!(m.screen, Screen::Enrol);
        // Back: on to the menu.
        m.back(false);
        assert_eq!(m.screen, Screen::Menu);
        assert!(m.enrol.is_none());

        // An account that may only add one stays on it, from a session
        // remembered too.
        let restricted = Enrol {
            policy: Policy::Required,
            deadline: Some(1),
            restricted: true,
        };
        answered(&mut m, &mut config, Reply::Me(Ok(lea(Some(restricted)))));
        assert_eq!(m.screen, Screen::Enrol);
        m.back(false);
        assert_eq!(m.screen, Screen::Enrol);
        // Asked again once it was added: the menu.
        answered(&mut m, &mut config, Reply::Me(Ok(lea(None))));
        assert_eq!(m.screen, Screen::Menu);
    }

    #[test]
    fn a_key_is_used_on_the_servers_own_page() {
        let (mut m, mut config) = (Menus::default(), Config::default());
        m.server = SERVER.into();
        m.screen = Screen::SecondFactor;
        let mut step = SecondStep::new("ch".into(), "lea".into());
        assert!(!step.takes_keys());
        step.methods.push(Method::Passkey);
        assert!(step.takes_keys());
        m.second = Some(step);

        // Somewhere else: not opened.
        let elsewhere = BrowserApproval {
            url: "https://mfa.example.org.evil.example/fr/valider#token=t".into(),
            code: "1234".into(),
            expires_at: 1,
        };
        answered(&mut m, &mut config, Reply::ToBrowser(Ok(elsewhere)));
        assert_eq!(m.error.as_deref(), Some(t("second.odd_page")));
        assert!(m.follow_sign_in(0.0).is_none());

        // Its own: opened once, then looked at every two seconds.
        let own = BrowserApproval {
            url: format!("{SERVER}/fr/valider#token=t"),
            code: "1234".into(),
            expires_at: 1,
        };
        answered(&mut m, &mut config, Reply::ToBrowser(Ok(own.clone())));
        assert_eq!(
            m.second.as_ref().unwrap().browser.as_ref().unwrap().code,
            "1234"
        );
        assert_eq!(m.follow_sign_in(10.0), Some(own.url));
        assert_eq!(m.follow_sign_in(10.5), None);
        answered(
            &mut m,
            &mut config,
            Reply::SignedIn("lea".into(), Ok(SignedIn::Waiting)),
        );
        assert_eq!(m.screen, Screen::SecondFactor);
        assert!(m.second.as_ref().unwrap().browser.is_some());
        // Given up: the code can still be typed.
        m.stop_key();
        assert!(m.second.as_ref().unwrap().browser.is_none());
    }

    #[test]
    fn this_computer_has_a_name() {
        // Wherever the tests run, a host has one.
        if let Some(name) = computer_name() {
            assert!(
                name.ends_with(" (Linux)") || name.ends_with(" (Windows)"),
                "{name}"
            );
        }
    }
}
