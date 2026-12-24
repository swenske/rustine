//! The riders of the server (the Community tab): the latest rides of
//! those the player follows, to give a bravo to; those who ask to follow
//! the player, to say yes or no to; a search for others; and who follows
//! whom. To follow is to ask: nothing of a rider shows before they said
//! yes (`rustine_net::social`).

use rustine_net::meetups::Meetup;
use rustine_net::social::{
    Bravos, Circle, FeedRide, Found, MailChange, MailSettings, Notice, NoticeKind, Notices,
    Relation, Rider, RidingNow, SEARCH_MIN_CHARS,
};

use super::{Menus, Reply, Screen};
use crate::api::Client;
use crate::config::Config;
use crate::i18n::{self, number};
use crate::menus::rides::{brief_of, day_of};
use crate::tr;

/// As many rides as the feed shows.
pub const FEED: usize = 30;
/// Seconds between two looks at the circle and the feed, while the tab is
/// up.
const LOOK_EVERY_S: f64 = 60.0;
/// The same elsewhere, for the requests the bar shows.
const LOOK_AWAY_EVERY_S: f64 = 300.0;
/// Seconds between two looks at who rides now, while the home page is
/// up.
const RIDING_EVERY_S: f64 = 10.0;
/// How often the home page asks for the rides with friends to come.
const MEETUPS_EVERY_S: f64 = 30.0;

/// What the menus know of the riders of the server.
#[derive(Default)]
pub struct People {
    /// Who the player follows and who follows them; none until the server
    /// said.
    pub circle: Option<Circle>,
    pub circle_failed: bool,
    /// The latest rides of those followed.
    pub feed: Option<Vec<FeedRide>>,
    pub feed_failed: bool,
    /// What is typed to look for a rider.
    pub query: String,
    /// What was looked for last, and who was found.
    pub found: Option<(String, Vec<Found>)>,
    /// What the player is told of: who asks to follow them, who said yes,
    /// who gave a bravo.
    pub notices: Option<Notices>,
    /// Of what they are told by mail.
    pub mails: Option<MailSettings>,
    /// The box « follow back » unticked: ticked at first, so that who
    /// the player lets follow them is followed back at once, on a server
    /// that says `follow_back`.
    pub follow_back_unticked: bool,
    /// What the tab marks as new while it is up: not seen when it came
    /// (the server hears at once that it is seen), until the tab is left.
    pub fresh: Vec<i64>,
    /// Who of those followed rides now, as the home page lists them.
    pub riding: Vec<RidingNow>,
    /// When to ask again who rides.
    next_riding: f64,
    /// The rides with friends to come (`rustine_net::meetups`), as the
    /// home page lists them, and when to ask for them again.
    pub meetups: Vec<Meetup>,
    next_meetups: f64,
    /// When to look again, and whether the tab was up then.
    next_look: Option<(f64, bool)>,
    /// Whether the tab was up at the last frame.
    up: bool,
    /// The asks for what the player is told of, counted, and the last of
    /// them that said all of it was seen: what one asked before answers is
    /// no longer so.
    asked: u64,
    seen_asked: u64,
}

impl People {
    /// How many riders wait for the player's word.
    pub fn requests(&self) -> usize {
        self.circle.as_ref().map_or(0, |c| c.requests.len())
    }

    /// Whether the player follows `username`, or asked to.
    fn follows_or_asked(&self, username: &str) -> bool {
        self.circle.as_ref().is_some_and(|c| {
            c.following
                .iter()
                .chain(&c.asked)
                .any(|r| r.username == username)
        })
    }

    /// Whether the box « follow back » means something: someone asks
    /// whom the player neither follows nor asked to.
    pub fn may_follow_back(&self) -> bool {
        self.circle.as_ref().is_some_and(|c| {
            c.requests
                .iter()
                .any(|r| !self.follows_or_asked(&r.username))
        })
    }

