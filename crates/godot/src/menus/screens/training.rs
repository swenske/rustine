//! The Training tab (`rustine_game::menus::training`): the catalogue's
//! plans and the sessions by family on the left, the one picked on the
//! right (a plan's weeks, what was done of it and what comes next, its
//! days and its reminder; a session's steps in the colours of their
//! zones, what it is and where it comes from, the FTP it is ridden at,
//! where to ride it, in ERG or not, and the way to ride it); and
//! what a session ridden came to: its score and stars, its power against
//! what was asked, a line for each part, the time in each zone.

use godot::builtin::{PackedVector2Array, Vector2};
use godot::classes::control::SizeFlags;
use godot::classes::{
    Control, GridContainer, HBoxContainer, Line2D, OptionButton, PanelContainer, SpinBox,
    VBoxContainer,
};
use godot::meta::ToGodot;
use godot::obj::{Gd, NewAlloc};
use rustine_game::i18n::{number, t};
use rustine_game::menus::training::{
    day_short, following, next_of, next_words, verdict, week_lines,
};
use rustine_game::session::{Block, blocks, clock, label_words};
use rustine_game::tr;
use rustine_workout::catalogue::{CATALOGUE, Family};
use rustine_workout::plans::{Item, PLANS, Plan};
use rustine_workout::run::Row;

use super::super::Action;
use super::super::ui::{
    ACCENT, Actions, DEEP, DEVICES_SLOT, FIRST, POWER_ZONES, SOFT, Shell, TEXT, button, check,
    keyed, link, primary, rgb, row, spring, strong, style, text, word,
};
use super::{Context, card, cell, error, figure, heading, muted, name_cell, rule, table_row};

/// The panel of the session picked.
const DETAILS: f32 = 560.0;
/// The blocks of a session, how high.
const BLOCKS: f32 = 90.0;
/// The summary's chart, how high.
const CHART: f32 = 170.0;
/// The widths of the summary's columns, but the first.
const COLUMN: f32 = 110.0;
/// The power ridden, on the summary's chart.
const POWER: u32 = 0xf4efe6;
/// The room the devices take in the panel of the session picked.
const DEVICES_HEIGHT: f32 = 128.0;

/// A session's steps as blocks, as wide as their frame, drawn again when
/// its width changes; and the power ridden over them, where given (each
/// point from 0 to 1 of the height).
fn chart(body: &mut Gd<VBoxContainer>, blocks: Vec<Block>, power: Option<Vec<f32>>, height: f32) {
    const INNER: f32 = 10.0;
    let mut frame = PanelContainer::new_alloc();
    frame.add_theme_stylebox_override("panel", &style(rgb(DEEP), 10, 0.0));
    frame.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let mut area = Control::new_alloc();
    area.set_custom_minimum_size(Vector2::new(0.0, height));
    area.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let mut drawn = area.clone();
    let draw = move || {
        for mut child in drawn.get_children().iter_shared() {
            drawn.remove_child(&child);
            child.queue_free();
        }
        let size = drawn.get_size();
        let (width, high) = (size.x - 2.0 * INNER, size.y - 2.0 * INNER);
        if width <= 0.0 || high <= 0.0 {
            return;
        }
        let mut holder = crate::hud::blocks_drawn(&blocks, width, high);
        holder.set_position(Vector2::new(INNER, INNER));
        drawn.add_child(&holder);
        if let Some(power) = &power {
            let step = width / power.len().max(1) as f32;
            let mut line = Line2D::new_alloc();
            line.set_width(2.0);
            line.set_antialiased(true);
            line.set_default_color(rgb(POWER));
            let mut points = PackedVector2Array::new();
            for (k, p) in power.iter().enumerate() {
                points.push(Vector2::new(
                    INNER + step * (k as f32 + 0.5),
                    INNER + high - 2.0 - p.clamp(0.0, 1.1) * (high - 4.0),
                ));
            }
            line.set_points(&points);
            drawn.add_child(&line);
        }
    };
    area.signals().resized().connect(draw);
    frame.add_child(&area);
    body.add_child(&frame);
}

