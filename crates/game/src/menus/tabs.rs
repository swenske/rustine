//! The bar at the top of the menus of an account: its tabs (home, the
//! routes, the rides, the community, the locker), the one that is lit,
//! and the way from
//! one to the next. Without an account (a demo, a try) the bar only has
//! the routes. And where going back leads, from every screen (Escape, or
//! the Ride's B), a ride asking first whether it is to end.

use super::{Menus, Screen};

/// What going back asks of the game, once the menus have done their part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Back {
    /// Done, or nowhere to go back to.
    Done,
    /// The route that loads is not waited for.
    GiveUp,
    /// The ride asks whether it is to end: the question is up.
    Asked,
    /// The question is gone: the ride goes on.
    Resumed,
}

impl Menus {
    /// Whether the menus are an account's: logged in, and not trying the
    /// game without one, nor in a demo.
    pub fn with_account(&self, demo: bool) -> bool {
        !demo && self.user.is_some() && self.tried_from.is_none()
    }

    /// The tabs of the bar, in their order.
    pub fn tabs(&self, demo: bool) -> Vec<Screen> {
        if !self.with_account(demo) {
            return vec![Screen::Routes, Screen::Training];
        }
        let mut tabs = vec![Screen::Menu, Screen::Routes, Screen::Training];
        if self.keeps_rides() {
            tabs.push(Screen::Rides);
        }
        if self.social() {
            tabs.push(Screen::People);
        }
        tabs.push(Screen::Locker);
        tabs
    }

    /// The tab the screen up belongs to: a ride looked at is in the tab it
    /// was opened from; the settings are in none.
    pub fn lit_tab(&self) -> Option<Screen> {
        match self.screen {
            Screen::Menu
            | Screen::Routes
            | Screen::Training
            | Screen::Rides
            | Screen::People
            | Screen::Locker => Some(self.screen),
            Screen::SessionDone => Some(Screen::Training),
            // A ride over is among the rides.
            Screen::RideDone => Some(Screen::Rides),
            Screen::Activity => Some(self.rides.back.unwrap_or(Screen::Menu)),
            _ => None,
        }
    }

    /// A tab is chosen: what the screen left was in the middle of is let
    /// go (a link to Strava waited for, a ride looked at, a word said).
    pub fn switch_tab(&mut self, screen: Screen) {
        if self.screen == screen {
            return;
        }
        if self.screen == Screen::Settings {
            self.settings.linking = false;
            self.settings.back = None;
        }
        if self.screen == Screen::Activity {
            self.rides.shown = None;
            self.rides.back = None;
        }
        self.error = None;
        self.notice = None;
        self.screen = screen;
    }

    /// The next tab (`by` 1) or the one before (-1), from the one lit
    /// (home when none is): the first and the last stay where they are.
    pub fn next_tab(&mut self, by: i32, demo: bool) {
        let tabs = self.tabs(demo);
        let lit = self.lit_tab().unwrap_or(Screen::Menu);
        let at = tabs.iter().position(|tab| *tab == lit);
        let to = match at {
            Some(at) => (at as i32 + by).clamp(0, tabs.len() as i32 - 1) as usize,
            None => 0,
        };
        if Some(to) != at || self.screen != tabs[to] {
            self.switch_tab(tabs[to]);
        }
    }
}

