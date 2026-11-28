//! A ride made up for the settings' picture of the HUD: a climb in
//! hairpins, a few riders ahead and behind, an FTP of 250 W, the last
//! minutes of an effort, so that every element shows what it would in a
//! ride. Nobody's: the names are the game's own.

use crate::devices::Devices;
use crate::hud::{Figure, Hud, Map, More, Others, Profile, RoadAhead, Row, gap_text, ladder};
use crate::hud_layout::{Figure as Kind, Layout};
use crate::hud_road::{Ahead, BARS, Steep};
use crate::i18n::{number, t};
use crate::map::Plan;
use crate::presence::Presence;
use crate::ride::RideSession;
use crate::tr;
use crate::zones::{Zone, Zones};

/// The riders around: name, flag, gap (metres), ghost.
const AROUND: [(&str, Option<&str>, f32, bool); 8] = [
    ("Léa M.", Some("FR"), 38.0, false),
    ("Pierre Kiroule · 3,0 W/kg", None, 95.0, false),
    ("Jonas K.", Some("DE"), 230.0, false),
    ("Marta P.", Some("ES"), 560.0, false),
    ("Tom H.", Some("NL"), -24.0, false),
    ("Sam R.", Some("IT"), -100.0, true),
    ("Nico V.", Some("BE"), -340.0, false),
    ("Ana S.", Some("IT"), -760.0, false),
];

/// A climb in hairpins, in the map's box.
fn climb() -> Vec<(f32, f32)> {
    let mut points = vec![(0.64, 0.98), (0.52, 0.965)];
    let (mut x, mut y) = (0.42, 0.945);
    for i in 0..8 {
        let to = if i % 2 == 0 {
            0.87 - 0.04 * (i as f32 * 1.3).cos()
        } else {
            0.13 + 0.04 * (i as f32 * 1.7).sin()
        };
        let down = y - 0.042;
        for k in 0..=16 {
            let f = k as f32 / 16.0;
            points.push((x + (to - x) * f, y + (down - y) * f));
        }
        (x, y) = (to, down);
        if i < 7 {
            let right = i % 2 == 0;
            let centre = y - 0.036;
            for k in 1..12 {
                let a = std::f32::consts::FRAC_PI_2
                    + if right { -1.0 } else { 1.0 } * std::f32::consts::PI * k as f32 / 12.0;
                points.push((x + 0.036 * a.cos(), centre + 0.036 * a.sin()));
            }
            y -= 0.072;
        }
    }
    points.push((0.18, 0.065));
    points
}

