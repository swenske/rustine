//! The rides: the list of them, as a table, and one of them looked at
//! closely, with its chart.

use godot::builtin::Vector2;
use godot::classes::control::SizeFlags;
use godot::classes::{GridContainer, HBoxContainer, PanelContainer, VBoxContainer};
use godot::obj::{Gd, NewAlloc};
use rustine_game::clock;
use rustine_game::i18n::{number, t};
use rustine_game::menus::rides::{
    Chart, Latest, STRAVA_IMPORT, StravaLine, bravos_line, day, figures, headline, session_lines,
    waiting,
};

use super::super::Action;
use super::super::ui::{
    ACCENT, Actions, DEEP, SOFT, Shell, TEXT, button, link, primary, rgb, row, strong, style, text,
    word,
};
use super::{Context, card, cell, error, muted, name_cell, rule, spinner, table_head, table_row};

/// The rides the server gave, a row each.
pub fn list(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let mut shell = Shell::new(true, false);
    let b = &mut shell.body;
    if let Some(words) = waiting(context.waiting) {
        muted(b, &words);
    }
    let columns =
        |date: String, ride: String, km: String, time: String, climb: String, power: String| {
            vec![
                cell(date, Some(130.0)),
                name_cell(ride),
                cell(km, Some(120.0)),
                cell(time, Some(110.0)),
                cell(climb, Some(110.0)),
                cell(power, Some(150.0)),
            ]
        };
    let (mut panel, mut inside) = card(0);
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    inside.add_child(&table_head(&columns(
        t("rides.column_date").to_string(),
        t("rides.column_ride").to_string(),
        t("activity.distance").to_string(),
        t("activity.time").to_string(),
        t("activity.climb").to_string(),
        t("activity.power").to_string(),
    )));
    inside.add_child(&rule());
    match m.rides.listed() {
        Latest::None => muted(&mut inside, t("menu.rides_none")),
        Latest::Failed => muted(&mut inside, t("menu.rides_failed")),
        Latest::Waiting => spinner(&mut inside, ""),
        Latest::Rides(list) => {
            for ride in list {
                let cells = columns(
                    day(ride),
                    ride.title.clone(),
                    format!("{} km", number(f64::from(ride.distance_m) / 1000.0, 1)),
                    clock::span(ride.moving_s),
                    format!("{:.0} m", ride.climb_m),
                    ride.avg_power_w
                        .map(|w| format!("{w} W"))
                        .unwrap_or_else(|| "–".to_string()),
                );
                inside.add_child(&table_row(
                    &cells,
                    false,
                    actions,
                    Action::OpenRide(ride.id),
                ));
                inside.add_child(&rule());
            }
        }
    }
    b.add_child(&panel);
    shell
}

/// One ride: what it adds up to, how it went, and what to do with it.
pub fn activity(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let busy = m.busy();
    let mut shell = Shell::new(true, false);
    let Some(shown) = &m.rides.shown else {
        return shell;
    };
    let ride = &shown.summary;
    let (mut panel, mut inside) = card(12);
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    let b = &mut inside;
    b.add_child(&strong(&ride.title, 30, TEXT));
    b.add_child(&text(&headline(ride), 17, SOFT));
    // What it adds up to, five by five.
    let mut grid = GridContainer::new_alloc();
    grid.set_columns(5);
    grid.add_theme_constant_override("h_separation", 22);
    grid.add_theme_constant_override("v_separation", 10);
    for (name, value, unit) in figures(ride) {
        let mut cell = VBoxContainer::new_alloc();
        cell.add_theme_constant_override("separation", 0);
        cell.add_child(&word(name, 12, SOFT));
        let mut r = HBoxContainer::new_alloc();
        r.add_theme_constant_override("separation", 4);
        r.add_child(&strong(&value, 24, TEXT));
        r.add_child(&word(unit, 14, SOFT));
        cell.add_child(&r);
        cell.set_h_size_flags(SizeFlags::EXPAND_FILL);
        grid.add_child(&cell);
    }
    b.add_child(&grid);
    // The session it followed, as the server judged it.
    if let Some((line, erg)) = session_lines(ride) {
        b.add_child(&word(&line, 17, TEXT));
        if let Some(erg) = erg {
            muted(b, &erg);
        }
    }
    if let Some(line) = bravos_line(shown) {
        b.add_child(&word(&line, 17, TEXT));
    }
    match &shown.detail {
        Some(detail) => chart(b, &detail.samples),
        None if shown.failed.is_some() => error(b, &shown.failed),
        None => spinner(b, t("activity.loading")),
    }
    error(b, &m.error);
    if shown.confirm {
        b.add_child(&text(t("activity.delete_confirm"), 18, TEXT));
        let mut r = row();
        r.add_child(&button(
            t("activity.delete_yes"),
            !busy,
            actions,
            Action::DeleteRide,
        ));
        r.add_child(&button(
            t("common.cancel"),
            true,
            actions,
            Action::ConfirmDelete(false),
        ));
        b.add_child(&r);
        if busy {
            spinner(b, "");
        }
        shell.body.add_child(&panel);
        return shell;
    }
    match m.strava_line() {
        StravaLine::Nothing => {}
        StravaLine::Queued => spinner(b, t("activity.strava_queued")),
        StravaLine::Sent => {
            let mut r = row();
            r.add_child(&word(t("activity.strava_sent"), 18, TEXT));
            let mut view = link(t("activity.strava_view"), 18, actions, Action::ViewStrava);
            view.add_theme_color_override("font_color", rgb(0xfc5200));
            r.add_child(&view);
            b.add_child(&r);
        }
        StravaLine::Failed(why) => {
            muted(b, &why);
            b.add_child(&button(
                t("activity.strava_again"),
                m.settings.linked() && !busy,
                actions,
                Action::SendStrava,
            ));
        }
        StravaLine::Send => {
            b.add_child(&button(
                t("activity.strava_send"),
                !busy,
                actions,
                Action::SendStrava,
            ));
        }
        StravaLine::Hint => muted(b, t("activity.strava_hint")),
    }
    let mut r = row();
    let mut save = primary(
        t("activity.save"),
        shown.detail.is_some(),
        actions,
        Action::SaveRide,
    );
    save.set_h_size_flags(SizeFlags::SHRINK_BEGIN);
    r.add_child(&save);
    // Garmin Connect takes rides only from its import page: the file
    // written, shown, and that page opened, at once.
    r.add_child(&button(
        t("activity.to_garmin"),
        shown.detail.is_some(),
        actions,
        Action::ToGarmin,
    ));
    b.add_child(&r);
    // Where the file went, once it has; until then, what it is for.
    muted(
        b,
        shown.notice.as_deref().unwrap_or(t("activity.save_hint")),
    );
    if shown.notice.is_some() {
        let mut r = row();
        r.add_child(&link(
            t("activity.import_strava"),
            14,
            actions,
            Action::Open(STRAVA_IMPORT),
        ));
        b.add_child(&r);
    }
    let mut r = row();
    r.add_child(&button(t("common.back"), true, actions, Action::CloseRide));
    r.add_child(&button(
        t("activity.delete"),
        true,
        actions,
        Action::ConfirmDelete(true),
    ));
    b.add_child(&r);
    shell.body.add_child(&panel);
    shell
}