impl Menus {
    /// Goes back from the screen up: to the page it came from, the home
    /// page from a tab, the server's choice from the login.
    pub fn back(&mut self, demo: bool) -> Back {
        // A form over the page goes first: for now.
        if self.feedback.form.is_some() && self.screen != Screen::Ride {
            match self.feedback.form {
                Some(
                    super::feedback::Form::Sent(_)
                    | super::feedback::Form::Rate { .. }
                    | super::feedback::Form::Propose { .. }
                    | super::feedback::Form::Proposed,
                ) => self.close_feedback(),
                _ => self.put_off_feedback(),
            }
            return Back::Done;
        }
        // A rider's card over the page goes first too, and what the rides
        // offer.
        if self.card.is_some() && self.screen != Screen::Ride {
            self.close_card();
            return Back::Done;
        }
        if self.fitness.tested.is_some() && self.screen != Screen::Ride {
            self.put_off_test();
            return Back::Done;
        }
        if self.fitness.offered.is_some() && self.screen != Screen::Ride {
            self.put_off_offer();
            return Back::Done;
        }
        match self.screen {
            Screen::Ride => {
                self.ending = !self.ending;
                return if self.ending {
                    Back::Asked
                } else {
                    Back::Resumed
                };
            }
            Screen::Loading => return Back::GiveUp,
            Screen::Activity => match &self.rides.shown {
                Some(shown) if shown.confirm => self.confirm_delete(false),
                _ => self.close_ride(),
            },
            Screen::Settings => self.leave_settings(),
            Screen::Locker | Screen::Rides | Screen::People | Screen::Profile => {
                self.switch_tab(Screen::Menu)
            }
            Screen::Fitness => match self.fitness.from.take() {
                Some(from) => self.switch_tab(from),
                None => self.switch_tab(Screen::Profile),
            },
            Screen::Achievements => self.switch_tab(Screen::Profile),
            Screen::SessionDone => self.switch_tab(Screen::Training),
            Screen::RideDone => self.switch_tab(Screen::Menu),
            Screen::Training if self.with_account(demo) => self.switch_tab(Screen::Menu),
            Screen::Training => self.switch_tab(Screen::Routes),
            Screen::Routes if self.with_account(demo) => self.switch_tab(Screen::Menu),
            Screen::Routes => {
                if let Some(back) = self.routes_page(demo).back {
                    self.screen = back;
                }
            }
            Screen::Register | Screen::Account => {
                self.error = None;
                self.screen = Screen::Login;
            }
            Screen::Identity => {
                self.error = None;
                self.screen = Screen::Connect;
            }
            Screen::SecondFactor => {
                self.error = None;
                self.second = None;
                self.screen = Screen::Login;
            }
            // Asked to add a second factor: on to the menu, unless the
            // account may do nothing else.
            Screen::Enrol => {
                if !self.enrol.as_ref().is_some_and(|enrol| enrol.restricted) {
                    self.enrol = None;
                    self.screen = Screen::Menu;
                }
            }
            Screen::Login | Screen::Setup => {
                self.error = None;
                self.screen = Screen::Connect;
            }
            // The vault waits; its recovery key, shown once, is to be
            // said noted.
            Screen::VaultLocked | Screen::Shield => self.vault_later(),
            // A step back; the game shell does it, with the settings.
            Screen::Connect
            | Screen::Riders
            | Screen::Menu
            | Screen::RecoveryKey
            | Screen::Welcome => {}
        }
        Back::Done
    }

    /// The ride is to end: where it goes back to, none when there is
    /// nowhere (a demo that went straight to it, which quits).
    pub fn end_ride(&mut self) -> Option<Screen> {
        self.ending = false;
        (self.ride_from != Screen::Ride).then(|| {
            self.screen = self.ride_from;
            self.ride_from
        })
    }
}

#[cfg(test)]
mod tests {
    use rustine_net::api::{ServerInfo, UserInfo};

    use super::*;

    fn menus(admin: bool, rides: bool) -> Menus {
        let user: UserInfo = serde_json::from_str(&format!(
            r#"{{"username":"lea","display_name":"Léa","is_admin":{admin}}}"#
        ))
        .unwrap();
        let info: ServerInfo = serde_json::from_str(&format!(
            r#"{{"name":"R","version":"0","initialized":true,"activities":{rides}}}"#
        ))
        .unwrap();
        Menus {
            user: Some(user),
            server_info: Some(info),
            screen: Screen::Menu,
            ..Menus::default()
        }
    }

    #[test]
    fn an_account_has_its_tabs() {
        let m = menus(false, true);
        assert_eq!(
            m.tabs(false),
            [
                Screen::Menu,
                Screen::Routes,
                Screen::Training,
                Screen::Rides,
                Screen::Locker
            ]
        );
        // An administrator has the same: administration is a link.
        assert_eq!(menus(true, true).tabs(false), m.tabs(false));
        // A server that keeps no rides: nothing to list.
        assert_eq!(
            menus(false, false).tabs(false),
            [
                Screen::Menu,
                Screen::Routes,
                Screen::Training,
                Screen::Locker
            ]
        );
        // One whose riders follow each other has its community.
        let mut social = menus(false, true);
        if let Some(info) = &mut social.server_info {
            info.social = true;
        }
        assert_eq!(
            social.tabs(false),
            [
                Screen::Menu,
                Screen::Routes,
                Screen::Training,
                Screen::Rides,
                Screen::People,
                Screen::Locker
            ]
        );
        social.screen = Screen::People;
        assert_eq!(social.lit_tab(), Some(Screen::People));
        social.back(false);
        assert_eq!(social.screen, Screen::Menu);
    }

    #[test]
    fn without_an_account_there_are_only_the_routes_and_the_sessions() {
        // A demo, even logged in.
        assert_eq!(
            menus(false, true).tabs(true),
            [Screen::Routes, Screen::Training]
        );
        // Trying without an account, from the login.
        let mut tried = menus(false, true);
        tried.tried_from = Some(Screen::Login);
        assert_eq!(tried.tabs(false), [Screen::Routes, Screen::Training]);
        assert!(!tried.with_account(false));
        // Nobody logged in.
        assert_eq!(
            Menus::default().tabs(false),
            [Screen::Routes, Screen::Training]
        );
    }

