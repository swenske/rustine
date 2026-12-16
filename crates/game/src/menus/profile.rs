//! The rider's profile (`Screen::Profile`, from their name on the bar, on
//! a server that says `profiles`): their names (for them and the
//! administrators), the name others see (once a month), the language,
//! the country and where they ride, the weight (kept on this computer),
//! their page at Strava, their picture; and what members see of another
//! rider, their card (`Card`, over the page). The pictures shown are
//! asked for once a session each (`Avatars`).

use std::collections::HashMap;
use std::sync::Arc;

use rustine_net::api::{Profile, UserInfo, strava_athlete};
use rustine_net::social::RiderCard;
use tracing::{info, warn};

use super::{Menus, Reply, Screen};
use crate::api::{ApiError, Client};
use crate::config::Config;
use crate::i18n::{language, t};

/// What is typed on the profile page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Form {
    pub first_name: String,
    pub last_name: String,
    pub display_name: String,
    pub region: String,
    pub strava_url: String,
}

impl Form {
    /// As the account says it now.
    pub fn of(user: &UserInfo) -> Self {
        Self {
            first_name: user.first_name.clone().unwrap_or_default(),
            last_name: user.last_name.clone().unwrap_or_default(),
            display_name: user.display_name.clone(),
            region: user.region.clone().unwrap_or_default(),
            strava_url: user.strava_url.clone().unwrap_or_default(),
        }
    }
}

/// A rider's picture, as far as the server said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Avatar {
    Asking,
    None,
    /// A PNG.
    Png(Arc<Vec<u8>>),
}

/// The pictures asked for this session, by user name.
#[derive(Debug, Default)]
pub struct Avatars {
    of: HashMap<String, Avatar>,
    /// How many came: the pages showing them are built again.
    pub came: usize,
}

impl Avatars {
    /// A picture as if the server had given it (`--preview`).
    #[cfg(debug_assertions)]
    pub fn preview(&mut self, username: &str, png: &[u8]) {
        self.of
            .insert(username.to_string(), Avatar::Png(Arc::new(png.to_vec())));
        self.came += 1;
    }

    /// A rider's picture, if it came and they have one.
    pub fn png(&self, username: &str) -> Option<&Arc<Vec<u8>>> {
        match self.of.get(username) {
            Some(Avatar::Png(png)) => Some(png),
            _ => None,
        }
    }
}

/// Another rider's card, over the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Card {
    Asking(String),
    Got(Box<RiderCard>),
    Failed(String),
}

impl Menus {
    /// Whether the server keeps riders' profiles.
    pub fn takes_profiles(&self) -> bool {
        self.user.is_some() && self.server_info.as_ref().is_some_and(|i| i.profiles)
    }

    /// Whether the player has yet to say their names: the bar's name
    /// carries a red dot until then.
    pub fn profile_missing(&self) -> bool {
        self.takes_profiles()
            && self
                .user
                .as_ref()
                .is_some_and(|user| user.first_name.is_none())
    }

    /// Opens the profile page, as the account says it now.
    pub fn open_profile(&mut self) {
        if let Some(user) = &self.user {
            self.profile = Form::of(user);
            self.country = user.country.clone();
        }
        self.pin_form = None;
        self.switch_tab(Screen::Profile);
    }

