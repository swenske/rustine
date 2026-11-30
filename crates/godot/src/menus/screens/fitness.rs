//! The rider's fitness (`rustine_game::menus::fitness`): their FTP, its
//! zones and how it went, on the left; their highest heart rate and its
//! zones, the year they were born and their sex, the VO2max their best
//! five minutes say, on the right. And what their rides offer when a ride
//! ends, over any page.

use godot::builtin::{PackedVector2Array, Vector2};
use godot::classes::control::SizeFlags;
use godot::classes::{Control, Line2D, OptionButton, PanelContainer, SpinBox, VBoxContainer};
use godot::obj::{Gd, NewAlloc};
use rustine_game::config::DEFAULT_WEIGHT_KG;
use rustine_game::i18n::{number, t};
use rustine_game::menus::fitness::FtpChart;
use rustine_game::menus::rides::day_of;
use rustine_game::tr;
use rustine_game::zones::{self, Zone};
use rustine_net::fitness::{Effort, How, Kind, Mark};

use super::super::Action;
use super::super::ui::{
    ACCENT, Actions, DEEP, HEART_ZONES, POWER_ZONES, Panel, SOFT, Shell, TEXT, button, column,
    keyed, link, primary, rgb, row, spring, strong, style, word,
};
use super::{Context, card, error, heading, muted, spinner};

/// The names of the zones, the lowest first.
const POWER_NAMES: [&str; 7] = [
    "fitness.zone_p1",
    "fitness.zone_p2",
    "fitness.zone_p3",
    "fitness.zone_p4",
    "fitness.zone_p5",
    "fitness.zone_p6",
    "fitness.zone_p7",
];
const HEART_NAMES: [&str; 5] = [
    "fitness.zone_h1",
    "fitness.zone_h2",
    "fitness.zone_h3",
    "fitness.zone_h4",
    "fitness.zone_h5",
];

/// A number to choose, `key` the focus's, sending `action` as it changes.
pub(super) fn spin(
    value: u16,
    range: (u16, u16),
    suffix: &str,
    key: &str,
    actions: &Actions,
    action: fn(u16) -> Action,
) -> Gd<SpinBox> {
    let mut spin = SpinBox::new_alloc();
    spin.set_min(f64::from(range.0));
    spin.set_max(f64::from(range.1));
    spin.set_step(1.0);
    spin.set_value_no_signal(f64::from(value));
    spin.set_suffix(suffix);
    // Room for four figures and the unit.
    spin.set_custom_minimum_size(Vector2::new(150.0, 0.0));
    let typed = actions.clone();
    spin.signals()
        .value_changed()
        .connect(move |value: f64| typed.borrow_mut().push(action(value.round() as u16)));
    keyed(spin, key)
}

/// Where a value came from, and when.
fn origin(how: How, at: Option<i64>) -> String {
    let Some(at) = at else {
        return String::new();
    };
    let day = day_of(at, None);
    match how {
        How::Test => tr!("fitness.how_test", day = day),
        How::Rides => tr!("fitness.how_rides", day = day),
        How::Age => tr!("fitness.how_age", day = day),
        How::Entered | How::Unknown => tr!("fitness.how_entered", day = day),
    }
}

/// An effort, in words: twenty minutes at 262 W.
fn effort_words(effort: Effort) -> String {
    tr!("fitness.effort", minutes = effort.s / 60, watts = effort.w)
}

/// A zone's line: its colour, its number and name, its range.
fn zone_line(body: &mut Gd<VBoxContainer>, colour: u32, k: usize, name: &str, range: &str) {
    let mut r = row();
    r.add_theme_constant_override("separation", 10);
    r.add_child(&word("●", 18, colour));
    r.add_child(&strong(&format!("Z{}", k + 1), 15, colour));
    r.add_child(&word(name, 15, SOFT));
    r.add_child(&spring());
    r.add_child(&word(range, 15, TEXT));
    body.add_child(&r);
}

