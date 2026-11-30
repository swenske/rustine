//! Where to ride: the routes of this computer, country by country, and
//! the velodrome in its own; the country looked at and the road picked,
//! whose details show beside the list.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use rustine_net::ride::RoomCount;

use crate::api::{ApiError, Client};
use crate::config::{RouteSort, SortBy};
use crate::i18n::t;
use crate::route::Found;
use crate::{tr, trn};

use super::{Menus, Reply, Screen};

/// How often the list asks how many ride each road, while it shows.
const ROOMS_EVERY: Duration = Duration::from_secs(15);

/// How many ride each road now, as the server last said (`GET
/// /ride/rooms`, on a server that says `virtual_riders`).
#[derive(Debug, Default)]
pub struct Rooms {
    pub counts: Vec<RoomCount>,
    asked: Option<Instant>,
}

impl Rooms {
    /// How many ride the road of `room` now, and the virtual riders with
    /// them: none where nobody does.
    pub fn of(&self, room: &str) -> Option<(u32, u32)> {
        self.counts
            .iter()
            .find(|count| count.room == room && count.riders > 0)
            .map(|count| (count.riders, count.virtual_riders))
    }
}

/// What the list says of a road `riders` ride now, with `virtual_riders`.
pub fn riding_words(riders: u32, virtual_riders: u32) -> String {
    if virtual_riders == 0 {
        trn!("routes.riding_now", riders)
    } else {
        tr!(
            "routes.riding_with_virtual",
            riders = riders,
            virtual_riders = virtual_riders
        )
    }
}

impl Menus {
    /// Whether the server says how many ride each road.
    pub fn counts_riders(&self) -> bool {
        self.user.is_some()
            && self
                .server_info
                .as_ref()
                .is_some_and(|info| info.virtual_riders)
    }

    /// Every frame: while the list shows, how many ride each road is
    /// asked for, every [`ROOMS_EVERY`].
    pub fn want_rooms(&mut self, token: Option<&str>) {
        let (Some(token), true) = (token, self.screen == Screen::Routes && self.counts_riders())
        else {
            return;
        };
        if self
            .rooms
            .asked
            .is_some_and(|at| at.elapsed() < ROOMS_EVERY)
        {
            return;
        }
        self.rooms.asked = Some(Instant::now());
        let (server, token) = (self.server.clone(), token.to_string());
        self.run_quietly(move || Reply::Rooms(Client::new(&server).rooms(&token)));
    }

    /// What the server said of who rides where.
    pub(super) fn rooms_came(&mut self, answer: Result<Vec<RoomCount>, ApiError>) {
        match answer {
            Ok(counts) => self.rooms.counts = counts,
            Err(e) => tracing::warn!("rooms: {}", e.message()),
        }
    }
}

/// The countries routes are filed under: the code a route file gives, and
/// the text that names the country. A region filed apart from its country
/// has its own line; any other region goes with its country.
const COUNTRIES: &[(&str, &str)] = &[
    (rustine_world::LISTENBOURG, "country.listenbourg"),
    ("FR", "country.france"),
    ("ES", "country.spain"),
    ("ES-CT", "country.catalonia"),
];
/// Where the velodrome is.
pub const HOME: &str = "country.listenbourg";
/// Where a route is filed when its file says nothing, or names a country
/// this build does not know.
pub const ELSEWHERE: &str = "country.elsewhere";

/// Where the routes made of members' tracks are filed: a tab of their
/// own, whatever their country.
pub const COMMUNITY: &str = "routes.community";

/// The text a route is filed under: the community's, else its country's.
pub fn filed_under(route: &Found) -> &'static str {
    if route.author.is_some() {
        COMMUNITY
    } else {
        country_key(route.country.as_deref())
    }
}

/// The text that names the country a code stands for.
pub fn country_key(code: Option<&str>) -> &'static str {
    let Some(code) = code.map(str::to_uppercase) else {
        return ELSEWHERE;
    };
    let whole = COUNTRIES.iter().find(|(known, _)| *known == code);
    let country = || {
        COUNTRIES
            .iter()
            .find(|(known, _)| code.split('-').next() == Some(*known))
    };
    whole.or_else(country).map_or(ELSEWHERE, |(_, key)| key)
}

/// The routes of one country, in the order asked for.
pub struct Group<'a> {
    /// The text that names the country.
    pub key: &'static str,
    pub routes: Vec<&'a Found>,
}

