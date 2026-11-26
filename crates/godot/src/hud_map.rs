//! The route on the HUD: its map, in look A north up with the road ridden
//! in coral, the drinking water and the cafés, a scale and the north; in
//! look C round and close, turning so that the road ahead goes up, its
//! hairpins numbered. And its profile: A, the whole route in bars of the
//! colour of their steepness (a click on it moves a route looked over
//! there); B, the grade of the kilometre ridden and the next two; C, the
//! next three kilometres.

use std::cell::Cell;
use std::rc::Rc;

use godot::builtin::{Color, PackedVector2Array, Vector2};
use godot::classes::control::SizeFlags;
use godot::classes::{
    ColorRect, Control, InputEvent, InputEventMouse, InputEventMouseButton, InputEventMouseMotion,
    Label, Line2D, PanelContainer, Polygon2D,
};
use godot::global::{MouseButton, MouseButtonMask};
use godot::obj::{EngineBitfield, Gd, NewAlloc, NewGd};
use rustine_game::hud::{Hud, Map, More, RoadAhead};
use rustine_game::hud_layout::Look;
use rustine_game::i18n::{number, t};
use rustine_game::map::Plan;
use rustine_game::{tr, trn};

use crate::hud_kit::{
    Chip, ON_COLOUR, PANEL_ALPHA, area, caption, column, dot, dressed, empty, label, line,
    move_dot, paint, panel, patch, quiet, redraw, row, spring, steep_colour, swatch,
};
use crate::menus::screens::map::{place, plan};
use crate::menus::ui::{ACCENT, DEEP, INK, SOFT, TEXT, rgb, rgba, seen};

/// The north map's side, and its line's width.
const SIDE: f32 = 336.0;
const LINE: f32 = 3.0;
/// The round map: its radius, how many metres it shows from the rider to
/// its rim, its line's width.
const ROUND: f32 = 160.0;
const ROUND_M: f32 = 650.0;
const ROUND_LINE: f32 = 5.0;
/// The others, on a map.
const OTHERS: u32 = 0x8ecae6;
const WATER: u32 = 0x5fa8e8;
const CAFE: u32 = 0xf4a261;
const HAIRPIN: u32 = 0xf2cc4b;

/// The map, as drawn now.
pub struct MapView {
    pub root: Gd<Control>,
    built: Option<(Look, (i32, i32))>,
    name: Option<Gd<Label>>,
    along: Option<Gd<Label>>,
    /// Where the plan is drawn, what it was drawn from, and its lines.
    holder: Option<Gd<Control>>,
    drawn: Option<(Plan, Gd<Control>)>,
    trail: Option<Gd<Line2D>>,
    stops: Vec<Gd<Line2D>>,
    others: Vec<Gd<Line2D>>,
    here: Vec<Gd<Line2D>>,
    scale: Option<(Gd<ColorRect>, Gd<Label>)>,
    /// The round map: its lines, cut at its rim (under, over, the road
    /// ridden), the hairpins' numbers, the north on its rim, the words
    /// under it.
    round_layer: Option<Gd<Control>>,
    round_lines: Vec<(Gd<Line2D>, Gd<Line2D>)>,
    round_trail: Vec<Gd<Line2D>>,
    pins: Vec<Gd<PanelContainer>>,
    north: Option<Gd<PanelContainer>>,
    hairpin: Option<Gd<Label>>,
}

impl MapView {
    pub fn new() -> Self {
        Self {
            root: quiet(Control::new_alloc()),
            built: None,
            name: None,
            along: None,
            holder: None,
            drawn: None,
            trail: None,
            stops: Vec::new(),
            others: Vec::new(),
            here: Vec::new(),
            scale: None,
            round_layer: None,
            round_lines: Vec::new(),
            round_trail: Vec::new(),
            pins: Vec::new(),
            north: None,
            hairpin: None,
        }
    }

