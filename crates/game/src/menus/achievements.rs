//! What the rider achieves (`Screen::Achievements`, from the profile, on a
//! server that says `achievements`; `rustine_net::achievements`): those
//! reached and how far up, the others and how far along, the three they
//! put on their card, and who sees the rest. Asked for once a session and
//! again when a ride reached the server; what came since the player last
//! looked carries a red dot (`Config::achievements_seen`), on the way to
//! the page and on each badge in it, whose names it says first
//! (`Page::new_ones`). Another rider's, on their card.

use rustine_net::achievements::{Audience, Choice, Got, Key, Mine, SHOWCASE, Shown};

use super::{Menus, Reply, Screen};
use crate::api::{ApiError, Client};
use crate::config::Config;
use crate::i18n::{t, whole};
use crate::{tr, trn};

/// What the page holds.
#[derive(Debug, Default)]
pub struct Page {
    /// What the server said, last.
    pub mine: Option<Mine>,
    pub failed: bool,
    /// Asked for this session, since the last ride kept.
    pub(super) asked: bool,
    /// Another rider's, as they let them be seen: by user name.
    pub of: Option<(String, Shown)>,
    /// While the page is up, when the player had last looked before it
    /// opened: what came since is new on it.
    pub(super) seen_before: Option<i64>,
}

impl Page {
    /// Whether `key` was reached, or went up a tier, since the player
    /// last looked before the page opened.
    pub fn is_new(&self, key: Key) -> bool {
        let Some(before) = self.seen_before else {
            return false;
        };
        self.mine
            .as_ref()
            .is_some_and(|mine| mine.got.iter().any(|g| g.key == key && g.at > before))
    }

    /// Those new on the page, each once, at their highest tier, the latest
    /// first.
    pub fn new_ones(&self) -> Vec<(Key, u8)> {
        let (Some(before), Some(mine)) = (self.seen_before, &self.mine) else {
            return Vec::new();
        };
        let mut new: Vec<&Got> = mine
            .got
            .iter()
            .filter(|g| g.at > before && g.key != Key::Unknown)
            .collect();
        new.sort_by_key(|g| std::cmp::Reverse((g.at, g.tier)));
        let mut ones: Vec<(Key, u8)> = Vec::new();
        for g in new {
            match ones.iter_mut().find(|(key, _)| *key == g.key) {
                Some(one) => one.1 = one.1.max(g.tier),
                None => ones.push((g.key, g.tier)),
            }
        }
        ones
    }
}

impl Menus {
    /// Whether the server works out what riders achieve.
    pub fn takes_achievements(&self) -> bool {
        self.user.is_some() && self.server_info.as_ref().is_some_and(|i| i.achievements)
    }

    /// Every frame: asked for once a session, and again once a ride was
    /// kept.
    pub fn want_achievements(&mut self, token: Option<&str>) {
        let Some(token) = token.filter(|_| self.takes_achievements()) else {
            return;
        };
        if !self.achievements.asked {
            self.achievements.asked = true;
            self.fetch_achievements(token.to_string());
        }
    }

    pub fn fetch_achievements(&mut self, token: String) {
        let server = self.server.clone();
        self.run_quietly(move || Reply::Achievements(Client::new(&server).achievements(&token)));
    }

    pub fn open_achievements(&mut self, token: Option<String>) {
        self.error = None;
        self.notice = None;
        self.screen = Screen::Achievements;
        if let Some(token) = token {
            self.fetch_achievements(token);
        }
    }

    /// What the server said of the rider's.
    pub(super) fn achievements_came(&mut self, answer: Result<Mine, ApiError>) {
        match answer {
            Ok(mine) => {
                self.achievements.mine = Some(mine);
                self.achievements.failed = false;
                // Asked for once the ride just over reached the server:
                // what it achieved is known.
                if let Some(recap) = self.recap.as_mut().filter(|recap| recap.sent) {
                    recap.heard = true;
                }
            }
            Err(e) => {
                tracing::warn!("achievements: {}", e.message());
                self.achievements.failed = self.achievements.mine.is_none();
            }
        }
    }

