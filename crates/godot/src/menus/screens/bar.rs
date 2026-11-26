//! The bar at the top of an account's pages: the name of the game, the
//! tabs (the one lit on paper), and on the right the settings, the
//! administration, who is logged in and the ways out. Without an account,
//! the routes' tab and the way back.

use godot::builtin::{Color, Side};
use godot::classes::Button;
use godot::classes::control::MouseFilter;
use godot::obj::Gd;
use rustine_game::i18n::t;
use rustine_game::menus::Screen;
use rustine_game::menus::settings::Tab;
use rustine_game::news;
use rustine_game::{tr, trn};

use super::super::Action;
use super::super::ui::{
    ACCENT, Actions, INK, PAPER, QUIET_HOVER, SOFT, STRONG_BUTTON, Shell, TEXT, button, end_stops,
    pin_badge, rgb, spring, strong, style, word,
};
use super::Context;

/// A tab: words on the bar, on paper when lit.
fn tab(caption: &str, lit: bool, actions: &Actions, action: Action) -> Gd<Button> {
    let mut b = button(caption, true, actions, action);
    b.set_theme_type_variation(STRONG_BUTTON);
    b.add_theme_font_size_override("font_size", 16);
    let look = |fill: Color| {
        let mut look = style(fill, 10, 8.0);
        look.set_content_margin(Side::LEFT, 18.0);
        look.set_content_margin(Side::RIGHT, 18.0);
        look
    };
    let (normal, hover) = if lit {
        (rgb(PAPER), rgb(PAPER))
    } else {
        (Color::from_rgba(0.0, 0.0, 0.0, 0.0), rgb(QUIET_HOVER))
    };
    b.add_theme_stylebox_override("normal", &look(normal));
    b.add_theme_stylebox_override("hover", &look(hover));
    b.add_theme_stylebox_override("pressed", &look(hover));
    let words = if lit { rgb(INK) } else { rgb(TEXT) };
    for name in [
        "font_color",
        "font_hover_color",
        "font_pressed_color",
        "font_focus_color",
    ] {
        b.add_theme_color_override(name, words);
    }
    b
}

/// A quiet button of the bar's right end: bare, lit under the pointer,
/// its words where they are in every state (the theme's wider margins
/// would cut them).
fn flat(caption: &str, actions: &Actions, action: Action) -> Gd<Button> {
    let mut b = button(caption, true, actions, action);
    b.add_theme_font_size_override("font_size", 16);
    let look = |fill: Color| {
        let mut look = style(fill, 10, 8.0);
        look.set_content_margin(Side::LEFT, 12.0);
        look.set_content_margin(Side::RIGHT, 12.0);
        look
    };
    let bare = Color::from_rgba(0.0, 0.0, 0.0, 0.0);
    for (name, fill) in [
        ("normal", bare),
        ("hover", rgb(QUIET_HOVER)),
        ("pressed", rgb(QUIET_HOVER)),
        ("disabled", bare),
    ] {
        b.add_theme_stylebox_override(name, &look(fill));
    }
    b
}

