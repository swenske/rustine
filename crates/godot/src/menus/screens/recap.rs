//! What a ride over came to (`rustine_game::menus::recap`): a page of its
//! own after a ride (`Screen::RideDone`), and the same part under a
//! session's summary (`training::done`). What it adds up to; the power,
//! the heart, the cadence and the speed, each its mean, highest and
//! lowest; the ride's chart, as its page draws it; what it achieved.

use godot::classes::control::SizeFlags;
use godot::classes::{GridContainer, VBoxContainer};
use godot::obj::{Gd, NewAlloc};
use rustine_game::i18n::t;
use rustine_game::menus::Screen;
use rustine_game::menus::achievements::{name, standing};
use rustine_game::menus::recap::{Reached, Recap};
use rustine_game::trn;

use super::super::Action;
use super::super::ui::{
    ACCENT, Actions, SOFT, Shell, TEXT, column, primary, row, spring, strong, word,
};
use super::{Context, card, figure, heading, muted};

/// The page of a ride over.
pub fn page(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let mut shell = Shell::new(true, false);
    let Some(recap) = &m.recap else {
        return shell;
    };
    let (mut panel, mut inside) = card(12);
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    let b = &mut inside;
    heading(b, t("recap.title"));
    b.add_child(&strong(&recap.title, 30, TEXT));
    section(b, context, recap, false);
    muted(b, t("recap.kept"));
    let mut r = row();
    r.add_child(&primary(
        t("recap.continue"),
        true,
        actions,
        Action::Go(Screen::Menu),
    ));
    r.add_child(&spring());
    b.add_child(&r);
    shell.body.add_child(&panel);
    shell
}

/// What the ride came to, in `b`: under a heading of its own where it
/// follows a session's summary (`headed`).
pub fn section(b: &mut Gd<VBoxContainer>, context: &Context, recap: &Recap, headed: bool) {
    let m = context.menus;
    if headed {
        heading(b, t("recap.yours"));
    }
    // What it adds up to.
    let mut grid = GridContainer::new_alloc();
    grid.set_columns(4);
    grid.add_theme_constant_override("h_separation", 22);
    for (name, value, unit) in recap.figures() {
        figure(&mut grid, &value, unit, name);
    }
    b.add_child(&grid);
    // Its mean, highest and lowest: a column of names, then the three.
    let mut table = GridContainer::new_alloc();
    table.set_columns(4);
    table.add_theme_constant_override("h_separation", 40);
    table.add_theme_constant_override("v_separation", 6);
    table.add_child(&word("", 13, SOFT));
    for head in [t("recap.mean"), t("recap.max"), t("recap.min")] {
        table.add_child(&strong(head, 13, SOFT));
    }
    for spread in recap.spreads() {
        let mut name = word(spread.name, 17, TEXT);
        name.set_h_size_flags(SizeFlags::EXPAND_FILL);
        table.add_child(&name);
        for (value, colour) in [
            (&spread.mean, ACCENT),
            (&spread.max, TEXT),
            (&spread.min, TEXT),
        ] {
            let mut cell = row();
            cell.add_theme_constant_override("separation", 5);
            cell.add_child(&strong(value, 20, colour));
            cell.add_child(&word(spread.unit, 14, SOFT));
            table.add_child(&cell);
        }
    }
    b.add_child(&table);
    // How it went along: the ground, the power, the heart.
    super::rides::chart(b, &recap.samples);
    // What it achieved, once the server says.
    if !m.takes_achievements() {
        return;
    }
    match recap.reached(m.achievements.mine.as_ref()) {
        Reached::Waiting => muted(b, t("recap.reached_waiting")),
        Reached::Nothing => muted(b, t("recap.reached_none")),
        Reached::Got(reached) => {
            heading(b, &trn!("recap.reached", reached.len()));
            let mut badges = row();
            badges.add_theme_constant_override("separation", 28);
            for (key, tier) in reached {
                let mut one = row();
                one.add_theme_constant_override("separation", 12);
                let gold = m
                    .achievements
                    .mine
                    .as_ref()
                    .is_some_and(|mine| mine.got.iter().any(|g| g.key == key && g.gold));
                one.add_child(&super::achievements::badge(key, tier, gold, false, 60.0));
                let mut said = column(2);
                said.add_child(&strong(name(key, tier), 17, TEXT));
                if let Some(standing) = standing(key, tier) {
                    said.add_child(&word(&standing, 13, ACCENT));
                }
                one.add_child(&said);
                badges.add_child(&one);
            }
            badges.add_child(&spring());
            b.add_child(&badges);
        }
    }
}
