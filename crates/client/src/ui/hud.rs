//! What the rider sees while riding: power, cadence, speed, the virtual
//! gear, laps.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, RichText};

use super::theme::ACCENT;
use crate::devices::Devices;
use crate::i18n::{number, t, tr, trn};
use crate::presence::{Link, Presence};
use crate::ride::{PowerSource, RideSession};
use crate::route::Course;
use crate::trainer::Gear;
use rustine_world::Surface;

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
    course: &Course,
    // Escape leaves the game rather than the ride.
    quits: bool,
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

    // The picture goes dark on the way from the end of a road back to
    // its start; the figures stay.
    if session.dark > 0.0 {
        let alpha = (session.dark.clamp(0.0, 1.0) * 255.0).round() as u8;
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
                    if devices.gears() {
                        ui.vertical(|ui| {
                            ui.label(label(t("hud.gear")));
                            ui.horizontal(|ui| {
                                ui.label(big(devices.gear.0.to_string()));
                                ui.label(unit(&format!("/ {}", Gear::COUNT)));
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
                    // On a road: its slope and the altitude; on the track: laps.
                    let first = match &course.route {
                        Some(route) => [
                            (
                                t("hud.grade"),
                                number(f64::from(session.grade) * 100.0, 1),
                                "%",
                            ),
                            (
                                t("hud.altitude"),
                                format!("{:.0}", route.altitude(session.road_m())),
                                "m",
                            ),
                        ]
                        .to_vec(),
                        None => vec![(t("hud.laps"), session.laps().to_string(), "")],
                    };
                    let rest = [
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
                    ];
                    for (name, value, u) in first.into_iter().chain(rest) {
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
    let hint = match (quits, devices.gears()) {
        (true, false) => t("hud.hint_quit"),
        (false, false) => t("hud.hint_menu"),
        (true, true) => t("hud.hint_quit_gears"),
        (false, true) => t("hud.hint_menu_gears"),
    };
    if let Some(route) = &course.route {
        // The place just entered, as a road sign would say it.
        if let Some((name, _)) = &course.entered {
            egui::Area::new(egui::Id::new("hud-place"))
                .anchor(Align2::CENTER_TOP, [0.0, 84.0])
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(0xf7, 0xf2, 0xe6))
                        .stroke(egui::Stroke::new(3.0, Color32::from_rgb(0xc0, 0x39, 0x2b)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::symmetric(26, 10))
                        .show(ui, |ui| {
                            // On one line, however long: the sign keeps
                            // the width of the last name it showed.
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
        egui::Area::new(egui::Id::new("hud-profile"))
            .anchor(Align2::LEFT_BOTTOM, [24.0, -72.0])
            .show(ctx, |ui| {
                panel(170).show(ui, |ui| {
                    let (width, height) = (430.0, 54.0);
                    let (area, _) =
                        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
                    let (low, high) = route
                        .line
                        .iter()
                        .fold((f32::MAX, f32::MIN), |(low, high), p| {
                            (low.min(p[2]), high.max(p[2]))
                        });
                    let span = (high - low).max(20.0);
                    let count = route.line.len();
                    let at = |k: usize| {
                        let x = area.left() + width * k as f32 / (count - 1).max(1) as f32;
                        let y = area.bottom() - (route.line[k][2] - low) / span * (height - 6.0);
                        egui::pos2(x, y)
                    };
                    // The profile: pale where the road is paved, the colour
                    // of sand where it is not.
                    let every = (count / 280).max(1);
                    let painter = ui.painter();
                    let samples: Vec<usize> = (0..count).step_by(every).collect();
                    let paved = |k: usize| route.surfaces[k] == Surface::Paved;
                    let mut from = 0;
                    while from + 1 < samples.len() {
                        let mut to = from + 1;
                        while to + 1 < samples.len() && paved(samples[to]) == paved(samples[from]) {
                            to += 1;
                        }
                        let color = if paved(samples[from]) {
                            Color32::from_rgb(0xf4, 0xef, 0xe6)
                        } else {
                            Color32::from_rgb(0xe9, 0xb8, 0x5c)
                        };
                        painter.add(egui::Shape::line(
                            samples[from..=to].iter().map(|k| at(*k)).collect(),
                            egui::Stroke::new(2.0, color),
                        ));
                        from = to;
                    }
                    let done = session.road_m().rem_euclid(f64::from(route.length));
                    let here = ((done / f64::from(route.length)) * (count - 1) as f64) as usize;
                    let mark = at(here.min(count - 1));
                    painter.line_segment(
                        [egui::pos2(mark.x, area.bottom()), mark],
                        egui::Stroke::new(2.0, ACCENT),
                    );
                    painter.circle_filled(mark, 4.5, ACCENT);
                    let (done_km, total_km) = (
                        number(done / 1000.0, 1),
                        number(f64::from(route.length) / 1000.0, 1),
                    );
                    let climb = format!("{:.0}", route.climb);
                    let off_asphalt = match session.surface {
                        Surface::Paved => None,
                        Surface::Gravel => Some(t("hud.surface_gravel")),
                        Surface::Track => Some(t("hud.surface_track")),
                        Surface::Path => Some(t("hud.surface_path")),
                    };
                    ui.label(label(&match off_asphalt {
                        Some(surface) => tr!(
                            "hud.of_route_on",
                            done = done_km,
                            total = total_km,
                            climb = climb,
                            surface = surface
                        ),
                        None => tr!(
                            "hud.of_route",
                            done = done_km,
                            total = total_km,
                            climb = climb
                        ),
                    }));
                    if let Some(source) = route.sources.first() {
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
                        RichText::new(format!("{source}   ·   {hint}"))
                            .size(15.0)
                            .color(Color32::from_rgb(0xf4, 0xef, 0xe6)),
                    )
                    .extend(),
                );
            });
        });
}