/// The routes country by country: the velodrome's first, even without a
/// route, then the others by their name (`name_of` words a country),
/// "elsewhere", then the community's, last.
pub fn groups<'a>(
    found: &'a [Found],
    sort: RouteSort,
    name_of: impl Fn(&'static str) -> String,
) -> Vec<Group<'a>> {
    let mut groups = vec![Group {
        key: HOME,
        routes: Vec::new(),
    }];
    for route in found {
        let key = filed_under(route);
        match groups.iter_mut().find(|group| group.key == key) {
            Some(group) => group.routes.push(route),
            None => groups.push(Group {
                key,
                routes: vec![route],
            }),
        }
    }
    let rank = |group: &Group| match group.key {
        HOME => 0,
        ELSEWHERE => 2,
        COMMUNITY => 3,
        _ => 1,
    };
    groups.sort_by_key(|group| (rank(group), name_of(group.key).to_lowercase()));
    for group in &mut groups {
        group.routes.sort_by(|a, b| {
            let by_name = a.name.to_lowercase().cmp(&b.name.to_lowercase());
            let order = match sort.by {
                SortBy::Name => by_name,
                SortBy::Distance => a.length_m.total_cmp(&b.length_m).then(by_name),
                SortBy::Climb => a.climb_m.total_cmp(&b.climb_m).then(by_name),
            };
            if sort.descending {
                order.reverse()
            } else {
                order
            }
        });
    }
    groups
}

/// A road of the list: the velodrome, or a route's file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Pick {
    Velodrome,
    Route(PathBuf),
}

/// Where the choice of a road stands: the country looked at and the road
/// picked, as the player left them (none: the defaults).
#[derive(Debug, Clone, Default)]
pub struct Choice {
    pub country: Option<&'static str>,
    pub picked: Option<Pick>,
}

/// The country a road is filed under.
fn country_of(pick: &Pick, found: &[Found]) -> Option<&'static str> {
    match pick {
        Pick::Velodrome => Some(HOME),
        Pick::Route(path) => found.iter().find(|f| &f.path == path).map(filed_under),
    }
}

impl Menus {
    /// The country whose roads are listed: the one looked at, else the
    /// picked road's, else the first with routes (by its name, as
    /// `name_of` words it), else the velodrome's.
    pub fn country(
        &self,
        found: &[Found],
        name_of: impl Fn(&'static str) -> String,
    ) -> &'static str {
        // The community's tab is there to propose a track, routes or not.
        let filed = |key: &'static str| {
            key == HOME
                || (key == COMMUNITY && self.takes_proposals())
                || found.iter().any(|f| filed_under(f) == key)
        };
        if let Some(key) = self.choice.country.filter(|key| filed(key)) {
            return key;
        }
        if let Some(key) = self
            .choice
            .picked
            .as_ref()
            .and_then(|p| country_of(p, found))
        {
            return key;
        }
        groups(found, RouteSort::default(), name_of)
            .into_iter()
            .find(|group| !group.routes.is_empty())
            .map_or(HOME, |group| group.key)
    }

    /// The road whose details show: the one picked while it is listed in
    /// the country looked at, else the first of that country (the
    /// velodrome in its own).
    pub fn picked(
        &self,
        found: &[Found],
        sort: RouteSort,
        name_of: impl Fn(&'static str) -> String + Copy,
    ) -> Pick {
        let country = self.country(found, name_of);
        if let Some(pick) = &self.choice.picked
            && country_of(pick, found) == Some(country)
        {
            return pick.clone();
        }
        if country == HOME {
            return Pick::Velodrome;
        }
        groups(found, sort, name_of)
            .into_iter()
            .find(|group| group.key == country)
            .and_then(|group| group.routes.first().map(|f| Pick::Route(f.path.clone())))
            .unwrap_or(Pick::Velodrome)
    }

    /// A road is picked, in its country.
    pub fn pick_road(&mut self, pick: Pick, found: &[Found]) {
        self.choice.country = country_of(&pick, found);
        self.choice.picked = Some(pick);
    }

    /// Another country is looked at: its first road shows.
    pub fn look_at(&mut self, country: &'static str) {
        self.choice.country = Some(country);
    }

    /// The route last ridden, as far as this computer has it: the one
    /// picked this session, else the latest ride's.
    pub fn last_route<'a>(&self, found: &'a [Found]) -> Option<&'a Found> {
        if let Some(Pick::Route(path)) = &self.choice.picked {
            return found.iter().find(|f| &f.path == path);
        }
        let name = self.rides.latest.as_ref()?.first()?.route.as_ref()?;
        found.iter().find(|f| &f.name == name)
    }
}

