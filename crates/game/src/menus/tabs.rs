//! The bar at the top of the menus of an account: its tabs (home, the
//! routes, the rides, the locker), the one that is lit, and the way from
//! one to the next. Without an account (a demo, a try) the bar only has
//! the routes.

use super::{Menus, Screen};

impl Menus {
    /// Whether the menus are an account's: logged in, and not trying the
    /// game without one, nor in a demo.
    pub fn with_account(&self, demo: bool) -> bool {
        !demo && self.user.is_some() && self.tried_from.is_none()
    }

    /// The tabs of the bar, in their order.
    pub fn tabs(&self, demo: bool) -> Vec<Screen> {
        if !self.with_account(demo) {
            return vec![Screen::Routes];
        }
        let mut tabs = vec![Screen::Menu, Screen::Routes];
        if self.keeps_rides() {
            tabs.push(Screen::Rides);
        }
        tabs.push(Screen::Locker);
        tabs
    }

    /// The tab the screen up belongs to: a ride looked at is in the tab it
    /// was opened from; the settings are in none.
    pub fn lit_tab(&self) -> Option<Screen> {
        match self.screen {
            Screen::Menu | Screen::Routes | Screen::Rides | Screen::Locker => Some(self.screen),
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
            [Screen::Menu, Screen::Routes, Screen::Rides, Screen::Locker]
        );
        // An administrator has the same: administration is a link.
        assert_eq!(menus(true, true).tabs(false), m.tabs(false));
        // A server that keeps no rides: nothing to list.
        assert_eq!(
            menus(false, false).tabs(false),
            [Screen::Menu, Screen::Routes, Screen::Locker]
        );
    }

    #[test]
    fn without_an_account_there_are_only_the_routes() {
        // A demo, even logged in.
        assert_eq!(menus(false, true).tabs(true), [Screen::Routes]);
        // Trying without an account, from the login.
        let mut tried = menus(false, true);
        tried.tried_from = Some(Screen::Login);
        assert_eq!(tried.tabs(false), [Screen::Routes]);
        assert!(!tried.with_account(false));
        // Nobody logged in.
        assert_eq!(Menus::default().tabs(false), [Screen::Routes]);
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