/// The FTP's steps across `area`, as big as it is now.
fn draw_ftp(area: &mut Gd<Control>, chart: &FtpChart) {
    const INNER: f32 = 12.0;
    for mut child in area.get_children().iter_shared() {
        area.remove_child(&child);
        child.queue_free();
    }
    let size = area.get_size();
    let (width, height) = (size.x - 2.0 * INNER, size.y - 2.0 * INNER);
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let at = |(x, y): (f32, f32)| Vector2::new(INNER + width * x, INNER + height * (1.0 - y));
    let mut line = Line2D::new_alloc();
    line.set_width(2.5);
    line.set_antialiased(true);
    line.set_default_color(rgb(ACCENT));
    let mut points = PackedVector2Array::new();
    for point in &chart.points {
        points.push(at(*point));
    }
    line.set_points(&points);
    area.add_child(&line);
    // The bottom and the top, in watts; the first and the last days.
    let mut label = |words: &str, x: f32, y: f32| {
        let mut l = word(words, 12, SOFT);
        l.set_position(Vector2::new(x, y));
        area.add_child(&l);
    };
    label(&format!("{} W", chart.high_w), INNER, 0.0);
    label(&format!("{} W", chart.low_w), INNER, size.y - 18.0);
    label(&day_of(chart.from, None), INNER + 60.0, size.y - 18.0);
    label(
        &day_of(chart.to, None),
        size.x - INNER - 60.0,
        size.y - 18.0,
    );
}

/// How the FTP went, as wide as the card, drawn again when its width
/// changes.
fn ftp_chart(body: &mut Gd<VBoxContainer>, history: &[Mark], now: i64) {
    let Some(chart) = FtpChart::of(history, now) else {
        muted(body, t("fitness.history_none"));
        return;
    };
    let mut frame = PanelContainer::new_alloc();
    frame.add_theme_stylebox_override("panel", &style(rgb(DEEP), 10, 0.0));
    frame.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let mut area = Control::new_alloc();
    area.set_custom_minimum_size(Vector2::new(0.0, 150.0));
    area.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let chart = std::rc::Rc::new(chart);
    let mut drawn = area.clone();
    area.signals()
        .resized()
        .connect(move || draw_ftp(&mut drawn, &chart));
    frame.add_child(&area);
    body.add_child(&frame);
}

/// The years one may say one was born in, the latest first, none first
/// of all; the one said picked.
pub(super) fn year_picker(current: Option<u16>, year: i32, actions: &Actions) -> Gd<OptionButton> {
    let mut picker = OptionButton::new_alloc();
    picker.add_item(t("fitness.not_said"));
    let years: Vec<u16> = (year - 100..=year - 10).rev().map(|y| y as u16).collect();
    for y in &years {
        picker.add_item(&y.to_string());
    }
    let at = current
        .and_then(|c| years.iter().position(|y| *y == c))
        .map_or(0, |k| k + 1);
    picker.select(at as i32);
    let actions = actions.clone();
    picker.signals().item_selected().connect(move |k: i64| {
        let year = (k > 0)
            .then(|| years.get(k as usize - 1).copied())
            .flatten();
        actions.borrow_mut().push(Action::BirthYear(year));
    });
    keyed(picker, "birth_year")
}

pub(super) fn sex_picker(current: Option<&str>, actions: &Actions) -> Gd<OptionButton> {
    const SEXES: [Option<&str>; 3] = [None, Some("female"), Some("male")];
    let mut picker = OptionButton::new_alloc();
    picker.add_item(t("fitness.not_said"));
    picker.add_item(t("fitness.female"));
    picker.add_item(t("fitness.male"));
    let at = SEXES.iter().position(|s| *s == current).unwrap_or(0);
    picker.select(at as i32);
    let actions = actions.clone();
    picker.signals().item_selected().connect(move |k: i64| {
        let sex = SEXES.get(k as usize).copied().flatten();
        actions.borrow_mut().push(Action::Sex(sex));
    });
    keyed(picker, "sex")
}

