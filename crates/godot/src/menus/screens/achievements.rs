//! What the rider achieves (`rustine_game::menus::achievements`): who sees
//! them at the top; then every one there is, a badge each, an
//! embroidered patch (`shaders/badge.gdshader`), its cloth the colour of
//! its family and its rim the metal of its tier once reached, its stars
//! under it for one done again, grey with how far along it is before;
//! those reached can go on the rider's card, three at most; those
//! reached since the player last looked carry a red dot, and are named
//! first. And a rider's card's own.

use std::cell::RefCell;

use godot::builtin::{Color, PackedVector2Array, Vector2};
use godot::classes::control::{MouseFilter, SizeFlags};
use godot::classes::{
    ColorRect, Control, Engine, GridContainer, Polygon2D, SceneTree, Shader, ShaderMaterial,
};
use godot::global::HorizontalAlignment;
use godot::meta::ToGodot;
use godot::obj::{Gd, NewAlloc, NewGd, Singleton};
use rustine_game::i18n::t;
use rustine_game::menus::achievements::{Shown1, all, name, named_new, progress, standing, takes};
use rustine_game::tr;
use rustine_net::achievements::{Audience, CATALOGUE, Got, Key, Metal, SHOWCASE};

use super::super::Action;
use super::super::ui::{
    ACCENT, Actions, SOFT, Shell, TEXT, button, column, keyed, paint, pin_badge, rgb, row, spring,
    strong, text, word,
};
use super::{Context, card, error, heading, muted, spinner};

/// The cloth of each family (the owner's canvas of 2026-12-14).
const DISTANCE: u32 = 0xe8704f;
const MOUNTAINS: u32 = 0xdd7f2a;
const DISCOVERY: u32 = 0x2a9d8f;
const POWER: u32 = 0x3d6fa8;
const TRAINING: u32 = 0x1f7a8c;
const COMMUNITY: u32 = 0xc2527f;
/// The climber's, under its polka dots.
const CLIMBER: u32 = 0xd94f3d;
const SOUVENIRS: u32 = 0x8a6cc0;

/// A badge's cloth, by what it is about.
fn colour(key: Key) -> u32 {
    match key {
        Key::FirstRide | Key::Kilometres | Key::Century | Key::VerticalKm => DISTANCE,
        Key::Everest
        | Key::EverestMonth
        | Key::Everesting
        | Key::Lurenberg
        | Key::Listenbourg
        | Key::TrackLaps => MOUNTAINS,
        Key::Explorer | Key::Pioneer | Key::Builder => DISCOVERY,
        Key::Peak
        | Key::TwentyMinutes
        | Key::HourPower
        | Key::Energy
        | Key::RedZone
        | Key::Rise => POWER,
        Key::Regular
        | Key::Test
        | Key::Sessions
        | Key::OnTarget
        | Key::HardMinutes
        | Key::PlanDone => TRAINING,
        Key::Supporter | Key::Popular | Key::First => COMMUNITY,
        Key::Climber => CLIMBER,
        Key::Rainbow | Key::ShootingStar | Key::Storm | Key::Snowfall | Key::NightRide => SOUVENIRS,
        Key::Unknown => 0x4a4d66,
    }
}

/// What a badge says, in its middle: a figure or a unit, no words (the
/// climber's mountain is drawn).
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
        Key::Climber => "",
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
        Key::PlanDone => "✔",
        Key::Supporter | Key::Popular => "×",
        // The emojis' font, drawn in one colour, the thread's.
        Key::Rainbow => "🌈",
        Key::ShootingStar => "☄",
        Key::Storm => "⚡",
        Key::Snowfall => "❄",
        Key::NightRide => "🌙",
        Key::Unknown => "?",
    }
}

thread_local! {
    /// The badges' shader, made once.
    static SHADER: RefCell<Option<Gd<Shader>>> = const { RefCell::new(None) };
}

/// Lets the shader go, while Godot is still there to take it back.
pub fn forget() {
    SHADER.with_borrow_mut(|made| *made = None);
}

/// The light of the metals' threads, as the shader has them: the glyph's.
fn thread(metal: Metal) -> u32 {
    match metal {
        Metal::Locked => 0xd4d6e0,
        Metal::Bronze => 0xf3cfa3,
        Metal::Silver => 0xeef2f6,
        Metal::Gold => 0xffe89a,
        Metal::Platinum | Metal::Legendary => 0xffffff,
    }
}

/// Whether the window mixes light as light (the hidden `--hdr`): the
/// shader's colours are then made its.
fn mixes_light() -> bool {
    Engine::singleton()
        .get_main_loop()
        .and_then(|main| main.try_cast::<SceneTree>().ok())
        .map(|tree| tree.get_root())
        .is_some_and(|root| root.is_using_hdr_2d())
}