    fn build(&mut self, look: Look, size: Vector2) {
        empty(&mut self.root);
        self.drawn = None;
        self.trail = None;
        self.stops.clear();
        self.others.clear();
        self.here.clear();
        self.scale = None;
        self.round_layer = None;
        self.round_lines.clear();
        self.round_trail.clear();
        self.pins.clear();
        self.north = None;
        self.hairpin = None;
        let mut shell = panel(PANEL_ALPHA, (18.0, 14.0));
        shell.set_size(size);
        shell.set_custom_minimum_size(size);
        self.root.set_clip_contents(true);
        let mut inside = column(8);
        let mut head = row(8);
        let mut name = label(19, TEXT, true);
        name.set_clip_text(true);
        name.set_h_size_flags(SizeFlags::EXPAND_FILL);
        name.set_text_overrun_behavior(godot::classes::text_server::OverrunBehavior::TRIM_ELLIPSIS);
        head.add_child(&name);
        let along = label(15, SOFT, false);
        head.add_child(&along);
        inside.add_child(&head);
        match look {
            Look::C => {
                let mut holder = area(SIDE, 2.0 * ROUND);
                let centre = Vector2::new(SIDE / 2.0, ROUND);
                let mut disc = Polygon2D::new_alloc();
                let mut points = PackedVector2Array::new();
                for p in crate::hud_kit::arc(centre, ROUND - 2.0, 0.0, std::f32::consts::TAU) {
                    points.push(p);
                }
                disc.set_polygon(&points);
                disc.set_color(rgba(DEEP, 160));
                holder.add_child(&disc);
                // What moves, under the rim, the rider and the north.
                let layer = area(SIDE, 2.0 * ROUND);
                holder.add_child(&layer);
                self.round_layer = Some(layer);
                let rim = line(
                    &crate::hud_kit::arc(centre, ROUND - 2.0, 0.0, std::f32::consts::TAU),
                    1.5,
                    rgba(TEXT, 90),
                );
                holder.add_child(&rim);
                // The rider in the middle, an arrow up the road.
                let mut arrow = Polygon2D::new_alloc();
                let mut tip = PackedVector2Array::new();
                for p in [(0.0, -11.0), (8.0, 9.0), (0.0, 4.5), (-8.0, 9.0)] {
                    tip.push(centre + Vector2::new(p.0, p.1));
                }
                arrow.set_polygon(&tip);
                arrow.set_color(rgb(ACCENT));
                holder.add_child(&arrow);
                let mut outline = line(
                    &[
                        centre + Vector2::new(0.0, -11.0),
                        centre + Vector2::new(8.0, 9.0),
                        centre + Vector2::new(0.0, 4.5),
                        centre + Vector2::new(-8.0, 9.0),
                        centre + Vector2::new(0.0, -11.0),
                    ],
                    2.0,
                    Color::WHITE,
                );
                outline.set_joint_mode(godot::classes::line_2d::LineJointMode::ROUND);
                holder.add_child(&outline);
                let north = badge("N", DEEP, TEXT);
                holder.add_child(&north);
                inside.add_child(&holder);
                let hairpin = label(16, TEXT, false);
                inside.add_child(&hairpin);
                self.north = Some(north);
                self.hairpin = Some(hairpin);
                self.holder = Some(holder);
            }
            _ => {
                let mut holder = area(SIDE, SIDE);
                let mut ground = patch(rgba(DEEP, 140), 10, (0.0, 0.0));
                ground.set_size(Vector2::new(SIDE, SIDE));
                holder.add_child(&ground);
                let mut north = label(14, SOFT, true);
                north.set_text("N ↑");
                north.set_position(Vector2::new(SIDE - 40.0, 6.0));
                holder.add_child(&north);
                let mut bar = swatch(rgb(TEXT), 10.0, 2.0);
                bar.set_position(Vector2::new(10.0, SIDE - 12.0));
                holder.add_child(&bar);
                let mut metres = label(12, SOFT, false);
                metres.set_position(Vector2::new(10.0, SIDE - 30.0));
                holder.add_child(&metres);
                self.scale = Some((bar, metres));
                inside.add_child(&holder);
                let mut legend = row(14);
                for (colour, words) in [
                    (ACCENT, t("hud.you")),
                    (OTHERS, t("hud.legend_others")),
                    (WATER, t("hud.legend_water")),
                    (CAFE, t("hud.legend_cafe")),
                ] {
                    let mut key = row(5);
                    let mut spot = patch(rgb(colour), 5, (0.0, 0.0));
                    spot.set_custom_minimum_size(Vector2::new(10.0, 10.0));
                    spot.set_v_size_flags(SizeFlags::SHRINK_CENTER);
                    key.add_child(&spot);
                    let mut name = label(13, SOFT, false);
                    name.set_text(words);
                    key.add_child(&name);
                    legend.add_child(&key);
                }
                inside.add_child(&legend);
                self.holder = Some(holder);
            }
        }
        shell.add_child(&inside);
        self.root.add_child(&shell);
        self.name = Some(name);
        self.along = Some(along);
    }