    /// Keeps the profile: the weight here, the rest with the account.
    /// Names go together; a Strava page is one of Strava's.
    pub fn save_profile(&mut self, config: &Config) {
        let (Some(token), Some(user)) = (config.token.clone(), self.user.as_ref()) else {
            return;
        };
        let form = &self.profile;
        let (first, last) = (form.first_name.trim(), form.last_name.trim());
        if first.is_empty() != last.is_empty() {
            self.error = Some(t("profile.names_both").to_string());
            return;
        }
        let strava = form.strava_url.trim();
        let strava = if strava.is_empty() {
            String::new()
        } else if let Some(page) = strava_athlete(strava) {
            page
        } else {
            self.error = Some(t("profile.strava_invalid").to_string());
            return;
        };
        let display = form.display_name.trim();
        let profile = Profile {
            display_name: (!display.is_empty() && display != user.display_name)
                .then(|| display.to_string()),
            appearance: None,
            country: Some(self.country.clone().unwrap_or_default()),
            first_name: (!first.is_empty()).then(|| first.to_string()),
            last_name: (!last.is_empty()).then(|| last.to_string()),
            region: Some(form.region.trim().to_string()),
            strava_url: Some(strava),
            lang: Some(language().code().to_string()),
            birth_year: None,
            sex: None,
        };
        let _ = config.save();
        let server = self.server.clone();
        self.error = None;
        self.run(move || Reply::Profile(Client::new(&server).update_profile(&token, &profile)));
    }

    /// The language the player chose in the game, while signed in: the
    /// account's too, for their mails and their other devices, which
    /// speak it from their next start (`Menus::rider_in`). Quietly: the
    /// game speaks it already.
    pub fn language_chosen(&mut self, config: &Config) {
        let (Some(user), Some(token)) = (&self.user, config.token.clone()) else {
            return;
        };
        let code = language().code();
        if user.lang.as_deref() == Some(code) {
            return;
        }
        let profile = Profile {
            lang: Some(code.to_string()),
            ..Profile::default()
        };
        let server = self.server.clone();
        self.run_quietly(move || {
            Reply::Language(Client::new(&server).update_profile(&token, &profile))
        });
    }

    /// The account, the language chosen in the game kept with it.
    pub(super) fn language_kept(&mut self, answer: Result<UserInfo, ApiError>) {
        match answer {
            Ok(user) => {
                info!(lang = ?user.lang, "the account's language: the game's");
                if self
                    .user
                    .as_ref()
                    .is_some_and(|u| u.username == user.username)
                {
                    self.user = Some(user);
                }
            }
            Err(e) => warn!(
                "the game's language not kept with the account: {}",
                e.message()
            ),
        }
    }

    /// The account as the server keeps it now, the profile saved.
    pub(super) fn profile_saved(&mut self, user: UserInfo) {
        self.country = user.country.clone();
        if self.screen == Screen::Profile {
            self.profile = Form::of(&user);
            self.notice = Some(t("profile.saved").to_string());
        } else {
            self.notice = Some(t("locker.saved").to_string());
        }
        // The player's own picture, as it is now.
        self.avatars.of.remove(&user.username);
        self.user = Some(user);
    }

    /// The player's new picture: a PNG the game shell made.
    pub fn set_avatar(&mut self, token: String, png: Vec<u8>) {
        let server = self.server.clone();
        self.error = None;
        self.run(move || Reply::Profile(Client::new(&server).put_avatar(&token, png)));
    }

    /// The player no longer has a picture.
    pub fn remove_avatar(&mut self, token: String) {
        let server = self.server.clone();
        self.run(move || Reply::Profile(Client::new(&server).delete_avatar(&token)));
    }

    /// Every frame: the pictures of the riders the page shows, each
    /// asked for once a session.
    pub fn want_avatars(&mut self, token: Option<&str>) {
        let Some(token) = token.filter(|_| self.takes_profiles()) else {
            return;
        };
        for username in self.riders_shown() {
            if self.avatars.of.contains_key(&username) {
                continue;
            }
            self.avatars.of.insert(username.clone(), Avatar::Asking);
            let (server, token) = (self.server.clone(), token.to_string());
            self.run_quietly(move || {
                let answer = Client::new(&server).avatar(&token, &username);
                Reply::Avatar(username, answer)
            });
        }
    }

