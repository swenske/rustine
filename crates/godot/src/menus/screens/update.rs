//! What stops it all: an update, from its offer to the new game, and a
//! route on its way to the screen.

use godot::classes::VBoxContainer;
use godot::obj::Gd;
use rustine_game::i18n::{self, number, t};
use rustine_game::menus::Screen;
use rustine_game::tr;
use rustine_game::update::{Offer, Stage};

use super::super::Action;
use super::super::ui::{Actions, Panel, TEXT, button, primary, row, text};
use super::{Context, Live, bar, error, muted};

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
        let notes = offer.notes_in(i18n::language().code());
        if !notes.is_empty() {
            b.add_child(&text(notes, 18, TEXT));
        }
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
            let mut panel = Panel::new(t("update.title"), &subtitle);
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
            let mut panel = Panel::new(
                t("update.title"),
                &tr!("update.arriving", version = offer.version),
            );
            notes(&mut panel.body, offer);
            progress(&mut panel.body, context);
            panel
        }
        Stage::Installing { offer, .. } => {
            let mut panel = Panel::new(
                t("update.title"),
                &tr!("update.arriving", version = offer.version),
            );
            notes(&mut panel.body, offer);
            progress(&mut panel.body, context);
            muted(&mut panel.body, t("update.stay"));
            panel
        }
        Stage::Ready(offer) => {
            let mut panel = Panel::new(
                t("update.title"),
                &tr!("update.ready", version = offer.version),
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
            let mut panel = Panel::new(
                t("update.title"),
                &tr!("update.failed", version = offer.version),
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

/// A route on its way to the screen: its name, how long and how hilly, and
/// how far it is; the way back, for who does not wait.
pub fn loading(context: &Context, actions: &Actions) -> Panel {
    let l = &context.menus.loading;
    let mut panel = match &l.route {
        Some((name, length_m, climb_m)) => Panel::new(
            name,
            &tr!(
                "routes.detail",
                km = number(f64::from(*length_m) / 1000.0, 1),
                climb = format!("{climb_m:.0}")
            ),
        ),
        None => Panel::new(t("loading.title"), ""),
    };
    let words = l
        .step
        .unwrap_or(rustine_game::prepare::Step::Reading)
        .words();
    bar(
        &mut panel.body,
        (words, Some(Live::LoadingWords)),
        Live::Loading,
        None,
        context,
    );
    let mut r = row();
    r.add_child(&button(
        t("common.back"),
        true,
        actions,
        Action::StopLoading,
    ));
    panel.body.add_child(&r);
    panel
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