    /// Shows `map` and what `more` says of the road, in `look`, `size`
    /// big.
    pub fn show(&mut self, map: &Map, more: &More, look: Look, size: Vector2) {
        let key = (look, (size.x as i32, size.y as i32));
        if self.built != Some(key) {
            self.build(look, size);
            self.built = Some(key);
        }
        let Some(road) = &more.road else {
            return;
        };
        if let Some(name) = &mut self.name {
            name.set_text(&road.name);
        }
        if let Some(along) = &mut self.along {
            along.set_text(if look == Look::C {
                &road.altitude
            } else {
                &road.along
            });
        }
        match look {
            Look::C => self.show_round(map, road),
            _ => self.show_north(map, road),
        }
    }

    /// The plan drawn again into `parent` for another route, `side` big.
    fn draw_plan(
        &mut self,
        parent: &mut Gd<impl godot::obj::Inherits<godot::classes::Node>>,
        map: &Map,
        side: f32,
        width: f32,
        under: i32,
    ) {
        if self.drawn.as_ref().map(|(drawn, _)| drawn) == Some(&map.plan) {
            return;
        }
        if let Some((_, mut lines)) = self.drawn.take() {
            lines.queue_free();
        }
        let lines = plan(&map.plan, Vector2::new(side, side), width, false);
        parent.upcast_mut().add_child(&lines);
        // Under the marks, over the ground.
        parent.upcast_mut().move_child(&lines, under);
        self.drawn = Some((map.plan.clone(), lines));
        // The marks again, on top.
        for mut old in self
            .stops
            .drain(..)
            .chain(self.others.drain(..))
            .chain(self.here.drain(..))
        {
            old.queue_free();
        }
        if let Some(mut trail) = self.trail.take() {
            trail.queue_free();
        }
        for mut pin in self.pins.drain(..) {
            pin.queue_free();
        }
    }

