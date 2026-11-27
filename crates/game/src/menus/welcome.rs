//! A first start's way round what matters, once an account is logged in
//! (`Screen::Welcome`): what the rider rides with besides the trainer,
//! what the trainer does, Strava where the server links it, the picture,
//! then the Vestiaire. A step at a time, each changing the settings at
//! once as their own pages do; "Passer" leaves it for good. Offered once
//! (`Config::welcome`): never to a file of an older game, whose player
//! knows their way.

use super::{Menus, Screen};
use crate::config::Config;

/// A step of the way round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Step {
    /// Zwift's controllers, a heart rate monitor: what the sign of the
    /// devices misses.
    #[default]
    Equipment,
    /// The trainer follows the road, and how much of its grade.
    Trainer,
    /// Rides sent on to Strava, on a server that links it.
    Strava,
    /// The light mode, the whole screen.
    Picture,
    /// On to the Vestiaire, the rider's colours.
    Locker,
}

/// Where the way round stands.
#[derive(Debug, Default)]
pub struct Welcome {
    pub step: Step,
}

impl Menus {
    /// The steps this account goes through: Strava only on a server that
    /// keeps rides and links it.
    pub fn welcome_steps(&self) -> Vec<Step> {
        let strava =
            self.keeps_rides() && self.server_info.as_ref().is_some_and(|info| info.strava);
        [
            Step::Equipment,
            Step::Trainer,
            Step::Strava,
            Step::Picture,
            Step::Locker,
        ]
        .into_iter()
        .filter(|step| *step != Step::Strava || strava)
        .collect()
    }

    /// Which step is up, from 1, and of how many.
    pub fn welcome_place(&self) -> (usize, usize) {
        let steps = self.welcome_steps();
        let at = steps
            .iter()
            .position(|step| *step == self.welcome.step)
            .unwrap_or(0);
        (at + 1, steps.len())
    }

    /// Every frame: the way round comes up once the menu is, on a first
    /// start, for an account that has nothing else to go through first.
    pub(super) fn welcome_screen(&mut self, config: &Config) {
        if self.screen == Screen::Menu
            && config.welcome
            && self.user.is_some()
            && self.enrol.is_none()
            && self.feedback.form.is_none()
        {
            self.error = None;
            self.screen = Screen::Welcome;
            self.arrive_at_step(config);
        }
    }

    /// What a step needs once it is up: Strava's, what the server says of
    /// the link.
    fn arrive_at_step(&mut self, config: &Config) {
        self.settings.linking = false;
        self.error = None;
        if self.welcome.step == Step::Strava
            && self.settings.connections.is_none()
            && let Some(token) = config.token.clone()
        {
            self.fetch_connections(token);
        }
    }

    /// On to the next step; from the last, to the Vestiaire, and the way
    /// round is over for good.
    pub fn welcome_next(&mut self, config: &mut Config) {
        let steps = self.welcome_steps();
        let at = steps
            .iter()
            .position(|step| *step == self.welcome.step)
            .unwrap_or(0);
        match steps.get(at + 1) {
            Some(next) => {
                self.welcome.step = *next;
                self.arrive_at_step(config);
            }
            None => self.welcome_over(config, Screen::Locker),
        }
    }

    /// Back to the step before; the first stays.
    pub fn welcome_back(&mut self, config: &Config) {
        let steps = self.welcome_steps();
        let at = steps
            .iter()
            .position(|step| *step == self.welcome.step)
            .unwrap_or(0);
        if let Some(before) = at.checked_sub(1).and_then(|k| steps.get(k)) {
            self.welcome.step = *before;
            self.arrive_at_step(config);
        }
    }

    /// Left for good: the home page.
    pub fn welcome_skip(&mut self, config: &mut Config) {
        self.welcome_over(config, Screen::Menu);
    }

    fn welcome_over(&mut self, config: &mut Config, to: Screen) {
        config.welcome = false;
        let _ = config.save();
        self.settings.linking = false;
        self.error = None;
        self.welcome = Welcome::default();
        self.screen = to;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustine_net::api::ServerInfo;

    fn menus(strava: bool) -> Menus {
        let info: ServerInfo = serde_json::from_str(&format!(
            r#"{{"name":"Rustine","version":"0","initialized":true,"activities":true,"strava":{strava}}}"#
        ))
        .unwrap();
        Menus {
            user: serde_json::from_str(
                r#"{"username":"lea","display_name":"Léa","is_admin":false}"#,
            )
            .ok(),
            server_info: Some(info),
            screen: Screen::Menu,
            ..Menus::default()
        }
    }

    #[test]
    fn a_first_start_goes_round_once_and_ends_in_the_vestiaire() {
        let mut config = Config::first_start();
        assert!(config.welcome);
        let mut m = menus(false);
        m.welcome_screen(&config);
        assert_eq!(m.screen, Screen::Welcome);
        assert_eq!(m.welcome_place(), (1, 4));
        // Back from the first step: it stays.
        m.welcome_back(&config);
        assert_eq!(m.welcome.step, Step::Equipment);
        m.welcome_next(&mut config);
        assert_eq!(m.welcome.step, Step::Trainer);
        // No Strava on this server: on to the picture.
        m.welcome_next(&mut config);
        assert_eq!(m.welcome.step, Step::Picture);
        m.welcome_back(&config);
        assert_eq!(m.welcome.step, Step::Trainer);
        m.welcome_next(&mut config);
        m.welcome_next(&mut config);
        assert_eq!((m.welcome.step, m.welcome_place()), (Step::Locker, (4, 4)));
        m.welcome_next(&mut config);
        assert_eq!(m.screen, Screen::Locker);
        assert!(!config.welcome);
        // Once: the menu is the menu from now on.
        m.screen = Screen::Menu;
        m.welcome_screen(&config);
        assert_eq!(m.screen, Screen::Menu);
    }

    #[test]
    fn strava_has_its_step_where_the_server_links_it() {
        let m = menus(true);
        assert_eq!(m.welcome_steps().len(), 5);
        assert!(m.welcome_steps().contains(&Step::Strava));
    }

    #[test]
    fn it_can_be_left_and_is_never_offered_to_who_played_before() {
        let mut config = Config::first_start();
        let mut m = menus(true);
        m.welcome_screen(&config);
        m.welcome_skip(&mut config);
        assert_eq!(m.screen, Screen::Menu);
        assert!(!config.welcome);
        // A file of an older game says nothing of it: no way round.
        let (old, _) = Config::read(r#"{"server":"https://rustine.example.org"}"#);
        assert!(!old.welcome);
        let mut m = menus(true);
        m.welcome_screen(&old);
        assert_eq!(m.screen, Screen::Menu);
        // Nor without an account.
        let mut nobody = Menus {
            screen: Screen::Menu,
            ..Menus::default()
        };
        nobody.welcome_screen(&Config::first_start());
        assert_eq!(nobody.screen, Screen::Menu);
    }
}
