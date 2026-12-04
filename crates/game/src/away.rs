//! What the game tells while it waits in the notification area
//! (`tray.rs`): what the player is told of on the Community tab (who asks
//! to follow them, who said yes, a bravo, a first place lost), one of
//! those followed who starts riding, a newer version, and to an
//! administrator, an account to approve and a report nobody has
//! answered. Each look of the game at the server (`menus/away.rs`) is
//! held against what it told or showed already, and what is new comes
//! out worded, a notification each ([`Note`]); the shell shows them
//! (`notify.rs`). A notification marks nothing as seen: the Community tab
//! does, and the mails go as they would.

use std::collections::{BTreeMap, BTreeSet};

use rustine_net::api::AdminWaiting;
use rustine_net::social::{Notices, RidingNow};
use rustine_net::version::Version;

use crate::i18n::t;
use crate::join::{Place, place_of};
use crate::menus::Screen;
use crate::menus::people::notice_what;
use crate::route::Found;
use crate::{tr, trn};

/// Where a click on a notification takes the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opens {
    /// To the front, on the page it was on.
    Front,
    /// The home page: who rides now, and the way to ride beside them.
    Home,
    /// The Community tab.
    Community,
}

/// A notification, worded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub title: String,
    pub body: String,
    pub opens: Opens,
}

/// As many things of a kind a look tells one by one: more, and one
/// notification counts them.
const ONE_BY_ONE: usize = 3;
/// A rider who rides again this soon after the player was told of them
/// is not told of again, seconds.
const RETOLD_AFTER_S: f64 = 3600.0;

/// What was told, or shown, already: for the whole run of the game.
#[derive(Debug, Default)]
pub struct Watch {
    /// The notices told, or on the Community tab when the game went away.
    notices: BTreeSet<i64>,
    /// Who rode at the last look since the game went away; none before
    /// the first, which tells nobody (they rode already).
    riding: Option<BTreeSet<String>>,
    /// When each rider was last told of, seconds of the game's clock.
    told_riding: BTreeMap<String, f64>,
    /// The newer version told of.
    update: Option<Version>,
    /// The newest account to approve, and report, told of.
    account: Option<i64>,
    report: Option<i64>,
}

impl Watch {
    /// The game goes away: what the Community tab had, and the newer
    /// version the menus offered (`update`), are not told again; who
    /// rides is seen afresh.
    pub fn going(&mut self, notices: Option<&Notices>, update: Option<Version>) {
        if let Some(notices) = notices {
            self.notices.extend(notices.notices.iter().map(|n| n.id));
        }
        self.update = self.update.max(update);
        self.riding = None;
    }

    /// What the player is told of that they have not seen, and were not
    /// told of: one by one, or counted.
    pub fn notices(&mut self, notices: &Notices) -> Vec<Note> {
        let new: Vec<_> = notices
            .notices
            .iter()
            .filter(|n| !n.seen && !self.notices.contains(&n.id))
            .collect();
        self.notices.extend(new.iter().map(|n| n.id));
        let note = |body: String| Note {
            title: t("away.community").to_string(),
            body,
            opens: Opens::Community,
        };
        if new.len() > ONE_BY_ONE {
            return vec![note(trn!("away.notices", new.len()))];
        }
        // The oldest first, as they happened.
        new.into_iter()
            .rev()
            .map(|n| note(notice_what(n)))
            .collect()
    }

    /// Those followed who started riding since the last look (`now`: the
    /// game's clock, seconds), where they ride as this computer knows it.
    pub fn riding(&mut self, riding: &[RidingNow], found: &[Found], now: f64) -> Vec<Note> {
        let names: BTreeSet<String> = riding.iter().map(|r| r.rider.username.clone()).collect();
        let Some(before) = self.riding.replace(names) else {
            return Vec::new();
        };
        let new: Vec<&RidingNow> = riding
            .iter()
            .filter(|r| !before.contains(&r.rider.username))
            .filter(|r| {
                self.told_riding
                    .get(&r.rider.username)
                    .is_none_or(|at| now - at >= RETOLD_AFTER_S)
            })
            .collect();
        for r in &new {
            self.told_riding.insert(r.rider.username.clone(), now);
        }
        if new.len() > ONE_BY_ONE {
            let names: Vec<&str> = new.iter().map(|r| r.rider.display_name.as_str()).collect();
            return vec![Note {
                title: trn!("away.riding_many", new.len()),
                body: names.join(", "),
                opens: Opens::Home,
            }];
        }
        new.into_iter()
            .map(|r| Note {
                title: tr!("away.riding", who = r.rider.display_name),
                body: match place_of(r, found) {
                    Place::Velodrome => t("routes.velodrome").to_string(),
                    Place::Route(route) => route.name.clone(),
                    Place::Elsewhere => t("away.riding_elsewhere").to_string(),
                },
                opens: Opens::Home,
            })
            .collect()
    }