/// A badge's patch `side` wide at its tier `tier` (0 before it is
/// reached), in gold where `gold`, its glyph in its middle; room under
/// it for the stars of one done again.
pub fn badge(key: Key, tier: u8, gold: bool, secret: bool, side: f32) -> Gd<Control> {
    let def = key.def();
    let metal = def.map_or(Metal::Locked, |def| def.metal(tier, gold));
    let reached = metal != Metal::Locked;
    let starred = def.is_some_and(|def| def.stars);
    let dots = key == Key::Climber && reached;
    let mut area = Control::new_alloc();
    area.set_custom_minimum_size(Vector2::new(side, side * 1.12));
    area.set_mouse_filter(MouseFilter::IGNORE);
    // Room round it for the sparkles, which go past its edges.
    let room = side * 0.08;
    let drawn = Vector2::new(side + 2.0 * room, side * 1.14 + 2.0 * room);
    // Badges side by side shine one after the other.
    let at = CATALOGUE.iter().position(|d| d.key == key).unwrap_or(0);
    let delay = (at as f32 * 0.27) % 4.2;
    let [_, r, g, b] = colour(key).to_be_bytes();
    let shader = SHADER.with_borrow_mut(|made| {
        made.get_or_insert_with(|| {
            let mut shader = Shader::new_gd();
            shader.set_code(include_str!("../../shaders/badge.gdshader"));
            shader
        })
        .clone()
    });
    let linear = mixes_light();
    let layer = |part: i32| {
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        for (name, value) in [
            ("side", side.to_variant()),
            ("origin", Vector2::new(room, room).to_variant()),
            ("drawn", drawn.to_variant()),
            (
                "cloth",
                godot::builtin::Vector3::new(
                    f32::from(r) / 255.0,
                    f32::from(g) / 255.0,
                    f32::from(b) / 255.0,
                )
                .to_variant(),
            ),
            ("metal", i32::from(metal.rank()).to_variant()),
            ("starred", starred.to_variant()),
            ("earned", i32::from(tier).to_variant()),
            ("dots", dots.to_variant()),
            ("delay", delay.to_variant()),
            ("part", part.to_variant()),
            ("linear_out", linear.to_variant()),
        ] {
            material.set_shader_parameter(name, &value);
        }
        let mut rect = ColorRect::new_alloc();
        rect.set_color(Color::WHITE);
        rect.set_material(&material);
        rect.set_position(Vector2::new(-room, -room));
        rect.set_size(drawn);
        rect.set_mouse_filter(MouseFilter::IGNORE);
        rect
    };
    area.add_child(&layer(0));
    // The glyph, tilted with the patch: the badge's colour on the polka
    // dots, else the thread's.
    let ink = if dots { colour(key) } else { thread(metal) };
    let tilt = -5f32.to_radians();
    if key == Key::Climber && !secret {
        // A mountain, drawn: the fonts have none.
        let mut mountain = PackedVector2Array::new();
        for (x, y) in [(0.5, 0.3), (0.73, 0.68), (0.27, 0.68)] {
            mountain.push(Vector2::new(side * x, side * y));
        }
        let mut shape = Polygon2D::new_alloc();
        shape.set_polygon(&mountain);
        shape.set_color(rgb(ink));
        shape.set_position(Vector2::new(side * 0.5, side * 0.5));
        shape.set_offset(Vector2::new(-side * 0.5, -side * 0.5));
        shape.set_rotation(tilt);
        if !reached {
            shape.set_modulate(Color::from_rgba(1.0, 1.0, 1.0, 0.6));
        }
        area.add_child(&shape);
    } else {
        let said = if secret { "?" } else { glyph(key) };
        let chars = said.chars().count();
        // A souvenir's emoji is drawn smaller than letters of its size.
        let emoji = !secret && key.souvenir().is_some();
        let size = match chars {
            _ if emoji => 0.34,
            0 | 1 => 0.36,
            2 => 0.3,
            3 => 0.25,
            _ => 0.2,
        };
        let mut label = strong(said, (side * size) as i32, ink);
        label.set_horizontal_alignment(HorizontalAlignment::CENTER);
        label.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        label.set_position(Vector2::ZERO);
        label.set_size(Vector2::new(side, side));
        label.set_pivot_offset(Vector2::new(side * 0.5, side * 0.5));
        label.set_rotation(tilt);
        label.add_theme_color_override(
            "font_shadow_color",
            Color::from_rgba(0.08, 0.086, 0.157, if dots { 0.12 } else { 0.3 }),
        );
        label.add_theme_constant_override("shadow_offset_x", 0);
        label
            .add_theme_constant_override("shadow_offset_y", (side * 0.018).round().max(1.0) as i32);
        label.set_mouse_filter(MouseFilter::IGNORE);
        if !reached {
            label.set_modulate(Color::from_rgba(1.0, 1.0, 1.0, 0.6));
        }
        area.add_child(&label);
    }
    area.add_child(&layer(1));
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
    let (tier, gold) = one.got.map_or((0, false), |g| (g.tier, g.gold));
    let mut drawn = badge(one.key, tier, gold, one.secret, 84.0);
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
    // What it took; else what it takes, and how far along.
    let next = if tier >= one.tiers { tier } else { tier + 1 };
    let what = if one.secret {
        t("achievements.secret_takes").to_string()
    } else {
        takes(one.key, next.max(1))
    };
    said.add_child(&text(&what, 15, SOFT));
    // The col's gold, its own way up.
    if one.key == Key::Lurenberg && !gold {
        said.add_child(&text(t("achievements.lurenberg_hour"), 13, SOFT));
    }
    if reached && let Some(standing) = standing(one.key, tier) {
        said.add_child(&word(&standing, 13, ACCENT));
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
            .map(|(key, tier)| named_new(*key, *tier))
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
        one.add_child(&badge(got.key, got.tier, got.gold, false, 60.0));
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
