//! The HUD's power and the figures the player chose, in one of three
//! looks: A, a band (the legs and the heart left of the power, the speed
//! and the slope right of it, the rest in a row under); B, a column (the
//! power large, the rest two by two under it); C, a dial (the power's arc
//! in the colours of its zones, an FTP mark, the rest beside it). And the
//! time spent in each zone of power: A, a bar of the zones' colours as
//! long as the time in each; B, the bar and a line for each zone. Each is
//! drawn at its own size (`hud_layout::Layout::inner`), which the HUD
//! scales.

use godot::builtin::{Color, Vector2};
use godot::classes::control::SizeFlags;
use godot::classes::{Control, GridContainer, Label, Line2D, PanelContainer};
use godot::obj::{Gd, NewAlloc};
use rustine_game::hud::{Hud, More};
use rustine_game::hud_layout::{Figure as Kind, Look};
use rustine_game::i18n::t;
use rustine_game::tr;
use rustine_game::zones::Zone;

use crate::hud_kit::{
    Chip, Mean, PANEL_ALPHA, Slot, arc, caption, centred, clock, column, empty, label, line, panel,
    quiet, redraw, row, rule, spring, swatch, tint,
};
use crate::menus::ui::{ACCENT, POWER_ZONES, SOFT, TEXT, rgb, rgba, seen, zone_colour};

/// The zones' names, 1 to 7.
const ZONE_NAMES: [&str; 7] = [
    "fitness.zone_p1",
    "fitness.zone_p2",
    "fitness.zone_p3",
    "fitness.zone_p4",
    "fitness.zone_p5",
    "fitness.zone_p6",
    "fitness.zone_p7",
];

/// "Z4 · Seuil".
fn zone_words(zone: u8) -> String {
    let k = usize::from(zone.clamp(1, 7));
    tr!("hud.zone_chip", n = k, name = t(ZONE_NAMES[k - 1]))
}

/// The dial's arc: its middle, radius and width, where it starts and how
/// far round it goes (radians, clockwise from the right), and how many
/// times the FTP its end is.
const DIAL_CENTRE: Vector2 = Vector2::new(150.0, 150.0);
const DIAL_RADIUS: f32 = 120.0;
const DIAL_WIDTH: f32 = 22.0;
const DIAL_FROM: f32 = -210.0 * std::f32::consts::PI / 180.0;
const DIAL_TURN: f32 = 240.0 * std::f32::consts::PI / 180.0;
const DIAL_FTPS: f32 = 1.8;
/// Where the zones end, times the FTP (Coggan's).
const ZONE_TOPS: [f32; 7] = [0.55, 0.75, 0.90, 1.05, 1.20, 1.50, DIAL_FTPS];

/// The dial's parts that move.
struct Dial {
    fills: Vec<Gd<Line2D>>,
    needle: Gd<Line2D>,
}

impl Dial {
    fn new(area: &mut Gd<Control>) -> Self {
        let angle = |share: f32| DIAL_FROM + DIAL_TURN * (share / DIAL_FTPS).clamp(0.0, 1.0);
        let mut fills = Vec::new();
        let mut from = 0.0;
        for (k, top) in ZONE_TOPS.iter().enumerate() {
            let gap = 0.008;
            let points = arc(
                DIAL_CENTRE,
                DIAL_RADIUS,
                angle(from) + gap,
                angle(*top) - gap,
            );
            let flat = |mut line: Gd<Line2D>| {
                line.set_begin_cap_mode(godot::classes::line_2d::LineCapMode::NONE);
                line.set_end_cap_mode(godot::classes::line_2d::LineCapMode::NONE);
                line
            };
            let track = flat(line(&points, DIAL_WIDTH, rgba(POWER_ZONES[k], 72)));
            area.add_child(&track);
            let fill = flat(line(&points, DIAL_WIDTH, rgb(POWER_ZONES[k])));
            area.add_child(&fill);
            fills.push(fill);
            from = *top;
        }
        // The FTP: a dark notch across the arc.
        let at = angle(1.0);
        let dir = Vector2::new(at.cos(), at.sin());
        let notch = line(
            &[
                DIAL_CENTRE + dir * (DIAL_RADIUS - 14.0),
                DIAL_CENTRE + dir * (DIAL_RADIUS + 14.0),
            ],
            3.0,
            rgb(0x1d1f30),
        );
        area.add_child(&notch);
        let mut ftp = label(12, SOFT, true);
        ftp.set_text("FTP");
        ftp.set_position(DIAL_CENTRE + dir * (DIAL_RADIUS + 26.0) - Vector2::new(12.0, 8.0));
        area.add_child(&ftp);
        let needle = line(&[DIAL_CENTRE, DIAL_CENTRE], 5.0, Color::WHITE);
        area.add_child(&needle);
        Self { fills, needle }
    }

