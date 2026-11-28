//! The Training tab (`Screen::Training`): the catalogue's sessions by
//! family, the one picked with what it asks, the FTP it is ridden at,
//! where, and whether the trainer holds its power (ERG); the training
//! plans (`rustine_workout::plans`), the one the rider follows as the
//! server says (`rustine_net::training`; kept on the computer too,
//! `Config::training`), on which days, with a reminder by mail or not,
//! and what comes next; and once a session was ridden, what it came to
//! (`Screen::SessionDone`, from `session::Done`).

use std::path::PathBuf;

use rustine_net::training::{Enrol, Following};
use rustine_workout::catalogue::{self, CATALOGUE, Entry};
use rustine_workout::plans::{self, Item, Kind, Plan};

use super::{Menus, Reply, Screen};
use crate::api::{ApiError, Client};
use crate::config::Config;
use crate::i18n::t;
use crate::session::Done;
use crate::tr;
use crate::zones::Zones;

/// The days a plan is ridden on at first: Tuesday, Thursday, Saturday.
pub const FIRST_DAYS: u8 = 0b0010_1010;
/// The hour of a reminder at first, in the rider's time.
pub const FIRST_REMINDER_HOUR: u8 = 18;

/// The FTP a session is ridden at when none is known, watts.
pub const DEFAULT_FTP_W: u16 = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct Training {
    /// The session picked, by its key.
    pub picked: &'static str,
    /// The FTP it is ridden at, as chosen here: none, the rider's.
    pub ftp_w: Option<u16>,
    /// Where: none is the velodrome, else a route's file; or the road
    /// made for the session (`session_road.rs`), in the land chosen.
    pub road: Option<PathBuf>,
    pub session_road: Option<rustine_world::corridor::Landscape>,
    /// Ridden in ERG, as chosen here: none, wherever it is offered.
    pub erg: Option<bool>,
    /// What the last session came to, and whether its ride is kept.
    pub done: Option<Done>,
    pub kept: bool,
    /// The plan looked at, by its key: none, the session picked.
    pub plan: Option<&'static str>,
    /// The player's own sessions, and the one picked (instead of the
    /// catalogue's), by its file.
    pub own: Vec<crate::workouts::Own>,
    pub own_picked: Option<PathBuf>,
    /// Its days as chosen here (Monday the first bit), and the hour of
    /// its reminder (none: no mail).
    pub days: u8,
    pub reminder_hour: Option<u8>,
}

impl Default for Training {
    fn default() -> Self {
        Self {
            picked: "endurance_60",
            ftp_w: None,
            road: None,
            session_road: None,
            erg: None,
            done: None,
            kept: false,
            plan: None,
            own: Vec::new(),
            own_picked: None,
            days: FIRST_DAYS,
            reminder_hour: None,
        }
    }
}

impl Training {
    /// The session picked.
    pub fn entry(&self) -> &'static Entry {
        catalogue::find(self.picked).unwrap_or(&CATALOGUE[0])
    }

    /// The FTP it is ridden at: as chosen here, else the rider's, else
    /// [`DEFAULT_FTP_W`].
    pub fn ftp(&self, zones: Zones) -> u16 {
        let (low, high) = rustine_workout::FTP_RANGE;
        self.ftp_w
            .or(zones.ftp_w)
            .unwrap_or(DEFAULT_FTP_W)
            .clamp(low, high)
    }

    /// Whether it is ridden in ERG: where it is offered
    /// (`trainer::erg_offered`), unless the rider unticked it.
    pub fn erg(&self, offered: bool) -> bool {
        offered && self.erg.unwrap_or(true)
    }
}

/// What a session's stars say, in words.
pub fn verdict(stars: u8) -> &'static str {
    match stars {
        3.. => t("session_done.verdict_3"),
        2 => t("session_done.verdict_2"),
        1 => t("session_done.verdict_1"),
        _ => t("session_done.verdict_0"),
    }
}

/// The plan a rider follows, as known: the server's word, else what this
/// computer kept of it.
pub fn following(config: &Config) -> Option<&Following> {
    config
        .training
        .as_ref()?
        .plan
        .as_ref()
        .filter(|f| !f.over())
}

/// What comes next in a plan followed, and the day it is suggested
/// (days since 1970 in the rider's time).
pub fn next_of(following: &Following, now: i64) -> Option<(Item, i64)> {
    let plan = following.plan()?;
    let (_, item) = plan.next(following.done.len())?;
    Some((item, *following.schedule(now).first()?))
}

/// The days of the week, Monday first, short then whole.
const DAYS: [(&str, &str); 7] = [
    ("training.day_0", "training.weekday_0"),
    ("training.day_1", "training.weekday_1"),
    ("training.day_2", "training.weekday_2"),
    ("training.day_3", "training.weekday_3"),
    ("training.day_4", "training.weekday_4"),
    ("training.day_5", "training.weekday_5"),
    ("training.day_6", "training.weekday_6"),
];