    fn show_north(&mut self, map: &Map, road: &RoadAhead) {
        let Some(mut holder) = self.holder.clone() else {
            return;
        };
        self.draw_plan(&mut holder, map, SIDE, LINE, 1);
        let size = Vector2::new(SIDE, SIDE);
        let at = place(size, LINE + 6.0);
        let points: Vec<Vector2> = road.trail.iter().map(|p| at(*p)).collect();
        match &mut self.trail {
            Some(trail) => redraw(trail, &points),
            None => {
                let trail = line(&points, LINE + 0.5, rgb(ACCENT));
                holder.add_child(&trail);
                self.trail = Some(trail);
            }
        }
        marks(
            &mut holder,
            &mut self.stops,
            road.stops
                .iter()
                .map(|(p, water)| (at(*p), if *water { WATER } else { CAFE })),
            5.5,
        );
        marks(
            &mut holder,
            &mut self.others,
            map.others.iter().map(|p| (at(*p), OTHERS)),
            6.0,
        );
        if self.here.is_empty() {
            for (radius, colour) in [(9.5, Color::WHITE), (7.0, rgb(ACCENT))] {
                let spot = dot(Vector2::ZERO, radius, colour);
                holder.add_child(&spot);
                self.here.push(spot);
            }
        }
        for spot in &mut self.here {
            move_dot(spot, at(map.here));
        }
        // The scale: a round length about a fifth of the map.
        if let Some((bar, words)) = &mut self.scale {
            let span = SIDE - 2.0 * (LINE + 6.0);
            let wanted = road.side_m / 5.0;
            let metres = [100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0]
                .into_iter()
                .min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()))
                .unwrap_or(1000.0);
            bar.set_size(Vector2::new(span * metres / road.side_m.max(1.0), 2.0));
            words.set_text(&if metres >= 1000.0 {
                tr!("hud.scale_km", km = number(f64::from(metres) / 1000.0, 0))
            } else {
                tr!("hud.scale_m", m = format!("{metres:.0}"))
            });
        }
    }

    fn show_round(&mut self, map: &Map, road: &RoadAhead) {
        let Some(mut holder) = self.round_layer.clone() else {
            return;
        };
        // The world turned so that the road ahead goes up, as large as the
        // disc shows `ROUND_M` metres, the rider in its middle; what falls
        // beyond its rim cut there.
        let centre = Vector2::new(SIDE / 2.0, ROUND);
        let rim = ROUND - 4.0;
        let px = ROUND / ROUND_M * road.side_m.max(1.0);
        let heading = road.forward.1.atan2(road.forward.0);
        let turned = -std::f32::consts::FRAC_PI_2 - heading;
        let (sin, cos) = turned.sin_cos();
        let here = Vector2::new(map.here.0, map.here.1);
        let put = |p: (f32, f32)| {
            let d = (Vector2::new(p.0, p.1) - here) * px;
            centre + Vector2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos)
        };
        let inside = |p: Vector2| p.distance_to(centre) <= rim;
        // Runs of a line within the rim, each cut where it leaves it.
        let runs = |points: &[(f32, f32)]| {
            let mut runs: Vec<Vec<Vector2>> = Vec::new();
            let mut run: Vec<Vector2> = Vec::new();
            let mut before: Option<Vector2> = None;
            for p in points.iter().map(|p| put(*p)) {
                match (before, inside(p)) {
                    (Some(b), true) if !inside(b) => {
                        run.push(cut(centre, rim, p, b));
                        run.push(p);
                    }
                    (_, true) => run.push(p),
                    (Some(b), false) if inside(b) => {
                        run.push(cut(centre, rim, b, p));
                        runs.push(std::mem::take(&mut run));
                    }
                    _ => {}
                }
                before = Some(p);
            }
            if run.len() > 1 {
                runs.push(run);
            }
            runs.retain(|r| r.len() > 1);
            runs
        };
        let road_runs: Vec<(Vec<Vector2>, bool)> = map
            .plan
            .pieces
            .iter()
            .flat_map(|(points, paved)| runs(points).into_iter().map(move |r| (r, *paved)))
            .collect();
        while self.round_lines.len() < road_runs.len() {
            let under = line(&[], ROUND_LINE + 3.0, rgb(INK));
            holder.add_child(&under);
            let over = line(&[], ROUND_LINE, Color::WHITE);
            holder.add_child(&over);
            self.round_lines.push((under, over));
        }
        for (k, (under, over)) in self.round_lines.iter_mut().enumerate() {
            match road_runs.get(k) {
                Some((points, paved)) => {
                    redraw(under, points);
                    redraw(over, points);
                    paint(over, rgb(if *paved { 0xf4efe6 } else { 0xe9b85c }));
                    under.set_visible(true);
                    over.set_visible(true);
                }
                None => {
                    under.set_visible(false);
                    over.set_visible(false);
                }
            }
        }
        let trail = runs(&road.trail);
        while self.round_trail.len() < trail.len() {
            let ridden = line(&[], ROUND_LINE + 0.5, rgb(ACCENT));
            holder.add_child(&ridden);
            self.round_trail.push(ridden);
        }
        for (k, ridden) in self.round_trail.iter_mut().enumerate() {
            match trail.get(k) {
                Some(points) => {
                    redraw(ridden, points);
                    ridden.set_visible(true);
                }
                None => ridden.set_visible(false),
            }
        }
        marks(
            &mut holder,
            &mut self.stops,
            road.stops
                .iter()
                .map(|(p, water)| (put(*p), if *water { WATER } else { CAFE }))
                .filter(|(p, _)| inside(*p)),
            6.0,
        );
        marks(
            &mut holder,
            &mut self.others,
            map.others
                .iter()
                .map(|p| (put(*p), OTHERS))
                .filter(|(p, _)| inside(*p)),
            7.0,
        );
        while self.pins.len() < road.hairpins.len() {
            let pin = badge(&(self.pins.len() + 1).to_string(), HAIRPIN, ON_COLOUR);
            holder.add_child(&pin);
            self.pins.push(pin);
        }
        for (k, pin) in self.pins.iter_mut().enumerate() {
            let at = road.hairpins.get(k).map(|p| put(*p)).filter(|p| inside(*p));
            match at {
                Some(at) => {
                    pin.set_visible(true);
                    let pivot = pin.get_pivot_offset();
                    pin.set_position(at - pivot);
                }
                None => pin.set_visible(false),
            }
        }
        if let Some(north) = &mut self.north {
            let up = Vector2::new(sin, -cos) * (ROUND - 18.0);
            let pivot = north.get_pivot_offset();
            north.set_position(centre + up - pivot);
        }
        if let Some(words) = &mut self.hairpin {
            words.set_text(&match road.ahead.hairpin {
                Some((n, metres)) => tr!(
                    "hud.hairpin_in",
                    n = n,
                    m = format!("{metres:.0}"),
                    left = trn!("hud.hairpins_left", road.ahead.hairpins_left as usize)
                ),
                None => String::new(),
            });
        }
    }
}

