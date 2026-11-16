//! Where to ride: the velodrome, and this computer's routes, country by
//! country.

use rustine_game::config::SortBy;
use rustine_game::i18n::{number, t};
use rustine_game::menus::routes::{HOME, groups};
use rustine_game::tr;
use rustine_game::velodrome::LAP_M;

use super::super::Action;
use super::super::ui::{ACCENT, Actions, SOFT, Shell, button, link, rgb, row, word};
use super::{Context, card, heading, line, muted};

pub fn routes(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let page = m.routes_page(context.demo);
    let mut shell = Shell::new(true, false);
    let (mut panel, mut b) = card(10);
    panel.set_h_size_flags(godot::classes::control::SizeFlags::SHRINK_BEGIN);
    panel.set_custom_minimum_size(godot::builtin::Vector2::new(720.0, 0.0));
    muted(&mut b, page.subtitle);
    let sort = context.config.routes_sort.unwrap_or_default();
    let mut r = row();
    r.add_child(&word(t("routes.sort"), 14, SOFT));
    for (by, label) in [
        (SortBy::Name, t("routes.sort_name")),
        (SortBy::Distance, t("routes.sort_distance")),
        (SortBy::Climb, t("routes.sort_climb")),
    ] {
        // The order in use says which way it goes; a click on it turns
        // it round.
        let active = sort.by == by;
        let caption = match (active, sort.descending) {
            (false, _) => label.to_string(),
            (true, false) => format!("{label} ⬆"),
            (true, true) => format!("{label} ⬇"),
        };
        let mut choice = button(&caption, true, actions, Action::Sort(by));
        if active {
            choice.add_theme_color_override("font_color", rgb(ACCENT));
        }
        r.add_child(&choice);
    }
    b.add_child(&r);
    if let Some((done, total)) = context.fetching {
        muted(&mut b, &tr!("routes.fetching", done = done, total = total));
    }
    for group in groups(context.found, sort, |key| t(key).to_string()) {
        heading(&mut b, t(group.key));
        if group.key == HOME {
            let detail = tr!("routes.velodrome_detail", lap = format!("{LAP_M:.0}"));
            b.add_child(&line(
                t("routes.velodrome"),
                &detail,
                actions,
                Action::Ride(None),
            ));
        }
        for found in group.routes {
            let detail = tr!(
                "routes.detail",
                km = number(f64::from(found.length_m) / 1000.0, 1),
                climb = format!("{:.0}", found.climb_m)
            );
            b.add_child(&line(
                &found.name,
                &detail,
                actions,
                Action::Ride(Some(found.path.clone())),
            ));
        }
    }
    if context.found.is_empty() {
        muted(&mut b, t("routes.none"));
    }
    let mut r = row();
    r.add_child(&link(
        t("routes.open_folder"),
        14,
        actions,
        Action::OpenRoutesFolder,
    ));
    b.add_child(&r);
    shell.body.add_child(&panel);
    shell
}
