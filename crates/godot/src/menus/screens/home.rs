//! The home page of an account: a word of welcome and the way to a ride,
//! what the last seven days add up to, and the latest rides.

use godot::builtin::{Color, Side, Vector2};
use godot::classes::control::{LayoutPreset, MouseFilter, SizeFlags};
use godot::classes::{Button, GridContainer, HBoxContainer, VBoxContainer};
use godot::obj::{Gd, NewAlloc};
use rustine_game::clock;
use rustine_game::i18n::{number, t, whole};
use rustine_game::menus::Screen;
use rustine_game::menus::rides::{Latest, brief, waiting, week};
use rustine_game::menus::routes::Pick;
use rustine_game::overview::Known;
use rustine_game::route::Found;
use rustine_game::{tr, trn};
use rustine_workout::plans::Item;

use super::super::Action;
use super::super::ui::{
    ACCENT, Actions, SOFT, STRONG_BUTTON, Shell, TEXT, button, paint, primary, row, spring, strong,
    text, word,
};
use super::profile::profile;
use super::{Context, card, figure, heading, line, muted, notice, spinner};

/// The routes the home page shows, as cards: the last ridden first.
const ROUTES_SHOWN: usize = 4;

/// The way to a whole list: a button as large as the one to ride, to be
/// seen from the bike, a step from the screen (but not the page's main
/// one, which the first move goes to).
fn to_all(caption: &str, actions: &Actions, action: Action) -> Gd<Button> {
    let mut b = button(caption, true, actions, action);
    paint(&mut b, ACCENT, 0xd9604a, Color::WHITE);
    b.set_theme_type_variation(STRONG_BUTTON);
    b.add_theme_font_size_override("font_size", 19);
    b.set_custom_minimum_size(Vector2::new(260.0, 0.0));
    b
}

/// A route as a card: its name, its figures, its profile; a click picks
/// it on the choice of a road.
fn route_card(context: &Context, route: &Found, actions: &Actions) -> Gd<Button> {
    let mut b = button(
        "",
        true,
        actions,
        Action::Select(Pick::Route(route.path.clone())),
    );
    let mut inside = VBoxContainer::new_alloc();
    inside.add_theme_constant_override("separation", 4);
    inside.set_mouse_filter(MouseFilter::IGNORE);
    // Its name, after what it is ridden on, once that is known.
    let mut head = HBoxContainer::new_alloc();
    head.add_theme_constant_override("separation", 10);
    head.set_mouse_filter(MouseFilter::IGNORE);
    if let Some(ground) = context.overviews.ground(route) {
        head.add_child(&super::ground::picto(Some(ground)));
    }
    let mut name = strong(&route.name, 18, TEXT);
    name.set_clip_text(true);
    name.set_h_size_flags(SizeFlags::EXPAND_FILL);
    head.add_child(&name);
    inside.add_child(&head);
    inside.add_child(&word(
        &tr!(
            "routes.detail",
            km = number(f64::from(route.length_m) / 1000.0, 1),
            climb = format!("{:.0}", route.climb_m)
        ),
        14,
        SOFT,
    ));
    if let Known::Read(overview) = context.overviews.of(route) {
        inside.add_child(&profile(overview, Vector2::new(300.0, 54.0), 40.0));
    }
    b.add_child(&inside);
    inside.set_anchors_preset(LayoutPreset::FULL_RECT);
    for (side, offset) in [
        (Side::LEFT, 16.0),
        (Side::TOP, 12.0),
        (Side::RIGHT, -16.0),
        (Side::BOTTOM, -10.0),
    ] {
        inside.set_offset(side, offset);
    }
    b.set_custom_minimum_size(Vector2::new(0.0, 128.0));
    b.set_h_size_flags(SizeFlags::EXPAND_FILL);
    b
}