/// Fills the bar of a page.
pub fn fill(shell: &mut Shell, context: &Context, actions: &Actions) {
    let m = context.menus;
    let bar = &mut shell.bar;
    let mut name = strong("Rustine", 22, ACCENT);
    name.add_theme_constant_override("outline_size", 0);
    bar.add_child(&name);
    let mut gap = spring();
    gap.set_h_size_flags(godot::classes::control::SizeFlags::FILL);
    gap.set_custom_minimum_size(godot::builtin::Vector2::new(24.0, 0.0));
    bar.add_child(&gap);
    let lit = m.lit_tab();
    for screen in m.tabs(context.demo) {
        let caption = match screen {
            Screen::Menu => t("bar.home"),
            Screen::Routes => t("bar.routes"),
            Screen::Training => t("bar.training"),
            Screen::Rides => t("bar.rides"),
            Screen::People => t("bar.people"),
            _ => t("bar.locker"),
        };
        let mut b = tab(caption, lit == Some(screen), actions, Action::Go(screen));
        if lit == Some(screen) {
            b.set_accessibility_name(&tr!("a11y.tab_open", tab = caption));
        }
        // A red dot: what waits for the player there (who asks, what they
        // are told of), counted; else what is new there, until it is seen.
        let count = if screen == Screen::People {
            m.people.badge()
        } else {
            0
        };
        if count > 0 {
            pin_badge(&mut b, Some(count));
        } else if news::on(context.config, screen) {
            pin_badge(&mut b, None);
        }
        bar.add_child(&b);
    }
    bar.add_child(&spring());
    if !m.with_account(context.demo) {
        // A try, or a demo: back where it was asked, or out.
        match m.routes_page(context.demo).back {
            Some(_) => bar.add_child(&flat(t("common.back"), actions, Action::BackFromRoutes)),
            None => bar.add_child(&flat(t("menu.quit"), actions, Action::Quit)),
        }
        end_stops(bar);
        return;
    }
    let is_admin = m.user.as_ref().is_some_and(|u| u.is_admin);
    if is_admin {
        let caption = if m.requests > 0 {
            format!(
                "{}  ·  {}",
                t("menu.administration"),
                trn!("bar.requests", m.requests)
            )
        } else {
            t("menu.administration").to_string()
        };
        bar.add_child(&flat(&caption, actions, Action::Administration));
    }
    let tab = if m.keeps_rides() {
        Tab::Rides
    } else {
        Tab::Video
    };
    let mut settings = tab_like(
        &format!("⚙  {}", t("menu.settings")),
        m.screen == Screen::Settings,
        actions,
        Action::Settings(tab),
    );
    settings.add_theme_font_size_override("font_size", 16);
    // A red dot: something new in the settings, until it is seen; not
    // for a page this server does not have.
    let absent: &[Tab] = if m.takes_telemetry() {
        &[]
    } else {
        &[Tab::Privacy]
    };
    if news::on_but(context.config, Screen::Settings, absent) {
        pin_badge(&mut settings, None);
    }
    bar.add_child(&settings);
    // Who is logged in, cut short so that the bar keeps room for all
    // the rest (the space before the administration and the settings
    // stays the one that gives way).
    let who = m.who(context.config);
    if !who.is_empty() && m.takes_profiles() {
        // Their picture and name: the way to their profile, with a red
        // dot while their names are not said.
        if let Some(user) = &m.user {
            bar.add_child(&super::avatar::avatar(
                context,
                &user.username,
                &user.display_name,
                30.0,
            ));
        }
        // Their name, short: the bar has room for little.
        let name = m
            .user
            .as_ref()
            .map_or(who.clone(), |user| user.display_name.clone());
        let mut b = tab_like(
            &short(&name, NAME_CHARS),
            matches!(
                m.screen,
                Screen::Profile | Screen::Fitness | Screen::Achievements
            ),
            actions,
            Action::OpenProfile,
        );
        b.set_tooltip_text(&if m.profile_missing() {
            format!("{who}\n{}", t("profile.missing"))
        } else {
            who.clone()
        });
        let fitness_new = m.takes_fitness() && news::on(context.config, Screen::Fitness);
        let reached = m.new_achievements(context.config);
        if m.profile_missing()
            || news::on(context.config, Screen::Profile)
            || fitness_new
            || reached
        {
            pin_badge(&mut b, None);
        }
        bar.add_child(&b);
    } else if !who.is_empty() {
        let mut label = word(&short(&who, WHO_CHARS), 15, SOFT);
        label.set_tooltip_text(&who);
        label.set_mouse_filter(MouseFilter::PASS);
        bar.add_child(&label);
    }
    // A word for the administrators, where the server takes one.
    if m.takes_feedback() {
        bar.add_child(&flat(t("menu.comment"), actions, Action::Comment));
    }
    bar.add_child(&flat(t("menu.log_out"), actions, Action::LogOut));
    bar.add_child(&flat(t("menu.quit"), actions, Action::Quit));
    end_stops(bar);
}

/// As many letters of who is logged in as the bar shows.
const WHO_CHARS: usize = 26;
/// As many of their name, where it is the way to their profile.
const NAME_CHARS: usize = 18;

/// `words`, cut to `most` letters, an ellipsis where they were cut.
fn short(words: &str, most: usize) -> String {
    if words.chars().count() <= most {
        words.to_string()
    } else {
        let kept: String = words.chars().take(most.saturating_sub(1)).collect();
        format!("{}…", kept.trim_end())
    }
}

/// The settings' button: a tab of its own, lit when they are up.
fn tab_like(caption: &str, lit: bool, actions: &Actions, action: Action) -> Gd<Button> {
    if lit {
        tab(caption, true, actions, action)
    } else {
        flat(caption, actions, action)
    }
}