/// The colours of the chart: the ground, the power.
const GROUND: u32 = 0x55587a;
const POWER: u32 = 0xf4efe6;

/// Draws `chart` across `area`, as big as it is now.
fn draw_chart(area: &mut Gd<godot::classes::Control>, chart: &Chart) {
    const INNER: f32 = 10.0;
    for mut child in area.get_children().iter_shared() {
        area.remove_child(&child);
        child.queue_free();
    }
    let size = area.get_size();
    let (width, height) = (size.x - 2.0 * INNER, size.y - 2.0 * INNER);
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    if !chart.ground.is_empty() {
        let bar = width / chart.ground.len() as f32;
        for (k, top) in chart.ground.iter().enumerate() {
            let mut rect = godot::classes::ColorRect::new_alloc();
            rect.set_color(rgb(GROUND));
            let y = INNER + height * (1.0 - top);
            rect.set_position(Vector2::new(INNER + bar * k as f32, y));
            rect.set_size(Vector2::new(bar + 0.5, INNER + height - y));
            area.add_child(&rect);
        }
    }
    let mut curve = |values: &[f32], colour: u32| {
        let step = width / values.len().max(1) as f32;
        let mut line = godot::classes::Line2D::new_alloc();
        line.set_width(1.5);
        line.set_antialiased(true);
        line.set_default_color(rgb(colour));
        let mut drawn = godot::builtin::PackedVector2Array::new();
        for (k, value) in values.iter().enumerate() {
            drawn.push(Vector2::new(
                INNER + step * (k as f32 + 0.5),
                INNER + height * (1.0 - value),
            ));
        }
        line.set_points(&drawn);
        area.add_child(&line);
    };
    if let Some(heart) = &chart.heart {
        curve(heart, ACCENT);
    }
    curve(&chart.power, POWER);
}

/// The ride from its first second to its last: the ground it went over,
/// and over it the power and the heart, each to its own scale; as wide as
/// the page, drawn again whenever its width changes.
pub(super) fn chart(body: &mut Gd<VBoxContainer>, samples: &rustine_net::activity::Samples) {
    /// A point every two pixels of the widest page: finer shows nothing
    /// more.
    const POINTS: usize = 720;
    const HEIGHT: f32 = 190.0;
    let (ground_colour, power_colour) = (GROUND, POWER);
    let mut frame = PanelContainer::new_alloc();
    frame.add_theme_stylebox_override("panel", &style(rgb(DEEP), 10, 0.0));
    frame.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let mut area = godot::classes::Control::new_alloc();
    area.set_custom_minimum_size(Vector2::new(0.0, HEIGHT));
    area.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let chart = std::rc::Rc::new(Chart::of(samples, POINTS));
    let has_heart = chart.heart.is_some();
    let mut drawn = area.clone();
    area.signals()
        .resized()
        .connect(move || draw_chart(&mut drawn, &chart));
    frame.add_child(&area);
    body.add_child(&frame);
    let mut keys = row();
    let mut key = |colour: u32, name: &str| {
        keys.add_child(&word("●", 14, colour));
        keys.add_child(&word(name, 14, SOFT));
    };
    key(power_colour, t("activity.legend_power"));
    if has_heart {
        key(ACCENT, t("activity.legend_heart"));
    }
    if !samples.altitude_dm.is_empty() {
        key(ground_colour, t("activity.legend_altitude"));
    }
    body.add_child(&keys);
}