pub fn fitness(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let page = &m.fitness;
    let busy = m.busy();
    let now = context.now;
    let mut shell = Shell::new(true, false);
    shell.body.add_child(&strong(t("fitness.title"), 26, TEXT));
    if page.got.is_none() {
        if page.failed {
            error(&mut shell.body, &Some(t("fitness.failed").to_string()));
        } else {
            spinner(&mut shell.body, "");
        }
    }
    let got = page.got.as_ref();
    let zones = m.page_zones();
    let mut columns = row();
    columns.add_theme_constant_override("separation", 18);

    // The FTP, its zones, how it went.
    let (mut panel, mut inside) = card(10);
    panel.set_h_size_flags(SizeFlags::EXPAND_FILL);
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    let b = &mut inside;
    heading(b, t("fitness.ftp"));
    let mut r = row();
    r.add_child(&spin(
        page.ftp.map_or(0, |f| f.value),
        (0, 2000),
        "W",
        "ftp",
        actions,
        Action::Ftp,
    ));
    if let Some(ftp) = page.ftp {
        let kg = context.config.weight_kg.unwrap_or(DEFAULT_WEIGHT_KG);
        r.add_child(&word(
            &tr!(
                "hud.per_kg",
                wkg = number(f64::from(ftp.value) / f64::from(kg), 1)
            ),
            17,
            SOFT,
        ));
    }
    r.add_child(&spring());
    b.add_child(&r);
    match (page.ftp, got.and_then(|f| f.ftp)) {
        (Some(typed), Some(held)) if typed.value == held.value => {
            muted(b, &origin(held.how, Some(held.at)));
        }
        (None, _) => muted(b, t("fitness.ftp_none")),
        _ => {}
    }
    muted(b, t("fitness.ftp_hint"));
    // The test, on the col, where it is on this computer.
    if context
        .found
        .iter()
        .any(|route| route.name == rustine_world::listenbourg::NAME)
    {
        let mut r = row();
        r.add_child(&keyed(
            primary(
                t("fitness.test_whole"),
                !busy,
                actions,
                Action::FitnessTest(true),
            ),
            "test_whole",
        ));
        r.add_child(&keyed(
            button(
                t("fitness.test_short"),
                !busy,
                actions,
                Action::FitnessTest(false),
            ),
            "test_short",
        ));
        b.add_child(&r);
        muted(b, t("fitness.test_hint"));
    }
    match got.and_then(|f| f.ftp_estimate) {
        Some(estimate) => {
            let words = tr!(
                "fitness.ftp_from_rides",
                watts = estimate.value,
                effort = estimate.effort.map(effort_words).unwrap_or_default(),
                day = day_of(estimate.at, None)
            );
            b.add_child(&keyed(
                button(&words, !busy, actions, Action::FtpFromRides),
                "ftp_from_rides",
            ));
        }
        None if got.is_some() => muted(b, t("fitness.ftp_no_estimate")),
        None => {}
    }
    if let Some(ftp) = zones.ftp_w {
        heading(b, t("fitness.zones_power"));
        for (k, (from, to)) in zones::power_bounds(ftp).into_iter().enumerate() {
            let range = match to {
                Some(to) => tr!("fitness.watts_range", from = from, to = to),
                None => tr!("fitness.watts_above", from = from),
            };
            zone_line(b, POWER_ZONES[k], k, t(POWER_NAMES[k]), &range);
        }
    }
    heading(b, t("fitness.history"));
    ftp_chart(b, got.map_or(&[][..], |f| &f.history), now);
    columns.add_child(&panel);

    // The heart, its zones; who the rider is; the VO2max.
    let (mut panel, mut inside) = card(10);
    panel.set_h_size_flags(SizeFlags::EXPAND_FILL);
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    let b = &mut inside;
    heading(b, t("fitness.max_heart"));
    let mut r = row();
    r.add_child(&spin(
        page.max_heart.map_or(0, |h| h.value),
        (0, 240),
        "bpm",
        "max_heart",
        actions,
        Action::MaxHeart,
    ));
    r.add_child(&spring());
    b.add_child(&r);
    match (page.max_heart, got.and_then(|f| f.max_heart)) {
        (Some(typed), Some(held)) if typed.value == held.value => {
            muted(b, &origin(held.how, Some(held.at)));
        }
        (None, _) => muted(b, t("fitness.heart_none")),
        _ => {}
    }
    muted(b, t("fitness.heart_hint"));
    if let Some(estimate) = got.and_then(|f| f.heart_estimate) {
        let words = tr!(
            "fitness.heart_from_rides",
            bpm = estimate.value,
            day = day_of(estimate.at, None)
        );
        b.add_child(&keyed(
            button(&words, !busy, actions, Action::HeartFromRides),
            "heart_from_rides",
        ));
    }
    if let Some(bpm) = m.heart_by_age(now) {
        b.add_child(&keyed(
            button(
                &tr!("fitness.heart_from_age", bpm = bpm),
                !busy,
                actions,
                Action::HeartFromAge,
            ),
            "heart_from_age",
        ));
    }
    if let Some(max) = zones.max_heart_bpm {
        heading(b, t("fitness.zones_heart"));
        for (k, (from, to)) in zones::heart_bounds(max).into_iter().enumerate() {
            let range = tr!("fitness.bpm_range", from = from, to = to);
            zone_line(b, HEART_ZONES[k], k, t(HEART_NAMES[k]), &range);
        }
    }
    heading(b, t("fitness.you"));
    let mut r = row();
    let mut half = column(4);
    half.add_child(&word(t("fitness.birth_year"), 14, SOFT));
    half.add_child(&year_picker(page.birth_year, zones::year_of(now), actions));
    r.add_child(&half);
    let mut half = column(4);
    half.add_child(&word(t("fitness.sex"), 14, SOFT));
    half.add_child(&sex_picker(page.sex.as_deref(), actions));
    r.add_child(&half);
    r.add_child(&spring());
    b.add_child(&r);
    muted(b, t("fitness.you_hint"));
    heading(b, t("fitness.vo2max"));
    let p5 = got.and_then(|f| f.curve.iter().find(|best| best.s == 300).copied());
    match (m.vo2max(context.config.weight_kg), p5) {
        (Some(vo2), Some(p5)) => {
            b.add_child(&strong(
                &tr!("fitness.vo2max_value", value = number(f64::from(vo2), 0)),
                24,
                TEXT,
            ));
            muted(b, &tr!("fitness.vo2max_hint", watts = p5.w));
            if let Some(median) = m.median_vo2max(now) {
                muted(
                    b,
                    &tr!(
                        "fitness.vo2max_median",
                        value = number(f64::from(median), 0)
                    ),
                );
            }
            if let Some(rank) = m.vo2max_rank(vo2, now) {
                muted(b, &tr!("fitness.vo2max_rank", share = rank));
            }
        }
        _ => muted(b, t("fitness.vo2max_none")),
    }
    columns.add_child(&panel);
    shell.body.add_child(&columns);

    let mut r = row();
    r.add_child(&primary(
        t("fitness.save"),
        !busy && page.got.is_some(),
        actions,
        Action::SaveFitness,
    ));
    if let Some(notice) = &m.notice {
        r.add_child(&word(notice, 17, TEXT));
    }
    r.add_child(&spring());
    r.add_child(&link(t("common.back"), 18, actions, Action::OpenProfile));
    shell.body.add_child(&r);
    error(&mut shell.body, &m.error);
    if busy {
        spinner(&mut shell.body, "");
    }
    shell
}