/// A day of the week in short (0 Monday), as the plan's days are ticked.
pub fn day_short(day: u8) -> &'static str {
    t(DAYS[usize::from(day.min(6))].0)
}

/// What an item of a plan is, in words.
pub fn item_words(item: Item) -> String {
    match item {
        Item::Session(key) => crate::workouts::name(key).to_string(),
        Item::Test => t("training.plan_test").to_string(),
    }
}

/// When a day (since 1970, in the rider's time) is, from `today`: today,
/// tomorrow, else its day of the week and its date.
fn when_words(day: i64, today: i64, utc_offset_s: i32) -> String {
    match day - today {
        0 => t("training.today").to_string(),
        1 => t("training.tomorrow").to_string(),
        _ => tr!(
            "training.plan_on",
            weekday = t(DAYS[usize::from(plans::weekday(day))].1),
            date = super::rides::day_of(day * 86_400 - i64::from(utc_offset_s), Some(utc_offset_s))
        ),
    }
}

/// What comes next in a plan followed, in words, at `now`.
pub fn next_words(following: &Following, now: i64) -> Option<String> {
    let (item, day) = next_of(following, now)?;
    Some(tr!(
        "training.plan_next",
        what = item_words(item),
        when = when_words(day, following.day_of(now), following.utc_offset_s)
    ))
}

/// What the home page says of a plan followed at `now`: the session of
/// the day, or the next one and when; what it is, and whether it is
/// today's.
pub fn home_line(following: &Following, now: i64) -> Option<(String, Item, bool)> {
    let (item, day) = next_of(following, now)?;
    let today = following.day_of(now);
    let plan = crate::workouts::plan_name(&following.key);
    let line = if day <= today {
        tr!("home.plan_today", what = item_words(item), plan = plan)
    } else {
        tr!(
            "home.plan_next",
            what = item_words(item),
            when = when_words(day, today, following.utc_offset_s),
            plan = plan
        )
    };
    Some((line, item, day <= today))
}

/// A line for each week of `plan`: its name, what it holds (what was done
/// of it ticked, `done` items in all), and whether the next item is in it.
pub fn week_lines(plan: &Plan, done: usize) -> Vec<(String, String, bool)> {
    let next = plan.next(done).map(|(week, _)| week);
    let mut k = 0;
    plan.weeks
        .iter()
        .enumerate()
        .map(|(w, week)| {
            let n = w + 1;
            let name = match week.kind {
                Kind::Load => tr!("training.plan_week", n = n),
                Kind::Easy => tr!("training.plan_week_easy", n = n),
                Kind::Test => tr!("training.plan_week_test", n = n),
            };
            let items: Vec<String> = week
                .items
                .iter()
                .map(|item| {
                    let words = item_words(*item);
                    k += 1;
                    if k <= done {
                        format!("{words} ✓")
                    } else {
                        words
                    }
                })
                .collect();
            (name, items.join("  ·  "), next == Some(w))
        })
        .collect()
}

/// Léa following the threshold plan for a week and a half, five of it
/// done, at `now`, for a look at it (`--preview training-plan`).
pub fn preview(now: i64) -> rustine_net::training::Training {
    let day = 86_400;
    let done = (0..5)
        .map(|k| rustine_net::training::Done {
            at: now - (11 - 2 * k) * day,
            ride: (k > 0).then_some(k),
            score: (k > 0).then_some([0, 92, 88, 97, 81][k as usize]),
        })
        .collect();
    rustine_net::training::Training {
        plan: Some(Following {
            key: "threshold".to_string(),
            version: 1,
            started_at: now - 12 * day,
            days: FIRST_DAYS,
            done,
            reminder_hour: Some(FIRST_REMINDER_HOUR),
            utc_offset_s: crate::clock::local_offset_s(now),
        }),
        finished: Vec::new(),
    }
}

impl Menus {
    /// A session of the catalogue is picked.
    pub fn pick_session(&mut self, key: &str) {
        if let Some(entry) = catalogue::find(key) {
            self.training.picked = entry.key;
            self.training.plan = None;
            self.training.own_picked = None;
        }
    }

    /// The player's own sessions, as their folder holds them now.
    pub fn load_own(&mut self) {
        self.training.own = crate::workouts::own_dir()
            .map(|dir| crate::workouts::own_in(&dir))
            .unwrap_or_default();
    }

    /// One of the player's own sessions is picked.
    pub fn pick_own(&mut self, path: PathBuf) {
        if self.training.own.iter().any(|own| own.path == path) {
            self.training.own_picked = Some(path);
            self.training.plan = None;
        }
    }

    /// The player's own picked, if it is still there.
    pub fn own_picked(&self) -> Option<&crate::workouts::Own> {
        let path = self.training.own_picked.as_ref()?;
        self.training.own.iter().find(|own| &own.path == path)
    }