    /// The power `share` times the FTP.
    fn show(&mut self, share: f32) {
        let angle = |s: f32| DIAL_FROM + DIAL_TURN * (s / DIAL_FTPS).clamp(0.0, 1.0);
        let mut from = 0.0;
        for (k, top) in ZONE_TOPS.iter().enumerate() {
            let gap = 0.008;
            let to = share.min(*top);
            let shown = to > from + 0.005;
            self.fills[k].set_visible(shown);
            if shown {
                redraw(
                    &mut self.fills[k],
                    &arc(DIAL_CENTRE, DIAL_RADIUS, angle(from) + gap, angle(to) - gap),
                );
            }
            from = *top;
        }
        let a = angle(share);
        let dir = Vector2::new(a.cos(), a.sin());
        redraw(
            &mut self.needle,
            &[
                DIAL_CENTRE + dir * (DIAL_RADIUS - 18.0),
                DIAL_CENTRE + dir * (DIAL_RADIUS + 18.0),
            ],
        );
    }
}

/// The power and the figures, as drawn now.
pub struct FiguresView {
    pub root: Gd<Control>,
    /// What it was built for: the look and the figures it holds.
    built: Option<(Look, Vec<Kind>, (i32, i32))>,
    power: Option<Gd<Label>>,
    chip: Option<Chip>,
    per_kg: Option<Gd<Label>>,
    slots: Vec<(Kind, Slot)>,
    dial: Option<Dial>,
}

impl FiguresView {
    pub fn new() -> Self {
        Self {
            root: quiet(Control::new_alloc()),
            built: None,
            power: None,
            chip: None,
            per_kg: None,
            slots: Vec::new(),
            dial: None,
        }
    }

