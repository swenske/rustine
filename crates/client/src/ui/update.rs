//! What the player sees of an update: its progress, and what to do when it
//! does not go through.

use bevy_egui::egui::{self, RichText};
use rustine_net::version::Version;

use super::theme::{Footer, FooterAction, MUTED, card, primary, show_error};
use crate::i18n::{language, t, tr};
use crate::update::{Offer, Stage};

/// What the player decided on the update screen.
pub enum Choice {
    Retry(Offer),
    Continue,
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

/// The screen an update takes while it downloads, installs, or waits for
/// a decision.
pub fn screen(
    ctx: &egui::Context,
    stage: &Stage,
    footer: &Footer,
) -> (Option<Choice>, Option<FooterAction>) {
    let mut choice = None;
    let action = match stage {
        Stage::Downloading { offer, received } => card(
            ctx,
            t("update.title"),
            &tr!("update.arriving", version = offer.version),
            footer,
            |ui| {
                notes(ui, offer);
                let total = offer.asset.as_ref().map_or(0, |asset| asset.size);
                ui.add(
                    egui::ProgressBar::new(share(*received, total))
                        .desired_height(18.0)
                        .corner_radius(9),
                );
                ui.label(
                    RichText::new(tr!(
                        "update.progress",
                        received = megabytes(*received),
                        total = megabytes(total)
                    ))
                    .color(MUTED),
                );
            },
        ),
        Stage::Installing(offer) => card(
            ctx,
            t("update.title"),
            &tr!("update.installing", version = offer.version),
            footer,
            |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(t("update.restarting"));
                });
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
                    choice = Some(Choice::Retry(offer.clone()));
                }
                if ui.button(t("update.skip")).clicked() {
                    choice = Some(Choice::Continue);
                }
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

/// A line for the menus when a newer version exists that this build cannot
/// install by itself.
pub fn notice(ui: &mut egui::Ui, newer: Option<Version>) {
    if let Some(version) = newer {
        ui.label(RichText::new(tr!("update.available", version = version)).color(MUTED));
    }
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