/// The ride made up, as the HUD and its elements would show it.
pub fn sample(layout: &Layout) -> (Hud, More) {
    let zones = Zones {
        ftp_w: Some(250),
        max_heart_bpm: Some(188),
    };
    let session = RideSession {
        power_w: 238.0,
        power_smooth_w: 238.0,
        cadence_rpm: 88.0,
        heart_rate: Some(152),
        grade: 0.053,
        ..RideSession::default()
    };
    let mut hud = Hud::of(
        &session,
        &Devices::default(),
        &Presence::default(),
        None,
        None,
        None,
        Some(72.0),
        zones,
        crate::devices::Uses {
            controllers: true,
            heart: true,
        },
    );
    // A trainer, both controllers and a heart rate monitor.
    hud.devices = Some(crate::devices::Standing {
        connected: 4,
        missing: Vec::new(),
    });
    let figure = |name: &str, value: &str, unit: &str, zone: Option<Zone>| Figure {
        name: name.to_string(),
        value: value.to_string(),
        unit: unit.to_string(),
        zone,
        mean: None,
    };
    hud.band.east = vec![
        figure(t("hud.speed"), &number(17.2, 1), "km/h", None),
        figure(t("hud.grade"), &number(5.3, 1), "%", None),
    ];
    hud.band.line = vec![
        figure(t("hud.distance"), &number(4.26, 2), "km", None),
        figure(t("hud.time"), "0:17:02", "", None),
        figure(t("hud.altitude"), "596", "m", None),
        figure(t("hud.temperature"), "9", "°C", None),
        figure(t("hud.gear"), "14", "/ 24", None),
    ];
    let rows: Vec<Row> = AROUND
        .iter()
        .map(|(name, country, gap, ghost)| Row {
            name: if *ghost {
                tr!("company.ghost", name = *name)
            } else {
                (*name).to_string()
            },
            country: country.map(str::to_string),
            gap: gap_text(*gap),
            gap_m: *gap,
            speed: format!("{:.0} km/h", 17.0 + gap / 400.0),
            ghost: *ghost,
            emote: None,
        })
        .collect();
    hud.others = Others::Riders {
        title: t("hud.riders_road").to_string(),
        rows: rows.clone(),
        hidden: 0,
    };
    let line = climb();
    let points: Vec<[f32; 2]> = line
        .iter()
        .map(|(x, y)| [x * 20_000.0, y * 20_000.0])
        .collect();
    let plan = Plan::of(&points, &vec![true; points.len()], false);
    let done = 0.17;
    let at = |share: f32| line[((line.len() - 1) as f32 * share) as usize];
    if let Some(plan) = plan {
        hud.map = Some(Map {
            here: at(done),
            others: rows
                .iter()
                .map(|r| at((done + r.gap_m / 25_000.0).clamp(0.0, 1.0)))
                .collect(),
            plan,
        });
    }
    let bars: Vec<(f32, Steep)> = (0..BARS)
        .map(|k| {
            let f = k as f32 / BARS as f32;
            let wave = (f * 23.0).sin() * 0.03;
            (
                0.12 + 0.86 * f + wave * 0.3,
                if wave > 0.015 {
                    Steep::Steep
                } else {
                    Steep::Climb
                },
            )
        })
        .collect();
    hud.profile = Some(Profile {
        pieces: vec![(
            bars.iter()
                .enumerate()
                .map(|(k, (h, _))| (k as f32 / BARS as f32, *h))
                .collect(),
            true,
        )],
        here: (done, 0.2),
        others: rows
            .iter()
            .map(|r| (done + r.gap_m / 25_000.0, 0.2))
            .collect(),
        caption: String::new(),
        source: None,
    });
    // The last minutes of an effort, a surge now and then.
    let seconds = (0..300)
        .map(|k| {
            let f = k as f32;
            let surge = if k % 45 < 11 {
                125.0 * (std::f32::consts::PI * (k % 45) as f32 / 11.0).sin()
            } else {
                0.0
            };
            let power = 226.0 + 20.0 * (f / 17.0).sin() + 12.0 * (f / 5.3).sin() + surge;
            (
                power,
                Some((140.0 + 0.06 * power + 6.0 * (f / 30.0).sin()) as u16),
            )
        })
        .collect();
    let mut figures = Vec::new();
    for kind in layout.figures_shown() {
        let shown = match kind {
            // With their means, as a ride shows them.
            Kind::Cadence => hud.band.west.first().cloned().map(|f| Figure {
                mean: Some(tr!("hud.mean_value", value = "86")),
                ..f
            }),
            Kind::Heart => hud.band.west.get(1).cloned().map(|f| Figure {
                mean: Some(tr!("hud.mean_value", value = "146")),
                ..f
            }),
            Kind::Speed => hud.band.east.first().cloned().map(|f| Figure {
                mean: Some(tr!("hud.mean_value", value = number(16.4, 1))),
                ..f
            }),
            Kind::Grade => hud.band.east.get(1).cloned(),
            Kind::Distance => hud.band.line.first().cloned(),
            Kind::Time => hud.band.line.get(1).cloned(),
            Kind::Climbed => Some(figure(t("hud.climbed"), "216", "m", None)),
            Kind::Altitude => hud.band.line.get(2).cloned(),
            Kind::Temperature => hud.band.line.get(3).cloned(),
            Kind::Gear => hud.band.line.get(4).cloned(),
            Kind::Other => None,
        };
        if let Some(shown) = shown {
            figures.push((kind, shown));
        }
    }
    let road = hud.map.as_ref().map(|map| RoadAhead {
        name: rustine_world::listenbourg::NAME.to_string(),
        along: tr!("hud.along", done = number(4.3, 1), total = number(25.0, 1)),
        altitude: "596 m".to_string(),
        ahead: Ahead {
            next_km: 0.058,
            kms: vec![(5, 0.054, 0.3), (6, 0.061, 0.0), (7, 0.048, 0.0)],
            next3: (0..60)
                .map(|k| {
                    (
                        k as f32 / 60.0,
                        if k % 20 < 7 {
                            Steep::Steep
                        } else {
                            Steep::Climb
                        },
                    )
                })
                .collect(),
            next3_kms: vec![(0.23, 6), (0.57, 7), (0.9, 8)],
            next3_grade: 0.052,
            top_m: Some(20_700.0),
            end_m: 20_700.0,
            climb_left_m: 1045.0,
            hairpin: Some((2, 430.0)),
            hairpins_left: 6,
        },
        bars,
        done,
        forward: (1.0, -0.2),
        stops: vec![(at(0.012), false), (at(0.36), true)],
        hairpins: (1..8).map(|k| at(k as f32 / 8.0)).collect(),
        side_m: map.plan.side_m(),
        trail: (0..=40).map(|k| at(done * k as f32 / 40.0)).collect(),
    });
    let more = More {
        figures,
        mean: tr!("hud.mean", w = "231"),
        zone: zones.power(238.0),
        zone_s: Some([62.0, 176.0, 410.0, 236.0, 78.0, 30.0, 8.0]),
        ladder: ladder(&rows, layout.ahead(), layout.behind()),
        everyone: rows,
        seconds,
        zones,
        road,
        emote: None,
        me: None,
    };
    (hud, more)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud_layout::{Preset, Size};

    #[test]
    fn the_sample_shows_every_element_as_a_ride_would() {
        for preset in Preset::ALL {
            let mut layout = Layout::preset(preset);
            layout.figures.size = Size::Small;
            let (hud, more) = sample(&layout);
            assert_eq!(more.figures.len(), layout.figures_shown().len());
            assert!(hud.map.is_some() && more.road.is_some());
            assert_eq!(more.ladder.ahead.len(), layout.ahead().min(4));
            assert_eq!(more.seconds.len(), 300);
            assert!(matches!(hud.others, Others::Riders { .. }));
        }
    }
}