/// Where the segment from `inside` to `outside` crosses the circle round
/// `centre`.
fn cut(centre: Vector2, radius: f32, inside: Vector2, outside: Vector2) -> Vector2 {
    let (mut a, mut b) = (inside, outside);
    for _ in 0..16 {
        let m = (a + b) / 2.0;
        if m.distance_to(centre) <= radius {
            a = m;
        } else {
            b = m;
        }
    }
    a
}

/// A round badge of a few letters, its pivot in its middle.
fn badge(words: &str, fill: u32, ink: u32) -> Gd<PanelContainer> {
    let mut circle = patch(rgb(fill), 13, (0.0, 0.0));
    circle.set_custom_minimum_size(Vector2::new(26.0, 26.0));
    circle.set_size(Vector2::new(26.0, 26.0));
    circle.set_pivot_offset(Vector2::new(13.0, 13.0));
    let mut letters = label(14, ink, true);
    letters.set_text(words);
    letters.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
    letters.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
    circle.add_child(&letters);
    circle
}

/// Dots at `spots`, as many as there are: those made before moved,
/// more made, the rest hidden.
fn marks(
    parent: &mut Gd<impl godot::obj::Inherits<godot::classes::Node>>,
    made: &mut Vec<Gd<Line2D>>,
    spots: impl Iterator<Item = (Vector2, u32)>,
    radius: f32,
) {
    let mut k = 0;
    for (at, colour) in spots {
        if made.len() <= k {
            let spot = dot(at, radius, rgb(colour));
            parent.upcast_mut().add_child(&spot);
            made.push(spot);
        }
        let spot = &mut made[k];
        paint(spot, rgb(colour));
        move_dot(spot, at);
        spot.set_visible(true);
        k += 1;
    }
    for spot in made.iter_mut().skip(k) {
        spot.set_visible(false);
    }
}

/// The profile, as drawn now.
pub struct ProfileView {
    pub root: Gd<Control>,
    built: Option<(Look, (i32, i32))>,
    /// The bars, what they were drawn from.
    bars: Vec<Gd<ColorRect>>,
    bars_of: Vec<(f32, rustine_game::hud_road::Steep)>,
    bars_area: Option<Gd<Control>>,
    here: Option<Gd<ColorRect>>,
    others: Vec<Gd<ColorRect>>,
    left: Option<Gd<Label>>,
    chip: Option<Chip>,
    kms: Vec<KmChip>,
    words: Option<Gd<Label>>,
    ticks: Vec<(Gd<ColorRect>, Gd<Label>)>,
    mean: Option<Gd<Label>>,
    /// Looking a route over: where along it a click or a drag asked to
    /// go, from 0 to 1.
    pub seek: Rc<Cell<Option<f32>>>,
    seeking: Rc<Cell<bool>>,
}

