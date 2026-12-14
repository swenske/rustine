//! What the rider achieves (`rustine_game::menus::achievements`): who sees
//! them at the top; then every one there is, a badge each, a hexagon like
//! the sun of the series' posters, in colour once reached (its tier
//! under it), grey with how far along it is before; those reached can go
//! on the rider's card, three at most; those reached since the player
//! last looked carry a red dot, and are named first. And a rider's
//! card's own.

use godot::builtin::{PackedVector2Array, Vector2};
use godot::classes::control::{MouseFilter, SizeFlags};
use godot::classes::{Control, GridContainer, Polygon2D};
use godot::global::HorizontalAlignment;
use godot::obj::{Gd, NewAlloc};
use rustine_game::i18n::t;
use rustine_game::menus::achievements::{Shown1, all, name, progress, takes};
use rustine_game::tr;
use rustine_net::achievements::{Audience, Got, Key, SHOWCASE};

use super::super::Action;
use super::super::ui::{
    ACCENT, Actions, SOFT, Shell, TEXT, button, column, keyed, paint, pin_badge, rgb, row, spring,
    strong, text, word,
};
use super::{Context, card, error, heading, muted, spinner};

/// The badges' colours: those of the series, a group each.
const CORAL: u32 = 0xe8704f;
const ORANGE: u32 = 0xf4a261;
const GREEN: u32 = 0x2a9d8f;
const SAND: u32 = 0xe9dfc8;
const LOCKED: u32 = 0x4a4d66;
/// The souvenirs', a colour of their own.
const VIOLET: u32 = 0x8a6cc0;

/// A badge's colour, by what it is about.
fn colour(key: Key) -> u32 {
    match key {
        Key::FirstRide | Key::Kilometres | Key::Century | Key::VerticalKm => CORAL,
        Key::Everest
        | Key::EverestMonth
        | Key::Everesting
        | Key::Lurenberg
        | Key::Listenbourg
        | Key::TrackLaps => ORANGE,
        Key::Explorer | Key::Pioneer | Key::Builder | Key::First => GREEN,
        Key::Climber => 0xd94f3d,
        Key::Rainbow | Key::ShootingStar | Key::Storm | Key::Snowfall | Key::NightRide => VIOLET,
        _ => 0x3d6fa8,
    }
}

/// What a badge says, in its middle: a figure or a unit, no words.
fn glyph(key: Key) -> &'static str {
    match key {
        Key::FirstRide => "1",
        Key::Kilometres => "km",
        Key::Century => "100",
        Key::VerticalKm => "1000",
        Key::Everest | Key::EverestMonth | Key::Everesting => "8849",
        Key::Lurenberg => "1616",
        Key::Listenbourg => "L",
        // The track's lap, metres.
        Key::TrackLaps => "250",
        Key::Explorer => "◎",
        Key::Pioneer | Key::First => "#1",
        Key::Climber => "⛰",
        Key::Builder => "GPX",
        Key::Regular => "52",
        Key::Test => "FTP",
        Key::RedZone => "Z6",
        Key::Rise => "+W",
        Key::Peak => "3 s",
        Key::TwentyMinutes => "20'",
        Key::HourPower => "60'",
        Key::Energy => "kWh",
        Key::Sessions => "4×8",
        Key::OnTarget => "95%",
        Key::HardMinutes => "Z5",
        Key::PlanDone => "✓",
        Key::Supporter | Key::Popular => "×",
        // The emojis' font, drawn in the badge's colour.
        Key::Rainbow => "🌈",
        Key::ShootingStar => "☄",
        Key::Storm => "⚡",
        Key::Snowfall => "❄",
        Key::NightRide => "🌙",
        Key::Unknown => "?",
    }
}

