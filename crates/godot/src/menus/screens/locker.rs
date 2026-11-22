//! The Vestiaire: the colours of the rider, tried on at once (the weight
//! and the country are the profile's). The page keeps to the left: the
//! rider turns on the right, in the world, not blurred.

use godot::builtin::Vector2;
use godot::classes::{CenterContainer, HFlowContainer, StyleBoxFlat};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::i18n::t;
use rustine_game::menus::locker::Part;
use rustine_game::news;

use super::super::Action;
use super::super::ui::{
    Actions, PAPER, SOFT, Shell, TEXT, badge, button, link, primary, rgb, row, word,
};
use super::{Context, card, error, muted, spinner};

/// A row of colours to pick one from: each a round swatch, the one worn
/// ringed.
fn swatches(part: Part, current: u32, actions: &Actions) -> Gd<HFlowContainer> {
    let mut flow = HFlowContainer::new_alloc();
    flow.add_theme_constant_override("h_separation", 6);
    flow.add_theme_constant_override("v_separation", 6);
    for &hex in part.palette() {
        let mut swatch = button("", true, actions, Action::Colour(part, hex));
        let chosen = current == hex;
        for name in ["normal", "hover", "pressed"] {
            let mut style = StyleBoxFlat::new_gd();
            style.set_bg_color(rgb(hex));
            style.set_corner_radius_all(13);
            style.set_border_width_all(if chosen { 3 } else { 1 });
            style.set_border_color(rgb(if chosen { PAPER } else { 0x6a6d86 }));
            swatch.add_theme_stylebox_override(name, &style);
        }
        swatch.set_custom_minimum_size(Vector2::new(26.0, 26.0));
        flow.add_child(&swatch);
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
    for part in Part::ALL {
        if part == Part::Bottle && news::is_new(context.config, news::BOTTLE) {
            // New: its name with a red dot.
            let mut r = row();
            r.add_child(&word(part.label(), 14, SOFT));
            let mut dot = CenterContainer::new_alloc();
            dot.add_child(&badge(None));
            r.add_child(&dot);
            b.add_child(&r);
        } else {
            muted(b, part.label());
        }
        b.add_child(&swatches(part, part.of(&mut look).0, actions));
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
