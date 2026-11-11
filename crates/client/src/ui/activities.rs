//! What was ridden: the latest rides on the menu, and one of them looked
//! at closely, with its file to take elsewhere.

use std::fs;
use std::path::{Path, PathBuf};

use bevy::prelude::NextState;
use bevy_egui::egui::{self, Color32, RichText, Sense, Stroke};
use directories::{ProjectDirs, UserDirs};
use rustine_net::activity::{ActivityDetail, ActivitySummary, Samples, Source, fit};
use rustine_net::connections::{Export, ExportError, ExportState};

use super::routes::line;
use super::settings::{STRAVA, strava_page};
use super::theme::{ACCENT, Footer, FooterAction, MUTED, card, primary, show_error};
use super::{Reply, Ui};
use crate::Screen;
use crate::api::Client;
use crate::clock;
use crate::config::Config;
use crate::i18n::{number, t, tr, trn};
use crate::logfile;

/// As many rides as the menu shows.
pub const LATEST: usize = 5;

/// The texts that name the months, January first.
const MONTHS: [&str; 12] = [
    "month.january",
    "month.february",
    "month.march",
    "month.april",
    "month.may",
    "month.june",
    "month.july",
    "month.august",
    "month.september",
    "month.october",
    "month.november",
    "month.december",
];

// The chart's colours: the ground the ride went over, and over it the
// power and the heart.
const GROUND: Color32 = Color32::from_rgb(0xe3, 0xd5, 0xbd);
const POWER: Color32 = Color32::from_rgb(0x26, 0x46, 0x53);
const HEART: Color32 = ACCENT;

/// The rides of the rider logged in, as far as the menus know them.
#[derive(Default)]
pub struct Rides {
    /// The latest, the most recent first; none until the server said.
    pub latest: Option<Vec<ActivitySummary>>,
    /// The server could not say.
    pub failed: bool,
    /// The one being looked at.
    pub shown: Option<Shown>,
    /// How many rides this game had sent when the list was last asked for.
    pub sent_seen: usize,
}

/// A ride being looked at.
pub struct Shown {
    pub summary: ActivitySummary,
    /// Its seconds, once the server gave them.
    pub detail: Option<ActivityDetail>,
    /// Why they will not come.
    pub failed: Option<String>,
    /// Deleting it was asked for, and waits for a yes.
    confirm: bool,
    /// Where its file was saved.
    notice: Option<String>,
    /// When to ask again where it stands at Strava, while it is on its
    /// way there.
    next_look: f64,
}

impl Shown {
    pub fn new(summary: ActivitySummary) -> Self {
        Self {
            summary,
            detail: None,
            failed: None,
            confirm: false,
            notice: None,
            next_look: 0.0,
        }
    }
}

impl Rides {
    /// A ride's standing at Strava changed: wherever the ride shows.
    pub fn set_export(&mut self, id: i64, export: Export) {
        if let Some(shown) = self.shown.as_mut().filter(|s| s.summary.id == id) {
            shown.summary.strava = Some(export.clone());
        }
        let listed = self.latest.iter_mut().flatten().find(|ride| ride.id == id);
        if let Some(ride) = listed {
            ride.strava = Some(export);
        }
    }
}

/// Where a file is handed over by hand: the pages of the two sites most
/// rides go to. Garmin offers independent applications no other way in.
const GARMIN_IMPORT: &str = "https://connect.garmin.com/app/import-data";
const STRAVA_IMPORT: &str = "https://www.strava.com/upload/select";

/// Seconds between two looks at a ride on its way to Strava.
const LOOK_EVERY_S: f64 = 3.0;

/// Why a ride is not at Strava, in the player's words.
fn failure(export: &Export) -> String {
    match export.error {
        Some(ExportError::NotLinked) => t("activity.strava_not_linked").to_string(),
        Some(ExportError::Unauthorized) => t("activity.strava_unauthorized").to_string(),
        Some(ExportError::Unreachable) => t("activity.strava_unreachable").to_string(),
        Some(ExportError::Refused) => match export.detail.as_deref() {
            Some(detail) => tr!("activity.strava_refused", detail = detail),
            None => t("activity.strava_failed").to_string(),
        },
        Some(ExportError::Unknown) | None => t("activity.strava_failed").to_string(),
    }
}