    #[test]
    fn the_tab_lit_is_the_screen_s_or_where_a_ride_was_opened() {
        let mut m = menus(false, true);
        assert_eq!(m.lit_tab(), Some(Screen::Menu));
        m.screen = Screen::Activity;
        assert_eq!(m.lit_tab(), Some(Screen::Menu));
        m.rides.back = Some(Screen::Rides);
        assert_eq!(m.lit_tab(), Some(Screen::Rides));
        m.screen = Screen::Settings;
        assert_eq!(m.lit_tab(), None);
    }

    #[test]
    fn tabs_follow_each_other_and_stop_at_the_ends() {
        let mut m = menus(false, true);
        m.next_tab(1, false);
        assert_eq!(m.screen, Screen::Routes);
        m.next_tab(1, false);
        assert_eq!(m.screen, Screen::Training);
        m.next_tab(1, false);
        m.next_tab(1, false);
        assert_eq!(m.screen, Screen::Locker);
        m.next_tab(1, false);
        assert_eq!(m.screen, Screen::Locker);
        m.next_tab(-1, false);
        assert_eq!(m.screen, Screen::Rides);
        // From the settings, the first tab.
        m.screen = Screen::Settings;
        m.settings.linking = true;
        m.next_tab(1, false);
        assert_eq!(m.screen, Screen::Routes);
        assert!(!m.settings.linking);
    }

    #[test]
    fn back_goes_where_it_came_from() {
        let mut m = menus(false, true);
        for screen in [
            Screen::Routes,
            Screen::Training,
            Screen::Rides,
            Screen::Locker,
        ] {
            m.screen = screen;
            assert_eq!(m.back(false), Back::Done);
            assert_eq!(m.screen, Screen::Menu, "from {screen:?}");
        }
        // The home page has nowhere to go back to.
        assert_eq!(m.back(false), Back::Done);
        assert_eq!(m.screen, Screen::Menu);
        // The settings, to where they were opened.
        m.screen = Screen::Rides;
        m.open_settings(super::super::settings::Tab::Video, None);
        m.back(false);
        assert_eq!(m.screen, Screen::Rides);
        // A ride looked at: its question first, then where it came from.
        m.screen = Screen::Rides;
        m.open_ride(
            serde_json::from_str(
                r#"{"id":1,"started_at":0,"title":"x","elapsed_s":1,"moving_s":1,"distance_m":1,"climb_m":0}"#,
            )
            .unwrap(),
            None,
        );
        m.confirm_delete(true);
        m.back(false);
        assert_eq!(m.screen, Screen::Activity);
        assert!(!m.rides.shown.as_ref().unwrap().confirm);
        m.back(false);
        assert_eq!(m.screen, Screen::Rides);
        // Before an account: the login, then the server.
        let mut m = Menus {
            screen: Screen::Register,
            ..Menus::default()
        };
        m.back(false);
        assert_eq!(m.screen, Screen::Login);
        m.back(false);
        assert_eq!(m.screen, Screen::Connect);
        // Trying without an account: back where it was asked.
        m.screen = Screen::Routes;
        m.tried_from = Some(Screen::Login);
        m.back(false);
        assert_eq!(m.screen, Screen::Login);
        // Loading: the shell gives up.
        m.screen = Screen::Loading;
        assert_eq!(m.back(false), Back::GiveUp);
        // A session's summary: to the sessions; without an account, from
        // them to the routes.
        m.screen = Screen::SessionDone;
        assert_eq!(m.lit_tab(), Some(Screen::Training));
        m.back(false);
        assert_eq!(m.screen, Screen::Training);
        m.back(false);
        assert_eq!(m.screen, Screen::Routes);
    }

    #[test]
    fn a_ride_asks_before_it_ends() {
        let mut m = menus(false, true);
        m.ride_from = Screen::Menu;
        m.screen = Screen::Ride;
        assert_eq!(m.back(false), Back::Asked);
        assert!(m.ending);
        // Back again: it goes on.
        assert_eq!(m.back(false), Back::Resumed);
        assert!(!m.ending);
        m.back(false);
        assert_eq!(m.end_ride(), Some(Screen::Menu));
        assert_eq!(m.screen, Screen::Menu);
        assert!(!m.ending);
        // A demo that went straight to the ride has nowhere to go: it
        // quits.
        m.screen = Screen::Ride;
        m.ride_from = Screen::Ride;
        assert_eq!(m.end_ride(), None);
    }

    #[test]
    fn leaving_a_ride_by_a_tab_lets_it_go() {
        let mut m = menus(false, true);
        m.screen = Screen::Activity;
        m.rides.back = Some(Screen::Rides);
        m.error = Some("no".to_string());
        m.switch_tab(Screen::Locker);
        assert_eq!(m.screen, Screen::Locker);
        assert!(m.rides.shown.is_none() && m.rides.back.is_none());
        assert!(m.error.is_none());
    }
}
