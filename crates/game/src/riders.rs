//! The riders this computer remembers, for one computer several ride on
//! (`riders.json`, beside `config.json`): each with their server, their
//! name, when they last rode here, and what of the settings is their own
//! ([`RiderSettings`]). Who rides is asked at a start among them
//! (`Screen::Riders`); "Changer d'utilisateur" goes back there, and keeps
//! the session of who stepped aside, as the vault's key: back to them,
//! nothing is asked again.
//!
//! The trainer, the picture, the sound, the language and the devices are
//! the computer's: the trainer for the rule of the hardware, the rest
//! because they are what the computer is. What is a rider's own stays at
//! the top of `config.json` for whoever rides now (an older game reads it
//! as it always did) and goes into this file when someone else rides;
//! older games never touch this file. What a newer game wrote here, and
//! this one does not know, is kept as it was.
//!
//! No secret here: sessions and keys stay with the other secrets
//! (`secrets.rs`), under the same server and name; forgetting a rider
//! takes them away too (`Menus::forget_rider`).

use std::path::PathBuf;

use anyhow::{Context, Result};
use directories::ProjectDirs;
use rustine_net::appearance::Appearance;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::api::normalize_server;
use crate::config::{Company, Config};

/// What of the settings is a rider's own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RiderSettings {
    #[serde(default)]
    pub welcome: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<Appearance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_kg: Option<f32>,
    #[serde(default)]
    pub zones: crate::zones::Zones,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub training: Option<rustine_net::training::Training>,
    #[serde(default)]
    pub achievements_seen: i64,
    #[serde(default)]
    pub company: Company,
    #[serde(default)]
    pub hud: crate::hud_layout::Layout,
    #[serde(default)]
    pub seen_news: Vec<String>,
    /// What a newer game keeps of a rider's own, and this one does not
    /// know.
    #[serde(flatten)]
    rest: Map<String, Value>,
}

impl RiderSettings {
    /// What of `config` is its rider's.
    pub fn of(config: &Config) -> Self {
        Self {
            welcome: config.welcome,
            appearance: config.appearance,
            weight_kg: config.weight_kg,
            zones: config.zones,
            training: config.training.clone(),
            achievements_seen: config.achievements_seen,
            company: config.company.clone(),
            hud: config.hud.clone(),
            seen_news: config.seen_news.clone(),
            rest: Map::new(),
        }
    }

    /// Puts them in `config`, for their rider to ride with.
    pub fn put(&self, config: &mut Config) {
        config.welcome = self.welcome;
        config.appearance = self.appearance;
        config.weight_kg = self.weight_kg;
        config.zones = self.zones;
        config.training = self.training.clone();
        config.achievements_seen = self.achievements_seen;
        config.company = self.company.clone();
        config.hud = self.hud.clone().settled();
        config.seen_news = self.seen_news.clone();
    }

    /// A rider new to this computer: as at a first start, the way round
    /// what matters offered, and nothing new to them.
    pub fn newcomer() -> Self {
        Self::of(&Config::first_start())
    }
}

/// A rider this computer remembers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rider {
    /// Their server, as `normalize_server` writes it.
    pub server: String,
    pub username: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub display_name: String,
    /// The server's short name, as in `lea@rustine`, when it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    /// When they last went on as themselves here, in seconds since 1970.
    #[serde(default)]
    pub last: i64,
    #[serde(default)]
    pub settings: RiderSettings,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

impl Rider {
    /// What they are called: their name, else their user name.
    pub fn name(&self) -> &str {
        if self.display_name.trim().is_empty() {
            &self.username
        } else {
            &self.display_name
        }
    }

    /// Where they ride: `lea@rustine`, else their server's address
    /// without its scheme.
    pub fn place(&self) -> String {
        match &self.handle {
            Some(handle) => format!("{}@{handle}", self.username),
            None => self
                .server
                .split_once("://")
                .map_or(self.server.as_str(), |(_, host)| host)
                .to_string(),
        }
    }