/// What the rides say has changed, over the page: to take, decline or
/// leave for later.
pub fn offered(context: &Context, actions: &Actions) -> Option<Panel> {
    let m = context.menus;
    if let Some(outcome) = m.fitness.tested {
        let mut panel = Panel::new(t("offer.title"), "");
        let b = &mut panel.body;
        b.add_child(&strong(
            &format!("{} W", outcome.ftp_w),
            34,
            zones_colour_of_ftp(),
        ));
        b.add_child(&super::super::ui::text(
            &if outcome.ramp {
                tr!(
                    "offer.test_ramp",
                    mean = outcome.mean_w,
                    ftp = outcome.ftp_w
                )
            } else {
                tr!("offer.test", mean = outcome.mean_w, ftp = outcome.ftp_w)
            },
            18,
            TEXT,
        ));
        let busy = m.busy();
        b.add_child(&primary(
            t("offer.save_test"),
            !busy,
            actions,
            Action::TakeTest,
        ));
        b.add_child(&button(
            t("offer.decline"),
            !busy,
            actions,
            Action::PutOffTest,
        ));
        return Some(panel);
    }
    let offer = m.fitness.offered?;
    let day = day_of(offer.at, None);
    let words = match (offer.kind, offer.falls()) {
        (Kind::Ftp, false) => tr!(
            "offer.ftp_up",
            effort = offer.effort.map(effort_words).unwrap_or_default(),
            day = day,
            watts = offer.value,
            was = offer.was
        ),
        (Kind::Ftp, true) => tr!("offer.ftp_down", watts = offer.value, was = offer.was),
        _ => tr!(
            "offer.heart_up",
            bpm = offer.value,
            day = day,
            was = offer.was
        ),
    };
    let colour = match offer.kind {
        Kind::Ftp => zones_colour_of_ftp(),
        _ => HEART_ZONES[4],
    };
    let mut panel = Panel::new(t("offer.title"), "");
    let b = &mut panel.body;
    b.add_child(&strong(
        &match offer.kind {
            Kind::Ftp => format!("{} W", offer.value),
            _ => format!("{} bpm", offer.value),
        },
        34,
        colour,
    ));
    b.add_child(&super::super::ui::text(&words, 18, TEXT));
    let busy = m.busy();
    b.add_child(&primary(t("offer.take"), !busy, actions, Action::TakeOffer));
    b.add_child(&button(
        t("offer.decline"),
        !busy,
        actions,
        Action::DeclineOffer,
    ));
    b.add_child(&button(
        t("offer.later"),
        !busy,
        actions,
        Action::PutOffOffer,
    ));
    Some(panel)
}

/// The colour an FTP is shown in: its threshold's.
fn zones_colour_of_ftp() -> u32 {
    super::super::ui::zone_colour(Some(Zone::Power(4)))
}
