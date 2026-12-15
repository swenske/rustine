//! What stops it all: an update, from its offer to the new game, and a
//! route on its way to the screen.

use godot::builtin::Vector2;
use godot::classes::control::SizeFlags;
use godot::classes::{PanelContainer, VBoxContainer};
use godot::global::{HorizontalAlignment, VerticalAlignment};
use godot::obj::{Gd, NewAlloc};
use rustine_game::i18n::{self, t};
use rustine_game::menus::Screen;
use rustine_game::tr;
use rustine_game::update::{NewsLine, Offer, Stage};

use super::super::Action;
use super::super::ui::{
    Actions, DEEP, Panel, QUIET, SOFT, TEXT, button, column, primary, rgb, rgba, row, scrolled,
    strong, style, text, word,
};
use super::{Context, Live, bar, error, muted};

/// How wide an update's panel is: it holds what is new, to read.
const WIDTH: f32 = 640.0;
/// How high what is new may be before it scrolls.
const NEWS_HIGH: f32 = 330.0;
/// A line of what is new: its emoji's patch, its words' size, and about
/// how many letters a row of them holds.
const EMOJI: f32 = 38.0;
const WORDS: i32 = 17;
const ROW_LETTERS: usize = 58;

/// What a release brings, a line a thing: its emoji in a round patch,
/// its words beside (a fix quieter); in a box that scrolls where there
/// is much to say.
fn whats_new(body: &mut Gd<VBoxContainer>, lines: &[NewsLine]) {
    if lines.is_empty() {
        return;
    }
    let mut list = column(10);
    list.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let mut high = 0.0;
    for line in lines {
        let fix = line
            .emoji
            .as_deref()
            .is_some_and(|emoji| emoji.starts_with('🔧'));
        let mut one = row();
        one.add_theme_constant_override("separation", 14);
        let mut patch = PanelContainer::new_alloc();
        patch.add_theme_stylebox_override("panel", &style(rgb(QUIET), (EMOJI / 2.0) as i32, 0.0));
        patch.set_custom_minimum_size(Vector2::new(EMOJI, EMOJI));
        patch.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
        let mut glyph = word(line.emoji.as_deref().unwrap_or("•"), 20, TEXT);
        glyph.set_horizontal_alignment(HorizontalAlignment::CENTER);
        glyph.set_vertical_alignment(VerticalAlignment::CENTER);
        patch.add_child(&glyph);
        one.add_child(&patch);
        let mut words = text(&line.words, WORDS, if fix { SOFT } else { TEXT });
        words.set_h_size_flags(SizeFlags::EXPAND_FILL);
        words.set_v_size_flags(SizeFlags::SHRINK_CENTER);
        one.add_child(&words);
        list.add_child(&one);
        let rows = line.words.chars().count().div_ceil(ROW_LETTERS).max(1);
        high += (rows as f32 * 24.0).max(EMOJI) + 10.0;
    }
    let mut frame = PanelContainer::new_alloc();
    frame.add_theme_stylebox_override("panel", &style(rgba(DEEP, 150), 14, 14.0));
    if high > NEWS_HIGH {
        // Much to say: it scrolls, and the buttons stay in sight.
        let mut scroll = scrolled(&list);
        scroll.set_custom_minimum_size(Vector2::new(0.0, NEWS_HIGH));
        frame.add_child(&scroll);
    } else {
        frame.add_child(&list);
    }
    body.add_child(&strong(&t("update.whats_new").to_uppercase(), 13, SOFT));
    body.add_child(&frame);
}

/// The two things an update is made of, and how far each is: the
/// download, in bytes, then the installation, as the installer says;
/// changed in place as they go.
fn progress(body: &mut Gd<VBoxContainer>, context: &Context) {
    bar(
        body,
        (t("update.download"), None),
        Live::Download,
        Some(Live::DownloadWords),
        context,
    );
    bar(
        body,
        (t("update.installation"), None),
        Live::Installation,
        None,
        context,
    );
}