/// The FTP to ride at, sending it as it changes.
fn ftp_spin(value: u16, actions: &Actions) -> Gd<SpinBox> {
    let (low, high) = rustine_workout::FTP_RANGE;
    let mut spin = SpinBox::new_alloc();
    spin.set_min(f64::from(low));
    spin.set_max(f64::from(high));
    spin.set_step(1.0);
    spin.set_value_no_signal(f64::from(value));
    spin.set_suffix("W");
    spin.set_custom_minimum_size(Vector2::new(150.0, 0.0));
    let typed = actions.clone();
    spin.signals().value_changed().connect(move |value: f64| {
        typed
            .borrow_mut()
            .push(Action::SessionFtp(value.round() as u16))
    });
    keyed(spin, "session_ftp")
}

/// The hour of a plan's reminder, sending it as it changes.
fn hour_spin(hour: u8, actions: &Actions) -> Gd<SpinBox> {
    let mut spin = SpinBox::new_alloc();
    spin.set_min(0.0);
    spin.set_max(23.0);
    spin.set_step(1.0);
    spin.set_value_no_signal(f64::from(hour));
    spin.set_suffix("h");
    spin.set_custom_minimum_size(Vector2::new(110.0, 0.0));
    let typed = actions.clone();
    spin.signals().value_changed().connect(move |value: f64| {
        typed
            .borrow_mut()
            .push(Action::PlanHour(value.round().clamp(0.0, 23.0) as u8))
    });
    keyed(spin, "plan_hour")
}

/// A plan looked at: its weeks, what was done of it and what comes next
/// where the rider follows it, its days and its reminder.
fn plan_panel(context: &Context, actions: &Actions, plan: &'static Plan) -> Gd<PanelContainer> {
    let m = context.menus;
    let page = &m.training;
    let (mut panel, mut inside) = card(10);
    panel.set_custom_minimum_size(Vector2::new(DETAILS, 0.0));
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    let d = &mut inside;
    d.add_child(&strong(
        rustine_game::workouts::plan_name(plan.key),
        28,
        TEXT,
    ));
    d.add_child(&word(
        &tr!(
            "training.plan_length",
            weeks = plan.weeks.len(),
            sessions = plan.len()
        ),
        16,
        SOFT,
    ));
    d.add_child(&text(
        rustine_game::workouts::plan_about(plan.key),
        17,
        TEXT,
    ));
    let followed = following(context.config);
    let this = followed.filter(|f| f.key == plan.key);
    let done = this.map_or(0, |f| f.done.len());
    let busy = m.busy();
    if let Some(f) = this {
        d.add_child(&rule());
        d.add_child(&strong(
            &tr!("training.plan_status", done = done, of = plan.len()),
            20,
            TEXT,
        ));
        if let Some(next) = next_words(f, context.now) {
            d.add_child(&word(&next, 18, ACCENT));
        }
        let go = match next_of(f, context.now) {
            Some((Item::Session(key), _)) => Some(primary(
                t("training.plan_go_session"),
                !busy,
                actions,
                Action::PickSession(key),
            )),
            Some((Item::Test, _)) => Some(primary(
                t("training.plan_go_test"),
                !busy,
                actions,
                Action::FitnessTest(true),
            )),
            None => None,
        };
        if let Some(go) = go {
            let mut r = row();
            r.add_child(&go);
            r.add_child(&spring());
            d.add_child(&r);
        }
    }
    // Its weeks, what was done ticked, the week of what comes next lit.
    d.add_child(&rule());
    for (name, items, current) in week_lines(plan, done) {
        let mut r = row();
        let mut label = strong(&name, 15, if current { ACCENT } else { SOFT });
        label.set_custom_minimum_size(Vector2::new(120.0, 0.0));
        r.add_child(&label);
        let mut what = text(&items, 15, if current { TEXT } else { SOFT });
        what.set_h_size_flags(SizeFlags::EXPAND_FILL);
        r.add_child(&what);
        d.add_child(&r);
    }
    // The rider's days, and the reminder.
    d.add_child(&rule());
    heading(d, t("training.plan_days"));
    let mut r = row();
    for day in 0..7u8 {
        let on = page.days & (1 << day) != 0;
        r.add_child(&check(day_short(day), on, actions, move |on| {
            Action::PlanDay(day, on)
        }));
    }
    r.add_child(&spring());
    d.add_child(&r);
    let mut r = row();
    r.add_child(&check(
        t("training.plan_remind"),
        page.reminder_hour.is_some(),
        actions,
        Action::PlanRemind,
    ));
    if let Some(hour) = page.reminder_hour {
        r.add_child(&hour_spin(hour, actions));
    }
    r.add_child(&spring());
    d.add_child(&r);
    let can = m.takes_training() && !busy;
    let follow = match (this, followed) {
        (Some(_), _) => t("training.plan_save").to_string(),
        (None, Some(other)) => tr!(
            "training.plan_replace",
            name = rustine_game::workouts::plan_name(&other.key)
        ),
        (None, None) => t("training.plan_follow").to_string(),
    };
    let mut r = row();
    r.add_child(&primary(&follow, can, actions, Action::FollowPlan));
    if this.is_some() {
        r.add_child(&button(
            t("training.plan_leave"),
            can,
            actions,
            Action::LeavePlan,
        ));
    }
    r.add_child(&spring());
    d.add_child(&r);
    error(d, &m.error);
    if let Some(notice) = &m.notice {
        d.add_child(&word(notice, 17, TEXT));
    }
    if !m.takes_training() {
        muted(d, t("training.plan_offline"));
    }
    muted(d, t("training.plan_hint"));
    // The devices' place, out of the way of the days.
    let mut slot = Control::new_alloc();
    slot.set_custom_minimum_size(Vector2::new(0.0, DEVICES_HEIGHT));
    slot.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
    slot.set_meta(DEVICES_SLOT, &true.to_variant());
    d.add_child(&slot);
    panel
}

