//! The rider's profile (`rustine_game::menus::profile`): their picture,
//! their names and the name others see, where they ride and their page
//! at Strava, on the left; the language, the country and the weight on
//! the right. And another rider's card, over any page.

use godot::classes::control::SizeFlags;
use godot::classes::line_edit::VirtualKeyboardType;
use godot::classes::{OptionButton, SpinBox, VBoxContainer};
use godot::meta::ToGodot;
use godot::obj::{Gd, NewAlloc};
use rustine_game::config::DEFAULT_WEIGHT_KG;
use rustine_game::i18n::{self, Lang, countries, t};
use rustine_game::menus::locker::WEIGHT_KG;
use rustine_game::menus::profile::Card;
use rustine_game::menus::rides::day_of;
use rustine_game::tr;

use super::super::ui::{
    AT_ONCE, Actions, Panel, SOFT, Shell, TEXT, button, keyed, link, primary, row, spring, strong,
    word,
};
use super::super::{Action, Field};
use super::avatar::avatar;
use super::{Context, card, error, heading, input, muted, spinner};
use crate::flags;

/// The rider's weight, kilograms, changed as it is typed (the profile's,
/// and a first start's way round).
pub(super) fn weight_box(context: &Context, actions: &Actions) -> Gd<SpinBox> {
    let mut kg = SpinBox::new_alloc();
    kg.set_min(f64::from(WEIGHT_KG.0));
    kg.set_max(f64::from(WEIGHT_KG.1));
    kg.set_step(1.0);
    let weight = context.config.weight_kg.unwrap_or(DEFAULT_WEIGHT_KG);
    kg.set_value_no_signal(f64::from(weight.round()));
    kg.set_suffix("kg");
    let typed = actions.clone();
    kg.signals()
        .value_changed()
        .connect(move |value: f64| typed.borrow_mut().push(Action::Weight(value as f32)));
    keyed(kg, "weight")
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

/// The game's languages, by their own names, the one spoken picked.
fn language_picker(actions: &Actions) -> Gd<OptionButton> {
    let mut picker = OptionButton::new_alloc();
    for lang in Lang::ALL {
        picker.add_item(lang.name());
    }
    let at = Lang::ALL
        .iter()
        .position(|lang| *lang == i18n::language())
        .unwrap_or(0);
    picker.select(at as i32);
    let actions = actions.clone();
    picker.signals().item_selected().connect(move |k: i64| {
        if let Some(lang) = Lang::ALL.get(k as usize) {
            actions.borrow_mut().push(Action::Language(*lang));
        }
    });
    keyed(picker, "language")
}

pub fn profile(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let busy = m.busy();
    let mut shell = Shell::new(true, false);
    let Some(user) = &m.user else {
        return shell;
    };
    let form = &m.profile;
    let mut columns = row();
    columns.add_theme_constant_override("separation", 18);

    // Who they are.
    let (mut panel, mut inside) = card(10);
    panel.set_h_size_flags(SizeFlags::EXPAND_FILL);
    panel.set_stretch_ratio(1.5);
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    let b = &mut inside;
    let mut top = row();
    top.add_theme_constant_override("separation", 18);
    top.add_child(&avatar(context, &user.username, &user.display_name, 96.0));
    let mut said = super::super::ui::column(6);
    said.add_child(&strong(&user.display_name, 26, TEXT));
    said.add_child(&word(&m.who(context.config), 15, SOFT));
    let mut r = row();
    r.add_child(&button(
        t("profile.choose_avatar"),
        !busy,
        actions,
        Action::ChooseAvatar,
    ));
    if user.avatar.is_some() {
        r.add_child(&button(
            t("profile.remove_avatar"),
            !busy,
            actions,
            Action::RemoveAvatar,
        ));
    }
    said.add_child(&r);
    top.add_child(&said);
    b.add_child(&top);
    muted(b, t("profile.avatar_hint"));
    let mut names = row();
    names.add_theme_constant_override("separation", 14);
    for (field, label, value) in [
        (Field::FirstName, t("profile.first_name"), &form.first_name),
        (Field::LastName, t("profile.last_name"), &form.last_name),
    ] {
        let mut half = super::super::ui::column(4);
        half.set_h_size_flags(SizeFlags::EXPAND_FILL);
        input(&mut half, actions, field, label, value, false, "", None);
        names.add_child(&half);
    }
    b.add_child(&names);
    muted(b, t("profile.names_hint"));
    input(
        b,
        actions,
        Field::ProfileName,
        t("profile.display_name"),
        &form.display_name,
        false,
        "",
        None,
    );
    match user.rename_from {
        Some(from) => muted(b, &tr!("profile.rename_from", day = day_of(from, None))),
        None => muted(b, t("profile.display_name_hint")),
    }
    input(
        b,
        actions,
        Field::Region,
        t("profile.region"),
        &form.region,
        false,
        t("profile.region_hint"),
        None,
    );
    input(
        b,
        actions,
        Field::StravaUrl,
        t("profile.strava"),
        &form.strava_url,
        false,
        "https://www.strava.com/athletes/…",
        None,
    );
    muted(b, t("profile.strava_hint"));
    columns.add_child(&panel);

    // How the game speaks to them, and what it knows of them.
    let (mut panel, mut inside) = card(10);
    panel.set_h_size_flags(SizeFlags::EXPAND_FILL);
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    let b = &mut inside;
    heading(b, t("profile.language"));
    b.add_child(&language_picker(actions));
    heading(b, t("locker.country"));
    b.add_child(&country_picker(m.country.as_deref(), actions));
    muted(b, t("locker.country_note"));
    heading(b, t("locker.weight"));
    let mut r = row();
    r.add_child(&weight_box(context, actions));
    r.add_child(&spring());
    b.add_child(&r);
    muted(b, t("locker.weight_note"));
    pin(b, context, actions);
    // The FTP and the heart, on a page of their own.
    if m.takes_fitness() {
        heading(b, t("fitness.title"));
        let mut open = button(t("fitness.open"), !busy, actions, Action::OpenFitness);
        if rustine_game::news::on(context.config, rustine_game::menus::Screen::Fitness) {
            super::super::ui::pin_badge(&mut open, None);
        }
        let mut r = row();
        r.add_child(&keyed(open, "fitness"));
        r.add_child(&spring());
        b.add_child(&r);
    }
    // What they achieve, on a page of its own.
    if m.takes_achievements() {
        heading(b, t("achievements.title"));
        let mut open = button(
            t("achievements.open"),
            !busy,
            actions,
            Action::OpenAchievements,
        );
        if m.new_achievements(context.config) {
            super::super::ui::pin_badge(&mut open, None);
        }
        let mut r = row();
        r.add_child(&keyed(open, "achievements"));
        r.add_child(&spring());
        b.add_child(&r);
    }
    columns.add_child(&panel);
    shell.body.add_child(&columns);

    let mut r = row();
    r.add_child(&primary(
        t("profile.save"),
        !busy,
        actions,
        Action::SaveProfile,
    ));
    // On the left: the devices' corner keeps the right.
    r.add_child(&button(t("menu.log_out"), !busy, actions, Action::LogOut));
    r.add_child(&link(t("common.back"), 18, actions, Action::BackToMenu));
    if let Some(notice) = &m.notice {
        r.add_child(&word(notice, 17, TEXT));
    }
    r.add_child(&spring());
    shell.body.add_child(&r);
    error(&mut shell.body, &m.error);
    if busy {
        spinner(&mut shell.body, "");
    }
    shell
}

/// The code asked before anyone rides as them on this computer: given
/// (typed twice), changed or taken away.
fn pin(b: &mut Gd<VBoxContainer>, context: &Context, actions: &Actions) {
    let m = context.menus;
    let busy = m.busy();
    heading(b, t("pin.title"));
    muted(b, t("pin.about"));
    let mut r = row();
    match &m.pin_form {
        Some(form) => {
            for (field, label, value, submit) in [
                (Field::NewPin, t("pin.new"), &form.first, None),
                (
                    Field::NewPinAgain,
                    t("pin.again"),
                    &form.again,
                    Some(Action::SavePin),
                ),
            ] {
                let mut edit = super::super::ui::field(
                    b,
                    label,
                    value,
                    true,
                    "",
                    &format!("{field:?}"),
                    actions,
                    move |text| Action::Typed(field, text),
                    submit,
                );
                edit.set_max_length(4);
                edit.set_virtual_keyboard_type(VirtualKeyboardType::NUMBER);
                if field == Field::NewPin {
                    edit.set_meta(AT_ONCE, &true.to_variant());
                }
            }
            r.add_child(&button(t("pin.save"), !busy, actions, Action::SavePin));
            r.add_child(&button(
                t("common.cancel"),
                true,
                actions,
                Action::EditPin(false),
            ));
        }
        None if m.own_pin() => {
            r.add_child(&button(
                t("pin.change"),
                !busy,
                actions,
                Action::EditPin(true),
            ));
            r.add_child(&button(t("pin.remove"), !busy, actions, Action::RemovePin));
        }
        None => {
            let mut add = button(t("pin.add"), !busy, actions, Action::EditPin(true));
            if rustine_game::news::is_new(context.config, rustine_game::news::PIN) {
                super::super::ui::pin_badge(&mut add, None);
            }
            r.add_child(&keyed(add, "pin"));
        }
    }
    r.add_child(&spring());
    b.add_child(&r);
    muted(b, t("pin.caution"));
}

/// Another rider's card, over the page: their picture, their name, their
/// country and region, their page at Strava.
pub fn rider_card(context: &Context, actions: &Actions) -> Option<Panel> {
    let card = context.menus.card.as_ref()?;
    let (title, username) = match card {
        Card::Asking(username) | Card::Failed(username) => (username.clone(), username.clone()),
        Card::Got(card) => (card.rider.display_name.clone(), card.rider.username.clone()),
    };
    let mut panel = Panel::new(&title, &username);
    let b = &mut panel.body;
    match card {
        Card::Asking(_) => spinner(b, ""),
        Card::Failed(_) => muted(b, t("profile.card_failed")),
        Card::Got(card) => {
            let mut top = row();
            top.add_theme_constant_override("separation", 18);
            top.add_child(&avatar(
                context,
                &card.rider.username,
                &card.rider.display_name,
                128.0,
            ));
            let mut said = super::super::ui::column(6);
            if let Some(code) = card.rider.country.as_deref() {
                let mut place = row();
                if let Some(flag) = flags::flag(code) {
                    let mut picture = godot::classes::TextureRect::new_alloc();
                    picture.set_texture(&flag);
                    picture.set_expand_mode(godot::classes::texture_rect::ExpandMode::IGNORE_SIZE);
                    picture.set_stretch_mode(
                        godot::classes::texture_rect::StretchMode::KEEP_ASPECT_CENTERED,
                    );
                    picture.set_custom_minimum_size(godot::builtin::Vector2::new(27.0, 18.0));
                    place.add_child(&picture);
                }
                place.add_child(&word(i18n::country(code).unwrap_or(code), 17, TEXT));
                said.add_child(&place);
            }
            if let Some(region) = &card.region {
                said.add_child(&word(region, 17, SOFT));
            }
            if let Some(page) = &card.strava_url {
                said.add_child(&button(
                    t("profile.strava_page"),
                    true,
                    actions,
                    Action::OpenStrava(page.clone()),
                ));
            }
            top.add_child(&said);
            b.add_child(&top);
            // What they show of what they achieve.
            if let Some((_, shown)) = context
                .menus
                .achievements
                .of
                .as_ref()
                .filter(|(of, _)| *of == card.rider.username)
                && let Some(badges) =
                    super::achievements::on_card(&shown.showcase, shown.all.as_deref())
            {
                b.add_child(&badges);
            }
        }
    }
    let mut r = row();
    r.add_child(&spring());
    r.add_child(&primary(
        t("profile.close"),
        true,
        actions,
        Action::CloseCard,
    ));
    b.add_child(&r);
    Some(panel)
}