/// When a ride started, on the clock it was ridden by.
fn started(ride: &ActivitySummary) -> clock::Shown {
    let offset = ride
        .utc_offset_s
        .unwrap_or_else(|| clock::local_offset_s(ride.started_at));
    clock::shown(ride.started_at, offset)
}

fn month(at: &clock::Shown) -> &'static str {
    t(MONTHS[(at.month as usize).clamp(1, 12) - 1])
}

/// A ride in a line of the menu: its day, how far, how long, how high.
fn brief(ride: &ActivitySummary) -> String {
    let at = started(ride);
    let day = tr!("activity.day", day = at.day, month = month(&at));
    let km = number(f64::from(ride.distance_m) / 1000.0, 1);
    let time = clock::span(ride.moving_s);
    if ride.climb_m >= 1.0 {
        tr!(
            "menu.ride_detail_climb",
            day = day,
            km = km,
            time = time,
            climb = format!("{:.0}", ride.climb_m)
        )
    } else {
        tr!("menu.ride_detail", day = day, km = km, time = time)
    }
}

/// The day and the time a ride started, and what its power came from.
fn headline(ride: &ActivitySummary) -> String {
    let at = started(ride);
    let when = tr!(
        "activity.when",
        day = at.day,
        month = month(&at),
        year = at.year,
        hour = at.hour,
        minute = format!("{:02}", at.minute)
    );
    match ride.source {
        Source::Trainer => tr!("activity.on_trainer", when = when),
        Source::Keyboard => tr!("activity.on_keyboard", when = when),
        Source::Simulated => tr!("activity.simulated", when = when),
        Source::Unknown => when,
    }
}

/// The latest rides, on the menu, and how many this computer still holds
/// for the server. Gives the one that was clicked.
pub fn latest(ui: &mut egui::Ui, rides: &Rides, waiting: usize) -> Option<ActivitySummary> {
    let mut opened = None;
    ui.label(RichText::new(t("menu.rides")).strong().color(MUTED));
    let quiet = |ui: &mut egui::Ui, text: &str| {
        ui.label(RichText::new(text).small().color(MUTED));
    };
    if waiting > 0 {
        quiet(ui, &trn!("menu.rides_waiting", waiting));
    }
    match &rides.latest {
        Some(list) if list.is_empty() => quiet(ui, t("menu.rides_none")),
        Some(list) => {
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for ride in list.iter().take(LATEST) {
                    if ui.button(line(&ride.title, &brief(ride))).clicked() {
                        opened = Some(ride.clone());
                    }
                }
            });
        }
        None if rides.failed => quiet(ui, t("menu.rides_failed")),
        None => {
            ui.spinner();
        }
    }
    opened
}

/// What a ride adds up to: a name, a number, its unit.
fn figures(ride: &ActivitySummary) -> Vec<(&'static str, String, &'static str)> {
    let whole = |value: f32| format!("{value:.0}");
    let mut all = vec![
        (
            t("activity.distance"),
            number(f64::from(ride.distance_m) / 1000.0, 1),
            "km",
        ),
        (t("activity.time"), clock::span(ride.moving_s), ""),
    ];
    if ride.climb_m >= 1.0 {
        all.push((t("activity.climb"), whole(ride.climb_m), "m"));
    }
    if ride.moving_s > 0 {
        let kmh = f64::from(ride.distance_m) / f64::from(ride.moving_s) * 3.6;
        all.push((t("activity.speed"), number(kmh, 1), "km/h"));
    }
    if let Some(watts) = ride.avg_power_w {
        all.push((t("activity.power"), watts.to_string(), "W"));
    }
    if let Some(watts) = ride.max_power_w {
        all.push((t("activity.power_max"), watts.to_string(), "W"));
    }
    if let Some(rpm) = ride.avg_cadence_rpm {
        all.push((
            t("activity.cadence"),
            rpm.to_string(),
            t("hud.cadence_unit"),
        ));
    }
    if let Some(bpm) = ride.avg_heart_bpm {
        all.push((t("activity.heart"), bpm.to_string(), "bpm"));
    }
    if let Some(bpm) = ride.max_heart_bpm {
        all.push((t("activity.heart_max"), bpm.to_string(), "bpm"));
    }
    all.push((t("activity.energy"), ride.energy_kj.to_string(), "kJ"));
    all
}