/// How long a ride takes, in words: minutes, or hours and minutes.
pub fn duration(seconds: f32) -> String {
    let minutes = (seconds / 60.0).round().max(1.0) as u32;
    if minutes < 60 {
        tr!("routes.minutes", min = minutes)
    } else {
        tr!(
            "routes.hours",
            h = minutes / 60,
            min = format!("{:02}", minutes % 60)
        )
    }
}

/// A click on a way of sorting: the order in use turns round, another
/// starts going up.
pub fn sorted_by(sort: RouteSort, by: SortBy) -> RouteSort {
    let active = sort.by == by;
    RouteSort {
        by,
        descending: active && !sort.descending,
    }
}

/// What the choice of a road is to whoever looks at it.
pub struct RoutesPage {
    /// A page of the menu, with an account; else the way into a ride
    /// from where "try without an account" was, or the whole of a demo.
    pub with_account: bool,
    /// Where "back" goes; none in a demo, where the way out quits.
    pub back: Option<Screen>,
    pub subtitle: &'static str,
}

impl Menus {
    pub fn routes_page(&self, demo: bool) -> RoutesPage {
        let with_account = self.with_account(demo);
        let back = if with_account {
            Some(Screen::Menu)
        } else {
            self.tried_from
        };
        let subtitle = if with_account {
            t("routes.subtitle")
        } else if back.is_some() {
            t("routes.subtitle_try")
        } else {
            t("routes.subtitle_demo")
        };
        RoutesPage {
            with_account,
            back,
            subtitle,
        }
    }

