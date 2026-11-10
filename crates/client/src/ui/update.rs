//! What the player sees of an update: its progress, and what to do when it
//! does not go through.

use bevy_egui::egui::{self, RichText};
use rustine_net::version::Version;

use super::theme::{Footer, FooterAction, MUTED, card, primary, show_error};
use crate::update::{Offer, Stage};

/// What the player decided on the update screen.
pub enum Choice {
    Retry(Offer),
    Continue,
}

fn megabytes(bytes: u64) -> String {
    format!("{:.0} Mo", bytes as f64 / 1_048_576.0)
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
            "Mise à jour",
            &format!("Rustine {} arrive.", offer.version),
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
                    RichText::new(format!(
                        "{} sur {}. Le jeu redémarre tout seul à la fin.",
                        megabytes(*received),
                        megabytes(total)
                    ))
                    .color(MUTED),
                );
            },
        ),
        Stage::Installing(offer) => card(
            ctx,
            "Mise à jour",
            &format!("Installation de Rustine {}.", offer.version),
            footer,
            |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Le jeu se ferme et redémarre.");
                });
            },
        ),
        Stage::Failed { offer, reason } => card(
            ctx,
            "Mise à jour",
            &format!("Rustine {} n'a pas pu s'installer.", offer.version),
            footer,
            |ui| {
                show_error(ui, &Some(reason.clone()));
                if primary(ui, "Réessayer", true) {
                    choice = Some(Choice::Retry(offer.clone()));
                }
                if ui.button("Continuer sans mettre à jour").clicked() {
                    choice = Some(Choice::Continue);
                }
            },
        ),
        Stage::Idle | Stage::Available(_) => None,
    };
    (choice, action)
}

fn notes(ui: &mut egui::Ui, offer: &Offer) {
    if !offer.notes.trim().is_empty() {
        ui.label(offer.notes.trim());
    }
}

/// A line for the menus when a newer version exists that this build cannot
/// install by itself.
pub fn notice(ui: &mut egui::Ui, newer: Option<Version>) {
    if let Some(version) = newer {
        ui.label(
            RichText::new(format!(
                "Rustine {version} est disponible, à télécharger sur le site."
            ))
            .color(MUTED),
        );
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