    /// Whether saying yes to `username` follows them back, the server
    /// `offering` it: as the box says, unless they are followed already.
    pub fn follows_back(&self, username: &str, offering: bool) -> bool {
        offering && !self.follow_back_unticked && !self.follows_or_asked(username)
    }

    /// What the tab counts: what the player has not seen yet, or, from a
    /// server that tells nothing, the riders who wait for their word.
    pub fn badge(&self) -> usize {
        match &self.notices {
            Some(notices) => notices.unseen as usize,
            None => self.requests(),
        }
    }

    /// Whether a notice is marked new on the tab.
    pub fn is_new(&self, notice: &Notice) -> bool {
        !notice.seen || self.fresh.contains(&notice.id)
    }

    /// Where the player stands with a rider, as the circle says.
    pub fn relation(&self, username: &str) -> Relation {
        let Some(circle) = &self.circle else {
            return Relation::None;
        };
        let among = |riders: &[Rider]| riders.iter().any(|r| r.username == username);
        if among(&circle.following) {
            Relation::Following
        } else if among(&circle.asked) {
            Relation::Asked
        } else {
            Relation::None
        }
    }

    /// A ride's bravos changed: in the feed.
    fn set_bravos(&mut self, id: i64, bravos: Bravos) {
        let listed = self.feed.iter_mut().flatten().find(|ride| ride.id == id);
        if let Some(ride) = listed {
            ride.bravos = bravos;
        }
    }
}

/// A rider as the lists show them: their name, and their country when
/// they say it.
pub fn named(rider: &Rider) -> String {
    match rider.country.as_deref().and_then(i18n::country) {
        Some(country) => tr!("people.from", name = rider.display_name, country = country),
        None => rider.display_name.clone(),
    }
}

/// A ride of the feed in a line: its day, how far, how long, how high,
/// how strong.
pub fn feed_brief(ride: &FeedRide) -> String {
    let line = brief_of(
        &day_of(ride.started_at, ride.utc_offset_s),
        ride.distance_m,
        ride.moving_s,
        ride.climb_m,
    );
    match ride.avg_power_w {
        Some(watts) => tr!("people.with_power", ride = line, watts = watts),
        None => line,
    }
}

/// What the player is told of, in a line: who did what, and when.
pub fn notice_line(notice: &Notice) -> String {
    tr!(
        "people.notice_when",
        what = notice_what(notice),
        day = day_of(notice.at, None)
    )
}

/// Who did what, of what the player is told of.
pub fn notice_what(notice: &Notice) -> String {
    let who = named(&notice.rider);
    match notice.kind {
        NoticeKind::Asked => tr!("people.notice_asked", who = who),
        NoticeKind::Accepted => tr!("people.notice_accepted", who = who),
        NoticeKind::Bravo => tr!(
            "people.notice_bravo",
            who = who,
            ride = notice.ride.as_ref().map_or("", |(_, title)| title.as_str())
        ),
        NoticeKind::FirstLost => tr!(
            "people.notice_first_lost",
            who = who,
            route = match notice.route.as_deref().unwrap_or_default() {
                rustine_net::ride::TRACK_ROUTE => i18n::t("routes.velodrome").to_string(),
                route => route.to_string(),
            }
        ),
        NoticeKind::Unknown => who,
    }
}

/// How many bravos a ride has, as its button says it.
pub fn bravo_count(bravos: &Bravos) -> String {
    number(f64::from(bravos.count), 0)
}