    /// A ride is chosen: it comes back, with an account, to the menu (riding
    /// together and what is kept of a ride go by that), else to the choice
    /// of a road. A route first loads; the velodrome is there already.
    pub fn ride(&mut self, page: &RoutesPage, route: bool) {
        self.ride_from = if page.with_account {
            Screen::Menu
        } else {
            Screen::Routes
        };
        self.screen = if route { Screen::Loading } else { Screen::Ride };
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn route(name: &str, country: Option<&str>, length_m: f32, climb_m: f32) -> Found {
        Found {
            path: PathBuf::from(format!("{name}.json")),
            name: name.to_string(),
            length_m,
            climb_m,
            country: country.map(str::to_string),
            unpaved: None,
            author: None,
        }
    }

    fn found() -> Vec<Found> {
        vec![
            route("Tour du lac", Some("FR"), 12_000.0, 90.0),
            route("la Corniche", Some("ES-CT"), 44_000.0, 510.0),
            route("Col", Some("fr"), 8_000.0, 620.0),
            route("Meseta", Some("ES"), 60_000.0, 300.0),
            route("Txakoli", Some("ES-PV"), 30_000.0, 400.0),
            route("Fjord", Some("NO"), 20_000.0, 150.0),
            route("Ancien", None, 5_000.0, 20.0),
        ]
    }

    #[test]
    fn every_country_has_its_name() {
        for (_, key) in COUNTRIES {
            assert_ne!(t(key), *key);
        }
        assert_ne!(t(ELSEWHERE), ELSEWHERE);
        assert_eq!(t(HOME), "Listenbourg");
    }

    #[test]
    fn routes_are_filed_by_country() {
        let found = found();
        let listed = groups(&found, RouteSort::default(), |key| t(key).to_string());
        let names = |key: &str| -> Vec<&str> {
            listed
                .iter()
                .find(|group| group.key == key)
                .map(|group| group.routes.iter().map(|r| r.name.as_str()).collect())
                .unwrap_or_default()
        };
        let order: Vec<&str> = listed.iter().map(|group| t(group.key)).collect();
        assert_eq!(
            order,
            ["Listenbourg", "Catalogne", "Espagne", "France", "Ailleurs"]
        );
        assert!(names(HOME).is_empty());
        assert_eq!(names("country.catalonia"), ["la Corniche"]);
        assert_eq!(names("country.spain"), ["Meseta", "Txakoli"]);
        assert_eq!(names("country.france"), ["Col", "Tour du lac"]);
        assert_eq!(names(ELSEWHERE), ["Ancien", "Fjord"]);
        let alone = groups(&[], RouteSort::default(), |key| key.to_string());
        assert_eq!(alone.len(), 1);
        assert_eq!(alone[0].key, HOME);
    }

    #[test]
    fn the_country_looked_at_is_the_first_with_routes_or_the_picked_road_s() {
        let found = found();
        let name = |key: &'static str| t(key).to_string();
        let mut m = Menus::default();
        // Catalonia comes first by its name.
        assert_eq!(m.country(&found, name), "country.catalonia");
        assert_eq!(
            m.picked(&found, RouteSort::default(), name),
            Pick::Route(PathBuf::from("la Corniche.json"))
        );
        // A road picked: its country, and it.
        let col = Pick::Route(PathBuf::from("Col.json"));
        m.pick_road(col.clone(), &found);
        assert_eq!(m.country(&found, name), "country.france");
        assert_eq!(m.picked(&found, RouteSort::default(), name), col);
        // Another country looked at: its first road.
        m.look_at("country.spain");
        assert_eq!(
            m.picked(&found, RouteSort::default(), name),
            Pick::Route(PathBuf::from("Meseta.json"))
        );
        // The velodrome's own.
        m.look_at(HOME);
        assert_eq!(
            m.picked(&found, RouteSort::default(), name),
            Pick::Velodrome
        );
        // Nothing on the computer: the velodrome.
        let alone = Menus::default();
        assert_eq!(alone.country(&[], name), HOME);
        assert_eq!(
            alone.picked(&[], RouteSort::default(), name),
            Pick::Velodrome
        );
    }

    #[test]
    fn a_road_that_went_is_no_longer_picked() {
        let found = found();
        let name = |key: &'static str| t(key).to_string();
        let mut m = Menus::default();
        m.pick_road(Pick::Route(PathBuf::from("Gone.json")), &found);
        assert_eq!(m.country(&found, name), "country.catalonia");
        assert_eq!(
            m.picked(&found, RouteSort::default(), name),
            Pick::Route(PathBuf::from("la Corniche.json"))
        );
        // A country of which nothing is left: the first with routes.
        m.look_at("country.norway");
        assert_eq!(m.country(&found, name), "country.catalonia");
    }

    #[test]
    fn the_last_route_is_the_one_picked_else_the_latest_ride_s() {
        let found = found();
        let mut m = Menus::default();
        assert!(m.last_route(&found).is_none());
        let mut ride: rustine_net::activity::ActivitySummary = serde_json::from_str(
            r#"{"id":1,"started_at":0,"title":"x","elapsed_s":1,"moving_s":1,"distance_m":1,"climb_m":0}"#,
        )
        .unwrap();
        ride.route = Some("Meseta".to_string());
        m.rides.latest = Some(vec![ride]);
        assert_eq!(
            m.last_route(&found).map(|f| f.name.as_str()),
            Some("Meseta")
        );
        m.pick_road(Pick::Route(PathBuf::from("Col.json")), &found);
        assert_eq!(m.last_route(&found).map(|f| f.name.as_str()), Some("Col"));
    }

    #[test]
    fn a_ride_s_time_is_said_in_minutes_or_hours() {
        assert_eq!(duration(3125.0), "52 min");
        assert_eq!(duration(4500.0), "1 h 15");
        assert_eq!(duration(7230.0), "2 h 01");
        assert_eq!(duration(5.0), "1 min");
    }

    #[test]
    fn a_community_route_is_filed_apart() {
        let mut found = found();
        found[0].author = Some("Léa".to_string());
        let listed = groups(&found, RouteSort::default(), |key| t(key).to_string());
        let last = listed.last().unwrap();
        assert_eq!(last.key, COMMUNITY);
        assert_eq!(last.routes[0].name, "Tour du lac");
        let france = listed.iter().find(|g| g.key == "country.france").unwrap();
        assert_eq!(france.routes.len(), 1);
        // Picked, it is looked at in its tab.
        let mut m = Menus::default();
        m.pick_road(Pick::Route(PathBuf::from("Tour du lac.json")), &found);
        assert_eq!(m.country(&found, |key| t(key).to_string()), COMMUNITY);
    }

    #[test]
    fn routes_are_sorted_within_their_country() {
        let found = vec![
            route("b", Some("FR"), 30_000.0, 100.0),
            route("C", Some("FR"), 10_000.0, 300.0),
            route("a", Some("FR"), 20_000.0, 200.0),
        ];
        let order = |by, descending| -> String {
            groups(&found, RouteSort { by, descending }, |key| key.to_string())
                .iter()
                .find(|group| group.key == "country.france")
                .map(|group| group.routes.iter().map(|r| r.name.as_str()).collect())
                .unwrap_or_default()
        };
        assert_eq!(order(SortBy::Name, false), "abC");
        assert_eq!(order(SortBy::Name, true), "Cba");
        assert_eq!(order(SortBy::Distance, false), "Cab");
        assert_eq!(order(SortBy::Distance, true), "baC");
        assert_eq!(order(SortBy::Climb, false), "baC");
        assert_eq!(order(SortBy::Climb, true), "Cab");
        // A click on the order in use turns it round.
        let name = RouteSort::default();
        assert!(sorted_by(name, name.by).descending);
        assert!(!sorted_by(name, SortBy::Climb).descending);
    }
}