fn show_figures(ui: &mut egui::Ui, ride: &ActivitySummary) {
    for row in figures(ride).chunks(3) {
        ui.columns(3, |columns| {
            for (column, (name, value, unit)) in columns.iter_mut().zip(row) {
                column.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
                column.label(RichText::new(*name).size(11.0).color(MUTED));
                column.horizontal(|ui| {
                    ui.label(RichText::new(value).size(22.0).strong());
                    ui.label(RichText::new(*unit).small().color(MUTED));
                });
            }
        });
    }
}

/// A column of a ride brought down to at most `points` values: the mean
/// of each stretch.
fn means<T: Copy + Into<f64>>(values: &[T], points: usize) -> Vec<f32> {
    let points = points.clamp(1, values.len().max(1));
    (0..points)
        .filter_map(|k| {
            let from = k * values.len() / points;
            let to = ((k + 1) * values.len() / points).clamp(from, values.len());
            let stretch = &values[from..to];
            let sum: f64 = stretch.iter().map(|v| (*v).into()).sum();
            (!stretch.is_empty()).then(|| (sum / stretch.len() as f64) as f32)
        })
        .collect()
}

/// The heart, without the holes a strap leaves: a second that says
/// nothing takes the one before.
fn beats(heart_bpm: &[u8]) -> Vec<u8> {
    let first = heart_bpm.iter().copied().find(|bpm| *bpm > 0).unwrap_or(0);
    heart_bpm
        .iter()
        .scan(first, |last, bpm| {
            if *bpm > 0 {
                *last = *bpm;
            }
            Some(*last)
        })
        .collect()
}

fn bounds(values: &[f32]) -> (f32, f32) {
    values.iter().fold((f32::MAX, f32::MIN), |(low, high), v| {
        (low.min(*v), high.max(*v))
    })
}

/// The ride from its first second to its last: the ground it went over,
/// and over it the power and the heart, each to its own scale.
fn chart(ui: &mut egui::Ui, samples: &Samples) {
    let size = egui::vec2(ui.available_width(), 130.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 10, Color32::from_rgb(0xf3, 0xea, 0xd9));
    let inner = rect.shrink(10.0);
    // A point every two pixels: finer than that shows nothing more.
    let points = (inner.width() / 2.0).max(1.0) as usize;
    let ground = means(&samples.altitude_dm, points);
    if !ground.is_empty() {
        let (low, high) = bounds(&ground);
        // Ten metres of relief at least: a flat road is drawn flat.
        let span = (high - low).max(100.0);
        let width = inner.width() / ground.len() as f32;
        for (k, dm) in ground.iter().enumerate() {
            let left = inner.left() + width * k as f32;
            let top = inner.bottom() - inner.height() * (0.08 + 0.55 * (dm - low) / span);
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(left, top),
                    egui::pos2(left + width + 0.5, inner.bottom()),
                ),
                0,
                GROUND,
            );
        }
    }
    let curve = |values: Vec<f32>, low: f32, high: f32, colour: Color32, width: f32| {
        let span = (high - low).max(1.0);
        let step = inner.width() / values.len().max(1) as f32;
        let line: Vec<egui::Pos2> = values
            .iter()
            .enumerate()
            .map(|(k, value)| {
                egui::pos2(
                    inner.left() + step * (k as f32 + 0.5),
                    inner.bottom() - inner.height() * ((value - low) / span).clamp(0.0, 1.0),
                )
            })
            .collect();
        painter.add(egui::Shape::line(line, Stroke::new(width, colour)));
    };
    let heart = means(&beats(&samples.heart_bpm), points);
    let with_heart = heart.iter().any(|bpm| *bpm > 0.0);
    if with_heart {
        let (low, high) = bounds(&heart);
        curve(heart, low - 25.0, high + 5.0, HEART, 1.5);
    }
    let power = means(&samples.power_w, points);
    let (_, most) = bounds(&power);
    curve(power, 0.0, most.max(100.0) * 1.05, POWER, 1.5);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let mut key = |colour: Color32, name: &str| {
            // A dot of the curve's colour: drawn, no font has to have it.
            let (dot, _) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.5, colour);
            ui.label(RichText::new(name).small().color(MUTED));
            ui.add_space(8.0);
        };
        key(POWER, t("activity.legend_power"));
        if with_heart {
            key(HEART, t("activity.legend_heart"));
        }
        if !samples.altitude_dm.is_empty() {
            key(GROUND, t("activity.legend_altitude"));
        }
    });
}

