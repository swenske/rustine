//! Who rides (`Screen::Riders`): at a start, among the riders this
//! computer remembers (`crate::riders`), before anything of anyone opens
//! (their rides, their vault, the world); and again at "Changer
//! d'utilisateur", which keeps the session of who steps aside and their
//! vault's key, so that back to them nothing is asked again. A rider
//! chosen is gone on as once their server says their session is still
//! good; else they sign in. Someone new signs in on the server the game
//! is on, with a newcomer's settings; a rider forgotten takes with them
//! what this computer kept of them, their secrets too.

use tracing::info;

use super::{Menus, Screen};
use crate::api::normalize_server;
use crate::config::Config;
use crate::recorder::Recorder;
use crate::secrets;
use rustine_net::api::UserInfo;

impl Menus {
    /// `user` is in: the rider this computer remembers riding last, with
    /// their own settings (`crate::riders`).
    pub(super) fn rider_in(&mut self, config: &mut Config, user: &UserInfo) {
        let server = normalize_server(&self.server);
        self.riders.ride(
            config,
            &server,
            &user.username,
            &user.display_name,
            crate::riders::now(),
        );
        self.forgetting = None;
        let _ = self.riders.save();
    }

    /// The player rides as the rider at `index`: their own settings, their
    /// server, and their session where this computer keeps it.
    pub fn choose_rider(&mut self, index: usize, config: &mut Config) {
        self.forgetting = None;
        // A session an older game wrote in the configuration, which goes
        // to the secrets once its server is reached: its rider's still.
        let written = config.token.clone().zip(config.username.clone());
        let server = config.server.as_deref().map(normalize_server);
        let Some(rider) = self.riders.choose(index, config) else {
            return;
        };
        if let (Some((token, username)), Some(server)) = (written, server) {
            if rider.is(&server, &username) {
                config.token = Some(token);
            } else {
                std::thread::spawn(move || {
                    secrets::remember_session(&server, &username, Some(&token));
                });
            }
        }
        info!(username = %rider.username, server = %rider.server, "riders: chosen");
        let _ = self.riders.save();
        let _ = config.save();
        self.server = rider.server;
        self.username = rider.username;
        self.password.clear();
        self.starting = true;
        self.check_server();
    }

    /// Someone new to this computer signs in, on the server the game is
    /// on, with a newcomer's settings.
    pub fn add_rider(&mut self, config: &mut Config) {
        info!("riders: someone new");
        self.forgetting = None;
        self.riders.add(config);
        let _ = self.riders.save();
        let _ = config.save();
        self.username.clear();
        self.password.clear();
        if self.server.trim().is_empty() {
            self.screen = Screen::Connect;
        } else {
            self.starting = true;
            self.check_server();
        }
    }

    /// Asks whether to forget the rider at `index`; `None`: not to.
    pub fn ask_forget(&mut self, index: Option<usize>) {
        self.forgetting = index.filter(|index| *index < self.riders.riders.len());
    }

    /// Forgets the rider whose forgetting was asked: what this computer
    /// kept of them goes, and from the secrets their session, the trust of
    /// their server in this computer and their vault's key.
    pub fn forget_rider(&mut self, config: &mut Config) {
        let Some(index) = self.forgetting.take() else {
            return;
        };
        let Some(rider) = self.riders.forget(index, config) else {
            return;
        };
        info!(username = %rider.username, server = %rider.server, "riders: forgotten");
        let keys = [
            secrets::session_key(&rider.server, &rider.username),
            secrets::device_key(&rider.server, &rider.username),
            crate::vault::key_of(&rider.server, &rider.username),
        ];
        std::thread::spawn(move || {
            for key in keys {
                secrets::delete(&key);
            }
        });
        if config.username.is_none() {
            self.username.clear();
        }
        let _ = self.riders.save();
        let _ = config.save();
    }

