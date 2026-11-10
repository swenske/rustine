//! What the rider sees while riding: power, cadence, speed, laps.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, RichText};

use super::theme::ACCENT;
use crate::devices::Devices;
use crate::presence::{Link, Presence};
use crate::ride::{PowerSource, RideSession};

/// Riders named in the list of who is on the track.
const RIDERS_SHOWN: usize = 8;

/// Where another rider is, in words.
fn gap_text(gap_m: f32) -> String {
    if gap_m.abs() < 2.0 {
        "à ta hauteur".to_string()
    } else if gap_m > 0.0 {
        format!("{gap_m:.0} m devant")
    } else {
        format!("{:.0} m derrière", -gap_m)
    }
}

pub fn hud(
    ctx: &egui::Context,
    session: &RideSession,
    devices: &Devices,
    presence: &Presence,
    demo: bool,
) {
    let panel = |fill_alpha: u8| {
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(
                0x2b, 0x2d, 0x42, fill_alpha,
            ))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(egui::Margin::symmetric(18, 12))
    };
    let big = |v: String| RichText::new(v).size(40.0).strong().color(Color32::WHITE);
    let unit = |v: &str| {
        RichText::new(v)
            .size(16.0)
            .color(Color32::from_rgb(0xe6, 0xdf, 0xd2))
    };
    let label = |v: &str| {
        RichText::new(v)
            .size(13.0)
            .color(Color32::from_rgb(0xb8, 0xb2, 0xa6))
    };

    egui::Area::new(egui::Id::new("hud-left"))
        .anchor(Align2::LEFT_TOP, [24.0, 24.0])
        .show(ctx, |ui| {
            panel(200).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 26.0;
                    for (name, value, u) in [
                        ("PUISSANCE", format!("{:.0}", session.power_w), "W"),
                        ("CADENCE", format!("{:.0}", session.cadence_rpm), "tr/min"),
                        (
                            "VITESSE",
                            format!("{:.1}", session.motion.speed_kmh()),
                            "km/h",
                        ),
                    ] {
                        ui.vertical(|ui| {
                            ui.label(label(name));
                            ui.horizontal(|ui| {
                                ui.label(big(value));
                                ui.label(unit(u));
                            });
                        });
                    }
                    if let Some(hr) = session.heart_rate {
                        ui.vertical(|ui| {
                            ui.label(label("CARDIO"));
                            ui.horizontal(|ui| {
                                ui.label(big(hr.to_string()));
                                ui.label(unit("bpm"));
                            });
                        });
                    }
                    if session.brake > 0.05 {
                        ui.vertical(|ui| {
                            ui.label(label(""));
                            ui.label(RichText::new("FREIN").size(26.0).strong().color(ACCENT));
                        });
                    }
                });
            });
        });

    let elapsed = session.motion.elapsed_s as u64;
    egui::Area::new(egui::Id::new("hud-right"))
        .anchor(Align2::RIGHT_TOP, [-24.0, 24.0])
        .show(ctx, |ui| {
            panel(200).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 26.0;
                    for (name, value, u) in [
                        ("TOURS", session.laps().to_string(), ""),
                        (
                            "DISTANCE",
                            format!("{:.2}", session.motion.distance_m / 1000.0),
                            "km",
                        ),
                        (
                            "TEMPS",
                            format!(
                                "{}:{:02}:{:02}",
                                elapsed / 3600,
                                elapsed / 60 % 60,
                                elapsed % 60
                            ),
                            "",
                        ),
                    ] {
                        ui.vertical(|ui| {
                            ui.label(label(name));
                            ui.horizontal(|ui| {
                                ui.label(big(value));
                                if !u.is_empty() {
                                    ui.label(unit(u));
                                }
                            });
                        });
                    }
                });
            });
        });

    // The others on the track, or why there are none to see.
    let others = presence.others(session.track_m());
    let word = match presence.link() {
        Link::Off => None,
        Link::Connecting => Some("Connexion à la piste…"),
        Link::Lost => Some("Connexion perdue : nouvel essai…"),
        Link::Unsupported => Some("Ce serveur ne fait pas encore rouler à plusieurs."),
        Link::Refused => Some("Session expirée : reconnecte-toi pour rouler à plusieurs."),
        Link::Online if others.is_empty() => Some("Seul sur la piste pour l'instant."),
        Link::Online => None,
    };
    if word.is_some() || !others.is_empty() {
        egui::Area::new(egui::Id::new("hud-riders"))
            .anchor(Align2::RIGHT_TOP, [-24.0, 130.0])
            .show(ctx, |ui| {
                panel(190).show(ui, |ui| {
                    if let Some(word) = word {
                        ui.label(unit(word));
                        return;
                    }
                    ui.label(label("SUR LA PISTE"));
                    egui::Grid::new("hud-riders-grid")
                        .num_columns(3)
                        .spacing([18.0, 4.0])
                        .show(ui, |ui| {
                            for other in others.iter().take(RIDERS_SHOWN) {
                                ui.label(
                                    RichText::new(&other.name)
                                        .size(16.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                );
                                ui.label(unit(&gap_text(other.gap_m)));
                                ui.label(unit(&format!("{:.0} km/h", other.speed_kmh)));
                                ui.end_row();
                            }
                        });
                    if others.len() > RIDERS_SHOWN {
                        ui.label(label(&format!(
                            "et {} de plus",
                            others.len() - RIDERS_SHOWN
                        )));
                    }
                });
            });
    }

    if devices.bluetooth_on() && devices.controllers.is_empty() {
        egui::Area::new(egui::Id::new("hud-controllers"))
            .anchor(Align2::CENTER_TOP, [0.0, 24.0])
            .show(ctx, |ui| {
                panel(200).show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Manettes non connectées : appuie sur un bouton de chaque manette pour les réveiller",
                            )
                            .size(15.0)
                            .color(Color32::from_rgb(0xf4, 0xa2, 0x61)),
                        )
                        .extend(),
                    );
                });
            });
    }
    let source = match session.source {
        PowerSource::Trainer => format!(
            "Home-trainer : {}",
            devices.trainer.clone().unwrap_or_default()
        ),
        PowerSource::Simulated => "Démo : puissance simulée".to_string(),
        PowerSource::Keyboard => {
            "Pas de home-trainer : touches haut / bas pour la puissance".to_string()
        }
    };
    let hint = if demo {
        "Tirer les palettes (ou gauche / droite) : changer de ligne   ·   Pousser (ou Espace) : freiner   ·   Échap : quitter"
    } else {
        "Tirer les palettes (ou gauche / droite) : changer de ligne   ·   Pousser (ou Espace) : freiner   ·   Échap : menu"
    };
    egui::Area::new(egui::Id::new("hud-bottom"))
        .anchor(Align2::CENTER_BOTTOM, [0.0, -20.0])
        .show(ctx, |ui| {
            panel(190).show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{source}   ·   {hint}"))
                            .size(15.0)
                            .color(Color32::from_rgb(0xf4, 0xef, 0xe6)),
                    )
                    .extend(),
                );
            });
        });
}