impl Menus {
    /// Every frame (`now`: the game's clock, seconds): the tab asks for
    /// what it shows when it comes up, and again now and then while it is
    /// up; elsewhere, the circle is asked for now and then, for the
    /// requests the bar shows.
    pub fn look_after_people(&mut self, config: &Config, now: f64) {
        // Away, the game looks as it does there (`look_while_away`).
        if self.away {
            return;
        }
        let up = self.screen == Screen::People;
        // Left, what it marked new is no longer.
        if self.people.up && !up {
            self.people.fresh.clear();
        }
        self.people.up = up;
        let Some(token) = config.token.clone().filter(|_| self.social()) else {
            return;
        };
        // Who rides now, for the home page: asked while it is up, and at
        // once when it comes up again.
        if self.screen == Screen::Menu && self.tells_riding() {
            if now >= self.people.next_riding {
                self.people.next_riding = now + RIDING_EVERY_S;
                self.fetch_riding(token.clone());
            }
        } else {
            self.people.next_riding = 0.0;
        }
        // The rides with friends to come, the same way.
        if self.screen == Screen::Menu && self.meets() {
            if now >= self.people.next_meetups {
                self.people.next_meetups = now + MEETUPS_EVERY_S;
                self.fetch_meetups(token.clone());
            }
        } else {
            self.people.next_meetups = 0.0;
        }
        let due = match self.people.next_look {
            Some((at, was_up)) => now >= at || (up && !was_up),
            None => up,
        };
        if !due {
            if self.people.next_look.is_none() {
                self.people.next_look = Some((now + LOOK_AWAY_EVERY_S, false));
            }
            return;
        }
        let every = if up { LOOK_EVERY_S } else { LOOK_AWAY_EVERY_S };
        self.people.next_look = Some((now + every, up));
        if up {
            self.fetch_people(token);
        } else {
            self.fetch_circle(token);
        }
    }

    /// Whether this server's riders follow each other, with a member
    /// logged in.
    pub fn social(&self) -> bool {
        self.user.is_some() && self.server_info.as_ref().is_some_and(|info| info.social)
    }

    /// Whether this server tells who of those followed rides now.
    pub fn tells_riding(&self) -> bool {
        self.social()
            && self
                .server_info
                .as_ref()
                .is_some_and(|info| info.riding_now)
    }

    /// Whether this server's riders agree on rides with friends.
    pub fn meets(&self) -> bool {
        self.social() && self.server_info.as_ref().is_some_and(|info| info.meetups)
    }

    /// Asks for the rides with friends to come.
    pub fn fetch_meetups(&mut self, token: String) {
        let server = self.server.clone();
        self.run_quietly(move || Reply::Meetups(Client::new(&server).meetups(&token)));
    }

    /// Says whether the player comes to one they are asked along to.
    pub fn answer_meetup(&mut self, token: String, id: i64, yes: bool) {
        let server = self.server.clone();
        self.run_quietly(move || {
            Reply::Meetup(Client::new(&server).answer_meetup(&token, id, yes))
        });
    }

    /// Asks who of those followed rides now.
    pub fn fetch_riding(&mut self, token: String) {
        let server = self.server.clone();
        self.run_quietly(move || Reply::Riding(Client::new(&server).riding(&token)));
    }

    /// Asks who the player follows and who follows them, and what they are
    /// told of.
    pub fn fetch_circle(&mut self, token: String) {
        let (server, again) = (self.server.clone(), token.clone());
        self.run_quietly(move || Reply::Circle(Client::new(&server).circle(&token)));
        self.ask_notices(again, false);
    }

    /// Asks for what the player is told of; `seen`: and says it is seen.
    pub(super) fn ask_notices(&mut self, token: String, seen: bool) {
        self.people.asked += 1;
        let asked = self.people.asked;
        if seen {
            self.people.seen_asked = asked;
        }
        let server = self.server.clone();
        self.run_quietly(move || {
            let client = Client::new(&server);
            Reply::Notices(
                asked,
                if seen {
                    client.notices_seen(&token)
                } else {
                    client.notices(&token)
                },
            )
        });
    }