/// Where to ride: the velodrome, the road made for the session, or a
/// route of this computer.
fn road_picker(context: &Context, actions: &Actions) -> Gd<OptionButton> {
    use rustine_world::corridor::Landscape;
    const FIRST_ROUTE: usize = 1 + Landscape::ALL.len();
    let mut picker = OptionButton::new_alloc();
    picker.add_item(t("training.velodrome"));
    for land in Landscape::ALL {
        picker.add_item(t(match land {
            Landscape::Mountains => "training.session_road",
            Landscape::Desert => "training.session_road_desert",
            Landscape::Volcano => "training.session_road_volcano",
            Landscape::City => "training.session_road_city",
        }));
    }
    let mut roads: Vec<_> = context.found.iter().collect();
    roads.sort_by(|a, b| a.name.cmp(&b.name));
    for road in &roads {
        picker.add_item(&road.name);
    }
    let page = &context.menus.training;
    let at = if let Some(land) = page.session_road {
        1 + Landscape::ALL.iter().position(|l| *l == land).unwrap_or(0)
    } else {
        page.road
            .as_ref()
            .and_then(|path| roads.iter().position(|road| &road.path == path))
            .map_or(0, |k| k + FIRST_ROUTE)
    };
    picker.select(at as i32);
    let paths: Vec<_> = roads.iter().map(|road| road.path.clone()).collect();
    let actions = actions.clone();
    picker.signals().item_selected().connect(move |k: i64| {
        let action = match k as usize {
            k if (1..FIRST_ROUTE).contains(&k) => Action::SessionMadeRoad(Landscape::ALL[k - 1]),
            k if k >= FIRST_ROUTE => Action::SessionRoad(paths.get(k - FIRST_ROUTE).cloned()),
            _ => Action::SessionRoad(None),
        };
        actions.borrow_mut().push(action);
    });
    keyed(picker, "session_road")
}