    /// Whether they are `username` on `server`.
    pub fn is(&self, server: &str, username: &str) -> bool {
        self.server == normalize_server(server) && self.username == username.trim().to_lowercase()
    }
}

/// The riders this computer remembers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Riders {
    /// The one who rode last first.
    #[serde(default)]
    pub riders: Vec<Rider>,
    #[serde(flatten)]
    rest: Map<String, Value>,
    /// Whose own settings the top of `config.json` holds now (their server,
    /// their name): nobody's at a first start, or once a new rider is
    /// added, until they are in. Never in the file: `config.json` says it.
    #[serde(skip)]
    owner: Option<(String, String)>,
}

fn path() -> Option<PathBuf> {
    // Tests never touch the computer's own riders.
    if cfg!(test) {
        return None;
    }
    ProjectDirs::from("", "", "Rustine").map(|dirs| dirs.config_dir().join("riders.json"))
}

/// Who `config` says rides: their server and their name.
fn owner_of(config: &Config) -> Option<(String, String)> {
    let server = config.server.as_deref()?;
    let username = config.username.as_deref()?.trim().to_lowercase();
    (!server.trim().is_empty() && !username.is_empty())
        .then(|| (normalize_server(server), username))
}

/// Now, in seconds since 1970.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

impl Riders {
    /// The riders this computer remembers; at the first start of a game
    /// that has them, the one `config.json` says rides.
    pub fn load(config: &Config) -> Self {
        let text = path().and_then(|path| std::fs::read_to_string(path).ok());
        let (riders, changed) = Self::read(text.as_deref(), config);
        if changed {
            let _ = riders.save();
        }
        riders
    }

    /// Reads the file (none: there is none yet), with `config` as it
    /// is; and whether there is something new to write. A file that
    /// cannot be read is no rider: they are added again as they ride.
    pub fn read(text: Option<&str>, config: &Config) -> (Self, bool) {
        let mut riders = text
            .and_then(|text| serde_json::from_str::<Self>(text).ok())
            .unwrap_or_default();
        riders.owner = owner_of(config);
        let mut changed = false;
        // Who rode before there were several: they are the first.
        if let Some((server, username)) = &riders.owner
            && riders.find(server, username).is_none()
        {
            riders.riders.push(Rider {
                server: server.clone(),
                username: username.clone(),
                display_name: String::new(),
                handle: config.handle.clone(),
                last: 0,
                settings: RiderSettings::of(config),
                rest: Map::new(),
            });
            changed = true;
        }
        (riders, changed)
    }