    /// What the player is told of, as answered to the ask `asked`: shown
    /// on the tab, it is seen at once (and marked new until the tab is
    /// left); the count on the tab goes with it.
    pub(super) fn take_notices(&mut self, asked: u64, mut notices: Notices, config: &Config) {
        if asked < self.people.seen_asked {
            return;
        }
        self.came.notices += 1;
        // Away in the notification area, the tab that was up shows
        // nothing: what came is not seen.
        let up = self.screen == Screen::People && !self.away;
        let token = config.token.clone().filter(|_| up && notices.unseen > 0);
        if let Some(token) = token {
            for notice in notices.notices.iter_mut().filter(|n| !n.seen) {
                if !self.people.fresh.contains(&notice.id) {
                    self.people.fresh.push(notice.id);
                }
                notice.seen = true;
            }
            notices.unseen = 0;
            self.ask_notices(token, true);
        }
        self.people.notices = Some(notices);
    }

    /// Asks for all the tab shows: the circle, what the player is told of,
    /// the feed and of what they are told by mail.
    pub fn fetch_people(&mut self, token: String) {
        self.fetch_circle(token.clone());
        let (server, again) = (self.server.clone(), token.clone());
        self.run_quietly(move || Reply::Feed(Client::new(&server).feed(&token, FEED)));
        let server = self.server.clone();
        self.run_quietly(move || Reply::Mails(Client::new(&server).mails(&again)));
    }

    /// Changes of what the player is told by mail.
    pub fn set_mails(&mut self, token: String, change: MailChange) {
        let server = self.server.clone();
        self.run_quietly(move || Reply::Mails(Client::new(&server).set_mails(&token, &change)));
    }

    /// Looks for the riders whose name holds what is typed.
    pub fn search_riders(&mut self, token: String) {
        let typed = self.people.query.trim().to_string();
        if typed.chars().count() < SEARCH_MIN_CHARS {
            self.people.found = None;
            return;
        }
        let server = self.server.clone();
        self.run_quietly(move || {
            let found = Client::new(&server).search_riders(&token, &typed);
            Reply::Found(typed, found)
        });
    }

    /// Asks to follow a rider (`on`), or no longer follows them.
    pub fn follow(&mut self, token: String, username: String, on: bool) {
        let server = self.server.clone();
        self.run_quietly(move || Reply::Circle(Client::new(&server).follow(&token, &username, on)));
    }

    /// Whether this server lets who says yes follow back at once.
    pub fn offers_follow_back(&self) -> bool {
        self.social()
            && self
                .server_info
                .as_ref()
                .is_some_and(|info| info.follow_back)
    }

    /// Lets a rider who asked follow the player (`on`), or no longer; a
    /// yes follows them back, as the box « follow back » says.
    pub fn let_follow(&mut self, token: String, username: String, on: bool) {
        let back = on
            && self
                .people
                .follows_back(&username, self.offers_follow_back());
        let server = self.server.clone();
        self.run_quietly(move || {
            Reply::Circle(Client::new(&server).let_follow(&token, &username, on, back))
        });
    }

    /// Gives a bravo to a ride of the feed (`on`), or takes it back.
    pub fn bravo(&mut self, token: String, id: i64, on: bool) {
        let server = self.server.clone();
        self.run_quietly(move || Reply::Bravo(id, Client::new(&server).bravo(&token, id, on)));
    }

    /// The circle changed, as the server says: who was found stands
    /// otherwise with the player now, and the feed follows other riders
    /// (asked again with `token`).
    pub(super) fn circle_changed(&mut self, circle: Circle, token: Option<String>) {
        let before = self
            .people
            .circle
            .as_ref()
            .map(|c| c.following.clone())
            .unwrap_or_default();
        let feed_changed = before != circle.following;
        self.people.circle = Some(circle);
        self.people.circle_failed = false;
        if let Some((typed, mut found)) = self.people.found.take() {
            for one in &mut found {
                one.relation = self.people.relation(&one.rider.username);
            }
            self.people.found = Some((typed, found));
        }
        if feed_changed && let Some(token) = token {
            let server = self.server.clone();
            self.run_quietly(move || Reply::Feed(Client::new(&server).feed(&token, FEED)));
        }
    }