/// A kilometre to come, look B: its chip, its name, its grade, how much
/// of it is ridden.
type KmChip = (Gd<PanelContainer>, Gd<Label>, Gd<Label>, Gd<ColorRect>);

/// The bars' area: as wide as the panel's inside, this high.
const BARS_W: f32 = 336.0;

impl ProfileView {
    pub fn new() -> Self {
        Self {
            root: quiet(Control::new_alloc()),
            built: None,
            bars: Vec::new(),
            bars_of: Vec::new(),
            bars_area: None,
            here: None,
            others: Vec::new(),
            left: None,
            chip: None,
            kms: Vec::new(),
            words: None,
            ticks: Vec::new(),
            mean: None,
            seek: Rc::default(),
            seeking: Rc::default(),
        }
    }

    fn build(&mut self, look: Look, size: Vector2) {
        empty(&mut self.root);
        self.bars.clear();
        self.bars_of.clear();
        self.bars_area = None;
        self.here = None;
        self.others.clear();
        self.left = None;
        self.chip = None;
        self.kms.clear();
        self.words = None;
        self.ticks.clear();
        self.mean = None;
        let mut shell = panel(PANEL_ALPHA, (18.0, 14.0));
        shell.set_size(size);
        shell.set_custom_minimum_size(size);
        self.root.set_clip_contents(true);
        let mut inside = column(10);
        match look {
            Look::B => {
                inside.add_child(&caption(t("hud.next_kms"), 13));
                let mut chips = row(8);
                for _ in 0..3 {
                    let mut chip = patch(rgb(0xf2cc4b), 12, (10.0, 8.0));
                    chip.set_h_size_flags(SizeFlags::EXPAND_FILL);
                    let mut stack = column(2);
                    let name = label(13, ON_COLOUR, true);
                    let pct = label(24, ON_COLOUR, true);
                    let mut track = swatch(rgba(ON_COLOUR, 64), 0.0, 4.0);
                    track.set_h_size_flags(SizeFlags::EXPAND_FILL);
                    let done = swatch(rgb(ON_COLOUR), 0.0, 4.0);
                    track.add_child(&done);
                    stack.add_child(&name);
                    stack.add_child(&pct);
                    stack.add_child(&track);
                    chip.add_child(&stack);
                    chips.add_child(&chip);
                    self.kms.push((chip, name, pct, done));
                }
                inside.add_child(&chips);
                let words = label(15, SOFT, false);
                inside.add_child(&words);
                self.words = Some(words);
            }
            Look::C => {
                let mut head = row(8);
                head.add_child(&caption(t("hud.next3"), 13));
                head.add_child(&spring());
                let mean = label(14, SOFT, false);
                head.add_child(&mean);
                inside.add_child(&head);
                let mut bars = area(BARS_W, 74.0);
                bars.set_clip_contents(true);
                inside.add_child(&bars);
                self.bars_area = Some(bars);
                self.mean = Some(mean);
            }
            Look::A => {
                let bars = area(BARS_W, 60.0);
                // A click on the profile, or a drag along it, while a route
                // is looked over: there.
                let (seek, seeking, width) = (self.seek.clone(), self.seeking.clone(), BARS_W);
                bars.signals()
                    .gui_input()
                    .connect(move |event: Gd<InputEvent>| {
                        if !seeking.get() {
                            return;
                        }
                        let held = if let Ok(click) =
                            event.clone().try_cast::<InputEventMouseButton>()
                        {
                            click.get_button_index() == MouseButton::LEFT && click.is_pressed()
                        } else if let Ok(drag) = event.clone().try_cast::<InputEventMouseMotion>() {
                            drag.get_button_mask().ord() & MouseButtonMask::LEFT.ord() != 0
                        } else {
                            false
                        };
                        if let Ok(mouse) = event.try_cast::<InputEventMouse>()
                            && held
                        {
                            seek.set(Some((mouse.get_position().x / width).clamp(0.0, 1.0)));
                        }
                    });
                inside.add_child(&bars);
                self.bars_area = Some(bars);
                let mut left = label(16, TEXT, false);
                left.set_clip_text(true);
                inside.add_child(&left);
                let mut chip_row = row(8);
                let chip = Chip::new(14);
                chip_row.add_child(&chip.root);
                inside.add_child(&chip_row);
                self.left = Some(left);
                self.chip = Some(chip);
            }
        }
        shell.add_child(&inside);
        self.root.add_child(&shell);
    }