pub fn training(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let page = &m.training;
    let picked = page.entry();
    let mut shell = Shell::new(true, false);
    shell.body.add_child(&strong(t("training.title"), 26, TEXT));
    muted(&mut shell.body, t("training.intro"));
    let mut columns = row();
    columns.add_theme_constant_override("separation", 18);

    // The plans, then the sessions by family.
    let (mut panel, mut inside) = card(4);
    panel.set_h_size_flags(SizeFlags::EXPAND_FILL);
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    heading(&mut inside, t("training.plans"));
    let followed = following(context.config).map(|f| f.key.clone());
    for plan in PLANS.iter() {
        let chosen = page.plan == Some(plan.key);
        let mut name = rustine_game::workouts::plan_name(plan.key).to_string();
        if followed.as_deref() == Some(plan.key) {
            name = format!("{name}  ·  {}", t("training.plan_followed"));
        }
        let mut b = table_row(
            &[
                name_cell(name),
                cell(
                    tr!(
                        "training.plan_length",
                        weeks = plan.weeks.len(),
                        sessions = plan.len()
                    ),
                    Some(190.0),
                ),
            ],
            chosen,
            actions,
            Action::PickPlan(plan.key),
        );
        if chosen {
            b.set_meta(FIRST, &true.to_variant());
        }
        inside.add_child(&keyed(b, &format!("plan_{}", plan.key)));
    }
    for family in Family::ALL {
        heading(&mut inside, rustine_game::workouts::family(family));
        for entry in CATALOGUE.iter().filter(|e| e.family == family) {
            let minutes = entry.workout().length_s() / 60;
            let chosen =
                entry.key == picked.key && page.plan.is_none() && page.own_picked.is_none();
            let mut b = table_row(
                &[
                    name_cell(rustine_game::workouts::name(entry.key)),
                    cell(tr!("training.minutes", minutes = minutes), Some(90.0)),
                ],
                chosen,
                actions,
                Action::PickSession(entry.key),
            );
            if chosen {
                b.set_meta(FIRST, &true.to_variant());
            }
            inside.add_child(&keyed(b, &format!("session_{}", entry.key)));
        }
    }
    // The player's own, and the way to take more.
    heading(&mut inside, t("training.own"));
    for own in &page.own {
        let chosen = page.own_picked.as_ref() == Some(&own.path) && page.plan.is_none();
        let minutes = own.workout.length_s() / 60;
        let mut b = table_row(
            &[
                name_cell(own.name.clone()),
                cell(tr!("training.minutes", minutes = minutes), Some(90.0)),
            ],
            chosen,
            actions,
            Action::PickOwn(own.path.clone()),
        );
        if chosen {
            b.set_meta(FIRST, &true.to_variant());
        }
        inside.add_child(&keyed(b, &format!("own_{}", own.path.display())));
    }
    if page.own.is_empty() {
        muted(&mut inside, t("training.own_none"));
    }
    let mut r = row();
    r.add_child(&button(
        t("training.import"),
        !m.busy(),
        actions,
        Action::ImportZwo,
    ));
    r.add_child(&spring());
    inside.add_child(&r);
    columns.add_child(&panel);

    // The plan looked at.
    if let Some(plan) = page.plan.and_then(rustine_workout::plans::find) {
        columns.add_child(&plan_panel(context, actions, plan));
        shell.body.add_child(&columns);
        return shell;
    }

    // The session picked.
    let (mut panel, mut inside) = card(10);
    panel.set_custom_minimum_size(Vector2::new(DETAILS, 0.0));
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    let d = &mut inside;
    // One of the player's own, or the catalogue's.
    let (title, line, workout, about, source) = match m.own_picked() {
        Some(own) => (
            own.name.clone(),
            tr!("training.own_line", minutes = own.workout.length_s() / 60),
            own.workout.clone(),
            own.about.clone(),
            tr!(
                "training.own_source",
                file = own
                    .path
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ),
        ),
        None => {
            let workout = picked.workout();
            (
                rustine_game::workouts::name(picked.key).to_string(),
                format!(
                    "{}  ·  {}",
                    rustine_game::workouts::family(picked.family),
                    tr!("training.minutes", minutes = workout.length_s() / 60)
                ),
                workout,
                rustine_game::workouts::about(picked.key).to_string(),
                tr!(
                    "training.source",
                    source = rustine_game::workouts::source(picked.key)
                ),
            )
        }
    };
    d.add_child(&strong(&title, 28, TEXT));
    d.add_child(&word(&line, 16, SOFT));
    chart(d, blocks(&workout.steps()), None, BLOCKS);
    if !about.is_empty() {
        d.add_child(&text(&about, 17, TEXT));
    }
    muted(d, &source);
    error(d, &m.error);
    if let Some(notice) = &m.notice {
        d.add_child(&word(notice, 17, TEXT));
    }
    d.add_child(&rule());
    heading(d, t("training.ftp"));
    let zones = context.config.zones;
    let mut r = row();
    r.add_child(&ftp_spin(page.ftp(zones), actions));
    r.add_child(&spring());
    d.add_child(&r);
    if page.ftp_w.is_none() && zones.ftp_w.is_none() {
        muted(d, t("training.ftp_none"));
        // Straight there, where the server keeps it.
        if m.takes_fitness() {
            let mut r = row();
            r.add_child(&link(
                t("training.ftp_open"),
                17,
                actions,
                Action::OpenFitness,
            ));
            d.add_child(&r);
        }
    } else {
        muted(d, t("training.ftp_hint"));
    }
    heading(d, t("training.where"));
    d.add_child(&road_picker(context, actions));
    if page.session_road.is_some() {
        muted(d, t("training.session_road_hint"));
    }
    // The trainer holds the power asked, where it can.
    let erg = page.erg(context.erg_offered);
    if context.erg_offered {
        d.add_child(&check(t("training.erg"), erg, actions, Action::SessionErg));
    } else if !context.demo {
        muted(d, t("training.erg_none"));
    }
    // What is found on the bike, before riding: the devices show here.
    let mut slot = Control::new_alloc();
    slot.set_custom_minimum_size(Vector2::new(0.0, DEVICES_HEIGHT));
    slot.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
    slot.set_meta(DEVICES_SLOT, &true.to_variant());
    d.add_child(&slot);
    let mut r = row();
    r.add_child(&primary(
        t("training.ride"),
        !m.busy(),
        actions,
        Action::RideSession,
    ));
    r.add_child(&spring());
    d.add_child(&r);
    if erg {
        muted(d, &rustine_game::session::erg_hint());
    } else {
        muted(d, t("training.trainer_hint"));
    }
    muted(
        d,
        t(if rustine_game::TOUCH {
            "training.skip_hint_touch"
        } else {
            "training.skip_hint"
        }),
    );
    columns.add_child(&panel);
    shell.body.add_child(&columns);
    shell
}