/// A hexagon `side` high, its glyph in its middle.
pub fn badge(key: Key, reached: bool, secret: bool, side: f32) -> Gd<Control> {
    let mut area = Control::new_alloc();
    area.set_custom_minimum_size(Vector2::new(side * 0.9, side));
    area.set_mouse_filter(MouseFilter::IGNORE);
    let mut hexagon = PackedVector2Array::new();
    let middle = Vector2::new(side * 0.45, side * 0.5);
    for k in 0..6 {
        let a = std::f32::consts::FRAC_PI_3 * k as f32 + std::f32::consts::FRAC_PI_6;
        hexagon.push(middle + Vector2::new(a.cos(), a.sin()) * side * 0.5);
    }
    let mut shape = Polygon2D::new_alloc();
    shape.set_polygon(&hexagon);
    shape.set_color(rgb(if reached { colour(key) } else { LOCKED }));
    area.add_child(&shape);
    // A souvenir's emoji is drawn smaller than letters of its size.
    let emoji = !secret && key.souvenir().is_some();
    let size = if emoji { 0.4 } else { 0.26 };
    let mut said = strong(
        if secret { "?" } else { glyph(key) },
        (side * size) as i32,
        if reached { SAND } else { SOFT },
    );
    said.set_horizontal_alignment(HorizontalAlignment::CENTER);
    said.set_position(Vector2::new(0.0, side * 0.32));
    said.set_size(Vector2::new(side * 0.9, side * 0.36));
    said.set_mouse_filter(MouseFilter::IGNORE);
    area.add_child(&said);
    area
}

/// One of them on the page.
fn cell(context: &Context, actions: &Actions, one: &Shown1) -> Gd<Control> {
    let m = context.menus;
    let mine = m.achievements.mine.as_ref();
    let mut line = row();
    line.add_theme_constant_override("separation", 14);
    line.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let reached = one.got.is_some();
    let mut drawn = badge(one.key, reached, one.secret, 66.0);
    // Reached, or a tier up, since the player last looked.
    if m.achievements.is_new(one.key) {
        pin_badge(&mut drawn, None);
    }
    line.add_child(&drawn);
    let mut said = column(2);
    said.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let title = if one.secret {
        t("achievements.secret")
    } else {
        name(one.key, one.got.map_or(0, |g| g.tier))
    };
    said.add_child(&strong(title, 18, if reached { TEXT } else { SOFT }));
    let tier = one.got.map_or(0, |g| g.tier);
    // What it took; else what it takes, and how far along.
    let next = if tier >= one.tiers { tier } else { tier + 1 };
    let what = if one.secret {
        t("achievements.secret_takes").to_string()
    } else {
        takes(one.key, next.max(1))
    };
    said.add_child(&word(&what, 15, SOFT));
    if one.tiers > 1 && reached {
        said.add_child(&word(
            &tr!("achievements.tier", n = tier, of = one.tiers),
            13,
            ACCENT,
        ));
    }
    if tier < one.tiers
        && let Some(value) = mine
            .and_then(|mine| mine.progress.iter().find(|p| p.key == one.key))
            .map(|p| p.value)
        && let Some(along) = progress(one.key, value, next)
    {
        said.add_child(&word(&along, 13, SOFT));
    }
    if reached {
        let on = mine.is_some_and(|mine| mine.showcase.contains(&one.key));
        let full = mine.is_some_and(|mine| mine.showcase.len() >= SHOWCASE);
        let mut put = button(
            if on {
                t("achievements.on_card")
            } else {
                t("achievements.to_card")
            },
            on || !full,
            actions,
            Action::Showcase(one.key),
        );
        if on {
            paint(&mut put, ACCENT, ACCENT, rgb(TEXT));
        } else if full {
            put.set_tooltip_text(t("achievements.card_full"));
        }
        let mut r = row();
        r.add_child(&keyed(put, &format!("showcase_{}", one.key.as_str())));
        r.add_child(&spring());
        said.add_child(&r);
    }
    line.add_child(&said);
    line.upcast()
}

