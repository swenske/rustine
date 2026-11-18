//! The Vestiaire: the colours of the rider, tried on at once, and the
//! cyclist's weight. The page keeps to the left: the rider turns on the
//! right, in the world, not blurred.

use godot::builtin::Vector2;
use godot::classes::{CenterContainer, HFlowContainer, OptionButton, SpinBox, StyleBoxFlat};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::config::DEFAULT_WEIGHT_KG;
use rustine_game::i18n::{countries, t};
use rustine_game::menus::locker::{Part, WEIGHT_KG};
use rustine_game::news;

use super::super::Action;
use super::super::ui::{
    Actions, PAPER, SOFT, Shell, TEXT, badge, button, keyed, link, primary, rgb, row, word,
};
use super::{Context, card, error, muted, spinner};
use crate::flags;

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

/// The countries to say one's own from, none first, the one said picked.
fn country_picker(current: Option<&str>, actions: &Actions) -> Gd<OptionButton> {
    let mut picker = OptionButton::new_alloc();
    let mut codes: Vec<Option<&'static str>> = vec![None];
    picker.add_item(t("locker.country_none"));
    // Each with its flag, small.
    picker.add_theme_constant_override("icon_max_width", 28);
    if let Some(mut list) = picker.get_popup() {
        list.add_theme_constant_override("icon_max_width", 28);
    }
    for (code, name) in countries() {
        match flags::flag(code) {
            Some(flag) => picker.add_icon_item(&flag, name),
            None => picker.add_item(name),
        }
        codes.push(Some(code));
    }
    let at = codes.iter().position(|code| *code == current).unwrap_or(0);
    picker.select(at as i32);
    let actions = actions.clone();
    picker.signals().item_selected().connect(move |k: i64| {
        if let Some(code) = codes.get(k as usize) {
            actions.borrow_mut().push(Action::RiderCountry(*code));
        }
    });
    keyed(picker, "country")
}

pub fn locker(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let busy = m.busy();
    let mut look = context.config.appearance.unwrap_or_default();
    let weight = context.config.weight_kg.unwrap_or(DEFAULT_WEIGHT_KG);
    let mut shell = Shell::new(true, true);
    let (panel, mut inside) = card(6);
    let b = &mut inside;
    b.add_child(&word(t("locker.subtitle"), 17, SOFT));
    for part in Part::ALL {
        muted(b, part.label());
        b.add_child(&swatches(part, part.of(&mut look).0, actions));
    }
    let mut r = row();
    r.add_child(&word(t("locker.weight"), 15, SOFT));
    let mut kg = SpinBox::new_alloc();
    kg.set_min(f64::from(WEIGHT_KG.0));
    kg.set_max(f64::from(WEIGHT_KG.1));
    kg.set_step(1.0);
    kg.set_value_no_signal(f64::from(weight.round()));
    kg.set_suffix("kg");
    let typed = actions.clone();
    kg.signals()
        .value_changed()
        .connect(move |value: f64| typed.borrow_mut().push(Action::Weight(value as f32)));
    r.add_child(&keyed(kg, "weight"));
    b.add_child(&r);
    muted(b, t("locker.weight_note"));
    if m.user.is_some() {
        let mut r = row();
        r.add_child(&word(t("locker.country"), 15, SOFT));
        r.add_child(&country_picker(m.country.as_deref(), actions));
        if news::is_new(context.config, news::COUNTRY) {
            let mut dot = CenterContainer::new_alloc();
            dot.add_child(&badge(None));
            r.add_child(&dot);
        }
        b.add_child(&r);
        muted(b, t("locker.country_note"));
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