/// A line of the summary: what it was, how long, what was asked, what
/// was given, how much of it held.
fn summary_row(body: &mut Gd<VBoxContainer>, cells: [String; 5], colour: u32, size: i32) {
    let mut r = HBoxContainer::new_alloc();
    r.add_theme_constant_override("separation", 12);
    for (k, words) in cells.iter().enumerate() {
        let mut label = if k == 0 {
            strong(words, size, colour)
        } else {
            word(words, size, colour)
        };
        if k == 0 {
            label.set_h_size_flags(SizeFlags::EXPAND_FILL);
        } else {
            label.set_custom_minimum_size(Vector2::new(COLUMN, 0.0));
        }
        r.add_child(&label);
    }
    body.add_child(&r);
}

/// A part of the session, in words.
fn row_cells(r: &Row) -> [String; 5] {
    let watts = |w: Option<u16>| w.map_or("–".to_string(), |w| format!("{w} W"));
    let mut part = label_words(r.label);
    if r.skipped {
        part = format!("{part} ({})", t("session_done.skipped"));
    }
    let mut mean = watts(r.mean_w);
    if let Some((_, rpm)) = r.cadence {
        mean = format!("{mean} · {rpm}");
    }
    [
        part,
        clock(r.seconds),
        watts(r.target_w),
        mean,
        r.in_band_pm.map_or("–".to_string(), |pm| {
            tr!("session_done.share", pct = (u32::from(pm) + 5) / 10)
        }),
    ]
}