    fn build(&mut self, look: Look, kinds: &[Kind], size: Vector2) {
        empty(&mut self.root);
        self.slots.clear();
        self.dial = None;
        let mut shell = panel(PANEL_ALPHA, (26.0, 10.0));
        shell.set_size(size);
        shell.set_custom_minimum_size(size);
        self.root.set_clip_contents(true);
        let (power, w, chip, per_kg) = power_parts(look);
        match look {
            Look::A => {
                let mut inside = centred(column(8));
                let mut top = centred(row(30));
                let mut slot = |kind: Kind, top: &mut Gd<godot::classes::HBoxContainer>| {
                    // Under the value, its mean: as the power's.
                    let slot = Slot::with_mean(52, 15, true, mean_of(kind, Mean::Under));
                    top.add_child(&slot.root);
                    self.slots.push((kind, slot));
                };
                let mains: Vec<Kind> = kinds.iter().copied().filter(|k| k.main()).collect();
                let left: Vec<Kind> = mains
                    .iter()
                    .copied()
                    .filter(|k| matches!(k, Kind::Cadence | Kind::Heart))
                    .collect();
                let right: Vec<Kind> = mains
                    .iter()
                    .copied()
                    .filter(|k| !matches!(k, Kind::Cadence | Kind::Heart))
                    .collect();
                for kind in &left {
                    slot(*kind, &mut top);
                }
                if !left.is_empty() {
                    top.add_child(&rule(true));
                }
                let mut middle = centred(column(-8));
                let mut head = centred(row(10));
                head.add_child(&caption(t("hud.power"), 15));
                head.add_child(&chip.root);
                middle.add_child(&head);
                let mut figure = centred(row(6));
                figure.add_child(&power);
                figure.add_child(&w);
                middle.add_child(&figure);
                middle.add_child(&per_kg);
                middle.set_custom_minimum_size(Vector2::new(260.0, 0.0));
                top.add_child(&middle);
                if !right.is_empty() {
                    top.add_child(&rule(true));
                }
                for kind in &right {
                    slot(*kind, &mut top);
                }
                inside.add_child(&top);
                let rest: Vec<Kind> = kinds.iter().copied().filter(|k| !k.main()).collect();
                if !rest.is_empty() {
                    inside.add_child(&rule(false));
                    let mut under = centred(row(40));
                    for kind in rest {
                        let slot = Slot::new(30, 13, true);
                        under.add_child(&slot.root);
                        self.slots.push((kind, slot));
                    }
                    inside.add_child(&under);
                }
                shell.add_child(&inside);
            }
            Look::B => {
                let mut inside = column(8);
                let mut head = row(8);
                head.add_child(&caption(t("hud.power"), 15));
                head.add_child(&spring());
                head.add_child(&chip.root);
                inside.add_child(&head);
                let mut figure = row(8);
                figure.add_child(&power);
                figure.add_child(&w);
                inside.add_child(&figure);
                inside.add_child(&per_kg);
                inside.add_child(&rule(false));
                let mut grid = GridContainer::new_alloc();
                grid.set_columns(2);
                grid.add_theme_constant_override("h_separation", 16);
                grid.add_theme_constant_override("v_separation", 12);
                let mut grid = quiet(grid);
                for kind in kinds {
                    let mut slot = Slot::with_mean(32, 13, false, mean_of(*kind, Mean::Beside));
                    slot.root.set_custom_minimum_size(Vector2::new(150.0, 54.0));
                    grid.add_child(&slot.root);
                    self.slots.push((*kind, slot));
                }
                inside.add_child(&grid);
                shell.add_child(&inside);
            }
            Look::C => {
                let mut inside = row(26);
                let mut dial_area = quiet(Control::new_alloc());
                dial_area.set_custom_minimum_size(Vector2::new(300.0, 232.0));
                self.dial = Some(Dial::new(&mut dial_area));
                // In the dial: what it is, the power, its zone; under it,
                // between the arc's ends, what it is a kilo.
                let mut middle = column(-10);
                middle.set_position(Vector2::new(40.0, 58.0));
                middle.set_size(Vector2::new(220.0, 140.0));
                let mut named = caption(t("hud.power"), 13);
                named.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
                middle.add_child(&named);
                let mut figure = centred(row(4));
                figure.add_child(&power);
                figure.add_child(&w);
                middle.add_child(&figure);
                let mut chip_at = centred(row(0));
                chip_at.add_child(&chip.root);
                middle.add_child(&chip_at);
                dial_area.add_child(&middle);
                // The same label, a handle on it.
                let mut placed = per_kg.clone();
                placed.set_position(Vector2::new(46.0, 204.0));
                placed.set_size(Vector2::new(208.0, 26.0));
                dial_area.add_child(&placed);
                inside.add_child(&dial_area);
                let mut grid = GridContainer::new_alloc();
                grid.set_columns(2);
                grid.add_theme_constant_override("h_separation", 20);
                grid.add_theme_constant_override("v_separation", 6);
                let mut grid = quiet(grid);
                grid.set_h_size_flags(SizeFlags::EXPAND_FILL);
                for kind in kinds {
                    let mut slot = Slot::with_mean(36, 13, false, mean_of(*kind, Mean::Beside));
                    slot.root.set_custom_minimum_size(Vector2::new(180.0, 54.0));
                    grid.add_child(&slot.root);
                    self.slots.push((*kind, slot));
                }
                inside.add_child(&grid);
                shell.add_child(&inside);
            }
        }
        self.root.add_child(&shell);
        self.power = Some(power);
        self.chip = Some(chip);
        self.per_kg = Some(per_kg);
    }