    /// A newer version, once; `notes`: what it brings, in the player's
    /// language.
    pub fn update(&mut self, version: Version, notes: &str) -> Option<Note> {
        if self.update.is_some_and(|told| told >= version) {
            return None;
        }
        self.update = Some(version);
        let notes = notes.trim();
        Some(Note {
            title: tr!("away.update", version = version),
            body: if notes.is_empty() {
                t("away.update_body").to_string()
            } else {
                notes.to_string()
            },
            opens: Opens::Front,
        })
    }

    /// What waits for an administrator, when something came since the
    /// last told.
    pub fn waiting(&mut self, waiting: &AdminWaiting) -> Vec<Note> {
        let mut notes = Vec::new();
        let note = |title: String| Note {
            title,
            body: t("away.on_website").to_string(),
            opens: Opens::Front,
        };
        if waiting.accounts > 0 && waiting.newest_account > self.account {
            notes.push(note(trn!("away.accounts", waiting.accounts)));
        }
        if waiting.reports > 0 && waiting.newest_report > self.report {
            notes.push(note(trn!("away.reports", waiting.reports)));
        }
        self.account = self.account.max(waiting.newest_account);
        self.report = self.report.max(waiting.newest_report);
        notes
    }
}

/// Where the shell keeps the game's picture for its notifications (the
/// notification area's own picture, as a file).
pub fn icon_path() -> Option<std::path::PathBuf> {
    directories::ProjectDirs::from("", "", "Rustine")
        .map(|dirs| dirs.data_local_dir().join("icon.png"))
}

/// Once, the first time its window closes: the game stays in the
/// notification area.
/// Whether a click on a notification may take the game off `screen`, to
/// the page it is about: one of the account's own pages, never one that
/// waits for an answer (the vault's, its recovery key shown once, a
/// first start's way round, what a ride added up to), a ride, or before
/// anyone is in.
pub fn may_leave(screen: Screen) -> bool {
    matches!(
        screen,
        Screen::Menu
            | Screen::Routes
            | Screen::Training
            | Screen::Rides
            | Screen::People
            | Screen::Locker
            | Screen::Profile
            | Screen::Fitness
            | Screen::Achievements
            | Screen::Activity
            | Screen::Settings
    )
}

pub fn staying() -> Note {
    Note {
        title: t("away.stays").to_string(),
        body: t("away.stays_hint").to_string(),
        opens: Opens::Front,
    }
}

#[cfg(test)]
mod tests {
    use rustine_net::social::{Notice, NoticeKind, Rider};

    use super::*;

    #[test]
    fn a_click_never_takes_the_game_off_a_page_that_waits() {
        for screen in [
            Screen::RecoveryKey,
            Screen::Shield,
            Screen::VaultLocked,
            Screen::Enrol,
            Screen::Welcome,
            Screen::RideDone,
            Screen::SessionDone,
            Screen::Loading,
            Screen::Ride,
            Screen::Login,
            Screen::Riders,
        ] {
            assert!(!may_leave(screen), "{screen:?}");
        }
        assert!(may_leave(Screen::Menu) && may_leave(Screen::People));
    }

    fn rider(username: &str, name: &str) -> Rider {
        Rider {
            username: username.to_string(),
            display_name: name.to_string(),
            country: None,
        }
    }

    fn notice(id: i64, kind: NoticeKind, seen: bool) -> Notice {
        Notice {
            id,
            kind,
            rider: rider("yann", "Yann"),
            ride: (kind == NoticeKind::Bravo).then(|| (7, "Le Col du Firn".to_string())),
            route: None,
            at: 1_764_800_000,
            seen,
        }
    }

    fn notices(list: Vec<Notice>) -> Notices {
        Notices {
            unseen: list.iter().filter(|n| !n.seen).count() as u32,
            notices: list,
        }
    }

    fn riding(username: &str, name: &str, room: Option<&str>) -> RidingNow {
        RidingNow {
            rider: rider(username, name),
            room: room.map(str::to_string),
            distance_m: 4200.0,
            speed_mps: 9.0,
        }
    }

