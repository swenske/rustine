//! What the rider sees while riding (`rustine_game::hud::Hud`), drawn
//! with egui.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, RichText};
use rustine_game::hud::{Hud, Others};

use super::theme::ACCENT;
use crate::devices::Devices;
use crate::presence::Presence;
use crate::ride::RideSession;
use crate::route::Course;

pub fn hud(
    ctx: &egui::Context,
    session: &RideSession,
    devices: &Devices,
    presence: &Presence,
    course: &Course,
    // Escape leaves the game rather than the ride.
    quits: bool,
) {
    let hud = Hud::of(
        session,
        devices,
        presence,
        course.route.as_deref(),
        course.signs.shown(),
        quits,
    );
    let panel = |fill_alpha: u8| {
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(
                0x2b, 0x2d, 0x42, fill_alpha,
            ))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(egui::Margin::symmetric(18, 12))
    };
    let big = |v: &str| RichText::new(v).size(40.0).strong().color(Color32::WHITE);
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

    // The picture goes dark on the way from the end of a road back to
    // its start; the figures stay.
    if hud.dark > 0.0 {
        let alpha = (hud.dark * 255.0).round() as u8;
        ctx.layer_painter(egui::LayerId::background()).rect_filled(
            ctx.content_rect(),
            0.0,
            Color32::from_black_alpha(alpha),
        );
    }

    egui::Area::new(egui::Id::new("hud-left"))
        .anchor(Align2::LEFT_TOP, [24.0, 24.0])
        .show(ctx, |ui| {
            panel(200).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 26.0;
                    for figure in &hud.left {
                        ui.vertical(|ui| {
                            ui.label(label(&figure.name));
                            ui.horizontal(|ui| {
                                ui.label(big(&figure.value));
                                ui.label(unit(&figure.unit));
                            });
                        });
                    }
                    if let Some(brake) = &hud.brake {
                        ui.vertical(|ui| {
                            ui.label(label(""));
                            ui.label(RichText::new(brake).size(26.0).strong().color(ACCENT));
                        });
                    }
                });
            });
        });

    egui::Area::new(egui::Id::new("hud-right"))
        .anchor(Align2::RIGHT_TOP, [-24.0, 24.0])
        .show(ctx, |ui| {
            panel(200).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 26.0;
                    for figure in &hud.right {
                        ui.vertical(|ui| {
                            ui.label(label(&figure.name));
                            ui.horizontal(|ui| {
                                ui.label(big(&figure.value));
                                if !figure.unit.is_empty() {
                                    ui.label(unit(&figure.unit));
                                }
                            });
                        });
                    }
                });
            });
        });

    if hud.others != Others::Nobody {
        egui::Area::new(egui::Id::new("hud-riders"))
            .anchor(Align2::RIGHT_TOP, [-24.0, 130.0])
            .show(ctx, |ui| {
                panel(190).show(ui, |ui| match &hud.others {
                    Others::Nobody => {}
                    Others::Word(word) => {
                        ui.label(unit(word));
                    }
                    Others::Riders { rows, more } => {
                        ui.label(label(rustine_game::i18n::t("hud.riders")));
                        egui::Grid::new("hud-riders-grid")
                            .num_columns(3)
                            .spacing([18.0, 4.0])
                            .show(ui, |ui| {
                                for [name, gap, speed] in rows {
                                    ui.label(
                                        RichText::new(name)
                                            .size(16.0)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                    ui.label(unit(gap));
                                    ui.label(unit(speed));
                                    ui.end_row();
                                }
                            });
                        if let Some(more) = more {
                            ui.label(label(more));
                        }
                    }
                });
            });
    }

    if let Some(asleep) = &hud.controllers_asleep {
        egui::Area::new(egui::Id::new("hud-controllers"))
            .anchor(Align2::CENTER_TOP, [0.0, 24.0])
            .show(ctx, |ui| {
                panel(200).show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(asleep)
                                .size(15.0)
                                .color(Color32::from_rgb(0xf4, 0xa2, 0x61)),
                        )
                        .extend(),
                    );
                });
            });
    }
    // The place just entered, as a road sign would say it.
    if let Some(name) = &hud.place {
        egui::Area::new(egui::Id::new("hud-place"))
            .anchor(Align2::CENTER_TOP, [0.0, 84.0])
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(0xf7, 0xf2, 0xe6))
                    .stroke(egui::Stroke::new(3.0, Color32::from_rgb(0xc0, 0x39, 0x2b)))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(26, 10))
                    .show(ui, |ui| {
                        // On one line, however long: the sign keeps the
                        // width of the last name it showed.
                        ui.add(
                            egui::Label::new(
                                RichText::new(name)
                                    .size(28.0)
                                    .strong()
                                    .color(Color32::from_rgb(0x2b, 0x2d, 0x42)),
                            )
                            .extend(),
                        );
                    });
            });
    }
    // The profile of the route, and where the rider is on it.
    if let Some(profile) = &hud.profile {
        egui::Area::new(egui::Id::new("hud-profile"))
            .anchor(Align2::LEFT_BOTTOM, [24.0, -72.0])
            .show(ctx, |ui| {
                panel(170).show(ui, |ui| {
                    let (width, height) = (430.0, 54.0);
                    let (area, _) =
                        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
                    let at = |(x, y): (f32, f32)| {
                        egui::pos2(area.left() + width * x, area.bottom() - y * (height - 6.0))
                    };
                    // Pale where the road is paved, the colour of sand
                    // where it is not.
                    let painter = ui.painter();
                    for (points, paved) in &profile.pieces {
                        let color = if *paved {
                            Color32::from_rgb(0xf4, 0xef, 0xe6)
                        } else {
                            Color32::from_rgb(0xe9, 0xb8, 0x5c)
                        };
                        painter.add(egui::Shape::line(
                            points.iter().map(|p| at(*p)).collect(),
                            egui::Stroke::new(2.0, color),
                        ));
                    }
                    let mark = at(profile.here);
                    painter.line_segment(
                        [egui::pos2(mark.x, area.bottom()), mark],
                        egui::Stroke::new(2.0, ACCENT),
                    );
                    painter.circle_filled(mark, 4.5, ACCENT);
                    ui.label(label(&profile.caption));
                    if let Some(source) = &profile.source {
                        ui.label(
                            RichText::new(source)
                                .size(10.5)
                                .color(Color32::from_rgb(0x9a, 0x95, 0x8a)),
                        );
                    }
                });
            });
    }

    egui::Area::new(egui::Id::new("hud-bottom"))
        .anchor(Align2::CENTER_BOTTOM, [0.0, -20.0])
        .show(ctx, |ui| {
            panel(190).show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&hud.bottom)
                            .size(15.0)
                            .color(Color32::from_rgb(0xf4, 0xef, 0xe6)),
                    )
                    .extend(),
                );
            });
        });
}