    /// Whether something was reached since the player last looked.
    pub fn new_achievements(&self, config: &Config) -> bool {
        self.achievements
            .mine
            .as_ref()
            .is_some_and(|mine| mine.got.iter().any(|g| g.at > config.achievements_seen))
    }

    /// What the page shows is seen, every frame it is up: whether that
    /// changed the configuration. What it shows new stays new while it is
    /// up.
    pub fn achievements_seen(&mut self, config: &mut Config) -> bool {
        if self.screen != Screen::Achievements {
            self.achievements.seen_before = None;
            return false;
        }
        self.achievements
            .seen_before
            .get_or_insert(config.achievements_seen);
        let latest = self
            .achievements
            .mine
            .as_ref()
            .and_then(|mine| mine.got.iter().map(|g| g.at).max())
            .unwrap_or(0);
        if latest > config.achievements_seen {
            config.achievements_seen = latest;
            true
        } else {
            false
        }
    }

    /// One on the card, or off it: no more than [`SHOWCASE`].
    pub fn toggle_showcase(&mut self, key: Key, token: Option<String>) {
        let Some(mine) = &self.achievements.mine else {
            return;
        };
        let mut showcase = mine.showcase.clone();
        if let Some(at) = showcase.iter().position(|k| *k == key) {
            showcase.remove(at);
        } else if showcase.len() < SHOWCASE && mine.got.iter().any(|g| g.key == key) {
            showcase.push(key);
        } else {
            return;
        }
        let audience = mine.audience;
        self.choose_achievements(Choice { showcase, audience }, token);
    }

    /// Who sees them, but for those on the card.
    pub fn set_audience(&mut self, audience: Audience, token: Option<String>) {
        let Some(mine) = &self.achievements.mine else {
            return;
        };
        let showcase = mine.showcase.clone();
        self.choose_achievements(Choice { showcase, audience }, token);
    }

    /// The page shows the choice at once; what the server keeps follows.
    fn choose_achievements(&mut self, choice: Choice, token: Option<String>) {
        let Some(token) = token else { return };
        if let Some(mine) = &mut self.achievements.mine {
            mine.showcase = choice.showcase.clone();
            mine.audience = choice.audience;
        }
        let server = self.server.clone();
        self.run_quietly(move || {
            Reply::Achievements(Client::new(&server).choose_achievements(&token, &choice))
        });
    }

    /// Another rider's, for their card.
    pub fn fetch_rider_achievements(&mut self, username: String, token: Option<String>) {
        let Some(token) = token.filter(|_| self.takes_achievements()) else {
            return;
        };
        self.achievements.of = None;
        let server = self.server.clone();
        self.run_quietly(move || {
            let answer = Client::new(&server).rider_achievements(&token, &username);
            Reply::RiderAchievements(username, answer)
        });
    }

    pub(super) fn rider_achievements_came(
        &mut self,
        username: String,
        answer: Result<Shown, ApiError>,
    ) {
        match answer {
            Ok(shown) => self.achievements.of = Some((username, shown)),
            Err(e) => tracing::warn!("achievements of {username}: {}", e.message()),
        }
    }
}

/// What the tiers of the peak of power are called, a machine that draws
/// as much each (the owner's wish, his page « Idées »).
const PEAK_NAMES: [&str; 8] = [
    "achievements.peak_1",
    "achievements.peak_2",
    "achievements.peak_3",
    "achievements.peak_4",
    "achievements.peak_5",
    "achievements.peak_6",
    "achievements.peak_7",
    "achievements.peak_8",
];

