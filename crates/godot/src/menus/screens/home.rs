//! The home page of an account: a word of welcome and the way to a ride,
//! what the last seven days add up to, and the latest rides.

use godot::builtin::Vector2;
use godot::classes::control::SizeFlags;
use godot::classes::{GridContainer, HBoxContainer, VBoxContainer};
use godot::obj::{Gd, NewAlloc};
use rustine_game::clock;
use rustine_game::i18n::{number, t};
use rustine_game::menus::Screen;
use rustine_game::menus::rides::{Latest, brief, waiting, week};
use rustine_game::{tr, trn};

use super::super::Action;
use super::super::ui::{
    Actions, SOFT, Shell, TEXT, link, primary, row, spring, strong, text, word,
};
use super::{Context, card, heading, line, muted, notice, spinner};

/// A figure of the week: its value large, its name under it.
fn figure(grid: &mut Gd<GridContainer>, value: &str, unit: &str, name: &str) {
    let mut cell = VBoxContainer::new_alloc();
    cell.add_theme_constant_override("separation", 0);
    let mut r = HBoxContainer::new_alloc();
    r.add_theme_constant_override("separation", 6);
    r.add_child(&strong(value, 30, TEXT));
    if !unit.is_empty() {
        r.add_child(&word(unit, 16, SOFT));
    }
    cell.add_child(&r);
    cell.add_child(&word(name, 13, SOFT));
    cell.set_h_size_flags(SizeFlags::EXPAND_FILL);
    grid.add_child(&cell);
}

pub fn home(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let mut shell = Shell::new(true, false);
    let b = &mut shell.body;

    let mut top = row();
    top.add_theme_constant_override("separation", 18);
    // The welcome, and the way to a ride.
    let (hero, mut inside) = card(12);
    let mut hero = hero;
    hero.set_h_size_flags(SizeFlags::EXPAND_FILL);
    hero.set_stretch_ratio(1.6);
    let (title, _) = m.greeting(context.config);
    inside.add_child(&strong(&title, 34, TEXT));
    inside.add_child(&text(t("home.ride_hint"), 18, SOFT));
    notice(&mut inside, context, actions);
    if let Some(words) = waiting(context.waiting) {
        muted(&mut inside, &words);
    }
    let mut r = row();
    let mut ride = primary(t("menu.ride"), true, actions, Action::Go(Screen::Routes));
    ride.set_h_size_flags(SizeFlags::SHRINK_BEGIN);
    ride.set_custom_minimum_size(Vector2::new(260.0, 0.0));
    r.add_child(&ride);
    r.add_child(&spring());
    inside.add_child(&r);
    top.add_child(&hero);

    // What the week adds up to, where the server keeps rides.
    if m.keeps_rides() {
        let (mut panel, mut inside) = card(10);
        panel.set_h_size_flags(SizeFlags::EXPAND_FILL);
        heading(&mut inside, t("home.week"));
        match m.rides.latest.as_deref() {
            Some(list) => {
                let w = week(list, context.now);
                if w.rides == 0 {
                    muted(&mut inside, t("home.week_none"));
                } else {
                    let mut grid = GridContainer::new_alloc();
                    grid.set_columns(2);
                    grid.add_theme_constant_override("h_separation", 24);
                    grid.add_theme_constant_override("v_separation", 12);
                    figure(
                        &mut grid,
                        &w.rides.to_string(),
                        "",
                        &trn!("home.week_rides", w.rides),
                    );
                    figure(
                        &mut grid,
                        &number(f64::from(w.distance_m) / 1000.0, 1),
                        "km",
                        t("activity.distance"),
                    );
                    figure(&mut grid, &clock::span(w.moving_s), "", t("activity.time"));
                    figure(
                        &mut grid,
                        &format!("{:.0}", w.climb_m),
                        "m",
                        t("activity.climb"),
                    );
                    inside.add_child(&grid);
                }
            }
            None if m.rides.failed => muted(&mut inside, t("menu.rides_failed")),
            None => spinner(&mut inside, ""),
        }
        top.add_child(&panel);
    }
    b.add_child(&top);

    // The latest rides, side by side.
    if m.keeps_rides() {
        let mut head = row();
        head.add_child(&strong(&t("menu.rides").to_uppercase(), 15, SOFT));
        head.add_child(&spring());
        head.add_child(&link(
            t("home.all_rides"),
            15,
            actions,
            Action::Go(Screen::Rides),
        ));
        b.add_child(&head);
        match m.rides.latest() {
            Latest::None => muted(b, t("menu.rides_none")),
            Latest::Failed => muted(b, t("menu.rides_failed")),
            Latest::Waiting => spinner(b, ""),
            Latest::Rides(list) => {
                let mut cards = row();
                cards.add_theme_constant_override("separation", 14);
                for ride in list {
                    let mut one = line(
                        &ride.title,
                        &brief(ride),
                        actions,
                        Action::OpenRide(ride.id),
                    );
                    one.set_custom_minimum_size(Vector2::new(0.0, 74.0));
                    cards.add_child(&one);
                }
                b.add_child(&cards);
            }
        }
    } else {
        muted(b, &tr!("home.no_rides", name = m.server_name()));
    }
    shell
}