/// Where a ride's file goes: the player's downloads, where files to hand
/// to a website are looked for; else beside the game's own files.
fn export_dir() -> Option<PathBuf> {
    UserDirs::new()
        .and_then(|dirs| dirs.download_dir().map(Path::to_path_buf))
        .or_else(|| {
            ProjectDirs::from("", "", "Rustine").map(|dirs| dirs.data_local_dir().join("exports"))
        })
}

/// The name of a ride's file: the day and the time it started.
fn file_name(ride: &ActivitySummary) -> String {
    let at = started(ride);
    format!(
        "rustine-{:04}-{:02}-{:02}-{:02}{:02}.fit",
        at.year, at.month, at.day, at.hour, at.minute
    )
}

/// Writes the ride as a FIT file, with or without where it went, and
/// says where the file is.
fn save(detail: &ActivityDetail, position: bool) -> Result<PathBuf, String> {
    let dir = export_dir().ok_or_else(|| "no directory".to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(file_name(&detail.summary));
    fs::write(&path, fit(detail, position)).map_err(|e| e.to_string())?;
    Ok(path)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked {
    Nothing,
    Save,
    /// To delete: asks for a yes first.
    Confirm,
    Delete,
    Keep,
    Back,
    /// To Strava: for the first time, or again.
    Send,
    /// The ride's page at Strava.
    View,
    /// A site's page for handing a file over.
    Import(&'static str),
}

/// One ride: what it adds up to, how it went, and what to do with it.
pub fn activity(
    ctx: &egui::Context,
    state: &mut Ui,
    config: &Config,
    footer: &Footer,
    next: &mut NextState<Screen>,
) -> Option<FooterAction> {
    let busy = state.busy();
    let now = ctx.input(|input| input.time);
    let session = config.server.clone().zip(config.token.clone());
    // A ride on its way to Strava: asked after until it is there.
    let look = state.rides.shown.as_mut().and_then(|shown| {
        let on_its_way = shown
            .summary
            .strava
            .as_ref()
            .is_some_and(|export| export.state == ExportState::Queued);
        (on_its_way && now >= shown.next_look).then(|| {
            shown.next_look = now + LOOK_EVERY_S;
            shown.summary.id
        })
    });
    if let Some((id, (server, token))) = look.zip(session.clone()) {
        state.run_quietly(move || Reply::Export {
            id,
            asked: false,
            answer: Client::new(&server).export_state(&token, id),
        });
    }
    let offered = state.server_info.as_ref().is_some_and(|info| info.strava);
    let linked = state.settings.linked();
    let position = state.settings.with_position();
    let Some(shown) = &state.rides.shown else {
        next.set(Screen::Menu);
        return None;
    };
    let ride = &shown.summary;
    let id = ride.id;
    let mut asked = Asked::Nothing;
    let action = card(ctx, &ride.title, &headline(ride), footer, |ui| {
        show_figures(ui, ride);
        ui.add_space(4.0);
        match &shown.detail {
            Some(detail) => chart(ui, &detail.samples),
            None if shown.failed.is_some() => show_error(ui, &shown.failed),
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(t("activity.loading")).color(MUTED));
                });
            }
        }
        show_error(ui, &state.error);
        if shown.confirm {
            ui.label(t("activity.delete_confirm"));
            ui.horizontal(|ui| {
                let yes = egui::Button::new(t("activity.delete_yes"));
                if ui.add_enabled(!busy, yes).clicked() {
                    asked = Asked::Delete;
                }
                if ui.button(t("common.cancel")).clicked() {
                    asked = Asked::Keep;
                }
                if busy {
                    ui.spinner();
                }
            });
        } else {
            if offered {
                let small = |text: &str| RichText::new(text).small().color(MUTED);
                let send = |ui: &mut egui::Ui, label: &str| {
                    ui.add_enabled(linked && !busy, egui::Button::new(label))
                        .clicked()
                };
                match ride.strava.as_ref().map(|export| (export, export.state)) {
                    Some((_, ExportState::Queued)) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new(t("activity.strava_queued")).color(MUTED));
                        });
                    }
                    Some((_, ExportState::Sent)) => {
                        ui.horizontal(|ui| {
                            ui.label(t("activity.strava_sent"));
                            // In Strava's own colour: a link's would hide it.
                            let view = RichText::new(t("activity.strava_view"))
                                .color(STRAVA)
                                .strong()
                                .underline();
                            let link = egui::Label::new(view).sense(Sense::click());
                            let shown =
                                ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand);
                            if shown.clicked() {
                                asked = Asked::View;
                            }
                        });
                    }
                    Some((export, ExportState::Failed)) => {
                        ui.label(small(&failure(export)));
                        if send(ui, t("activity.strava_again")) {
                            asked = Asked::Send;
                        }
                    }
                    Some((_, ExportState::Unknown)) => {}
                    None if linked => {
                        if send(ui, t("activity.strava_send")) {
                            asked = Asked::Send;
                        }
                    }
                    None => {
                        ui.label(small(t("activity.strava_hint")));
                    }
                }
            }
            if primary(ui, t("activity.save"), shown.detail.is_some()) {
                asked = Asked::Save;
            }
            // Where the file went, once it has; until then, what it is for.
            let under = shown.notice.as_deref().unwrap_or(t("activity.save_hint"));
            ui.label(RichText::new(under).small().color(MUTED));
            if shown.notice.is_some() {
                // The file is there: the way to where it is handed over,
                // in the colour of what can be clicked.
                ui.horizontal_wrapped(|ui| {
                    let garmin = RichText::new(t("activity.import_garmin"))
                        .small()
                        .color(ACCENT);
                    if ui.link(garmin).clicked() {
                        asked = Asked::Import(GARMIN_IMPORT);
                    }
                    let strava = RichText::new(t("activity.import_strava"))
                        .small()
                        .color(ACCENT);
                    if ui.link(strava).clicked() {
                        asked = Asked::Import(STRAVA_IMPORT);
                    }
                });
            }
            ui.horizontal(|ui| {
                if ui.button(t("common.back")).clicked() {
                    asked = Asked::Back;
                }
                if ui.button(t("activity.delete")).clicked() {
                    asked = Asked::Confirm;
                }
            });
        }
    });
    match asked {
        Asked::Nothing => {}
        Asked::Back => {
            state.rides.shown = None;
            state.error = None;
            next.set(Screen::Menu);
        }
        Asked::Confirm | Asked::Keep => {
            if let Some(shown) = &mut state.rides.shown {
                shown.confirm = asked == Asked::Confirm;
            }
        }
        Asked::Save => {
            let saved = state
                .rides
                .shown
                .as_ref()
                .and_then(|shown| shown.detail.as_ref())
                .map(|detail| save(detail, position));
            match saved {
                Some(Ok(path)) => {
                    if let Some(dir) = path.parent() {
                        logfile::show(dir);
                    }
                    state.error = None;
                    if let Some(shown) = &mut state.rides.shown {
                        shown.notice = Some(tr!("activity.saved", file = path.display()));
                    }
                }
                Some(Err(why)) => state.error = Some(tr!("activity.save_failed", detail = why)),
                None => {}
            }
        }
        Asked::Delete => {
            if let Some((server, token)) = session {
                state.run(move || {
                    Reply::RideDeleted(id, Client::new(&server).delete_activity(&token, id))
                });
            }
        }
        Asked::Send => {
            if let Some((server, token)) = session {
                state.run(move || Reply::Export {
                    id,
                    asked: true,
                    answer: Client::new(&server).export_to_strava(&token, id),
                });
            }
        }
        Asked::Import(page) => ctx.open_url(egui::OpenUrl::new_tab(page)),
        Asked::View => {
            let page = state
                .rides
                .shown
                .as_ref()
                .and_then(|shown| shown.summary.strava.as_ref())
                .and_then(|export| export.url.clone());
            // A ride's page at Strava is at Strava: nothing else is opened.
            if let Some(url) = page.filter(|url| strava_page(url)) {
                ctx.open_url(egui::OpenUrl::new_tab(url));
            }
        }
    }
    action
}