    /// A ride of the feed was given a bravo, or no longer.
    pub(super) fn bravo_given(&mut self, id: i64, bravos: Bravos) {
        self.people.set_bravos(id, bravos);
    }
}

/// Riders who are nobody, following each other, for `--preview people`.
#[cfg(debug_assertions)]
pub fn preview() -> People {
    use rustine_net::activity::Source;
    let rider = |username: &str, name: &str, country: Option<&str>| Rider {
        username: username.to_string(),
        display_name: name.to_string(),
        country: country.map(str::to_string),
    };
    let ride = |id: i64, who: Rider, title: &str, hours_ago: i64, km: f32, climb: f32| FeedRide {
        id,
        rider: who,
        started_at: crate::clock::now() - hours_ago * 3600,
        utc_offset_s: None,
        title: title.to_string(),
        route: None,
        country: None,
        source: Source::Trainer,
        moving_s: (km * 120.0) as u32,
        distance_m: km * 1000.0,
        climb_m: climb,
        avg_power_w: Some(170 + (id as u16) * 9),
        bravos: Bravos {
            count: (id as u32 * 2) % 5,
            given: id == 2,
            who: Vec::new(),
        },
    };
    let tom = rider("tom", "Tom", Some("BE"));
    let ines = rider("ines", "Inès", Some("ES"));
    let max = rider("max", "Max", Some("DE"));
    People {
        circle: Some(Circle {
            following: vec![ines.clone(), tom.clone()],
            asked: vec![max.clone()],
            followers: vec![tom.clone()],
            requests: vec![rider("jules", "Jules", None)],
        }),
        feed: Some(vec![
            ride(1, tom.clone(), "Tour du lac", 3, 24.6, 180.0),
            ride(2, ines.clone(), "La corniche", 27, 43.8, 513.0),
            ride(3, tom, "Vélodrome de Lurenberg", 50, 18.2, 0.0),
        ]),
        notices: Some(Notices {
            unseen: 2,
            notices: vec![
                Notice {
                    id: 3,
                    kind: NoticeKind::Bravo,
                    rider: rider("ines", "Inès", Some("ES")),
                    ride: Some((9, "Tour du lac".to_string())),
                    route: None,
                    at: crate::clock::now() - 1800,
                    seen: false,
                },
                Notice {
                    id: 2,
                    kind: NoticeKind::Asked,
                    rider: rider("jules", "Jules", None),
                    ride: None,
                    route: None,
                    at: crate::clock::now() - 7200,
                    seen: false,
                },
                Notice {
                    id: 1,
                    kind: NoticeKind::Accepted,
                    rider: rider("tom", "Tom", Some("BE")),
                    ride: None,
                    route: None,
                    at: crate::clock::now() - 86_400,
                    seen: true,
                },
            ],
        }),
        mails: Some(MailSettings {
            follows: true,
            bravos: false,
            news: Some(true),
            firsts: Some(true),
        }),
        query: "ma".to_string(),
        found: Some((
            "ma".to_string(),
            vec![
                Found {
                    rider: max,
                    relation: Relation::Asked,
                    follows_you: false,
                },
                Found {
                    rider: rider("marie", "Marie", Some("FR")),
                    relation: Relation::None,
                    follows_you: true,
                },
            ],
        )),
        ..People::default()
    }
}

#[cfg(test)]
mod tests {
    use rustine_net::activity::Source;

    use super::*;

    fn rider(username: &str, country: Option<&str>) -> Rider {
        Rider {
            username: username.to_string(),
            display_name: username.to_uppercase(),
            country: country.map(str::to_string),
        }
    }

    fn feed_ride(id: i64) -> FeedRide {
        FeedRide {
            id,
            rider: rider("tom", None),
            // 2026-11-11 08:05 UTC.
            started_at: 1_794_384_300,
            utc_offset_s: Some(3600),
            title: "Tour du lac".to_string(),
            route: None,
            country: None,
            source: Source::Trainer,
            moving_s: 3723,
            distance_m: 24_640.0,
            climb_m: 180.4,
            avg_power_w: Some(185),
            bravos: Bravos::default(),
        }
    }