    /// Shows the figures of `hud` and `more` in `look`, drawn `size` big.
    pub fn show(&mut self, hud: &Hud, more: &More, look: Look, size: Vector2) {
        let kinds: Vec<Kind> = more.figures.iter().map(|(kind, _)| *kind).collect();
        let key = (look, kinds.clone(), (size.x as i32, size.y as i32));
        if self.built.as_ref() != Some(&key) {
            self.build(look, &kinds, size);
            self.built = Some(key);
        }
        let band = &hud.band;
        let colour = rgb(zone_colour(band.power.zone));
        if let Some(power) = &mut self.power {
            power.set_text(&band.power.value);
            tint(power, colour);
        }
        if let Some(per_kg) = &mut self.per_kg {
            per_kg.set_text(&tr!(
                "hud.per_kg_mean",
                per_kg = band.per_kg.as_str(),
                mean = more.mean.as_str()
            ));
        }
        if let Some(chip) = &mut self.chip {
            match more.zone {
                Some(zone) => {
                    chip.root.set_visible(true);
                    chip.show(&zone_words(zone), zone_colour(Some(Zone::Power(zone))));
                }
                None => chip.root.set_visible(false),
            }
        }
        for (kind, slot) in &mut self.slots {
            if let Some((_, figure)) = more.figures.iter().find(|(k, _)| k == kind) {
                slot.show(figure);
            }
        }
        if let Some(dial) = &mut self.dial {
            let ftp = f32::from(more.zones.ftp_w.unwrap_or(250).max(1));
            let watts: f32 = band.power.value.parse().unwrap_or(0.0);
            dial.show(watts / ftp);
        }
    }
}

/// Where a figure of `kind` says its mean: `at`, for those that have one
/// (the legs, the heart, the speed), as the power has its own.
fn mean_of(kind: Kind, at: Mean) -> Mean {
    if matches!(kind, Kind::Cadence | Kind::Heart | Kind::Speed) {
        at
    } else {
        Mean::No
    }
}

/// The power's value, its "W", its zone's chip and what it is a kilo, as
/// large as `look` has them.
fn power_parts(look: Look) -> (Gd<Label>, Gd<Label>, Chip, Gd<Label>) {
    let (value, unit, kilo) = match look {
        Look::A => (92, 30, 20),
        Look::B => (124, 36, 22),
        Look::C => (88, 28, 20),
    };
    let mut power = label(value, TEXT, true);
    power.set_vertical_alignment(godot::global::VerticalAlignment::BOTTOM);
    let mut w = label(unit, ACCENT, true);
    w.set_text("W");
    w.set_vertical_alignment(godot::global::VerticalAlignment::BOTTOM);
    w.set_v_size_flags(SizeFlags::SHRINK_END);
    let mut per_kg = label(kilo, TEXT, false);
    if look != Look::B {
        per_kg.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
    }
    (power, w, Chip::new(14), per_kg)
}

/// The time in each zone of power, as drawn now.
pub struct ZonesView {
    pub root: Gd<Control>,
    built: Option<(Look, (i32, i32), bool)>,
    /// The bar's pieces: each zone's colour and words.
    pieces: Vec<(Gd<PanelContainer>, Gd<Label>)>,
    now: Option<Gd<Label>>,
    /// The detail's lines: name, time, share.
    lines: Vec<(Gd<Label>, Gd<Label>, Gd<Label>)>,
}

impl ZonesView {
    pub fn new() -> Self {
        Self {
            root: quiet(Control::new_alloc()),
            built: None,
            pieces: Vec::new(),
            now: None,
            lines: Vec::new(),
        }
    }