/// Rides that are nobody's, to look at the screens that show some.
#[cfg(debug_assertions)]
pub fn preview() -> Rides {
    // Fifty-eight minutes over two hills.
    let mut samples = Samples::default();
    let mut metres = 0.0;
    for second in 0..3480 {
        let s = f64::from(second);
        let hill = (s / 554.0).sin();
        let speed = 7.6 - 2.6 * (s / 554.0).cos() + 0.4 * (s / 37.0).sin();
        metres += speed;
        samples.distance_dm.push((metres * 10.0) as u32);
        samples.speed_cms.push((speed * 100.0) as u16);
        let power = 195.0 + 55.0 * (s / 554.0).cos() + 22.0 * (s / 53.0).sin();
        samples
            .power_w
            .push((power + 12.0 * (s / 7.0).sin()) as u16);
        samples
            .cadence_rpm
            .push((86.0 + 6.0 * (s / 120.0).sin()) as u8);
        let heart = 141.0 + 16.0 * (s / 554.0 - 0.5).cos() + 3.0 * (s / 45.0).sin();
        samples.heart_bpm.push(heart as u8);
        let altitude = 152.0 + 85.0 * hill + 9.0 * (s / 170.0).sin();
        samples.altitude_dm.push((altitude * 10.0) as i32);
    }
    let ride = |id: i64, title: &str, started_at: i64, source: Source, samples: &Samples| {
        let totals = samples.totals();
        ActivitySummary {
            id,
            started_at,
            utc_offset_s: Some(3600),
            title: title.to_string(),
            route: None,
            country: None,
            source,
            elapsed_s: totals.elapsed_s,
            moving_s: totals.moving_s,
            distance_m: totals.distance_m,
            climb_m: totals.climb_m,
            avg_power_w: totals.avg_power_w,
            max_power_w: totals.max_power_w,
            avg_heart_bpm: totals.avg_heart_bpm,
            max_heart_bpm: totals.max_heart_bpm,
            avg_cadence_rpm: totals.avg_cadence_rpm,
            energy_kj: totals.energy_kj,
            has_position: samples.has_position(),
            strava: None,
        }
    };
    // Shorter ones, and one on the track: no hill there.
    let part = |seconds: usize, flat: bool| Samples {
        distance_dm: samples.distance_dm[..seconds].to_vec(),
        speed_cms: samples.speed_cms[..seconds].to_vec(),
        power_w: samples.power_w[..seconds].to_vec(),
        cadence_rpm: samples.cadence_rpm[..seconds].to_vec(),
        heart_bpm: samples.heart_bpm[..seconds].to_vec(),
        altitude_dm: if flat {
            Vec::new()
        } else {
            samples.altitude_dm[..seconds].to_vec()
        },
        ..Samples::default()
    };
    // Tuesday 10 November 2026, 18:42 in Paris, and the days before.
    let evening = 1_794_332_520;
    let day = 86_400;
    let mut hills = ride(5, "La corniche", evening, Source::Trainer, &samples);
    hills.strava = Some(Export {
        state: ExportState::Sent,
        url: Some("https://www.strava.com/activities/1".to_string()),
        ..Export::default()
    });
    let latest = vec![
        hills.clone(),
        ride(
            4,
            t("routes.velodrome"),
            evening - day - 3_000,
            Source::Trainer,
            &part(1500, true),
        ),
        ride(
            3,
            "Tour du lac",
            evening - 3 * day + 2_000,
            Source::Trainer,
            &part(2700, false),
        ),
        ride(
            2,
            "Les trois clochers",
            evening - 6 * day,
            Source::Keyboard,
            &part(900, false),
        ),
        ride(
            1,
            "Tour du lac",
            evening - 9 * day - 7_000,
            Source::Trainer,
            &part(3100, false),
        ),
    ];
    Rides {
        latest: Some(latest),
        failed: false,
        shown: Some(Shown {
            detail: Some(ActivityDetail {
                summary: hills.clone(),
                samples,
            }),
            ..Shown::new(hills)
        }),
        sent_seen: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ride() -> ActivitySummary {
        ActivitySummary {
            id: 7,
            // 2026-11-11 08:05 UTC.
            started_at: 1_794_384_300,
            utc_offset_s: Some(3600),
            title: "Tour du lac".to_string(),
            route: Some("Tour du lac".to_string()),
            country: Some("FR".to_string()),
            source: Source::Trainer,
            elapsed_s: 3800,
            moving_s: 3723,
            distance_m: 24_640.0,
            climb_m: 180.4,
            avg_power_w: Some(185),
            max_power_w: Some(420),
            avg_heart_bpm: None,
            max_heart_bpm: None,
            avg_cadence_rpm: Some(88),
            energy_kj: 703,
            has_position: true,
            strava: None,
        }
    }

    #[test]
    fn a_ride_that_did_not_get_to_strava_says_why() {
        let failed = |error, detail: Option<&str>| Export {
            state: ExportState::Failed,
            error,
            detail: detail.map(str::to_string),
            ..Export::default()
        };
        assert_eq!(
            failure(&failed(
                Some(ExportError::Refused),
                Some("The file is empty")
            )),
            "Strava n'en a pas voulu : The file is empty"
        );
        assert_eq!(
            failure(&failed(Some(ExportError::Unauthorized), None)),
            "Pas envoyée : Strava ne reconnaît plus le lien. Relie ton compte dans Paramètres."
        );
        // What a newer server says, or says nothing of, is still a failure.
        for odd in [Some(ExportError::Unknown), None, Some(ExportError::Refused)] {
            assert_eq!(failure(&failed(odd, None)), "Pas envoyée vers Strava.");
        }
        // The news reaches the ride wherever it shows.
        let mut rides = Rides {
            latest: Some(vec![ride()]),
            shown: Some(Shown::new(ride())),
            ..Rides::default()
        };
        let sent = Export {
            state: ExportState::Sent,
            ..Export::default()
        };
        rides.set_export(7, sent.clone());
        rides.set_export(8, failed(None, None));
        assert_eq!(rides.shown.unwrap().summary.strava, Some(sent.clone()));
        assert_eq!(rides.latest.unwrap()[0].strava, Some(sent));
    }

    #[test]
    fn every_month_has_its_name() {
        for key in MONTHS {
            assert_ne!(t(key), key);
        }
    }

    #[test]
    fn a_ride_is_told_in_a_line_and_in_a_headline() {
        let ride = ride();
        assert_eq!(brief(&ride), "11 novembre · 24,6 km · 1:02:03 · 180 m D+");
        assert_eq!(headline(&ride), "11 novembre 2026 à 9:05 · au home-trainer");
        // The track has no hill, and an older server may not say whence
        // the power.
        let flat = ActivitySummary {
            climb_m: 0.0,
            source: Source::Unknown,
            ..ride.clone()
        };
        assert_eq!(brief(&flat), "11 novembre · 24,6 km · 1:02:03");
        assert_eq!(headline(&flat), "11 novembre 2026 à 9:05");
        // The file is named after the clock the ride was ridden by.
        assert_eq!(file_name(&ride), "rustine-2026-11-11-0905.fit");
    }

    #[test]
    fn only_what_a_ride_has_is_shown() {
        let ride = ride();
        let names: Vec<&str> = figures(&ride).iter().map(|f| f.0).collect();
        assert_eq!(
            names,
            [
                "DISTANCE",
                "TEMPS",
                "DÉNIVELÉ",
                "VITESSE MOY.",
                "PUISSANCE MOY.",
                "PUISSANCE MAX",
                "CADENCE MOY.",
                "ÉNERGIE"
            ]
        );
        let speed = &figures(&ride)[3];
        assert_eq!((speed.1.as_str(), speed.2), ("23,8", "km/h"));
        let with_strap = ActivitySummary {
            avg_heart_bpm: Some(142),
            max_heart_bpm: Some(171),
            ..ride
        };
        assert_eq!(figures(&with_strap).len(), 10);
    }

    #[test]
    fn a_chart_takes_the_mean_of_each_stretch() {
        let values: Vec<u16> = (0..100).collect();
        assert_eq!(means(&values, 4), [12.0, 37.0, 62.0, 87.0]);
        // Never more points than there are seconds; nothing from nothing.
        assert_eq!(means(&[5u8, 7], 10), [5.0, 7.0]);
        assert!(means::<u8>(&[], 10).is_empty());
        // A strap that missed beats leaves no hole.
        assert_eq!(
            beats(&[0, 0, 120, 0, 125, 0]),
            [120, 120, 120, 120, 125, 125]
        );
        assert_eq!(beats(&[0, 0]), [0, 0]);
    }
}