/// What a session ridden came to.
pub fn done(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let mut shell = Shell::new(true, false);
    let Some(done) = &m.training.done else {
        return shell;
    };
    let (mut panel, mut inside) = card(12);
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    let b = &mut inside;
    heading(b, t("session_done.title"));
    b.add_child(&strong(&done.name, 30, TEXT));
    let mut r = row();
    r.add_theme_constant_override("separation", 22);
    r.add_child(&strong(
        &tr!("session_done.score", score = done.score.score),
        48,
        ACCENT,
    ));
    let stars: String = (0..3)
        .map(|k| if k < done.stars { '★' } else { '☆' })
        .collect();
    r.add_child(&strong(&stars, 40, 0xf2cc4b));
    r.add_child(&word(verdict(done.stars), 20, TEXT));
    r.add_child(&spring());
    b.add_child(&r);
    // What it adds up to.
    let share = |pm: u16| tr!("session_done.share", pct = (u32::from(pm) + 5) / 10);
    let mut grid = GridContainer::new_alloc();
    grid.set_columns(5);
    grid.add_theme_constant_override("h_separation", 22);
    grid.add_theme_constant_override("v_separation", 10);
    if let Some(pm) = done.score.power_pm {
        figure(&mut grid, &share(pm), "", t("session_done.power"));
    }
    if let Some(pm) = done.score.cadence_pm {
        figure(&mut grid, &share(pm), "", t("session_done.cadence"));
    }
    figure(
        &mut grid,
        &share(done.score.completion_pm),
        "",
        t("session_done.completion"),
    );
    figure(
        &mut grid,
        &number(done.score.work_j as f64 / 1000.0, 0),
        "kJ",
        t("session_done.work"),
    );
    figure(
        &mut grid,
        &clock(done.score.ridden_s),
        "",
        t("session_done.time"),
    );
    b.add_child(&grid);
    muted(b, &tr!("session_done.ftp", watts = done.ftp_w));
    if done.score.erg_pm > 0 {
        muted(
            b,
            &tr!(
                "session_done.erg",
                pct = (u32::from(done.score.erg_pm) + 5) / 10
            ),
        );
    }
    chart(b, done.blocks.clone(), Some(done.power.clone()), CHART);
    let mut keys = row();
    keys.add_child(&word("●", 14, POWER_ZONES[3]));
    keys.add_child(&word(t("session_done.legend_target"), 14, SOFT));
    keys.add_child(&word("●", 14, POWER));
    keys.add_child(&word(t("session_done.legend_power"), 14, SOFT));
    b.add_child(&keys);
    // A line for each part.
    summary_row(
        b,
        [
            t("session_done.column_part").to_string(),
            t("session_done.column_time").to_string(),
            t("session_done.column_target").to_string(),
            t("session_done.column_mean").to_string(),
            t("session_done.column_held").to_string(),
        ],
        SOFT,
        13,
    );
    for r in &done.rows {
        summary_row(b, row_cells(r), TEXT, 16);
    }
    // The time in each zone.
    heading(b, t("session_done.zones"));
    const ZONE_NAMES: [&str; 7] = [
        "fitness.zone_p1",
        "fitness.zone_p2",
        "fitness.zone_p3",
        "fitness.zone_p4",
        "fitness.zone_p5",
        "fitness.zone_p6",
        "fitness.zone_p7",
    ];
    let mut zones = row();
    zones.add_theme_constant_override("separation", 20);
    for (k, seconds) in done.zones_s.iter().enumerate() {
        if *seconds == 0 {
            continue;
        }
        let mut z = HBoxContainer::new_alloc();
        z.add_theme_constant_override("separation", 6);
        z.add_child(&word("●", 16, POWER_ZONES[k]));
        z.add_child(&strong(&format!("Z{}", k + 1), 15, POWER_ZONES[k]));
        z.add_child(&word(t(ZONE_NAMES[k]), 15, SOFT));
        z.add_child(&word(&clock(*seconds), 15, TEXT));
        zones.add_child(&z);
    }
    b.add_child(&zones);
    // What the ride came to, once kept: its mean, highest and lowest,
    // its curves, what it achieved.
    if let Some(recap) = &m.recap {
        super::recap::section(b, context, recap, true);
    }
    muted(
        b,
        if m.training.kept {
            t("session_done.kept")
        } else {
            t("session_done.not_kept")
        },
    );
    let mut r = row();
    r.add_child(&primary(
        t("session_done.again"),
        true,
        actions,
        Action::Go(rustine_game::menus::Screen::Training),
    ));
    r.add_child(&spring());
    b.add_child(&r);
    shell.body.add_child(&panel);
    shell
}
