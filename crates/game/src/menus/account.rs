//! Asking for an account, and waiting for it: what the screens between
//! "I have no account" and the menu check and send.

use rustine_net::api::{RegisterRequest, ResendRequest};
use rustine_net::rules;

use super::{Menus, Reply, password_problem, username_problem};
use crate::api::Client;
use crate::i18n::t;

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
        let req = RegisterRequest {
            username: self.username.trim().to_string(),
            password: self.password.clone(),
            email: self.email.trim().to_string(),
            display_name: optional(&self.display_name),
            first_name: optional(&self.profile.first_name).filter(|_| self.names_asked()),
            last_name: optional(&self.profile.last_name).filter(|_| self.names_asked()),
            message: optional(&self.message),
            // What the player lets the game tell, where the server takes
            // it.
            telemetry: Some(self.privacy.asked).filter(|consent| consent.any()),
        };
        self.run(move || Reply::Registered(Client::new(&server).register(&req)));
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
        let req = ResendRequest {
            username: self.username.trim().to_lowercase(),
            password: self.password.clone(),
            email: Some(address).filter(|a| !a.is_empty()),
        };
        self.run(move || Reply::Resent(Client::new(&server).resend(&req)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