    /// "Changer d'utilisateur": back to who rides. The session of who
    /// steps aside is kept, as their vault's key, and their own settings go
    /// with them; nothing of theirs stays open.
    pub fn step_aside(&mut self, config: &mut Config, recorder: &Recorder) {
        info!("riders: who rides is asked again");
        // What was asked for them answers nobody now.
        self.pending = None;
        self.shut_vault(recorder);
        self.riders.keep(config);
        let _ = self.riders.save();
        let _ = config.save();
        config.token = None;
        self.user = None;
        self.forget_session();
        recorder.forget_session();
        self.forgetting = None;
        self.error = None;
        self.notice = None;
        self.screen = Screen::Riders;
    }

    /// Back to who rides from the sign-in, nobody in: what was asked
    /// meanwhile answers nobody.
    pub fn back_to_riders(&mut self) {
        self.pending = None;
        self.starting = false;
        self.password.clear();
        self.forgetting = None;
        self.error = None;
        self.notice = None;
        self.screen = Screen::Riders;
    }

    /// What the page of who rides shows: for the game shell to see it
    /// change.
    pub fn riders_say(&self) -> String {
        let names: Vec<String> = self
            .riders
            .riders
            .iter()
            .map(|rider| format!("{} {}", rider.name(), rider.place()))
            .collect();
        format!("{}|{:?}", names.join(","), self.forgetting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menus::Reply;
    use crate::update::Updater;

    const SERVER: &str = "https://riders.example.org";

    fn user(username: &str, name: &str) -> UserInfo {
        serde_json::from_value(serde_json::json!({
            "username": username,
            "display_name": name,
            "is_admin": false,
        }))
        .unwrap()
    }

    fn answered(m: &mut Menus, config: &mut Config, reply: Reply) {
        m.answer(reply, config, &Recorder::default(), &mut Updater::default());
    }

    /// A computer where Léa rode, with her weight.
    fn lea_rode() -> (Menus, Config) {
        let mut config = Config {
            server: Some(SERVER.to_string()),
            username: Some("lea".to_string()),
            weight_kg: Some(58.0),
            ..Config::default()
        };
        let mut m = Menus::default();
        m.start(&mut config, None, true);
        (m, config)
    }

    #[test]
    fn at_a_start_who_rides_is_asked_before_anything_of_theirs_opens() {
        let (mut m, mut config) = lea_rode();
        assert_eq!(m.screen, Screen::Riders);
        // Nothing asked of any server yet, nothing of hers open.
        assert!(!m.busy());
        assert!(m.user.is_none() && m.rides.latest.is_none());
        assert_eq!(m.riders.riders.len(), 1);
        assert_eq!(m.riders.riders[0].place(), "riders.example.org");

        m.choose_rider(0, &mut config);
        // Her server is asked whether her session is good.
        assert!(m.busy());
        answered(&mut m, &mut config, Reply::Me(Ok(user("lea", "Léa"))));
        assert_eq!(m.screen, Screen::Menu);
        assert_eq!(m.riders.riders[0].name(), "Léa");
        assert!(m.riders.riders[0].last > 0);
    }

    #[test]
    fn a_session_an_older_game_wrote_stays_its_riders() {
        let (mut m, mut config) = lea_rode();
        config.token = Some("written by 0.20".to_string());
        m.choose_rider(0, &mut config);
        assert_eq!(config.token.as_deref(), Some("written by 0.20"));
    }

    #[test]
    fn a_preview_or_a_command_lines_server_asks_nobody() {
        let mut config = Config {
            server: Some(SERVER.to_string()),
            username: Some("lea".to_string()),
            ..Config::default()
        };
        let mut m = Menus::default();
        m.start(&mut config, None, false);
        assert_ne!(m.screen, Screen::Riders);
        let mut m = Menus::default();
        m.start(&mut config, Some("http://localhost:7425"), true);
        assert_ne!(m.screen, Screen::Riders);
        // Nobody remembered: nobody to choose.
        let mut m = Menus::default();
        m.start(&mut Config::first_start(), None, true);
        assert_ne!(m.screen, Screen::Riders);
    }

    #[test]
    fn stepping_aside_keeps_the_session_and_brings_each_their_own() {
        let (mut m, mut config) = lea_rode();
        m.choose_rider(0, &mut config);
        config.token = Some("lea's".to_string());
        answered(&mut m, &mut config, Reply::Me(Ok(user("lea", "Léa"))));
        m.step_aside(&mut config, &Recorder::default());
        assert_eq!(m.screen, Screen::Riders);
        assert!(m.user.is_none());
        // Gone from memory, not from the computer: never logged out.
        assert_eq!(config.token, None);
        assert!(!m.busy());

        // Max is new here: a newcomer's settings, and he signs in.
        m.add_rider(&mut config);
        assert_eq!(config.weight_kg, None);
        assert!(config.welcome);
        assert!(m.username.is_empty());
        answered(&mut m, &mut config, Reply::Me(Ok(user("max", "Max"))));
        config.weight_kg = Some(80.0);
        assert_eq!(m.riders.riders[0].name(), "Max");

        // Max went to sign in by mistake: back, nothing of anyone's lost.
        m.step_aside(&mut config, &Recorder::default());
        m.add_rider(&mut config);
        m.back_to_riders();
        assert_eq!(m.screen, Screen::Riders);
        assert!(!m.busy());
        assert_eq!(m.riders.riders.len(), 2);

        // Back to Léa, hers again.
        m.step_aside(&mut config, &Recorder::default());
        m.choose_rider(1, &mut config);
        assert_eq!(config.weight_kg, Some(58.0));
        assert_eq!(m.username, "lea");
        answered(&mut m, &mut config, Reply::Me(Ok(user("lea", "Léa"))));
        m.step_aside(&mut config, &Recorder::default());
        let max = m
            .riders
            .riders
            .iter()
            .position(|rider| rider.username == "max")
            .unwrap();
        m.choose_rider(max, &mut config);
        assert_eq!(config.weight_kg, Some(80.0));
    }

    #[test]
    fn who_signs_in_after_a_log_out_never_gets_the_others_settings() {
        let (mut m, mut config) = lea_rode();
        m.choose_rider(0, &mut config);
        answered(&mut m, &mut config, Reply::Me(Ok(user("lea", "Léa"))));
        config.zones.max_heart_bpm = Some(188);
        answered(&mut m, &mut config, Reply::LoggedOut);
        assert_eq!(m.screen, Screen::Login);
        // Max signs in on the page she left.
        m.username = "max".to_string();
        answered(&mut m, &mut config, Reply::Me(Ok(user("max", "Max"))));
        assert_eq!(config.weight_kg, None);
        assert_eq!(config.zones.max_heart_bpm, None);
        // Léa again: hers, zones included.
        m.step_aside(&mut config, &Recorder::default());
        let lea = m.riders.riders.iter().position(|r| r.username == "lea");
        m.choose_rider(lea.unwrap(), &mut config);
        assert_eq!(config.weight_kg, Some(58.0));
        assert_eq!(config.zones.max_heart_bpm, Some(188));
    }

    #[test]
    fn forgetting_a_rider_is_asked_then_done() {
        let (mut m, mut config) = lea_rode();
        m.ask_forget(Some(3));
        assert_eq!(m.forgetting, None);
        m.ask_forget(Some(0));
        let before = m.riders_say();
        m.ask_forget(None);
        assert_ne!(m.riders_say(), before);
        // Not asked: nothing forgotten.
        m.forget_rider(&mut config);
        assert_eq!(m.riders.riders.len(), 1);
        m.ask_forget(Some(0));
        m.forget_rider(&mut config);
        assert!(m.riders.is_empty());
        assert_eq!(config.username, None);
        assert_eq!(config.weight_kg, None);
        assert!(m.username.is_empty());
    }
}
