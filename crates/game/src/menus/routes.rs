//! Where to ride: the routes of this computer, country by country, and
//! the velodrome in its own.

use crate::config::{RouteSort, SortBy};
use crate::i18n::t;
use crate::route::Found;

use super::{Menus, Screen};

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
/// "elsewhere" last.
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
        let key = country_key(route.country.as_deref());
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
        let with_account = !demo && self.user.is_some() && self.tried_from.is_none();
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
