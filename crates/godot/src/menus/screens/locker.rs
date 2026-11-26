//! The Vestiaire: the colours of the rider, tried on at once (the weight
//! and the country are the profile's). The page keeps to the left: the
//! rider turns on the right, in the world, not blurred.

use godot::builtin::Vector2;
use godot::classes::{CenterContainer, HFlowContainer, StyleBoxFlat, VBoxContainer};
use godot::meta::ToGodot;
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::i18n::t;
use rustine_game::menus::locker::{Group, Part, brakes_name, pattern_name};
use rustine_game::news;
use rustine_game::tr;
use rustine_net::appearance::{Brakes, Pattern};

use super::super::Action;
use super::super::ui::{
    Actions, FIRST, INK, PAPER, SOFT, Shell, TEXT, badge, button, keyed, link, paint, pin_badge,
    primary, rgb, row, word,
};
use super::{Context, card, error, muted, spinner};

/// A row of colours to pick one from: each a round swatch, the one worn
/// ringed.
fn swatches(part: Part, current: u32, actions: &Actions) -> Gd<HFlowContainer> {
    let mut flow = HFlowContainer::new_alloc();
    flow.add_theme_constant_override("h_separation", 6);
    flow.add_theme_constant_override("v_separation", 6);
    let count = part.palette().len();
    for (k, &hex) in part.palette().iter().enumerate() {
        let mut swatch = button("", true, actions, Action::Colour(part, hex));
        let chosen = current == hex;
        swatch.set_accessibility_name(&if chosen {
            tr!("a11y.colour_worn", k = k + 1, n = count)
        } else {
            tr!("a11y.colour", k = k + 1, n = count)
        });
        for name in ["normal", "hover", "pressed"] {
            let mut style = StyleBoxFlat::new_gd();
            style.set_bg_color(rgb(hex));
            style.set_corner_radius_all(13);
            style.set_border_width_all(if chosen { 3 } else { 1 });
            style.set_border_color(rgb(if chosen { PAPER } else { 0x6a6d86 }));
            swatch.add_theme_stylebox_override(name, &style);
        }
        swatch.set_custom_minimum_size(Vector2::new(26.0, 26.0));
        flow.add_child(&keyed(swatch, &format!("colour_{part:?}_{hex:06x}")));
    }
    flow
}

pub fn locker(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let busy = m.busy();
    let mut look = context.config.appearance.unwrap_or_default();
    let mut shell = Shell::new(true, true);
    let (panel, mut inside) = card(6);
    let b = &mut inside;
    b.add_child(&word(t("locker.subtitle"), 17, SOFT));
    let new_kit = news::is_new(context.config, news::KIT);
    let new_bottle = news::is_new(context.config, news::BOTTLE);
    let is_new =
        |part: Part| (part.is_new_kit() && new_kit) || (part == Part::Bottle && new_bottle);
    // Its pages, a tab each; a red dot on one that holds something new.
    let mut tabs = row();
    for group in Group::ALL {
        let mut tab = button(group.label(), true, actions, Action::LockerGroup(group));
        if group == m.locker_group {
            paint(&mut tab, PAPER, PAPER, rgb(INK));
            // From the bike, the first move comes onto the page's tab.
            tab.set_meta(FIRST, &true.to_variant());
        }
        let new =
            group.parts().iter().any(|&part| is_new(part)) || (new_kit && group == Group::Bike);
        if new {
            pin_badge(&mut tab, None);
        }
        tabs.add_child(&keyed(tab, &format!("locker_{group:?}")));
    }
    b.add_child(&tabs);
    // A name, with a red dot while it is new.
    let title = |b: &mut Gd<VBoxContainer>, words: &str, new: bool| {
        if new {
            let mut r = row();
            r.add_child(&word(words, 14, SOFT));
            let mut dot = CenterContainer::new_alloc();
            dot.add_child(&badge(None));
            r.add_child(&dot);
            b.add_child(&r);
        } else {
            muted(b, words);
        }
    };
    // A choice of several, the one chosen lit.
    let choices =
        |b: &mut Gd<VBoxContainer>, words: &str, options: Vec<(String, String, Action, bool)>| {
            title(b, words, new_kit);
            let mut flow = HFlowContainer::new_alloc();
            flow.add_theme_constant_override("h_separation", 6);
            flow.add_theme_constant_override("v_separation", 6);
            for (name, key, action, chosen) in options {
                let mut choice = button(&name, true, actions, action);
                if chosen {
                    paint(&mut choice, PAPER, PAPER, rgb(INK));
                }
                flow.add_child(&keyed(choice, &key));
            }
            b.add_child(&flow);
        };
    for &part in m.locker_group.parts() {
        title(b, part.label(), is_new(part));
        b.add_child(&swatches(part, part.of(&mut look).0, actions));
        // The pattern under its colours, the brakes under the bike's.
        if part == Part::Jersey2 {
            // The polka dots are earned, as the best climber
            // (`achievements::Key::Climber`).
            let earned = m.achievements.mine.as_ref().is_some_and(|mine| {
                mine.got
                    .iter()
                    .any(|got| got.key == rustine_net::achievements::Key::Climber)
            });
            let options = Pattern::ALL
                .into_iter()
                .filter(|p| *p != Pattern::PolkaDots || earned || look.pattern == *p)
                .map(|p| {
                    let key = format!("pattern_{p:?}");
                    (
                        pattern_name(p).to_string(),
                        key,
                        Action::Pattern(p),
                        look.pattern == p,
                    )
                })
                .collect();
            choices(b, t("locker.pattern"), options);
            if !earned && m.takes_achievements() {
                b.add_child(&word(t("locker.pattern_earned"), 14, SOFT));
            }
        }
        if part == Part::Wheels {
            let options = Brakes::ALL
                .into_iter()
                .map(|k| {
                    let key = format!("brakes_{k:?}");
                    (
                        brakes_name(k).to_string(),
                        key,
                        Action::Brakes(k),
                        look.brakes == k,
                    )
                })
                .collect();
            choices(b, t("locker.brakes"), options);
        }
    }
    // The weight and the country are the profile's.
    if m.takes_profiles() {
        let mut r = row();
        r.add_child(&link(
            t("locker.to_profile"),
            16,
            actions,
            Action::OpenProfile,
        ));
        b.add_child(&r);
    }
    if let Some(notice) = &m.notice {
        b.add_child(&word(notice, 18, TEXT));
    }
    error(b, &m.error);
    b.add_child(&primary(
        t("locker.save"),
        !busy,
        actions,
        Action::SaveLocker,
    ));
    let mut r = row();
    r.add_child(&link(t("common.back"), 18, actions, Action::BackToMenu));
    b.add_child(&r);
    if busy {
        spinner(b, "");
    }
    shell.body.add_child(&panel);
    shell
}
