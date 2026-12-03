//! Who rides, at a start (`Screen::Riders`): the account of the session
//! this computer keeps, which the server said is still good, shown on the
//! Accueil to go on as; until then nothing of it opens (its rides, its
//! vault, the world), for a computer several ride on.

use super::Menus;
use crate::config::Config;
use crate::recorder::Recorder;

impl Menus {
    /// The player goes on as the rider of the session kept.
    pub fn go_on(&mut self, config: &mut Config, recorder: &Recorder) {
        if let Some(user) = self.returning.take() {
            self.known(user, config, recorder);
        }
    }

    /// Who the session kept is of, while it is asked: their name.
    pub fn returning_name(&self) -> Option<&str> {
        self.returning.as_ref().map(|user| {
            if user.display_name.trim().is_empty() {
                user.username.as_str()
            } else {
                user.display_name.as_str()
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menus::{Reply, Screen};
    use crate::update::Updater;
    use rustine_net::api::UserInfo;

    fn lea() -> UserInfo {
        serde_json::from_str(r#"{"username":"lea","display_name":"Léa","is_admin":false}"#).unwrap()
    }

    fn answered(m: &mut Menus, config: &mut Config, reply: Reply) {
        m.answer(reply, config, &Recorder::default(), &mut Updater::default());
    }

    #[test]
    fn at_a_start_who_rides_is_asked_before_anything_of_theirs_opens() {
        let (mut m, mut config) = (Menus::default(), Config::default());
        m.server = "https://riders.example.org".into();
        answered(&mut m, &mut config, Reply::Returning(Ok(lea())));
        assert_eq!(m.screen, Screen::Riders);
        assert_eq!(m.returning_name(), Some("Léa"));
        // Nothing of hers yet: no account's pages, no rides asked for.
        assert!(m.user.is_none());
        assert!(m.rides.latest.is_none());

        m.go_on(&mut config, &Recorder::default());
        assert_eq!(m.screen, Screen::Menu);
        assert_eq!(
            m.user.as_ref().map(|user| user.username.as_str()),
            Some("lea")
        );
        assert!(m.returning.is_none());
        // Once in, the account asked again is the account's pages.
        answered(&mut m, &mut config, Reply::Me(Ok(lea())));
        assert_eq!(m.screen, Screen::Menu);
    }

    #[test]
    fn who_is_not_them_logs_them_out() {
        let (mut m, mut config) = (Menus::default(), Config::default());
        m.server = "https://riders.example.org".into();
        answered(&mut m, &mut config, Reply::Returning(Ok(lea())));
        answered(&mut m, &mut config, Reply::LoggedOut);
        assert_eq!(m.screen, Screen::Login);
        assert!(m.returning.is_none());
        m.go_on(&mut config, &Recorder::default());
        assert_eq!(m.screen, Screen::Login);
        assert!(m.user.is_none());
    }
}
