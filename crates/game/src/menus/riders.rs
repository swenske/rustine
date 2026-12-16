//! Who rides (`Screen::Riders`): at a start, among the riders this
//! computer remembers (`crate::riders`), before anything of anyone opens
//! (their rides, their vault, the world); and again at "Changer
//! d'utilisateur", which keeps the session of who steps aside and their
//! vault's key, so that back to them nothing is asked again. A rider
//! chosen is gone on as once their server says their session is still
//! good; else they sign in. Someone new signs in on the server the game
//! is on, with a newcomer's settings; a rider forgotten takes with them
//! what this computer kept of them, their secrets too. A rider who asked
//! for a code of four figures (`crate::riders::Pin`, given on their
//! profile) is chosen once it is typed: three wrong in a row, and none is
//! tried for 30 s; forgotten, their password signs them in instead.

use std::time::{Duration, Instant};

use tracing::{info, warn};

use super::{Menus, Screen};
use crate::api::normalize_server;
use crate::config::Config;
use crate::i18n::{Lang, language, set_language, t};
use crate::recorder::Recorder;
use crate::riders::Pin;
use crate::secrets;
use rustine_net::api::UserInfo;

/// Codes typed wrong in a row before the next waits.
const MISSES: u32 = 3;
/// How long it waits.
const WAIT: Duration = Duration::from_secs(30);

/// The rider chosen whose code is asked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Unlocking {
    pub index: usize,
    /// What is typed of it.
    pub typed: String,
}

/// The code a rider gives themselves, typed twice.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PinForm {
    pub first: String,
    pub again: String,
}