    /// Shows the profile of `hud` and what `more` says of the road ahead,
    /// in `look`, `size` big; `inspecting`: clicks move the rider.
    pub fn show(&mut self, hud: &Hud, more: &More, look: Look, size: Vector2, inspecting: bool) {
        let key = (look, (size.x as i32, size.y as i32));
        if self.built != Some(key) {
            self.build(look, size);
            self.built = Some(key);
        }
        self.seeking.set(inspecting);
        if let Some(area) = &mut self.bars_area {
            area.set_mouse_filter(if inspecting && look == Look::A {
                godot::classes::control::MouseFilter::STOP
            } else {
                godot::classes::control::MouseFilter::IGNORE
            });
        }
        let Some(road) = &more.road else {
            return;
        };
        let ahead = &road.ahead;
        match look {
            Look::A => {
                let Some(mut area) = self.bars_area.clone() else {
                    return;
                };
                let high = 60.0;
                if self.bars_of != road.bars {
                    for mut bar in self.bars.drain(..) {
                        bar.queue_free();
                    }
                    let n = road.bars.len().max(1) as f32;
                    let w = BARS_W / n;
                    for (k, (h, steep)) in road.bars.iter().enumerate() {
                        let mut bar = swatch(rgb(steep_colour(*steep)), w - 1.0, high * h);
                        bar.set_position(Vector2::new(k as f32 * w, high * (1.0 - h)));
                        bar.set_size(Vector2::new((w - 1.0).max(1.0), high * h));
                        area.add_child(&bar);
                        self.bars.push(bar);
                    }
                    self.bars_of = road.bars.clone();
                    if let Some(mut here) = self.here.take() {
                        here.queue_free();
                    }
                }
                let n = self.bars.len().max(1);
                for (k, bar) in self.bars.iter_mut().enumerate() {
                    let done = (k as f32 + 1.0) / n as f32 <= road.done;
                    bar.set_modulate(seen(Color::from_rgba(
                        1.0,
                        1.0,
                        1.0,
                        if done { 0.4 } else { 1.0 },
                    )));
                }
                let put = |rect: &mut Gd<ColorRect>, x: f32, wide: f32| {
                    rect.set_position(Vector2::new(BARS_W * x - wide / 2.0, -4.0));
                    rect.set_size(Vector2::new(wide, high + 4.0));
                };
                if self.here.is_none() {
                    let here = swatch(Color::WHITE, 3.0, high);
                    area.add_child(&here);
                    self.here = Some(here);
                }
                if let Some(here) = &mut self.here {
                    put(here, road.done, 3.0);
                }
                let others: Vec<f32> = hud
                    .profile
                    .as_ref()
                    .map(|p| p.others.iter().map(|(x, _)| *x).collect())
                    .unwrap_or_default();
                while self.others.len() < others.len() {
                    let other = swatch(rgb(OTHERS), 2.0, high);
                    area.add_child(&other);
                    self.others.push(other);
                }
                for (k, other) in self.others.iter_mut().enumerate() {
                    match others.get(k) {
                        Some(x) => {
                            other.set_visible(true);
                            put(other, *x, 2.0);
                        }
                        None => other.set_visible(false),
                    }
                }
                if let Some(left) = &mut self.left {
                    let km = |m: f64| number(m / 1000.0, 1);
                    left.set_text(&match ahead.top_m {
                        Some(top) => tr!(
                            "hud.top_in",
                            km = km(top),
                            m = format!("{:.0}", ahead.climb_left_m)
                        ),
                        None => tr!(
                            "hud.end_in",
                            km = km(ahead.end_m),
                            m = format!("{:.0}", ahead.climb_left_m)
                        ),
                    });
                }
                if let Some(chip) = &mut self.chip {
                    chip.show(
                        &tr!(
                            "hud.next_km",
                            pct = number(f64::from(ahead.next_km) * 100.0, 1)
                        ),
                        steep_colour(rustine_game::hud_road::Steep::of(ahead.next_km)),
                    );
                }
            }
            Look::B => {
                for (k, (chip, name, pct, done)) in self.kms.iter_mut().enumerate() {
                    let Some((n, grade, ridden)) = ahead.kms.get(k) else {
                        continue;
                    };
                    let colour = steep_colour(rustine_game::hud_road::Steep::of(*grade));
                    dressed(chip, i64::from(colour), || {
                        let mut look = godot::classes::StyleBoxFlat::new_gd();
                        look.set_bg_color(rgb(colour));
                        look.set_corner_radius_all(12);
                        look.set_content_margin_all(8.0);
                        look
                    });
                    name.set_text(&tr!("hud.km", n = *n));
                    pct.set_text(&format!("{} %", number(f64::from(*grade) * 100.0, 1)));
                    let wide = done
                        .get_parent()
                        .and_then(|p| p.try_cast::<Control>().ok())
                        .map_or(0.0, |p| p.get_size().x);
                    done.set_size(Vector2::new(wide * ridden.clamp(0.0, 1.0), 4.0));
                }
                if let Some(words) = &mut self.words {
                    let top = ahead
                        .top_m
                        .map(|top| tr!("hud.top_short", km = number(top / 1000.0, 1)));
                    let pin = ahead.hairpin.map(|(n, metres)| {
                        tr!("hud.hairpin_short", n = n, m = format!("{metres:.0}"))
                    });
                    let said: Vec<String> = pin.into_iter().chain(top).collect();
                    words.set_text(&said.join(" · "));
                }
            }
            Look::C => {
                let Some(mut area) = self.bars_area.clone() else {
                    return;
                };
                let high = 74.0;
                let n = ahead.next3.len().max(1);
                let w = BARS_W / n as f32;
                while self.bars.len() < n {
                    let bar = swatch(Color::WHITE, w - 1.0, 1.0);
                    area.add_child(&bar);
                    self.bars.push(bar);
                }
                for (k, bar) in self.bars.iter_mut().enumerate() {
                    let Some((h, steep)) = ahead.next3.get(k) else {
                        bar.set_visible(false);
                        continue;
                    };
                    let h = 0.14 + 0.86 * h;
                    bar.set_visible(true);
                    bar.set_color(rgb(steep_colour(*steep)));
                    bar.set_position(Vector2::new(k as f32 * w, high * (1.0 - h)));
                    bar.set_size(Vector2::new((w - 1.0).max(1.0), high * h));
                }
                while self.ticks.len() < 3 {
                    let tick = swatch(rgba(ON_COLOUR, 200), 1.0, high);
                    area.add_child(&tick);
                    let mut words = label(12, TEXT, true);
                    words.add_theme_color_override("font_outline_color", rgb(ON_COLOUR));
                    words.add_theme_constant_override("outline_size", 4);
                    area.add_child(&words);
                    self.ticks.push((tick, words));
                }
                for (k, (tick, words)) in self.ticks.iter_mut().enumerate() {
                    let Some((x, n)) = ahead.next3_kms.get(k) else {
                        tick.set_visible(false);
                        words.set_visible(false);
                        continue;
                    };
                    tick.set_visible(true);
                    words.set_visible(true);
                    tick.set_position(Vector2::new(BARS_W * x, 0.0));
                    words.set_position(Vector2::new(BARS_W * x + 4.0, 2.0));
                    words.set_text(&tr!("hud.km", n = *n));
                }
                if self.here.is_none() {
                    let mut here = swatch(Color::WHITE, 5.0, high);
                    here.set_position(Vector2::ZERO);
                    area.add_child(&here);
                    self.here = Some(here);
                }
                if let Some(mean) = &mut self.mean {
                    mean.set_text(&tr!(
                        "hud.mean_grade",
                        pct = number(f64::from(ahead.next3_grade) * 100.0, 1)
                    ));
                }
            }
        }
    }

    /// Where a click on the profile asked to go, since the last time.
    pub fn take_seek(&mut self) -> Option<f32> {
        self.seek.take()
    }
}