    fn build(&mut self, look: Look, size: Vector2, known: bool) {
        empty(&mut self.root);
        self.pieces.clear();
        self.lines.clear();
        self.now = None;
        let mut shell = panel(PANEL_ALPHA, (18.0, 10.0));
        shell.set_size(size);
        shell.set_custom_minimum_size(size);
        self.root.set_clip_contents(true);
        let mut inside = column(10);
        if !known {
            // No FTP: what to do to see them.
            let mut words = label(15, SOFT, false);
            words.set_text(t("hud.no_ftp"));
            words.set_autowrap_mode(godot::classes::text_server::AutowrapMode::WORD_SMART);
            words.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
            words.set_v_size_flags(SizeFlags::EXPAND_FILL);
            inside.add_child(&words);
            shell.add_child(&inside);
            self.root.add_child(&shell);
            return;
        }
        let mut top = row(14);
        top.add_child(&caption(t("hud.zones"), 13));
        let mut bar = row(0);
        bar.set_h_size_flags(SizeFlags::EXPAND_FILL);
        bar.set_custom_minimum_size(Vector2::new(0.0, 24.0));
        for colour in POWER_ZONES {
            let mut piece = crate::hud_kit::patch(rgb(colour), 4, (0.0, 0.0));
            piece.set_h_size_flags(SizeFlags::EXPAND_FILL);
            piece.set_clip_contents(true);
            let mut words = label(13, crate::hud_kit::ON_COLOUR, true);
            words.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
            words.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
            piece.add_child(&words);
            bar.add_child(&piece);
            self.pieces.push((piece, words));
        }
        top.add_child(&bar);
        if look == Look::A && size.x >= 700.0 {
            let now = label(15, SOFT, false);
            top.add_child(&now);
            self.now = Some(now);
        }
        inside.add_child(&top);
        if look == Look::B {
            let mut lines = column(1);
            for colour in POWER_ZONES {
                let mut line = row(10);
                line.add_child(&swatch(rgb(colour), 12.0, 12.0));
                let mut name = label(15, SOFT, false);
                name.set_custom_minimum_size(Vector2::new(170.0, 0.0));
                let mut time = label(15, SOFT, false);
                time.set_h_size_flags(SizeFlags::EXPAND_FILL);
                time.set_horizontal_alignment(godot::global::HorizontalAlignment::RIGHT);
                let mut share = label(15, SOFT, false);
                share.set_custom_minimum_size(Vector2::new(46.0, 0.0));
                share.set_horizontal_alignment(godot::global::HorizontalAlignment::RIGHT);
                line.add_child(&name);
                line.add_child(&time);
                line.add_child(&share);
                lines.add_child(&line);
                self.lines.push((name, time, share));
            }
            inside.add_child(&lines);
        }
        shell.add_child(&inside);
        self.root.add_child(&shell);
    }

    /// Shows the time in each zone `more` says, in `look`, `size` big.
    pub fn show(&mut self, more: &More, look: Look, size: Vector2) {
        let key = (look, (size.x as i32, size.y as i32), more.zone_s.is_some());
        if self.built != Some(key) {
            self.build(look, size, more.zone_s.is_some());
            self.built = Some(key);
        }
        let Some(seconds) = more.zone_s else {
            return;
        };
        let total: f32 = seconds.iter().sum::<f32>().max(1.0);
        let now = more.zone.map(|z| usize::from(z.clamp(1, 7)) - 1);
        for (k, (piece, words)) in self.pieces.iter_mut().enumerate() {
            let share = seconds[k] / total;
            piece.set_visible(seconds[k] > 0.0);
            piece.set_stretch_ratio(share.max(0.0001));
            piece.set_modulate(if Some(k) == now {
                Color::WHITE
            } else {
                seen(Color::from_rgba(1.0, 1.0, 1.0, 0.72))
            });
            let pct = (share * 100.0).round();
            let wide = share * size.x;
            words.set_text(&if wide > 110.0 {
                format!("Z{} · {pct:.0} %", k + 1)
            } else if wide > 30.0 {
                format!("Z{}", k + 1)
            } else {
                String::new()
            });
        }
        if let (Some(label), Some(k)) = (&mut self.now, now) {
            label.set_text(&tr!("hud.zone_time", n = k + 1, time = clock(seconds[k])));
        }
        for (k, (name, time, share)) in self.lines.iter_mut().enumerate() {
            let lit = Some(k) == now;
            let colour = rgb(if lit { TEXT } else { SOFT });
            name.set_text(&format!("Z{} {}", k + 1, t(ZONE_NAMES[k])));
            time.set_text(&clock(seconds[k]));
            share.set_text(&format!("{:.0} %", seconds[k] / total * 100.0));
            for label in [&mut *name, &mut *time, &mut *share] {
                tint(label, colour);
            }
        }
    }
}
