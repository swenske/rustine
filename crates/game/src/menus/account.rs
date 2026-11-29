//! Asking for an account, and waiting for it: what the screens between
//! "I have no account" and the menu check and send.

use rustine_net::api::{RegisterRequest, ResendRequest};
use rustine_net::rules;

use super::{Menus, Reply, password_problem, username_problem};
use crate::api::{Client, normalize_server};
use crate::i18n::t;
use crate::proven;

pub fn email_problem(email: &str) -> Option<&'static str> {
    rules::validate_email(email).err().map(|_| t("error.email"))
}

impl Menus {
    /// What is wrong with the form to ask for an account, for the first
    /// field that is filled in and not right: an empty form has nothing
    /// to be told.
    pub fn register_problem(&self) -> Option<String> {
        let filled = |text: &str| !text.trim().is_empty();
        if filled(&self.username)
            && let Some(problem) = username_problem(self.username.trim())
        {
            return Some(problem.to_string());
        }
        if filled(&self.email)
            && let Some(problem) = email_problem(self.email.trim())
        {
            return Some(problem.to_string());
        }
        if !self.password.is_empty()
            && let Some(problem) = password_problem(&self.password)
        {
            return Some(problem);
        }
        if !self.password_again.is_empty() && self.password != self.password_again {
            return Some(t("error.passwords_differ").to_string());
        }
        None
    }

    /// Whether the form can be sent.
    pub fn register_ready(&self) -> bool {
        // A server that keeps profiles is told the person's names.
        let named = !self.names_asked()
            || (!self.profile.first_name.trim().is_empty()
                && !self.profile.last_name.trim().is_empty());
        named
            && username_problem(self.username.trim()).is_none()
            && email_problem(self.email.trim()).is_none()
            && password_problem(&self.password).is_none()
            && self.password == self.password_again
    }

    /// Whether the form asks for the person's names: on a server that
    /// keeps profiles.
    pub fn names_asked(&self) -> bool {
        self.server_info.as_ref().is_some_and(|i| i.profiles)
    }

    /// Asks for an account with what was typed.
    pub fn register(&mut self) {
        let server = self.server.clone();
        let optional = |text: &str| Some(text.trim().to_string()).filter(|t| !t.is_empty());
        let mut req = RegisterRequest {
            username: self.username.trim().to_string(),
            password: self.password.clone(),
            new_password: None,
            email: self.email.trim().to_string(),
            display_name: optional(&self.display_name),
            first_name: optional(&self.profile.first_name).filter(|_| self.names_asked()),
            last_name: optional(&self.profile.last_name).filter(|_| self.names_asked()),
            message: optional(&self.message),
            // What the player lets the game tell, where the server takes
            // it.
            telemetry: Some(self.privacy.asked).filter(|consent| consent.any()),
        };
        let proves = self.proves();
        self.run(move || {
            // Where the server takes proofs, it never sees the password.
            if proves {
                match proven::new_password(&req.password) {
                    Ok(new) => {
                        req.new_password = Some(new);
                        req.password.clear();
                    }
                    Err(e) => return Reply::Registered(Err(e)),
                }
            }
            Reply::Registered(Client::new(&server).register(&req))
        });
    }

    /// Whether the verification mail can be asked for again: to the
    /// address typed, if one is.
    pub fn resendable(&self) -> bool {
        let address = self.email.trim();
        address.is_empty() || email_problem(address).is_none()
    }

    /// Asks for the verification mail again.
    pub fn resend(&mut self) {
        let server = self.server.clone();
        let address = self.email.trim().to_string();
        let mut req = ResendRequest {
            username: self.username.trim().to_lowercase(),
            password: self.password.clone(),
            proof: None,
            email: Some(address).filter(|a| !a.is_empty()),
        };
        let proves = self.proves();
        self.run(move || {
            let client = Client::new(&server);
            if proves {
                let url = normalize_server(&server);
                match proven::prove(&client, &url, &req.username, &req.password) {
                    // An account made before proofs still takes its
                    // password here: it gets its keys at its first
                    // sign-in.
                    Ok(proven) if proven.proof.is_some() => {
                        req.proof = proven.proof;
                        req.password.clear();
                    }
                    Ok(_) => {}
                    Err(e) => return Reply::Resent(Err(e)),
                }
            }
            Reply::Resent(client.resend(&req))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menus::Screen;

    #[test]
    fn the_form_speaks_only_of_what_was_typed() {
        let mut state = Menus::default();
        assert_eq!(state.register_problem(), None);
        assert!(!state.register_ready());
        state.username = "Léa".into();
        assert!(state.register_problem().unwrap().contains("minuscules"));
        state.username = "lea".into();
        state.email = "lea@example".into();
        assert!(state.register_problem().unwrap().contains("adresse e-mail"));
        state.email = "lea@example.org".into();
        state.password = "court".into();
        assert!(state.register_problem().unwrap().contains("10"));
        state.password = "un long mot de passe".into();
        state.password_again = "un long mot de pass".into();
        assert!(state.register_problem().unwrap().contains("diffèrent"));
        assert!(!state.register_ready());
        state.password_again = "un long mot de passe".into();
        assert_eq!(state.register_problem(), None);
        assert!(state.register_ready());
    }

    #[test]
    fn what_the_forms_say_changes_with_a_button_and_not_at_each_key() {
        // Logging in: the button can be pressed once both are typed, and
        // the page is built again then, not at the next keys.
        let mut m = Menus {
            username: "lea".into(),
            ..Menus::default()
        };
        let named = m.forms_say();
        assert!(!m.login_ready());
        m.password = "u".into();
        assert!(m.login_ready());
        let typed = m.forms_say();
        assert_ne!(typed, named);
        m.password = "un mot".into();
        assert_eq!(m.forms_say(), typed);
        // Emptied, it is greyed again.
        m.password.clear();
        assert_eq!(m.forms_say(), named);
        // A problem said, or no more, is a change too.
        m.password = "un long mot de passe".into();
        m.password_again = "un long".into();
        let differ = m.forms_say();
        m.password_again = "un long mot de passe".into();
        assert_ne!(m.forms_say(), differ);
    }

    #[test]
    fn the_eye_shows_the_passwords_of_its_screen_only() {
        let mut m = Menus {
            screen: Screen::Login,
            ..Menus::default()
        };
        assert!(!m.password_shown());
        let hidden = m.forms_say();
        m.reveal_password();
        assert!(m.password_shown());
        // The page is built again, its field showing what is typed.
        assert_ne!(m.forms_say(), hidden);
        // Another screen does not show them; once it is up, they are
        // hidden again, coming back too.
        m.screen = Screen::Register;
        assert!(!m.password_shown());
        m.hide_passwords();
        m.screen = Screen::Login;
        assert!(!m.password_shown());
        m.reveal_password();
        m.reveal_password();
        assert!(!m.password_shown());
    }
}