/// The screen an update takes from the moment it is offered to the moment
/// the new game is started, or the player puts it off.
pub fn update(context: &Context, actions: &Actions) -> Option<Panel> {
    let updater = context.updater;
    if !updater.busy() || context.menus.screen == Screen::Ride {
        return None;
    }
    let notes = |b: &mut Gd<VBoxContainer>, offer: &Offer| {
        whats_new(b, &offer.news_in(i18n::language().code()));
    };
    // The way out of an update: later, or out of the game when this
    // version may not go on.
    let way_out = |b: &mut Gd<VBoxContainer>| {
        if updater.may_wait() {
            b.add_child(&button(t("update.later"), true, actions, Action::Later));
        } else {
            b.add_child(&button(t("menu.quit"), true, actions, Action::Quit));
        }
    };
    let panel = match &updater.stage {
        Stage::Offered(offer) => {
            let subtitle = match updater.needed_by_server() {
                _ if offer.required => tr!("update.required", version = offer.version),
                Some(needed) => tr!("update.needed_by_server", version = needed),
                None => tr!("update.offered", version = offer.version),
            };
            let mut panel = Panel::wide(t("update.title"), &subtitle, WIDTH);
            notes(&mut panel.body, offer);
            panel.body.add_child(&primary(
                t("update.install"),
                true,
                actions,
                Action::Install,
            ));
            way_out(&mut panel.body);
            panel
        }
        Stage::Downloading { offer, .. } => {
            let mut panel = Panel::wide(
                t("update.title"),
                &tr!("update.arriving", version = offer.version),
                WIDTH,
            );
            notes(&mut panel.body, offer);
            progress(&mut panel.body, context);
            panel
        }
        Stage::Installing { offer, .. } => {
            let mut panel = Panel::wide(
                t("update.title"),
                &tr!("update.arriving", version = offer.version),
                WIDTH,
            );
            notes(&mut panel.body, offer);
            progress(&mut panel.body, context);
            muted(&mut panel.body, t("update.stay"));
            panel
        }
        // Android installs it, once the player says yes.
        Stage::Ready(offer) if cfg!(target_os = "android") => {
            let mut panel = Panel::wide(
                t("update.title"),
                &tr!("update.downloaded", version = offer.version),
                WIDTH,
            );
            notes(&mut panel.body, offer);
            let hint = if updater.asks_sources() {
                "update.sources"
            } else {
                "update.downloaded_hint"
            };
            panel.body.add_child(&text(t(hint), 18, TEXT));
            panel.body.add_child(&primary(
                t("update.hand_over"),
                true,
                actions,
                Action::Restart,
            ));
            way_out(&mut panel.body);
            panel
        }
        Stage::Ready(offer) => {
            let mut panel = Panel::wide(
                t("update.title"),
                &tr!("update.ready", version = offer.version),
                WIDTH,
            );
            progress(&mut panel.body, context);
            panel
                .body
                .add_child(&text(t("update.ready_hint"), 18, TEXT));
            panel.body.add_child(&primary(
                t("update.restart"),
                true,
                actions,
                Action::Restart,
            ));
            panel
        }
        Stage::Failed { offer, reason } => {
            let mut panel = Panel::wide(
                t("update.title"),
                &tr!("update.failed", version = offer.version),
                WIDTH,
            );
            error(&mut panel.body, &Some(reason.clone()));
            panel
                .body
                .add_child(&primary(t("update.retry"), true, actions, Action::Install));
            way_out(&mut panel.body);
            panel
        }
        Stage::Idle | Stage::Available(_) => return None,
    };
    Some(panel)
}

/// In a ride: is it to end? The ride goes on behind the question.
pub fn ending(context: &Context, actions: &Actions) -> Panel {
    let quits = context.menus.ride_from == Screen::Ride;
    let mut panel = Panel::new(t("ride.end_title"), t("ride.end_hint"));
    let end = if quits { t("ride.quit") } else { t("ride.end") };
    panel
        .body
        .add_child(&primary(end, true, actions, Action::EndRide));
    panel
        .body
        .add_child(&button(t("ride.resume"), true, actions, Action::Resume));
    panel
}