/// Only figures, four at most.
fn figures(typed: &str) -> String {
    typed.chars().filter(char::is_ascii_digit).take(4).collect()
}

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
        self.unlocking = None;
        let _ = self.riders.save();
        self.riders_here(config);
        // The account's language is the rider's on every device: the game
        // speaks it from now on, this computer's own until someone else
        // comes in.
        if let Some(lang) = spoken(user) {
            if lang != language() {
                info!(lang = lang.code(), "the game speaks the account's language");
                set_language(lang);
            }
            if config.language.as_deref() != Some(lang.code()) {
                config.language = Some(lang.code().to_string());
                let _ = config.save();
            }
        }
    }

    /// What the news say of the riders: whether several ride here.
    pub(super) fn riders_here(&self, config: &mut Config) {
        config.here.riders = self.riders.riders.len() > 1;
    }

    /// The player rides as the rider at `index`: their own settings, their
    /// server, and their session where this computer keeps it; once their
    /// code is typed, if they asked for one.
    pub fn choose_rider(&mut self, index: usize, config: &mut Config) {
        self.forgetting = None;
        self.unlocking = None;
        let Some(rider) = self.riders.riders.get(index) else {
            return;
        };
        if rider.pin.is_some() {
            self.unlocking = Some(Unlocking {
                index,
                typed: String::new(),
            });
            self.error = self.pin_waits().then(|| t("pin.wait").to_string());
            return;
        }
        self.ride_as(index, config, true);
    }

    /// Whether a code is to wait before it is tried.
    pub fn pin_waits(&self) -> bool {
        self.pin_wait.is_some_and(|until| Instant::now() < until)
    }

    /// What is typed of the code asked: once it has its four figures,
    /// it is tried.
    pub fn type_pin(&mut self, typed: &str, config: &mut Config) {
        let Some(unlocking) = self.unlocking.as_mut() else {
            return;
        };
        unlocking.typed = figures(typed);
        if Pin::is_code(&unlocking.typed) {
            self.unlock(config);
        }
    }

    /// Tries the code typed: right, the rider is chosen; wrong, it is
    /// typed again, after a wait at every third.
    pub fn unlock(&mut self, config: &mut Config) {
        let Some(unlocking) = self.unlocking.clone() else {
            return;
        };
        if self.pin_waits() {
            self.error = Some(t("pin.wait").to_string());
            return;
        }
        // Not all of it yet: no try counted.
        if !Pin::is_code(&unlocking.typed) {
            self.error = Some(t("pin.not_four").to_string());
            return;
        }
        let opens = self
            .riders
            .riders
            .get(unlocking.index)
            .and_then(|rider| rider.pin.as_ref())
            .is_some_and(|pin| pin.opens(&unlocking.typed));
        if opens {
            self.unlocking = None;
            self.pin_misses = 0;
            self.pin_wait = None;
            self.error = None;
            self.ride_as(unlocking.index, config, true);
            return;
        }
        self.pin_misses += 1;
        warn!(misses = self.pin_misses, "riders: a wrong code");
        if let Some(unlocking) = self.unlocking.as_mut() {
            unlocking.typed.clear();
        }
        if self.pin_misses.is_multiple_of(MISSES) {
            self.pin_wait = Some(Instant::now() + WAIT);
            self.error = Some(t("pin.wait").to_string());
        } else {
            self.error = Some(t("pin.wrong").to_string());
        }
    }

    /// The code is not typed after all.
    pub fn cancel_pin(&mut self) {
        self.unlocking = None;
        self.error = None;
    }

    /// The code is forgotten: the rider signs in with their password,
    /// their session kept here left aside.
    pub fn forgot_pin(&mut self, config: &mut Config) {
        let Some(unlocking) = self.unlocking.take() else {
            return;
        };
        self.error = None;
        info!("riders: the code forgotten, the password asked");
        self.ride_as(unlocking.index, config, false);
    }

    /// The player rides as the rider at `index`, with the session this
    /// computer keeps for them (`kept`), else with their password.
    fn ride_as(&mut self, index: usize, config: &mut Config, kept: bool) {
        // A session an older game wrote in the configuration, which goes
        // to the secrets once its server is reached: its rider's still.
        let written = config.token.clone().zip(config.username.clone());
        let server = config.server.as_deref().map(normalize_server);
        let Some(rider) = self.riders.choose(index, config) else {
            return;
        };
        if let (Some((token, username)), Some(server)) = (written, server) {
            if rider.is(&server, &username) {
                // Theirs: used, unless they sign in with their password.
                if kept {
                    config.token = Some(token);
                }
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
        self.reach(kept);
    }

    /// Someone new to this computer signs in, on the server the game is
    /// on, with a newcomer's settings.
    pub fn add_rider(&mut self, config: &mut Config) {
        info!("riders: someone new");
        self.forgetting = None;
        self.unlocking = None;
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
        if self.forgetting.is_some() {
            self.cancel_pin();
        }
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
        self.riders_here(config);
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
        self.unlocking = None;
        self.pin_form = None;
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
        self.unlocking = None;
        self.error = None;
        self.notice = None;
        self.screen = Screen::Riders;
    }

    /// Whether the rider in asks for their code here.
    pub fn own_pin(&self) -> bool {
        self.user
            .as_ref()
            .is_some_and(|user| self.riders.pinned(&self.server, &user.username))
    }

    /// The form to give oneself a code, open or not.
    pub fn edit_pin(&mut self, open: bool) {
        self.pin_form = open.then(PinForm::default);
        self.error = None;
        self.notice = None;
    }

    /// What is typed of the code given, the first time or the second.
    pub fn type_new_pin(&mut self, again: bool, typed: &str) {
        if let Some(form) = self.pin_form.as_mut() {
            let slot = if again {
                &mut form.again
            } else {
                &mut form.first
            };
            *slot = figures(typed);
        }
    }

    /// The rider in asks for the code typed twice from now on.
    pub fn save_pin(&mut self) {
        let Some(form) = self.pin_form.clone() else {
            return;
        };
        if !Pin::is_code(&form.first) {
            self.error = Some(t("pin.not_four").to_string());
            return;
        }
        if form.again != form.first {
            self.error = Some(t("pin.differ").to_string());
            return;
        }
        self.give_pin(Pin::new(&form.first), "pin.saved");
    }

    /// The rider in asks for no code any more.
    pub fn remove_pin(&mut self) {
        self.give_pin(None, "pin.removed");
    }

    fn give_pin(&mut self, pin: Option<Pin>, said: &'static str) {
        let Some(user) = &self.user else {
            return;
        };
        let given = pin.is_some();
        if !self.riders.set_pin(&self.server, &user.username, pin) {
            return;
        }
        info!(given, "riders: a code");
        let _ = self.riders.save();
        self.pin_form = None;
        self.error = None;
        self.notice = Some(t(said).to_string());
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
        let pictures: Vec<bool> = self
            .riders
            .riders
            .iter()
            .map(|rider| rider.picture.is_some())
            .collect();
        format!(
            "{}|{pictures:?}|{:?}|{:?}|{}|{}|{}|{}",
            names.join(","),
            self.forgetting,
            self.unlocking.as_ref().map(|unlocking| unlocking.index),
            self.pin_misses,
            self.pin_waits(),
            self.own_pin(),
            self.pin_form.is_some(),
        )
    }
}

/// The language an account says its rider speaks, where it says one of
/// the game's (a server before it, or an account that never said, none).
fn spoken(user: &UserInfo) -> Option<Lang> {
    user.lang.as_deref().and_then(Lang::from_tag)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menus::{Reply, Who};
    use crate::update::Updater;

    #[test]
    fn the_game_speaks_the_language_an_account_says() {
        let mut lea = user("lea", "Léa");
        assert_eq!(spoken(&lea), None);
        for (code, lang) in [("fr", Lang::Fr), ("en", Lang::En), ("de", Lang::De)] {
            lea.lang = Some(code.to_string());
            assert_eq!(spoken(&lea), Some(lang));
        }
        lea.lang = Some("xx".to_string());
        assert_eq!(spoken(&lea), None);
    }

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
        m.start(&mut config, None, Who::Asked);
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
        m.start(&mut config, None, Who::Same);
        assert_ne!(m.screen, Screen::Riders);
        let mut m = Menus::default();
        m.start(&mut config, Some("http://localhost:7425"), Who::Asked);
        assert_ne!(m.screen, Screen::Riders);
        // Nobody remembered: nobody to choose.
        let mut m = Menus::default();
        m.start(&mut Config::first_start(), None, Who::Asked);
        assert_ne!(m.screen, Screen::Riders);
    }

    #[test]
    fn started_with_the_computer_who_rode_last_goes_on_but_for_a_code() {
        let mut config = Config {
            server: Some(SERVER.to_string()),
            username: Some("lea".to_string()),
            ..Config::default()
        };
        let mut m = Menus::default();
        m.start(&mut config, None, Who::SameUnlessCoded);
        assert_ne!(m.screen, Screen::Riders);
        assert!(m.busy(), "her server is asked whether her session is good");
        // One who asks for their code is asked who rides.
        assert!(Who::SameUnlessCoded.asks(true));
        assert!(!Who::Same.asks(true) && Who::Asked.asks(false));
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
        // Two ride here now: a code to ride as oneself is news.
        assert!(config.here.riders);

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
        assert!(m.riders.is_empty() && !config.here.riders);
        assert_eq!(config.username, None);
        assert_eq!(config.weight_kg, None);
        assert!(m.username.is_empty());
    }

    /// Léa, in, gives herself a code, then steps aside.
    fn lea_with_a_code() -> (Menus, Config) {
        let (mut m, mut config) = lea_rode();
        m.choose_rider(0, &mut config);
        answered(&mut m, &mut config, Reply::Me(Ok(user("lea", "Léa"))));
        m.open_profile();
        m.edit_pin(true);
        m.type_new_pin(false, "04 27x");
        assert_eq!(m.pin_form.as_ref().unwrap().first, "0427");
        m.type_new_pin(true, "0428");
        m.save_pin();
        assert_eq!(m.error.as_deref(), Some(t("pin.differ")));
        assert!(!m.own_pin());
        m.type_new_pin(true, "0427");
        m.save_pin();
        assert!(m.own_pin() && m.pin_form.is_none());
        assert_eq!(m.notice.as_deref(), Some(t("pin.saved")));
        m.step_aside(&mut config, &Recorder::default());
        (m, config)
    }

    #[test]
    fn a_rider_with_a_code_is_chosen_once_it_is_typed() {
        let (mut m, mut config) = lea_with_a_code();
        m.choose_rider(0, &mut config);
        // Nothing asked of her server before her code.
        assert!(!m.busy());
        assert_eq!(m.unlocking.as_ref().map(|u| u.index), Some(0));
        let shown = m.riders_say();
        m.type_pin("12", &mut config);
        assert_eq!(
            m.riders_say(),
            shown,
            "what is typed leaves the page as it is"
        );
        // Entered before its four figures: said, and no try counted.
        m.unlock(&mut config);
        assert_eq!(m.error.as_deref(), Some(t("pin.not_four")));
        assert_eq!(m.pin_misses, 0);
        m.type_pin("1234", &mut config);
        assert_eq!(m.error.as_deref(), Some(t("pin.wrong")));
        assert!(!m.busy() && m.unlocking.as_ref().unwrap().typed.is_empty());
        // Wrong again: the page is drawn again, the field emptied.
        m.type_pin("1235", &mut config);
        assert_ne!(m.riders_say(), shown);
        // The third: a wait, during which even hers is not tried.
        m.type_pin("1236", &mut config);
        assert!(m.pin_waits());
        assert_eq!(m.error.as_deref(), Some(t("pin.wait")));
        m.type_pin("0427", &mut config);
        assert!(!m.busy());
        // Left and chosen again: it still waits.
        m.cancel_pin();
        m.choose_rider(0, &mut config);
        assert_eq!(m.error.as_deref(), Some(t("pin.wait")));
        // The wait over, hers opens.
        m.pin_wait = None;
        m.type_pin("0427", &mut config);
        assert!(m.busy() && m.unlocking.is_none() && m.pin_misses == 0);
        answered(&mut m, &mut config, Reply::Me(Ok(user("lea", "Léa"))));
        assert_eq!(m.screen, Screen::Menu);
        // And she takes it away.
        m.remove_pin();
        assert!(!m.own_pin());
        m.step_aside(&mut config, &Recorder::default());
        m.choose_rider(0, &mut config);
        assert!(m.busy() && m.unlocking.is_none());
    }

    #[test]
    fn a_forgotten_code_asks_for_the_password_instead() {
        let (mut m, mut config) = lea_with_a_code();
        // A session an older game wrote for her: not used either.
        config.token = Some("written by 0.20".to_string());
        m.choose_rider(0, &mut config);
        m.forgot_pin(&mut config);
        assert!(m.busy() && m.unlocking.is_none());
        assert_eq!(config.token, None);
        assert_eq!(m.username, "lea");
        assert!(m.password.is_empty());
    }

    #[test]
    fn a_riders_picture_is_kept_for_their_card() {
        let (mut m, mut config) = lea_rode();
        m.choose_rider(0, &mut config);
        answered(&mut m, &mut config, Reply::Me(Ok(user("lea", "Léa"))));
        let before = m.riders_say();
        let picture = |m: &Menus| m.riders.riders[0].picture.as_deref().cloned();
        answered(
            &mut m,
            &mut config,
            Reply::Avatar("lea".into(), Ok(Some(vec![1, 2]))),
        );
        assert_eq!(picture(&m), Some(vec![1, 2]));
        assert_ne!(m.riders_say(), before);
        // Someone else's is not hers.
        answered(
            &mut m,
            &mut config,
            Reply::Avatar("max".into(), Ok(Some(vec![3]))),
        );
        assert_eq!(picture(&m), Some(vec![1, 2]));
        // Her server could not be asked: what was kept stays.
        answered(
            &mut m,
            &mut config,
            Reply::Avatar(
                "lea".into(),
                Err(crate::api::ApiError::Network("down".into())),
            ),
        );
        assert_eq!(picture(&m), Some(vec![1, 2]));
        // Taken away on her profile: gone from her card.
        answered(&mut m, &mut config, Reply::Avatar("lea".into(), Ok(None)));
        assert_eq!(picture(&m), None);
    }
}