    /// Who the page up shows, by user name: the player, on every page.
    fn riders_shown(&self) -> Vec<String> {
        let mut shown: Vec<String> = self.user.iter().map(|u| u.username.clone()).collect();
        if let Some(Card::Got(card)) = &self.card {
            shown.push(card.rider.username.clone());
        }
        match self.screen {
            Screen::People => {
                let p = &self.people;
                if let Some(circle) = &p.circle {
                    for rider in circle
                        .following
                        .iter()
                        .chain(&circle.followers)
                        .chain(&circle.requests)
                        .chain(&circle.asked)
                    {
                        shown.push(rider.username.clone());
                    }
                }
                for ride in p.feed.iter().flatten() {
                    shown.push(ride.rider.username.clone());
                }
                for found in p.found.iter().flat_map(|(_, found)| found) {
                    shown.push(found.rider.username.clone());
                }
            }
            Screen::Routes => {
                for board in self.boards.got() {
                    for time in board.recent.iter().chain(&board.ever) {
                        shown.push(time.rider.username.clone());
                    }
                }
            }
            _ => {}
        }
        shown.sort();
        shown.dedup();
        shown
    }

    /// What the server said of a rider's picture.
    pub(super) fn avatar_came(
        &mut self,
        username: String,
        answer: Result<Option<Vec<u8>>, ApiError>,
    ) {
        // The player's own, for their card on this computer.
        if self
            .user
            .as_ref()
            .is_some_and(|user| user.username == username)
            && let Ok(png) = &answer
            && self
                .riders
                .picture_came(&self.server, &username, png.clone())
        {
            info!("riders: a picture kept");
        }
        let avatar = match answer {
            Ok(Some(png)) => Avatar::Png(Arc::new(png)),
            Ok(None) => Avatar::None,
            Err(e) => {
                warn!("avatar of {username}: {}", e.message());
                Avatar::None
            }
        };
        self.avatars.of.insert(username, avatar);
        self.avatars.came += 1;
    }

    /// Opens a rider's card, over the page.
    pub fn open_card(&mut self, username: String, token: Option<String>) {
        let Some(token) = token.filter(|_| self.takes_profiles()) else {
            return;
        };
        self.card = Some(Card::Asking(username.clone()));
        let server = self.server.clone();
        self.run_quietly(move || {
            let answer = Client::new(&server).rider_card(&token, &username);
            Reply::Card(username, answer)
        });
    }

    /// What the server said of a rider's card, if it is still asked for.
    pub(super) fn card_came(&mut self, username: String, answer: Result<RiderCard, ApiError>) {
        if self.card != Some(Card::Asking(username.clone())) {
            return;
        }
        self.card = Some(match answer {
            Ok(card) => Card::Got(Box::new(card)),
            Err(e) => Card::Failed(e.message()),
        });
    }

    pub fn close_card(&mut self) {
        self.card = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user() -> UserInfo {
        serde_json::from_str(
            r#"{"username":"lea","display_name":"Léa M.","is_admin":false,
                "first_name":"Léa","last_name":"Martin","region":"Vexin"}"#,
        )
        .unwrap()
    }

    #[test]
    fn the_form_says_what_the_account_does() {
        let form = Form::of(&user());
        assert_eq!(
            (form.first_name.as_str(), form.region.as_str()),
            ("Léa", "Vexin")
        );
        assert_eq!(form.strava_url, "");
    }

    #[test]
    fn half_a_name_or_another_site_is_not_sent() {
        let mut m = Menus {
            user: Some(user()),
            ..Menus::default()
        };
        let config = Config {
            token: Some("t".to_string()),
            ..Config::default()
        };
        m.profile = Form {
            first_name: "Léa".to_string(),
            ..Form::default()
        };
        m.save_profile(&config);
        assert!(!m.busy());
        assert_eq!(m.error.as_deref(), Some(t("profile.names_both")));
        m.profile = Form::of(&user());
        m.profile.strava_url = "https://example.org/athletes/1".to_string();
        m.save_profile(&config);
        assert!(!m.busy());
        assert_eq!(m.error.as_deref(), Some(t("profile.strava_invalid")));
    }
}