    /// A `.zwo` file of the player's is taken among their sessions: said,
    /// or why not.
    pub fn import_own(&mut self, from: &std::path::Path) {
        self.error = None;
        self.notice = None;
        let Some(dir) = crate::workouts::own_dir() else {
            return;
        };
        match crate::workouts::import_into(&dir, from) {
            Ok(said) => {
                self.notice = Some(said);
                self.load_own();
            }
            Err(why) => self.error = Some(crate::workouts::not_taken_words(why).to_string()),
        }
    }

    /// Whether the server keeps training plans.
    pub fn takes_training(&self) -> bool {
        self.user.is_some() && self.server_info.as_ref().is_some_and(|i| i.training)
    }

    /// Asks the server for the rider's plan.
    pub fn fetch_training(&mut self, token: String) {
        if !self.takes_training() {
            return;
        }
        let server = self.server.clone();
        self.run_quietly(move || Reply::Training(Client::new(&server).training(&token), false));
    }

    /// What the server said of the rider's plan: kept here too.
    pub(super) fn training_came(
        &mut self,
        answer: Result<rustine_net::training::Training, ApiError>,
        changed: bool,
        config: &mut Config,
    ) {
        match answer {
            Ok(training) => {
                if config.training.as_ref() != Some(&training) {
                    config.training = Some(training);
                    let _ = config.save();
                }
                if changed {
                    self.notice = Some(t("training.plan_saved").to_string());
                }
            }
            Err(e) if changed => self.error = Some(e.message()),
            Err(e) => tracing::warn!("training: {}", e.message()),
        }
    }

    /// A plan is looked at: its days and reminder as followed, else as
    /// chosen last.
    pub fn pick_plan(&mut self, key: &str, config: &Config) {
        let Some(plan) = plans::find(key) else {
            return;
        };
        self.training.plan = Some(plan.key);
        self.training.own_picked = None;
        if let Some(f) = following(config).filter(|f| f.key == plan.key) {
            self.training.days = f.days;
            self.training.reminder_hour = f.reminder_hour;
        }
    }

    /// A day of the week ticked or not (0 Monday).
    pub fn plan_day(&mut self, day: u8, on: bool) {
        let bit = 1 << day.min(6);
        if on {
            self.training.days |= bit;
        } else {
            self.training.days &= !bit;
        }
    }

    /// The reminder by mail, at its hour, or none.
    pub fn plan_reminder(&mut self, hour: Option<u8>) {
        self.training.reminder_hour = hour.map(|h| h.min(23));
    }

    /// The plan looked at is followed, from today, or its days and
    /// reminder kept.
    pub fn follow_plan(&mut self, token: Option<String>) {
        let (Some(key), Some(token)) = (self.training.plan, token) else {
            return;
        };
        if self.training.days == 0 {
            self.error = Some(t("training.plan_no_day").to_string());
            return;
        }
        let enrol = Enrol {
            key: key.to_string(),
            days: self.training.days,
            reminder_hour: self.training.reminder_hour,
            utc_offset_s: crate::clock::local_offset_s(crate::clock::now()),
        };
        let server = self.server.clone();
        self.run(move || Reply::Training(Client::new(&server).enrol(&token, &enrol), true));
    }

    /// The rider follows no plan any more.
    pub fn leave_plan(&mut self, token: Option<String>) {
        let Some(token) = token else {
            return;
        };
        let server = self.server.clone();
        self.run(move || Reply::Training(Client::new(&server).leave_plan(&token), true));
    }

    /// A session ridden came to `done`, its ride kept or not: its summary
    /// shows.
    pub fn session_done(&mut self, done: Done, kept: bool) {
        self.training.done = Some(done);
        self.training.kept = kept;
        // What the ride came to follows, where it was kept (`recap.rs`).
        self.recap = None;
        self.screen = Screen::SessionDone;
    }

    /// The ride of a session starts from the Training tab, on a route
    /// (it loads) or the velodrome: back there once it ends.
    pub fn ride_session(&mut self, route: bool) {
        self.ride_from = Screen::Training;
        self.screen = if route { Screen::Loading } else { Screen::Ride };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_ridden_at_the_ftp_chosen_or_known() {
        let mut training = Training::default();
        assert_eq!(training.entry().key, "endurance_60");
        assert_eq!(training.ftp(Zones::default()), DEFAULT_FTP_W);
        let zones = Zones {
            ftp_w: Some(262),
            max_heart_bpm: None,
        };
        assert_eq!(training.ftp(zones), 262);
        training.ftp_w = Some(30);
        assert_eq!(training.ftp(zones), 50, "at least the lowest");
        // ERG where the trainer holds a power, unless unticked.
        assert!(training.erg(true));
        assert!(!training.erg(false));
        training.erg = Some(false);
        assert!(!training.erg(true));
        let mut m = Menus::default();
        m.pick_session("tabata");
        m.pick_session("nothing_such");
        assert_eq!(m.training.picked, "tabata");
        m.ride_session(true);
        assert_eq!((m.screen, m.ride_from), (Screen::Loading, Screen::Training));
        assert_eq!(verdict(3), "Parfait, tout y est.");
    }
}