    #[test]
    fn a_yes_follows_back_who_is_not_followed_yet_as_the_box_says() {
        let mut people = People {
            circle: Some(Circle {
                following: vec![rider("max", None)],
                asked: vec![rider("zoe", None)],
                requests: vec![rider("tom", None), rider("max", None), rider("zoe", None)],
                ..Circle::default()
            }),
            ..People::default()
        };
        // Ticked at first, on a server that offers it.
        assert!(people.may_follow_back());
        assert!(people.follows_back("tom", true));
        assert!(!people.follows_back("tom", false));
        // Followed already, or asked: nothing more to ask.
        assert!(!people.follows_back("max", true));
        assert!(!people.follows_back("zoe", true));
        people.follow_back_unticked = true;
        assert!(!people.follows_back("tom", true));
        // Nobody left to follow back: the box means nothing.
        people.circle.as_mut().unwrap().requests.remove(0);
        assert!(!people.may_follow_back());
    }

    #[test]
    fn what_the_player_is_told_of_reads_as_a_line() {
        let notice = |kind, ride: Option<&str>| Notice {
            id: 1,
            kind,
            rider: rider("tom", Some("BE")),
            ride: ride.map(|title| (7, title.to_string())),
            route: None,
            // 2026-11-11 08:05 UTC.
            at: 1_794_384_300,
            seen: false,
        };
        let mut first = notice(NoticeKind::FirstLost, None);
        first.route = Some("Tour du lac".to_string());
        assert!(
            notice_line(&first).contains("t'a pris la première place sur « Tour du lac »"),
            "{}",
            notice_line(&first)
        );
        // The velodrome's track, which has no route of its own, named.
        first.route = Some(rustine_net::ride::TRACK_ROUTE.to_string());
        assert!(notice_line(&first).contains("première place sur « Vélodrome de Lurenberg »"));
        let line = notice_line(&notice(NoticeKind::Asked, None));
        assert!(
            line.starts_with("TOM (Belgique) veut te suivre · "),
            "{line}"
        );
        assert!(
            notice_line(&notice(NoticeKind::Bravo, Some("Tour du lac")))
                .contains("a donné un bravo à « Tour du lac »")
        );
        assert!(notice_line(&notice(NoticeKind::Accepted, None)).contains("a accepté ta demande"));
    }

    #[test]
    fn a_rider_is_named_with_their_country() {
        assert_eq!(named(&rider("lea", Some("FR"))), "LEA (France)");
        assert_eq!(named(&rider("lea", None)), "LEA");
        assert_eq!(named(&rider("lea", Some("??"))), "LEA");
        assert_eq!(
            feed_brief(&feed_ride(1)),
            "11 novembre · 24,6 km · 1:02:03 · 180 m D+ · 185 W"
        );
    }

    #[test]
    fn the_tab_asks_when_it_comes_up_and_now_and_then() {
        let mut m = Menus {
            user: serde_json::from_str(
                r#"{"username":"lea","display_name":"Léa","is_admin":false}"#,
            )
            .ok(),
            server_info: serde_json::from_str(
                r#"{"name":"R","version":"0","initialized":true,"social":true}"#,
            )
            .ok(),
            // Nothing answers there: the calls are only counted.
            server: "http://127.0.0.1:9".to_string(),
            ..Menus::default()
        };
        let config = Config {
            token: Some("t".to_string()),
            ..Config::default()
        };
        let asked = |m: &Menus| m.quiet.len();
        m.screen = Screen::Menu;
        m.look_after_people(&config, 0.0);
        assert_eq!(asked(&m), 0);
        m.screen = Screen::People;
        m.look_after_people(&config, 1.0);
        // The circle, the notices, the feed and the mails.
        assert_eq!(asked(&m), 4);
        m.look_after_people(&config, 30.0);
        assert_eq!(asked(&m), 4);
        m.look_after_people(&config, 62.0);
        assert_eq!(asked(&m), 8);
        // Away, the circle and the notices only, and seldom.
        m.screen = Screen::Menu;
        m.look_after_people(&config, 130.0);
        assert_eq!(asked(&m), 10);
        m.look_after_people(&config, 200.0);
        assert_eq!(asked(&m), 10);
        // Back: at once.
        m.screen = Screen::People;
        m.look_after_people(&config, 201.0);
        assert_eq!(asked(&m), 14);
    }