    #[test]
    fn what_the_community_tab_had_is_not_told_and_the_rest_once() {
        let mut watch = Watch::default();
        // The tab had two when the game went away, one of them unseen.
        watch.going(
            Some(&notices(vec![
                notice(2, NoticeKind::Asked, false),
                notice(1, NoticeKind::Accepted, true),
            ])),
            None,
        );
        let now = notices(vec![
            notice(4, NoticeKind::Bravo, false),
            notice(3, NoticeKind::Accepted, true),
            notice(2, NoticeKind::Asked, false),
        ]);
        let told = watch.notices(&now);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].title, "Communauté");
        assert_eq!(told[0].body, "Yann a donné un bravo à « Le Col du Firn »");
        assert_eq!(told[0].opens, Opens::Community);
        // Told once.
        assert!(watch.notices(&now).is_empty());
    }

    #[test]
    fn many_notices_at_once_are_counted() {
        let mut watch = Watch::default();
        // Nothing seen before: a game started with the computer.
        watch.going(None, None);
        let many = notices(
            (1..=5)
                .map(|id| notice(id, NoticeKind::Bravo, false))
                .collect(),
        );
        let told = watch.notices(&many);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].body, "5 nouveautés t'attendent dans Communauté");
        let few = notices(vec![
            notice(7, NoticeKind::Asked, false),
            notice(6, NoticeKind::Accepted, false),
        ]);
        let told = watch.notices(&few);
        // The oldest first.
        assert_eq!(told[0].body, "Yann a accepté ta demande");
        assert_eq!(told[1].body, "Yann veut te suivre");
    }

    #[test]
    fn a_rider_who_starts_riding_is_told_once_an_hour() {
        let mut watch = Watch::default();
        watch.going(None, None);
        // Who rode at the first look rode already.
        let lea = riding("lea", "Léa", None);
        assert!(
            watch
                .riding(std::slice::from_ref(&lea), &[], 0.0)
                .is_empty()
        );
        let yann = riding("yann", "Yann", Some("elsewhere"));
        let told = watch.riding(&[lea.clone(), yann.clone()], &[], 60.0);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].title, "Yann roule");
        assert_eq!(told[0].body, "Sur un parcours que tu n'as pas");
        assert_eq!(told[0].opens, Opens::Home);
        // Stopped, and off again ten minutes later: not told again.
        assert!(
            watch
                .riding(std::slice::from_ref(&lea), &[], 120.0)
                .is_empty()
        );
        assert!(
            watch
                .riding(&[lea.clone(), yann.clone()], &[], 660.0)
                .is_empty()
        );
        // An hour after they were told of: again.
        assert!(
            watch
                .riding(std::slice::from_ref(&lea), &[], 3600.0)
                .is_empty()
        );
        let told = watch.riding(&[yann], &[], 3700.0);
        assert_eq!(told.len(), 1);
        // On the track: its name.
        let mut watch = Watch::default();
        watch.riding(&[], &[], 0.0);
        let told = watch.riding(&[riding("max", "Max", None)], &[], 60.0);
        assert_eq!(told[0].body, "Vélodrome de Lurenberg");
        // Away again: who rides then is seen afresh.
        watch.going(None, None);
        assert!(
            watch
                .riding(&[riding("zoe", "Zoé", None)], &[], 120.0)
                .is_empty()
        );
    }

    #[test]
    fn many_riders_at_once_are_counted() {
        let mut watch = Watch::default();
        watch.riding(&[], &[], 0.0);
        let all: Vec<RidingNow> = ["Léa", "Yann", "Max", "Zoé"]
            .iter()
            .map(|name| riding(&name.to_lowercase(), name, None))
            .collect();
        let told = watch.riding(&all, &[], 60.0);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].title, "4 amis roulent");
        assert_eq!(told[0].body, "Léa, Yann, Max, Zoé");
    }

    #[test]
    fn a_newer_version_is_told_once() {
        let mut watch = Watch::default();
        let v = Version::new(0, 93, 0);
        let told = watch
            .update(v, "Plusieurs cyclistes sur un même ordinateur.\n")
            .unwrap();
        assert_eq!(told.title, "Rustine 0.93.0 est disponible");
        assert_eq!(told.body, "Plusieurs cyclistes sur un même ordinateur.");
        assert!(watch.update(v, "").is_none());
        // Offered in the menus before the game went away: not told.
        let mut offered = Watch::default();
        offered.going(None, Some(v));
        assert!(offered.update(v, "").is_none());
        let told = watch.update(Version::new(0, 93, 1), " ").unwrap();
        assert_eq!(told.body, "Ouvre Rustine pour l'installer.");
    }

    #[test]
    fn an_administrator_hears_of_what_came_since() {
        let mut watch = Watch::default();
        let waiting = |accounts, newest_account, reports, newest_report| AdminWaiting {
            accounts,
            newest_account,
            reports,
            newest_report,
        };
        assert!(watch.waiting(&waiting(0, None, 0, None)).is_empty());
        let told = watch.waiting(&waiting(1, Some(12), 2, Some(40)));
        let titles: Vec<&str> = told.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Un compte attend d'être accepté",
                "2 signalements attendent une réponse"
            ]
        );
        // The same: nothing; a newer account: told, counted with the rest.
        assert!(watch.waiting(&waiting(1, Some(12), 2, Some(40))).is_empty());
        let told = watch.waiting(&waiting(2, Some(13), 1, Some(40)));
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].title, "2 comptes attendent d'être acceptés");
    }
}