/// The page.
pub fn achievements(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let page = &m.achievements;
    let mut shell = Shell::new(true, false);
    shell
        .body
        .add_child(&strong(t("achievements.title"), 26, TEXT));
    muted(&mut shell.body, t("achievements.intro"));
    // What came since the player last looked, by name: the red dot that
    // led here says where.
    let new = page.new_ones();
    if !new.is_empty() {
        let names: Vec<String> = new
            .iter()
            .map(|(key, tier)| {
                let tiers = key.def().map_or(1, |def| def.tiers.len());
                if tiers > 1 {
                    tr!("achievements.new_tier", name = name(*key, *tier), n = tier)
                } else {
                    name(*key, *tier).to_string()
                }
            })
            .collect();
        shell.body.add_child(&text(
            &tr!("achievements.new_since", names = names.join(", ")),
            17,
            ACCENT,
        ));
    }
    let Some(mine) = &page.mine else {
        if page.failed {
            error(&mut shell.body, &Some(t("achievements.failed").to_string()));
        } else {
            spinner(&mut shell.body, "");
        }
        return shell;
    };
    // Who sees them.
    let (panel, mut inside) = card(8);
    heading(&mut inside, t("achievements.audience"));
    let mut choices = row();
    for (audience, words) in [
        (Audience::Followers, t("achievements.followers")),
        (Audience::Everyone, t("achievements.everyone")),
    ] {
        let mut b = button(words, true, actions, Action::Audience(audience));
        if mine.audience == audience {
            paint(&mut b, ACCENT, ACCENT, rgb(TEXT));
        }
        choices.add_child(&b);
    }
    choices.add_child(&spring());
    inside.add_child(&choices);
    muted(&mut inside, t("achievements.audience_hint"));
    shell.body.add_child(&panel);
    // Every one, two a row; the souvenirs apart, as what the game said.
    let (souvenirs, achieved): (Vec<Shown1>, Vec<Shown1>) = all(mine)
        .into_iter()
        .partition(|one| one.key.def().is_some_and(|def| def.souvenir));
    for (ones, said) in [
        (achieved, None),
        (souvenirs, Some(t("achievements.souvenirs"))),
    ] {
        let (mut panel, mut inside) = card(8);
        if let Some(said) = said {
            heading(&mut inside, said);
            muted(&mut inside, t("achievements.souvenirs_intro"));
        }
        let mut grid = GridContainer::new_alloc();
        grid.set_columns(2);
        grid.add_theme_constant_override("h_separation", 28);
        grid.add_theme_constant_override("v_separation", 18);
        grid.set_h_size_flags(SizeFlags::EXPAND_FILL);
        for one in &ones {
            grid.add_child(&cell(context, actions, one));
        }
        inside.add_child(&grid);
        panel.set_h_size_flags(SizeFlags::EXPAND_FILL);
        shell.body.add_child(&panel);
    }
    shell
}

/// A rider's on their card: those they show, then how many more there are
/// when they let them be seen.
pub fn on_card(showcase: &[Got], all: Option<&[Got]>) -> Option<Gd<Control>> {
    if showcase.is_empty() && all.is_none_or(|all| all.is_empty()) {
        return None;
    }
    let mut b = column(8);
    b.add_child(&strong(t("achievements.card"), 18, TEXT));
    let mut badges = row();
    badges.add_theme_constant_override("separation", 16);
    let shown: Vec<Got> = if showcase.is_empty() {
        all.unwrap_or_default()
            .iter()
            .take(SHOWCASE)
            .copied()
            .collect()
    } else {
        showcase.to_vec()
    };
    for got in &shown {
        let mut one = column(2);
        one.add_child(&badge(got.key, true, false, 54.0));
        let mut said = word(name(got.key, got.tier), 13, SOFT);
        said.set_horizontal_alignment(HorizontalAlignment::CENTER);
        one.add_child(&said);
        badges.add_child(&one);
    }
    b.add_child(&badges);
    if let Some(all) = all {
        let more = all.len().saturating_sub(shown.len());
        if more > 0 {
            b.add_child(&word(
                &rustine_game::trn!("achievements.card_more", more),
                14,
                SOFT,
            ));
        }
    }
    Some(b.upcast())
}