    pub fn save(&self) -> Result<()> {
        let path = path().context("no configuration directory")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("cannot write {}", path.display()))
    }

    fn find(&self, server: &str, username: &str) -> Option<usize> {
        self.riders
            .iter()
            .position(|rider| rider.is(server, username))
    }

    /// Whether nobody is remembered.
    pub fn is_empty(&self) -> bool {
        self.riders.is_empty()
    }

    /// What `config` holds of its rider's own goes with them.
    pub fn keep(&mut self, config: &Config) {
        let Some((server, username)) = self.owner.clone() else {
            return;
        };
        if let Some(k) = self.find(&server, &username) {
            let rest = std::mem::take(&mut self.riders[k].settings.rest);
            self.riders[k].settings = RiderSettings {
                rest,
                ..RiderSettings::of(config)
            };
        }
    }

    /// `username` on `server` is in (`display_name`, the server's
    /// `handle`): `config` gets their own settings if it held someone
    /// else's, and they are the one who rode last. A rider new here
    /// keeps what `config` holds if it is nobody's (a first start, a
    /// rider added), else gets a newcomer's.
    pub fn ride(
        &mut self,
        config: &mut Config,
        server: &str,
        username: &str,
        display_name: &str,
        now: i64,
    ) {
        let them = (normalize_server(server), username.trim().to_lowercase());
        if self.owner.as_ref() != Some(&them) {
            self.keep(config);
            match self.find(&them.0, &them.1) {
                Some(k) => self.riders[k].settings.put(config),
                None if self.owner.is_some() => RiderSettings::newcomer().put(config),
                None => {}
            }
            self.owner = Some(them.clone());
        }
        let k = match self.find(&them.0, &them.1) {
            Some(k) => k,
            None => {
                self.riders.push(Rider {
                    server: them.0.clone(),
                    username: them.1.clone(),
                    display_name: String::new(),
                    handle: None,
                    last: 0,
                    settings: RiderSettings::default(),
                    rest: Map::new(),
                });
                self.riders.len() - 1
            }
        };
        let rider = &mut self.riders[k];
        rider.display_name = display_name.to_string();
        if config.handle.is_some() {
            rider.handle = config.handle.clone();
        }
        rider.last = now;
        // The one who rode last first.
        let rider = self.riders.remove(k);
        self.riders.insert(0, rider);
        self.keep(config);
    }

    /// Someone else is to ride, the rider at `index`: what `config` holds
    /// goes with its rider, and `config` gets theirs, their server and
    /// name, and no session yet (it is looked for in the secrets as the
    /// server is reached).
    pub fn choose(&mut self, index: usize, config: &mut Config) -> Option<Rider> {
        let rider = self.riders.get(index)?.clone();
        if self.owner.as_ref() != Some(&(rider.server.clone(), rider.username.clone())) {
            self.keep(config);
            rider.settings.put(config);
            self.owner = Some((rider.server.clone(), rider.username.clone()));
        }
        if config.server.as_deref().map(normalize_server).as_deref() != Some(rider.server.as_str())
        {
            config.server = Some(rider.server.clone());
            config.handle = rider.handle.clone();
        }
        config.username = Some(rider.username.clone());
        config.token = None;
        Some(rider)
    }

    /// A rider new to this computer is to sign in: what `config` holds
    /// goes with its rider, and `config` gets a newcomer's settings, which
    /// are nobody's until they are in.
    pub fn add(&mut self, config: &mut Config) {
        self.keep(config);
        RiderSettings::newcomer().put(config);
        self.owner = None;
        config.username = None;
        config.token = None;
    }

    /// Forgets the rider at `index`: what this computer kept of them
    /// goes, and if `config` held their own settings, it holds a
    /// newcomer's, nobody's. Their secrets are the caller's to take away.
    pub fn forget(&mut self, index: usize, config: &mut Config) -> Option<Rider> {
        if index >= self.riders.len() {
            return None;
        }
        let rider = self.riders.remove(index);
        if self.owner.as_ref() == Some(&(rider.server.clone(), rider.username.clone())) {
            RiderSettings::newcomer().put(config);
            self.owner = None;
            config.username = None;
            config.token = None;
        }
        Some(rider)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: &str = "https://riders.example.org";

    fn config_of(username: &str, weight: f32) -> Config {
        Config {
            server: Some(SERVER.to_string()),
            username: Some(username.to_string()),
            weight_kg: Some(weight),
            achievements_seen: 7,
            ..Config::default()
        }
    }

    #[test]
    fn who_rode_before_there_were_several_is_remembered_first() {
        let config = config_of("lea", 58.0);
        let (riders, changed) = Riders::read(None, &config);
        assert!(changed);
        assert_eq!(riders.riders.len(), 1);
        let lea = &riders.riders[0];
        assert!(lea.is("riders.example.org/", "Lea"));
        assert_eq!(lea.settings.weight_kg, Some(58.0));
        assert_eq!(lea.settings.achievements_seen, 7);
        // Read again, nothing new.
        let text = serde_json::to_string(&riders).unwrap();
        let (again, changed) = Riders::read(Some(&text), &config);
        assert!(!changed);
        assert_eq!(again.riders, riders.riders);
        // A computer nobody signed in on remembers nobody.
        let (nobody, changed) = Riders::read(None, &Config::first_start());
        assert!(nobody.is_empty() && !changed);
    }

    #[test]
    fn each_rider_rides_with_their_own_settings_and_the_computers() {
        let mut config = config_of("lea", 58.0);
        config.low_graphics = true;
        config.trainer.resistance = false;
        let (mut riders, _) = Riders::read(None, &config);
        riders.ride(&mut config, SERVER, "lea", "Léa", 100);
        // Someone new is added: a newcomer's settings, and the wizard.
        riders.add(&mut config);
        assert_eq!(config.weight_kg, None);
        assert!(config.welcome);
        assert_eq!(config.username, None);
        riders.ride(&mut config, SERVER, "max", "Max", 200);
        config.weight_kg = Some(80.0);
        config.welcome = false;
        assert_eq!(riders.riders[0].name(), "Max");
        assert_eq!(riders.riders[1].name(), "Léa");
        // Back to Léa: hers, and what is the computer's stays.
        let lea = riders.choose(1, &mut config).unwrap();
        assert_eq!(lea.username, "lea");
        assert_eq!(config.weight_kg, Some(58.0));
        assert_eq!(config.achievements_seen, 7);
        assert!(!config.welcome);
        assert!(config.low_graphics && !config.trainer.resistance);
        assert_eq!(config.username.as_deref(), Some("lea"));
        assert_eq!(config.token, None);
        riders.ride(&mut config, SERVER, "lea", "Léa", 300);
        assert_eq!(riders.riders[0].name(), "Léa");
        // And to Max: what he had changed.
        riders.choose(1, &mut config).unwrap();
        assert_eq!(config.weight_kg, Some(80.0));
        assert!(!config.welcome);
    }

    #[test]
    fn signing_in_as_someone_remembered_brings_their_settings() {
        let mut config = config_of("lea", 58.0);
        let (mut riders, _) = Riders::read(None, &config);
        riders.ride(&mut config, SERVER, "lea", "Léa", 100);
        // "Add a rider", and Léa signs in all the same.
        riders.add(&mut config);
        riders.ride(&mut config, SERVER, "lea", "Léa", 200);
        assert_eq!(config.weight_kg, Some(58.0));
        assert_eq!(riders.riders.len(), 1);
        // A first start: what the player set before signing in is theirs.
        let mut first = Config::first_start();
        first.weight_kg = Some(70.0);
        first.server = Some(SERVER.to_string());
        let (mut riders, _) = Riders::read(None, &first);
        riders.ride(&mut first, SERVER, "zoe", "Zoé", 100);
        assert_eq!(first.weight_kg, Some(70.0));
        assert_eq!(riders.riders[0].settings.weight_kg, Some(70.0));
    }

    #[test]
    fn a_rider_forgotten_leaves_nothing_of_theirs() {
        let mut config = config_of("lea", 58.0);
        let (mut riders, _) = Riders::read(None, &config);
        riders.ride(&mut config, SERVER, "lea", "Léa", 100);
        let forgotten = riders.forget(0, &mut config).unwrap();
        assert_eq!(forgotten.username, "lea");
        assert!(riders.is_empty());
        assert_eq!(config.weight_kg, None);
        assert_eq!(config.username, None);
        assert!(riders.forget(0, &mut config).is_none());
    }

    #[test]
    fn what_a_newer_game_wrote_is_kept() {
        let config = Config::default();
        let text = r#"{"riders":[{"server":"https://riders.example.org","username":"lea","last":5,"pronouns":"elle","settings":{"weight_kg":58.0,"theme":"dark"}}],"order":"by-name"}"#;
        let (riders, _) = Riders::read(Some(text), &config);
        let written = serde_json::to_string(&riders).unwrap();
        for kept in [
            r#""pronouns":"elle""#,
            r#""theme":"dark""#,
            r#""order":"by-name""#,
        ] {
            assert!(written.contains(kept), "{kept} in {written}");
        }
        assert_eq!(riders.riders[0].place(), "riders.example.org");
    }
}
