//! Signing in with a second factor (`rustine_net::mfa`), on a server that
//! says `sign_in`: the password, then a code of the account's
//! authenticator app or one of its recovery codes (`Screen::SecondFactor`).
//! The computer may be trusted from then on: the server gives it a token,
//! kept with the system's secrets (`crate::secrets`), with which the
//! password is enough. What the server asks of an account without a second
//! factor shows once signed in (`Screen::Enrol`): one is added on the
//! website's account page, which the game opens.

use rustine_net::mfa::{Enrol, Policy};

use crate::i18n::t;
use crate::tr;

/// A sign-in waiting for its second factor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecondStep {
    /// What names it for the server.
    pub challenge: String,
    /// The account it is for: whose this computer's token is.
    pub username: String,
    /// What is typed.
    pub code: String,
    /// Trust this computer from now on: ticked at first.
    pub trust: bool,
}

impl SecondStep {
    pub fn new(challenge: String, username: String) -> Self {
        Self {
            challenge,
            username,
            code: String::new(),
            trust: true,
        }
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

/// The name this computer gives itself, for its owner to know it again
/// among the devices their account trusts: its host name and its system.
pub fn computer_name() -> Option<String> {
    let host = if cfg!(windows) {
        std::env::var("COMPUTERNAME").ok()
    } else {
        std::fs::read_to_string("/etc/hostname")
            .ok()
            .or_else(|| std::env::var("HOSTNAME").ok())
    };
    let host = host
        .map(|host| host.trim().to_string())
        .filter(|host| !host.is_empty())?;
    let system = if cfg!(windows) { "Windows" } else { "Linux" };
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
    use rustine_net::mfa::{Challenge, DeviceGrant, Method, SignedIn};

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
