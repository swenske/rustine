//! The Vestiaire: the colours of the rider, tried on at once, and the
//! cyclist's weight.

use bevy::prelude::{NextState, ResMut};
use bevy_egui::egui::{self, Color32, RichText, Stroke};
use rustine_net::api::Profile;
use rustine_net::appearance::{Appearance, Rgb};

use super::theme::{Footer, FooterAction, INK, MUTED, card, primary, show_error};
use super::{Reply, Ui};
use crate::Screen;
use crate::api::Client;
use crate::config::Config;

/// Colours for the kit and the bike: the game's own palette, and a few
/// more that sit well next to it.
const KIT: &[u32] = &[
    0xe76f51, 0xf4a261, 0xe9c46a, 0x80b918, 0x2a9d8f, 0x3a86ff, 0x264653, 0x6a4c93, 0xef476f,
    0xd62828, 0xf4f1de, 0x8d99ae, 0x2b2d42, 0x1b1b1e,
];
const SKIN: &[u32] = &[0xf6d7c3, 0xe9c4a6, 0xd9a47c, 0xb97f55, 0x8d5a3b, 0x5c3a24];

/// The weight assumed until the cyclist gives theirs, kg.
pub const DEFAULT_WEIGHT_KG: f32 = 75.0;

struct Part {
    label: &'static str,
    colour: fn(&mut Appearance) -> &mut Rgb,
    palette: &'static [u32],
}

const PARTS: [Part; 7] = [
    Part {
        label: "Maillot",
        colour: |look| &mut look.jersey,
        palette: KIT,
    },
    Part {
        label: "Manches",
        colour: |look| &mut look.sleeves,
        palette: KIT,
    },
    Part {
        label: "Cuissard",
        colour: |look| &mut look.shorts,
        palette: KIT,
    },
    Part {
        label: "Casque",
        colour: |look| &mut look.helmet,
        palette: KIT,
    },
    Part {
        label: "Cadre",
        colour: |look| &mut look.frame,
        palette: KIT,
    },
    Part {
        label: "Pneus, selle et guidoline",
        colour: |look| &mut look.wheels,
        palette: KIT,
    },
    Part {
        label: "Peau",
        colour: |look| &mut look.skin,
        palette: SKIN,
    },
];

/// A row of colours to pick one from.
fn swatches(ui: &mut egui::Ui, current: &mut Rgb, palette: &[u32]) {
    ui.horizontal_wrapped(|ui| {
        // A swatch is its colour and nothing else: no room for a label.
        ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
        ui.spacing_mut().button_padding = egui::Vec2::ZERO;
        for &hex in palette {
            let [_, r, g, b] = hex.to_be_bytes();
            let chosen = current.0 == hex;
            let ring = if chosen {
                Stroke::new(3.0, INK)
            } else {
                Stroke::new(1.0, MUTED)
            };
            let swatch = egui::Button::new("")
                .fill(Color32::from_rgb(r, g, b))
                .stroke(ring)
                .corner_radius(12)
                .min_size(egui::vec2(24.0, 24.0));
            if ui.add(swatch).clicked() {
                current.0 = hex;
            }
        }
    });
}

pub fn locker(
    ctx: &egui::Context,
    state: &mut Ui,
    config: &mut ResMut<Config>,
    footer: &Footer,
    next: &mut NextState<Screen>,
) -> Option<FooterAction> {
    let busy = state.busy();
    let before = (
        config.appearance.unwrap_or_default(),
        config.weight_kg.unwrap_or(DEFAULT_WEIGHT_KG),
    );
    let (mut look, mut weight) = before;
    let (mut save, mut back) = (false, false);
    let action = card(
        ctx,
        "Vestiaire",
        "Les couleurs de ton coureur, telles que les autres les verront.",
        footer,
        |ui| {
            // Seven rows of colours: closer together than a form's fields.
            ui.spacing_mut().item_spacing.y = 6.0;
            for part in &PARTS {
                ui.label(RichText::new(part.label).small().color(MUTED));
                swatches(ui, (part.colour)(&mut look), part.palette);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Ton poids").small().color(MUTED));
                ui.add(
                    egui::DragValue::new(&mut weight)
                        .range(35.0..=150.0)
                        .speed(0.25)
                        .max_decimals(0)
                        .suffix(" kg"),
                );
            });
            ui.label(
                RichText::new(
                    "Il compte dans ta vitesse, surtout quand ça monte. Il reste sur cet ordinateur.",
                )
                .small()
                .color(MUTED),
            );
            if let Some(notice) = &state.notice {
                ui.label(RichText::new(notice).strong());
            }
            show_error(ui, &state.error);
            save = primary(ui, "Enregistrer", !busy);
            ui.horizontal(|ui| {
                back = ui.link("Retour").clicked();
                if busy {
                    ui.spinner();
                }
            });
        },
    );
    // Tried on at once: the rider wears what is chosen.
    if (look, weight) != before {
        config.appearance = Some(look);
        config.weight_kg = Some(weight);
    }
    if save {
        let _ = config.save();
        match config.token.clone() {
            // The colours go with the account; the weight stays here.
            Some(token) => {
                let server = state.server.clone();
                let profile = Profile {
                    display_name: None,
                    appearance: Some(look),
                };
                state.run(move || {
                    Reply::Profile(Client::new(&server).update_profile(&token, &profile))
                });
            }
            None => state.notice = Some("Enregistré sur cet ordinateur.".to_string()),
        }
    }
    if back {
        state.notice = None;
        state.error = None;
        next.set(Screen::Menu);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_has_its_colour_and_the_default_is_on_offer() {
        let defaults = Appearance::default();
        let mut look = defaults;
        for (n, part) in PARTS.iter().enumerate() {
            // The default can be picked again after trying another.
            let current = *(part.colour)(&mut look);
            assert!(part.palette.contains(&current.0), "{}", part.label);
            // Each part is its own.
            *(part.colour)(&mut look) = Rgb(n as u32);
        }
        let all = [
            look.jersey,
            look.sleeves,
            look.shorts,
            look.helmet,
            look.frame,
            look.wheels,
            look.skin,
        ];
        for (n, colour) in all.iter().enumerate() {
            assert_eq!(colour.0, n as u32);
        }
    }
}
