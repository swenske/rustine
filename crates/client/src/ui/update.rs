//! What the player sees of an update: that there is one, how far its
//! download and its installation are, and the button that starts the new
//! game. Nothing here happens without a click.

use bevy_egui::egui::{self, RichText};
use rustine_net::version::Version;

use super::theme::{Footer, FooterAction, MUTED, card, primary, show_error};
use crate::i18n::{language, t, tr};
use crate::update::{Offer, Stage, Updater};

/// What the player decided on the update screen.
pub enum Choice {
    /// Download and install it: the first time, or again.
    Install(Offer),
    /// Go on with this version for now.
    Later,
    /// Start the game that was just installed.
    Restart,
    Quit,
}

fn megabytes(bytes: u64) -> String {
    tr!(
        "common.megabytes",
        n = format!("{:.0}", bytes as f64 / 1_048_576.0)
    )
}

/// The share of a download that is done, 0 to 1.
fn share(received: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (received as f64 / total as f64).min(1.0) as f32
    }
}

fn bar(ui: &mut egui::Ui, name: &str, done: f32, detail: &str) {
    ui.label(RichText::new(name).small().color(MUTED));
    ui.add(
        egui::ProgressBar::new(done)
            .desired_height(18.0)
            .corner_radius(9),
    );
    if !detail.is_empty() {
        ui.label(RichText::new(detail).small().color(MUTED));
    }
}

/// The two things an update is made of, and how far each is: the
/// download, in bytes, then the installation, as the installer says.
fn progress(ui: &mut egui::Ui, offer: &Offer, received: u64, installed: u8) {
    let total = offer.asset.as_ref().map_or(0, |asset| asset.size);
    let so_far = tr!(
        "update.download_progress",
        received = megabytes(received),
        total = megabytes(total)
    );
    bar(ui, t("update.download"), share(received, total), &so_far);
    ui.add_space(2.0);
    bar(
        ui,
        t("update.installation"),
        f32::from(installed.min(100)) / 100.0,
        "",
    );
}

/// Enter does what the screen's main button does.
fn confirmed(ui: &egui::Ui) -> bool {
    ui.input(|input| input.key_pressed(egui::Key::Enter))
}

/// The screen an update takes from the moment it is offered to the
/// moment the new game is started, or the player puts it off.
pub fn screen(
    ctx: &egui::Context,
    updater: &Updater,
    footer: &Footer,
) -> (Option<Choice>, Option<FooterAction>) {
    let mut choice = None;
    let may_wait = updater.may_wait();
    // The way out of an update: later, or out of the game when this
    // version may not go on.
    let way_out = |ui: &mut egui::Ui, choice: &mut Option<Choice>| {
        if may_wait {
            if ui.button(t("update.later")).clicked() {
                *choice = Some(Choice::Later);
            }
        } else if ui.button(t("menu.quit")).clicked() {
            *choice = Some(Choice::Quit);
        }
    };
    let whole = |offer: &Offer| offer.asset.as_ref().map_or(0, |asset| asset.size);
    let action = match &updater.stage {
        Stage::Offered(offer) => {
            let subtitle = match updater.needed_by_server() {
                _ if offer.required => tr!("update.required", version = offer.version),
                Some(needed) => tr!("update.needed_by_server", version = needed),
                None => tr!("update.offered", version = offer.version),
            };
            card(ctx, t("update.title"), &subtitle, footer, |ui| {
                notes(ui, offer);
                if primary(ui, t("update.install"), true) || confirmed(ui) {
                    choice = Some(Choice::Install(offer.clone()));
                }
                way_out(ui, &mut choice);
            })
        }
        Stage::Downloading { offer, received } => card(
            ctx,
            t("update.title"),
            &tr!("update.arriving", version = offer.version),
            footer,
            |ui| {
                notes(ui, offer);
                progress(ui, offer, *received, 0);
            },
        ),
        Stage::Installing { offer, percent } => card(
            ctx,
            t("update.title"),
            &tr!("update.arriving", version = offer.version),
            footer,
            |ui| {
                notes(ui, offer);
                progress(ui, offer, whole(offer), *percent);
                ui.label(RichText::new(t("update.stay")).small().color(MUTED));
            },
        ),
        Stage::Ready(offer) => card(
            ctx,
            t("update.title"),
            &tr!("update.ready", version = offer.version),
            footer,
            |ui| {
                progress(ui, offer, whole(offer), 100);
                ui.label(t("update.ready_hint"));
                if primary(ui, t("update.restart"), true) || confirmed(ui) {
                    choice = Some(Choice::Restart);
                }
            },
        ),
        Stage::Failed { offer, reason } => card(
            ctx,
            t("update.title"),
            &tr!("update.failed", version = offer.version),
            footer,
            |ui| {
                show_error(ui, &Some(reason.clone()));
                if primary(ui, t("update.retry"), true) {
                    choice = Some(Choice::Install(offer.clone()));
                }
                way_out(ui, &mut choice);
            },
        ),
        Stage::Idle | Stage::Available(_) => None,
    };
    (choice, action)
}

fn notes(ui: &mut egui::Ui, offer: &Offer) {
    let notes = offer.notes_in(language().code());
    if !notes.is_empty() {
        ui.label(notes);
    }
}

/// A newer version the menus have a line about: which, and whether this
/// build can install it by itself.
pub type Newer = Option<(Version, bool)>;

/// What the menus say of a newer version that is not on the screen: put
/// off, or to be fetched from the website by a build that cannot install
/// it. True when the player asks for it after all.
pub fn notice(ui: &mut egui::Ui, newer: Newer) -> bool {
    let Some((version, installs)) = newer else {
        return false;
    };
    if !installs {
        ui.label(RichText::new(tr!("update.available", version = version)).color(MUTED));
        return false;
    }
    let mut asked = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr!("update.offered", version = version)).color(MUTED));
        asked = ui.link(t("update.install")).clicked();
    });
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_reads_well() {
        assert_eq!(megabytes(13_067_535), "12 Mo");
        assert_eq!(megabytes(0), "0 Mo");
        assert_eq!(share(0, 0), 0.0);
        assert_eq!(share(50, 100), 0.5);
        assert_eq!(share(150, 100), 1.0);
    }
}
