//! What the rider sees while riding: power, cadence, speed, laps.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, RichText};

use super::theme::ACCENT;
use crate::devices::Devices;
use crate::i18n::{number, t, tr, trn};
use crate::presence::{Link, Presence};
use crate::ride::{PowerSource, RideSession};

/// Riders named in the list of who is on the track.
const RIDERS_SHOWN: usize = 8;

/// Where another rider is, in words.
fn gap_text(gap_m: f32) -> String {
    if gap_m.abs() < 2.0 {
        t("hud.level").to_string()
    } else if gap_m > 0.0 {
        tr!("hud.ahead", m = format!("{gap_m:.0}"))
    } else {
        tr!("hud.behind", m = format!("{:.0}", -gap_m))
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
                        (t("hud.power"), format!("{:.0}", session.power_w), "W"),
                        (
                            t("hud.cadence"),
                            format!("{:.0}", session.cadence_rpm),
                            t("hud.cadence_unit"),
                        ),
                        (
                            t("hud.speed"),
                            number(f64::from(session.motion.speed_kmh()), 1),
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
                            ui.label(label(t("hud.heart")));
                            ui.horizontal(|ui| {
                                ui.label(big(hr.to_string()));
                                ui.label(unit("bpm"));
                            });
                        });
                    }
                    if session.brake > 0.05 {
                        ui.vertical(|ui| {
                            ui.label(label(""));
                            ui.label(
                                RichText::new(t("hud.brake"))
                                    .size(26.0)
                                    .strong()
                                    .color(ACCENT),
                            );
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
                        (t("hud.laps"), session.laps().to_string(), ""),
                        (
                            t("hud.distance"),
                            number(session.motion.distance_m / 1000.0, 2),
                            "km",
                        ),
                        (
                            t("hud.time"),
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
        Link::Connecting => Some(t("hud.connecting")),
        Link::Lost => Some(t("hud.lost")),
        Link::Unsupported => Some(t("hud.unsupported")),
        Link::Refused => Some(t("hud.refused")),
        Link::Online if others.is_empty() => Some(t("hud.alone")),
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
                    ui.label(label(t("hud.riders")));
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
                        ui.label(label(&trn!("hud.more", others.len() - RIDERS_SHOWN)));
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
                            RichText::new(t("hud.controllers_asleep"))
                                .size(15.0)
                                .color(Color32::from_rgb(0xf4, 0xa2, 0x61)),
                        )
                        .extend(),
                    );
                });
            });
    }
    let source = match session.source {
        PowerSource::Trainer => tr!(
            "hud.source_trainer",
            name = devices.trainer.clone().unwrap_or_default()
        ),
        PowerSource::Simulated => t("hud.source_simulated").to_string(),
        PowerSource::Keyboard => t("hud.source_keyboard").to_string(),
    };
    let hint = if demo {
        t("hud.hint_quit")
    } else {
        t("hud.hint_menu")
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