pub fn home(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let mut shell = Shell::new(true, false);
    let b = &mut shell.body;
    // A route that would not load says why here, where it was asked.
    super::error(b, &m.error);

    let mut top = row();
    top.add_theme_constant_override("separation", 18);
    // The welcome, and the way to a ride.
    let (hero, mut inside) = card(12);
    let mut hero = hero;
    hero.set_h_size_flags(SizeFlags::EXPAND_FILL);
    hero.set_stretch_ratio(1.6);
    inside.add_child(&strong(&m.greeting(), 34, TEXT));
    // Back to the last route, or to the choice of one.
    let last = m.last_route(context.found);
    let (hint, go) = match last {
        Some(route) => (
            tr!("home.last_route", name = route.name),
            Action::Select(Pick::Route(route.path.clone())),
        ),
        None => (t("home.ride_hint").to_string(), Action::Go(Screen::Routes)),
    };
    inside.add_child(&text(&hint, 18, SOFT));
    notice(&mut inside, context, actions);
    if let Some(words) = waiting(context.waiting) {
        muted(&mut inside, &words);
    }
    // The session of the day, where the rider follows a plan.
    let planned = rustine_game::menus::training::following(context.config)
        .and_then(|f| rustine_game::menus::training::home_line(f, context.now));
    if let Some((line, _, today)) = &planned {
        inside.add_child(&text(line, 18, if *today { ACCENT } else { SOFT }));
    }
    let mut r = row();
    let mut ride = primary(t("menu.ride"), true, actions, go);
    ride.set_h_size_flags(SizeFlags::SHRINK_BEGIN);
    ride.set_custom_minimum_size(Vector2::new(260.0, 0.0));
    r.add_child(&ride);
    if let Some((_, item, _)) = planned {
        let action = match item {
            Item::Session(key) => Action::PlanSession(key),
            Item::Test => Action::FitnessTest(true),
        };
        r.add_child(&to_all(t("home.plan_go"), actions, action));
    }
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

    // What all the members rode, where the server says.
    if let Some(all) = &m.stats {
        let (mut panel, mut inside) = card(10);
        panel.set_h_size_flags(SizeFlags::EXPAND_FILL);
        heading(&mut inside, t("home.everyone"));
        let mut grid = GridContainer::new_alloc();
        grid.set_columns(2);
        grid.add_theme_constant_override("h_separation", 24);
        grid.add_theme_constant_override("v_separation", 12);
        figure(
            &mut grid,
            &whole(f64::from(all.members)),
            "",
            &trn!("home.members", u64::from(all.members)),
        );
        figure(
            &mut grid,
            &whole(all.distance_m / 1000.0),
            "km",
            t("activity.distance"),
        );
        figure(&mut grid, &whole(all.climb_m), "m", t("activity.climb"));
        figure(
            &mut grid,
            &whole(all.moving_s as f64 / 3600.0),
            "h",
            t("home.riding_time"),
        );
        inside.add_child(&grid);
        top.add_child(&panel);
    }
    b.add_child(&top);

    // Those followed who ride now: where, how far along, how fast, and
    // the way to ride beside them where this computer has their road.
    if !m.people.riding.is_empty() {
        use rustine_game::join::{Place, brief, place_of};
        let (panel, mut inside) = card(8);
        heading(&mut inside, t("home.riding_now"));
        for riding in &m.people.riding {
            let place = place_of(riding, context.found);
            let mut one = row();
            one.add_theme_constant_override("separation", 14);
            one.add_child(&super::avatar::avatar(
                context,
                &riding.rider.username,
                &riding.rider.display_name,
                34.0,
            ));
            let mut name = strong(&riding.rider.display_name, 19, TEXT);
            name.set_custom_minimum_size(Vector2::new(220.0, 0.0));
            name.set_clip_text(true);
            one.add_child(&name);
            let mut words = word(&brief(riding, place), 17, SOFT);
            words.set_h_size_flags(SizeFlags::EXPAND_FILL);
            words.set_clip_text(true);
            one.add_child(&words);
            if place != Place::Elsewhere {
                let mut join = to_all(
                    t("home.join"),
                    actions,
                    Action::Join(riding.rider.username.clone()),
                );
                join.set_custom_minimum_size(Vector2::new(180.0, 0.0));
                one.add_child(&super::super::ui::keyed(
                    join,
                    &format!("join {}", riding.rider.username),
                ));
            }
            inside.add_child(&one);
        }
        b.add_child(&panel);
    }

    // The rides with friends to come: when, where, who asks, and what
    // the player may do about each now.
    if rustine_game::meetup::listed(&m.people.meetups)
        .next()
        .is_some()
    {
        use rustine_game::join::Place;
        use rustine_game::meetup::{Offer, about, listed, offer, place_of, when};
        let (panel, mut inside) = card(8);
        heading(&mut inside, t("home.meetups"));
        for meetup in listed(&m.people.meetups) {
            let here = place_of(meetup, context.found) != Place::Elsewhere;
            let mut one = row();
            one.add_theme_constant_override("separation", 14);
            let mut title = strong(&meetup.title, 19, TEXT);
            title.set_custom_minimum_size(Vector2::new(260.0, 0.0));
            title.set_clip_text(true);
            one.add_child(&title);
            one.add_child(&word(&when(meetup), 17, TEXT));
            let mut words = word(&about(meetup), 17, SOFT);
            words.set_h_size_flags(SizeFlags::EXPAND_FILL);
            words.set_clip_text(true);
            one.add_child(&words);
            if meetup.together {
                one.add_child(&word(t("home.meetup_together"), 15, ACCENT));
            }
            let pressed = |caption: &str, action: Action, key: &str| {
                let mut b = to_all(caption, actions, action);
                b.set_custom_minimum_size(Vector2::new(180.0, 0.0));
                super::super::ui::keyed(b, &format!("meetup {key} {}", meetup.id))
            };
            match offer(meetup, here, context.now) {
                Offer::Answer => {
                    one.add_child(&pressed(
                        t("home.meetup_yes"),
                        Action::MeetupAnswer(meetup.id, true),
                        "yes",
                    ));
                    one.add_child(&pressed(
                        t("home.meetup_no"),
                        Action::MeetupAnswer(meetup.id, false),
                        "no",
                    ));
                }
                Offer::Go => {
                    one.add_child(&pressed(t("home.join"), Action::MeetupGo(meetup.id), "go"))
                }
                Offer::Going => one.add_child(&word(t("home.meetup_going"), 17, SOFT)),
                Offer::Missing => one.add_child(&word(t("home.meetup_missing"), 17, SOFT)),
            }
            inside.add_child(&one);
        }
        b.add_child(&panel);
    }

    // A few routes, the last ridden first.
    if !context.found.is_empty() {
        let mut head = row();
        head.add_child(&strong(&t("home.routes").to_uppercase(), 15, SOFT));
        head.add_child(&spring());
        head.add_child(&to_all(
            t("home.all_routes"),
            actions,
            Action::Go(Screen::Routes),
        ));
        b.add_child(&head);
        let mut routes: Vec<&Found> = last.into_iter().collect();
        let mut others: Vec<&Found> = context
            .found
            .iter()
            .filter(|f| last.is_none_or(|l| l.path != f.path))
            .collect();
        others.sort_by_key(|f| f.name.to_lowercase());
        routes.extend(others);
        let mut cards = row();
        cards.add_theme_constant_override("separation", 14);
        for route in routes.into_iter().take(ROUTES_SHOWN) {
            cards.add_child(&route_card(context, route, actions));
        }
        b.add_child(&cards);
    }

    // The latest rides, side by side.
    if m.keeps_rides() {
        let mut head = row();
        head.add_child(&strong(&t("menu.rides").to_uppercase(), 15, SOFT));
        head.add_child(&spring());
        head.add_child(&to_all(
            t("home.all_rides"),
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