/// What one is called at its tier `tier` (0 before the first): the same
/// at every tier, but the peak of power's.
pub fn name(key: Key, tier: u8) -> &'static str {
    if key == Key::Peak
        && let Some(name) = usize::from(tier)
            .checked_sub(1)
            .and_then(|k| PEAK_NAMES.get(k))
    {
        return t(name);
    }
    t(match key {
        Key::FirstRide => "achievements.first_ride",
        Key::Kilometres => "achievements.kilometres",
        Key::Century => "achievements.century",
        Key::VerticalKm => "achievements.vertical_km",
        Key::Everest => "achievements.everest",
        Key::EverestMonth => "achievements.everest_month",
        Key::Everesting => "achievements.everesting",
        Key::Lurenberg => "achievements.lurenberg",
        Key::TrackLaps => "achievements.track_laps",
        Key::Explorer => "achievements.explorer",
        Key::Pioneer => "achievements.pioneer",
        Key::Builder => "achievements.builder",
        Key::Regular => "achievements.regular",
        Key::Test => "achievements.test",
        Key::RedZone => "achievements.red_zone",
        Key::Rise => "achievements.rise",
        Key::Peak => "achievements.peak",
        Key::TwentyMinutes => "achievements.twenty_minutes",
        Key::HourPower => "achievements.hour_power",
        Key::Energy => "achievements.energy",
        Key::Sessions => "achievements.sessions",
        Key::OnTarget => "achievements.on_target",
        Key::HardMinutes => "achievements.hard_minutes",
        Key::PlanDone => "achievements.plan_done",
        Key::Supporter => "achievements.supporter",
        Key::Popular => "achievements.popular",
        Key::First => "achievements.first",
        Key::Climber => "achievements.climber",
        Key::Listenbourg => "achievements.listenbourg",
        Key::Rainbow => "achievements.rainbow",
        Key::ShootingStar => "achievements.shooting_star",
        Key::Storm => "achievements.storm",
        Key::Snowfall => "achievements.snowfall",
        Key::NightRide => "achievements.night_ride",
        Key::Unknown => "achievements.secret",
    })
}

/// What its tier `tier` (1 the first) takes, in words.
pub fn takes(key: Key, tier: u8) -> String {
    let at = key
        .def()
        .and_then(|def| def.tiers.get(usize::from(tier.max(1)) - 1).copied())
        .unwrap_or(0.0);
    let n = whole(at);
    let everest = rustine_net::achievements::EVEREST_M;
    let times = (at / everest).round() as u64;
    match key {
        Key::FirstRide => t("achievements.first_ride_takes").to_string(),
        Key::Kilometres => tr!("achievements.kilometres_takes", km = n),
        Key::Century => trn!("achievements.century_takes", at as u64),
        Key::VerticalKm => tr!("achievements.vertical_km_takes", m = n),
        Key::Everest => trn!("achievements.everest_takes", times, m = n),
        Key::EverestMonth => tr!("achievements.everest_month_takes", m = n),
        Key::Everesting => tr!("achievements.everesting_takes", m = whole(everest)),
        Key::Lurenberg => trn!("achievements.lurenberg_takes", at as u64),
        Key::TrackLaps => tr!("achievements.track_laps_takes", n = n),
        Key::Explorer if tier >= 2 => t("achievements.explorer_all").to_string(),
        Key::Explorer => t("achievements.explorer_takes").to_string(),
        Key::Pioneer => t("achievements.pioneer_takes").to_string(),
        Key::Builder => trn!("achievements.builder_takes", at as u64),
        Key::Regular => tr!("achievements.regular_takes", n = n),
        Key::Test => trn!("achievements.test_takes", at as u64),
        Key::RedZone => trn!("achievements.red_zone_takes", at as u64),
        Key::Rise => trn!("achievements.rise_takes", at as u64),
        Key::Peak => tr!("achievements.peak_takes", n = n),
        Key::TwentyMinutes => tr!("achievements.twenty_minutes_takes", n = n),
        Key::HourPower => tr!("achievements.hour_power_takes", n = n),
        Key::Energy => tr!("achievements.energy_takes", n = n),
        Key::Sessions => trn!("achievements.sessions_takes", at as u64),
        Key::OnTarget => trn!("achievements.on_target_takes", at as u64),
        Key::HardMinutes => tr!("achievements.hard_minutes_takes", n = n),
        Key::PlanDone => trn!("achievements.plan_done_takes", at as u64),
        Key::Supporter => tr!("achievements.supporter_takes", n = n),
        Key::Popular => tr!("achievements.popular_takes", n = n),
        Key::First => trn!("achievements.first_takes", at as u64),
        Key::Climber => trn!("achievements.climber_takes", at as u64),
        Key::Listenbourg if at >= 5.0 => t("achievements.listenbourg_all").to_string(),
        Key::Listenbourg => trn!("achievements.listenbourg_takes", at as u64),
        Key::Rainbow => trn!("achievements.rainbow_takes", at as u64),
        Key::ShootingStar => trn!("achievements.shooting_star_takes", at as u64),
        Key::Storm => trn!("achievements.storm_takes", at as u64),
        Key::Snowfall => trn!("achievements.snowfall_takes", at as u64),
        Key::NightRide => trn!("achievements.night_ride_takes", at as u64),
        Key::Unknown => t("achievements.secret_takes").to_string(),
    }
}