    #[test]
    fn what_the_tab_shows_is_seen_at_once_and_marked_new_until_it_is_left() {
        let mut m = Menus {
            server: "http://127.0.0.1:9".to_string(),
            ..Menus::default()
        };
        let config = Config {
            token: Some("t".to_string()),
            ..Config::default()
        };
        let notices = |unseen: u32| Notices {
            unseen,
            notices: (1..=3)
                .map(|id| Notice {
                    id,
                    kind: NoticeKind::Bravo,
                    rider: rider("tom", None),
                    ride: Some((id, "Tour du lac".to_string())),
                    route: None,
                    at: 1_794_384_300,
                    seen: id > i64::from(unseen),
                })
                .collect(),
        };
        // Elsewhere, the tab counts what was not seen.
        m.screen = Screen::Menu;
        m.take_notices(1, notices(2), &config);
        assert_eq!(m.people.badge(), 2);
        assert!(m.quiet.is_empty());
        // Shown: seen at once, the count gone, the two marked new.
        m.screen = Screen::People;
        m.people.asked = 2;
        m.take_notices(2, notices(2), &config);
        assert_eq!(m.people.badge(), 0);
        assert_eq!(m.quiet.len(), 1);
        assert_eq!(m.people.seen_asked, 3);
        let shown = m.people.notices.clone().unwrap();
        let new: Vec<bool> = shown.notices.iter().map(|n| m.people.is_new(n)).collect();
        assert_eq!(new, [true, true, false]);
        // An answer to an ask from before that is no longer so.
        m.take_notices(2, notices(2), &config);
        assert_eq!(m.people.badge(), 0);
        assert_eq!(m.quiet.len(), 1);
        // The tab left: nothing new any more.
        m.server_info = None;
        m.people.up = true;
        m.screen = Screen::Menu;
        m.look_after_people(&config, 10.0);
        assert!(m.people.fresh.is_empty());
    }

    #[test]
    fn what_the_circle_says_is_what_the_lists_show() {
        let mut m = Menus::default();
        m.people.found = Some((
            "lea".to_string(),
            vec![Found {
                rider: rider("lea", None),
                relation: Relation::None,
                follows_you: false,
            }],
        ));
        m.people.feed = Some(vec![feed_ride(7)]);
        m.circle_changed(
            Circle {
                asked: vec![rider("lea", None)],
                requests: vec![rider("tom", None), rider("max", None)],
                ..Circle::default()
            },
            None,
        );
        assert_eq!(m.people.requests(), 2);
        assert_eq!(m.people.relation("lea"), Relation::Asked);
        assert_eq!(
            m.people.found.as_ref().unwrap().1[0].relation,
            Relation::Asked
        );
        m.circle_changed(
            Circle {
                following: vec![rider("lea", None)],
                ..Circle::default()
            },
            None,
        );
        assert_eq!(
            m.people.found.as_ref().unwrap().1[0].relation,
            Relation::Following
        );
        assert_eq!(m.people.requests(), 0);
        // A bravo shows where the ride is.
        m.bravo_given(
            7,
            Bravos {
                count: 3,
                given: true,
                who: Vec::new(),
            },
        );
        let ride = &m.people.feed.as_ref().unwrap()[0];
        assert_eq!((ride.bravos.count, ride.bravos.given), (3, true));
        assert_eq!(bravo_count(&ride.bravos), "3");
    }
}
