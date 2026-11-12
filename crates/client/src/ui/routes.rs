//! Where to ride: the routes of this computer, country by country, and
//! the velodrome in its own.

use bevy::prelude::*;
use bevy_egui::egui::{self, RichText};

use super::theme::{Footer, FooterAction, INK, MUTED, card};
use super::{Ui, devices_panel};
use crate::Screen;
use crate::config::{Config, RouteSort, SortBy};
use crate::devices::Devices;
use crate::i18n::{number, t, tr};
use crate::ride::RideOrigin;
use crate::route::{self, Course, Found};
use crate::velodrome::LAP_M;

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
const HOME: &str = "country.listenbourg";
/// Where a route is filed when its file says nothing, or names a country
/// this build does not know.
const ELSEWHERE: &str = "country.elsewhere";

/// The text that names the country a code stands for.
fn country_key(code: Option<&str>) -> &'static str {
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

/// What a line of a list says: a name, and under it, smaller, what there
/// is to know about it.
pub(super) fn line(name: &str, detail: &str) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let text = |size: f32, color| egui::TextFormat {
        font_id: egui::FontId::proportional(size),
        color,
        ..Default::default()
    };
    job.append(name, 0.0, text(18.0, INK));
    job.append("\n", 0.0, text(6.0, INK));
    job.append(detail, 0.0, text(14.0, MUTED));
    job
}

/// The routes of one country, in the order asked for.
struct Group<'a> {
    /// The text that names the country.
    key: &'static str,
    routes: Vec<&'a Found>,
}

/// The routes country by country: the velodrome's first, even without a
/// route, then the others by their name (`name_of` words a country),
/// "elsewhere" last.
fn groups<'a>(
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

pub fn routes(
    ctx: &egui::Context,
    state: &mut Ui,
    config: &mut ResMut<Config>,
    course: &mut Course,
    devices: &Devices,
    origin: &mut RideOrigin,
    demo: bool,
    footer: &Footer,
    next: &mut NextState<Screen>,
    exit: &mut MessageWriter<AppExit>,
) -> Option<FooterAction> {
    // With an account, this is a page of the menu; without one, the way
    // into a ride from where "try without an account" was, or the whole
    // of a demo.
    let with_account = !demo && state.user.is_some() && state.tried_from.is_none();
    let back = if with_account {
        Some(Screen::Menu)
    } else {
        state.tried_from
    };
    let subtitle = if with_account {
        t("routes.subtitle")
    } else if back.is_some() {
        t("routes.subtitle_try")
    } else {
        t("routes.subtitle_demo")
    };
    let before = config.routes_sort.unwrap_or_default();
    let mut sort = before;
    let (mut chosen, mut ride, mut leave, mut quit, mut open) = (None, false, false, false, false);
    let action = card(ctx, t("routes.title"), subtitle, footer, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("routes.sort")).small().color(MUTED));
            for (by, label) in [
                (SortBy::Name, t("routes.sort_name")),
                (SortBy::Distance, t("routes.sort_distance")),
                (SortBy::Climb, t("routes.sort_climb")),
            ] {
                // The order in use says which way it goes; a click on it
                // turns it round.
                let active = sort.by == by;
                let text = match (active, sort.descending) {
                    (false, _) => label.to_string(),
                    (true, false) => format!("{label} ⬆"),
                    (true, true) => format!("{label} ⬇"),
                };
                if ui.selectable_label(active, text).clicked() {
                    sort = RouteSort {
                        by,
                        descending: active && !sort.descending,
                    };
                }
            }
        });
        if let Some((done, total)) = course.fetching {
            ui.label(
                RichText::new(tr!("routes.fetching", done = done, total = total))
                    .small()
                    .color(MUTED),
            );
        }
        for group in groups(&course.found, sort, |key| t(key).to_string()) {
            ui.add_space(6.0);
            ui.label(RichText::new(t(group.key)).strong().color(MUTED));
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                if group.key == HOME {
                    let detail = tr!("routes.velodrome_detail", lap = format!("{LAP_M:.0}"));
                    ride |= ui.button(line(t("routes.velodrome"), &detail)).clicked();
                }
                for found in group.routes {
                    let detail = tr!(
                        "routes.detail",
                        km = number(f64::from(found.length_m) / 1000.0, 1),
                        climb = format!("{:.0}", found.climb_m)
                    );
                    if ui.button(line(&found.name, &detail)).clicked() {
                        chosen = Some(found.path.clone());
                    }
                }
            });
        }
        ui.add_space(6.0);
        if course.found.is_empty() {
            ui.label(RichText::new(t("routes.none")).small().color(MUTED));
        }
        // The way out before the devices: on a small screen they are below
        // what shows.
        ui.horizontal(|ui| {
            match back {
                Some(_) => leave = ui.button(t("common.back")).clicked(),
                None => quit = ui.button(t("menu.quit")).clicked(),
            }
            open = ui
                .link(RichText::new(t("routes.open_folder")).small())
                .clicked();
        });
        if !with_account {
            ui.add_space(4.0);
            devices_panel(ui, devices);
        }
    });
    if sort != before {
        config.routes_sort = Some(sort);
        let _ = config.save();
    }
    if open {
        route::show_routes_dir();
    }
    if ride || chosen.is_some() {
        course.chosen = chosen;
        // A ride with an account comes back to the menu, like any other:
        // riding together and what is kept of a ride go by that.
        *origin = RideOrigin(if with_account {
            Screen::Menu
        } else {
            Screen::Routes
        });
        next.set(Screen::Ride);
    } else if let Some(screen) = back.filter(|_| leave) {
        next.set(screen);
    } else if quit {
        exit.write(AppExit::Success);
    }
    action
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
        // The velodrome's country comes first, with or without a route;
        // then the others by their name; what is from nowhere known, last.
        let order: Vec<&str> = listed.iter().map(|group| t(group.key)).collect();
        assert_eq!(
            order,
            ["Listenbourg", "Catalogne", "Espagne", "France", "Ailleurs"]
        );
        assert!(names(HOME).is_empty());
        // Catalonia is not Spain; another region of Spain is.
        assert_eq!(names("country.catalonia"), ["la Corniche"]);
        assert_eq!(names("country.spain"), ["Meseta", "Txakoli"]);
        // Codes are read whatever their case.
        assert_eq!(names("country.france"), ["Col", "Tour du lac"]);
        assert_eq!(names(ELSEWHERE), ["Ancien", "Fjord"]);
        // Without any route, the velodrome still has its country.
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
    }
}