/// How far along the next tier one is, when it is counted (kilometres,
/// metres, weeks, bravos, the best watts, kilowatt-hours; the times one
/// done again was, once its first star is had): `now / of`.
pub fn progress(key: Key, value: f64, next_tier: u8) -> Option<String> {
    let def = key.def()?;
    let counted = matches!(
        key,
        Key::Kilometres
            | Key::VerticalKm
            | Key::TrackLaps
            | Key::Everest
            | Key::EverestMonth
            | Key::Regular
            | Key::Supporter
            | Key::Popular
            | Key::HardMinutes
            | Key::Listenbourg
            | Key::Peak
            | Key::TwentyMinutes
            | Key::HourPower
            | Key::Energy
    ) || ((def.stars || key == Key::Sessions) && next_tier > 1);
    let of = def.tiers.get(usize::from(next_tier.max(1)) - 1).copied()?;
    counted.then(|| {
        tr!(
            "achievements.progress",
            now = whole(value.min(of).floor()),
            of = whole(of)
        )
    })
}

/// Where one stands, under its name: its stars, or its tier, where it
/// has more than one.
pub fn standing(key: Key, tier: u8) -> Option<String> {
    let def = key.def()?;
    if def.stars {
        Some(trn!("achievements.stars", tier, of = def.tiers.len()))
    } else {
        (def.tiers.len() > 1).then(|| tr!("achievements.tier", n = tier, of = def.tiers.len()))
    }
}

/// One reached since the player last looked, by name: with its stars,
/// or its tier, where it has more than one.
pub fn named_new(key: Key, tier: u8) -> String {
    match key.def() {
        Some(def) if def.stars => trn!("achievements.new_stars", tier, name = name(key, tier)),
        Some(def) if def.tiers.len() > 1 => {
            tr!("achievements.new_tier", name = name(key, tier), n = tier)
        }
        _ => name(key, tier).to_string(),
    }
}

/// What a page shows of one: reached (how far up), or not yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown1 {
    pub key: Key,
    pub got: Option<Got>,
    /// Its tiers.
    pub tiers: u8,
    /// Kept secret, not reached yet.
    pub secret: bool,
}

/// Every one there is, in the catalogue's order, as the rider stands.
pub fn all(mine: &Mine) -> Vec<Shown1> {
    rustine_net::achievements::CATALOGUE
        .iter()
        .map(|def| {
            let got = mine.got.iter().find(|g| g.key == def.key).copied();
            Shown1 {
                key: def.key,
                got,
                tiers: def.tiers.len() as u8,
                secret: def.secret && got.is_none(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustine_net::achievements::Progress;

    #[test]
    fn what_each_takes_is_worded_and_counted() {
        // Tests read French.
        assert_eq!(takes(Key::Kilometres, 2), "1\u{a0}000 km en tout.");
        // One done again counts the times, once its first star is had.
        assert_eq!(takes(Key::Century, 1), "Une sortie de 100 km.");
        assert_eq!(takes(Key::Century, 3), "20 sorties de 100 km.");
        assert_eq!(progress(Key::Century, 0.0, 1), None);
        assert_eq!(progress(Key::Century, 7.0, 3).as_deref(), Some("7 / 20"));
        assert_eq!(
            takes(Key::Everest, 2),
            "3 fois la hauteur de l'Everest, 26\u{a0}547 m, en tout."
        );
        assert_eq!(
            standing(Key::Century, 2).as_deref(),
            Some("2 étoiles sur 3")
        );
        assert_eq!(
            standing(Key::Century, 1).as_deref(),
            Some("Une étoile sur 3")
        );
        assert_eq!(
            standing(Key::Kilometres, 2).as_deref(),
            Some("Palier 2 sur 5")
        );
        assert_eq!(standing(Key::Pioneer, 1), None);
        assert_eq!(named_new(Key::Storm, 2), "Sous l'orage (2 étoiles)");
        assert_eq!(named_new(Key::Kilometres, 3), "Kilomètres (palier 3)");
        assert_eq!(
            progress(Key::Kilometres, 6240.7, 4).as_deref(),
            Some("6\u{a0}240 / 10\u{a0}000")
        );
        assert_eq!(progress(Key::Pioneer, 0.0, 1), None, "reached or not");
        let mine = Mine {
            got: vec![Got {
                key: Key::Century,
                tier: 1,
                at: 10,
                gold: false,
            }],
            progress: vec![Progress {
                key: Key::Kilometres,
                value: 120.0,
            }],
            ..Mine::default()
        };
        let shown = all(&mine);
        assert_eq!(shown.len(), rustine_net::achievements::CATALOGUE.len());
        assert!(
            shown
                .iter()
                .any(|s| s.key == Key::Century && s.got.is_some())
        );
        assert!(shown.iter().any(|s| s.key == Key::Everesting && s.secret));
        // A souvenir: rides that saw it, counted once the first is had.
        assert_eq!(takes(Key::Rainbow, 1), "Une sortie sous un arc-en-ciel.");
        assert_eq!(takes(Key::Rainbow, 2), "5 sorties sous un arc-en-ciel.");
        assert_eq!(progress(Key::Rainbow, 0.0, 1), None);
        assert_eq!(progress(Key::Rainbow, 3.0, 2).as_deref(), Some("3 / 5"));
    }

    #[test]
    fn what_came_since_the_player_looked_is_new_once() {
        let mut menus = Menus::default();
        let mut config = Config::default();
        menus.screen = Screen::Achievements;
        menus.achievements.mine = Some(Mine {
            got: vec![Got {
                key: Key::FirstRide,
                tier: 1,
                at: 100,
                gold: false,
            }],
            ..Mine::default()
        });
        assert!(menus.new_achievements(&config));
        assert!(menus.achievements_seen(&mut config));
        assert!(!menus.new_achievements(&config));
        assert!(!menus.achievements_seen(&mut config), "nothing changed");
    }

    #[test]
    fn the_page_says_which_are_new_while_it_is_up() {
        let mut menus = Menus::default();
        let mut config = Config {
            achievements_seen: 100,
            ..Config::default()
        };
        let got = |key, tier, at| Got {
            key,
            tier,
            at,
            gold: false,
        };
        menus.achievements.mine = Some(Mine {
            got: vec![
                got(Key::FirstRide, 1, 50),
                got(Key::Kilometres, 1, 60),
                got(Key::Kilometres, 2, 150),
                got(Key::VerticalKm, 1, 120),
                got(Key::Kilometres, 3, 160),
            ],
            ..Mine::default()
        });
        // Not on the page: nothing is new on it.
        assert!(!menus.achievements_seen(&mut config));
        assert!(!menus.achievements.is_new(Key::Kilometres));
        menus.screen = Screen::Achievements;
        assert!(menus.achievements_seen(&mut config));
        assert_eq!(config.achievements_seen, 160);
        // Seen, and still new while the page is up: each once, at its
        // highest tier, the latest first.
        for _ in 0..2 {
            assert!(menus.achievements.is_new(Key::Kilometres));
            assert!(menus.achievements.is_new(Key::VerticalKm));
            assert!(!menus.achievements.is_new(Key::FirstRide));
            assert_eq!(
                menus.achievements.new_ones(),
                [(Key::Kilometres, 3), (Key::VerticalKm, 1)]
            );
            menus.achievements_seen(&mut config);
        }
        // Left, and opened again: none new.
        menus.screen = Screen::Menu;
        menus.achievements_seen(&mut config);
        menus.screen = Screen::Achievements;
        menus.achievements_seen(&mut config);
        assert!(menus.achievements.new_ones().is_empty());
    }
}
