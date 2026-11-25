//! What the rider sees while riding (`rustine_game::hud::Hud`): a band at
//! the top, the power large in its middle between the legs and the heart
//! and the speed and the slope, distance, time, height and gear under it;
//! the brakes and the place just entered under the band, a road sign; the
//! route seen from above in the top right corner, with the rider and the
//! others on it, and who the others are under it, their flags before
//! their names; the route's profile across the bottom, where the others
//! are on it too, and without a trainer where the power comes from above
//! it; the picture going dark at the end of a road; a session's strip
//! above the profile (its steps in the colours of their zones, where the
//! rider is, what is asked now and next, how much is left), and the last
//! seconds before a step changes, large. Read from three metres away, on
//! a bike. In the menus' look (`menus::ui`).

use std::cell::Cell;
use std::rc::Rc;

use godot::builtin::{Color, PackedVector2Array, Side, Vector2};
use godot::classes::control::{LayoutPreset, MouseFilter};
use godot::classes::text_server::AutowrapMode;
use godot::classes::texture_rect::{ExpandMode, StretchMode};
use godot::classes::{
    CanvasLayer, ColorRect, Control, GridContainer, HBoxContainer, InputEvent, InputEventMouse,
    InputEventMouseButton, InputEventMouseMotion, Label, Line2D, PanelContainer, Polygon2D,
    StyleBoxFlat, TextureRect, VBoxContainer,
};
use godot::global::{MouseButton, MouseButtonMask};
use godot::obj::{EngineBitfield, Gd, NewAlloc, NewGd};
use rustine_game::hud::{Figure, Hud, Map, Others, Profile, Row, nearest};
use rustine_game::map::Plan;
use rustine_game::session::{Block, Strip};
use rustine_game::trn;

use crate::flags;
use crate::menus::screens::map::{dot, place, plan};
use crate::menus::ui::{
    ACCENT, INK, POWER_ZONES, SOFT, STRONG, TEXT, rgb, rgba, style, theme, zone_colour,
};

/// How far from the edges.
const MARGIN: f32 = 24.0;
/// The profile's height, and how far it keeps from the sides.
const PROFILE_HEIGHT: f32 = 64.0;
/// The map's side, and how wide its line is.
const MAP_SIDE: f32 = 270.0;
const MAP_LINE: f32 = 3.5;
/// The others, on the map.
const OTHERS: u32 = 0x8ecae6;
/// A session's strip: its blocks' height; what is held, and what not.
const STRIP_HEIGHT: f32 = 46.0;
const HELD: u32 = 0x6cc58a;
const NOT_HELD: u32 = 0xf4a261;

/// A profile's line, as [`Profile::pieces`] gives it.
type Pieces = Vec<(Vec<(f32, f32)>, bool)>;

fn panel(alpha: u8) -> Gd<PanelContainer> {
    let mut look = style(rgba(INK, alpha), 16, 12.0);
    look.set_content_margin(Side::LEFT, 20.0);
    look.set_content_margin(Side::RIGHT, 20.0);
    let mut panel = PanelContainer::new_alloc();
    panel.add_theme_stylebox_override("panel", &look);
    panel.set_mouse_filter(MouseFilter::IGNORE);
    panel
}

fn label(size: i32, color: Color, strong: bool) -> Gd<Label> {
    let mut label = Label::new_alloc();
    label.add_theme_font_size_override("font_size", size);
    label.add_theme_color_override("font_color", color);
    if strong {
        label.set_theme_type_variation(STRONG);
    }
    label.set_mouse_filter(MouseFilter::IGNORE);
    label
}

/// A figure: its name above, its value and unit below; `size` the
/// value's.
struct Slot {
    root: Gd<VBoxContainer>,
    name: Gd<Label>,
    value: Gd<Label>,
    unit: Gd<Label>,
}

impl Slot {
    fn new(size: i32) -> Self {
        let mut root = VBoxContainer::new_alloc();
        root.add_theme_constant_override("separation", -2);
        root.set_mouse_filter(MouseFilter::IGNORE);
        let name = label(12, rgb(SOFT), true);
        let mut row = HBoxContainer::new_alloc();
        row.add_theme_constant_override("separation", 6);
        row.set_mouse_filter(MouseFilter::IGNORE);
        let value = label(size, rgb(TEXT), true);
        let mut unit = label((size / 2).max(13), rgb(SOFT), false);
        unit.set_vertical_alignment(godot::global::VerticalAlignment::BOTTOM);
        row.add_child(&value);
        row.add_child(&unit);
        root.add_child(&name);
        root.add_child(&row);
        Self {
            root,
            name,
            value,
            unit,
        }
    }

    fn show(&mut self, figure: &Figure) {
        self.name.set_text(&figure.name);
        self.value.set_text(&figure.value);
        // In the colour of its zone, when it has one.
        self.value
            .add_theme_color_override("font_color", rgb(zone_colour(figure.zone)));
        self.unit.set_text(&figure.unit);
        self.root.set_visible(true);
    }
}

/// A row of figures, as many as it is given.
struct Figures {
    row: Gd<HBoxContainer>,
    slots: Vec<Slot>,
    size: i32,
}

impl Figures {
    fn new(size: i32, separation: i32) -> Self {
        let mut row = HBoxContainer::new_alloc();
        row.add_theme_constant_override("separation", separation);
        row.set_mouse_filter(MouseFilter::IGNORE);
        Self {
            row,
            slots: Vec::new(),
            size,
        }
    }

    fn show(&mut self, figures: &[Figure]) {
        while self.slots.len() < figures.len() {
            let slot = Slot::new(self.size);
            self.row.add_child(&slot.root);
            self.slots.push(slot);
        }
        for (k, slot) in self.slots.iter_mut().enumerate() {
            match figures.get(k) {
                Some(figure) => slot.show(figure),
                None => slot.root.set_visible(false),
            }
        }
    }
}

/// Another rider in the list: a cell each of a row of the grid.
struct RowView {
    flag: Gd<TextureRect>,
    name: Gd<Label>,
    gap: Gd<Label>,
    speed: Gd<Label>,
    /// The country whose flag it shows.
    country: Option<String>,
}

impl RowView {
    fn new(grid: &mut Gd<GridContainer>) -> Self {
        let mut flag = TextureRect::new_alloc();
        flag.set_expand_mode(ExpandMode::IGNORE_SIZE);
        flag.set_stretch_mode(StretchMode::KEEP_ASPECT_CENTERED);
        flag.set_custom_minimum_size(Vector2::new(32.0, 24.0));
        flag.set_mouse_filter(MouseFilter::IGNORE);
        let name = label(22, rgb(TEXT), true);
        let gap = label(20, rgb(SOFT), false);
        let mut speed = label(20, rgb(TEXT), false);
        speed.set_horizontal_alignment(godot::global::HorizontalAlignment::RIGHT);
        grid.add_child(&flag);
        grid.add_child(&name);
        grid.add_child(&gap);
        grid.add_child(&speed);
        Self {
            flag,
            name,
            gap,
            speed,
            country: None,
        }
    }

    fn show(&mut self, row: Option<&Row>) {
        let shown = row.is_some();
        self.flag.set_visible(shown);
        self.name.set_visible(shown);
        self.gap.set_visible(shown);
        self.speed.set_visible(shown);
        let Some(row) = row else {
            return;
        };
        self.name.set_text(&row.name);
        self.gap.set_text(&row.gap);
        self.speed.set_text(&row.speed);
        if self.country != row.country {
            self.country = row.country.clone();
            match row.country.as_deref().and_then(flags::flag) {
                Some(flag) => self.flag.set_texture(&flag),
                None => self
                    .flag
                    .set_texture(None::<&Gd<godot::classes::Texture2D>>),
            }
        }
    }
}

/// Who else rides: a title (or why there is nobody to see), a row each,
/// and how many more.
struct OthersView {
    panel: Gd<PanelContainer>,
    title: Gd<Label>,
    grid: Gd<GridContainer>,
    rows: Vec<RowView>,
    more: Gd<Label>,
}

impl OthersView {
    fn new() -> Self {
        let mut panel = panel(200);
        let mut column = VBoxContainer::new_alloc();
        column.add_theme_constant_override("separation", 8);
        column.set_mouse_filter(MouseFilter::IGNORE);
        let title = label(18, rgb(SOFT), true);
        let mut grid = GridContainer::new_alloc();
        grid.set_columns(4);
        grid.add_theme_constant_override("h_separation", 14);
        grid.add_theme_constant_override("v_separation", 6);
        grid.set_mouse_filter(MouseFilter::IGNORE);
        let more = label(18, rgb(SOFT), false);
        column.add_child(&title);
        column.add_child(&grid);
        column.add_child(&more);
        panel.add_child(&column);
        panel.set_visible(false);
        Self {
            panel,
            title,
            grid,
            rows: Vec::new(),
            more,
        }
    }

    /// Shows them, at most `room` rows of riders (the nearest to the
    /// rider): how many there are, none when there is nothing to show.
    fn show(&mut self, others: &Others, room: usize) -> Option<usize> {
        let (title, rows, hidden): (&str, Vec<&Row>, usize) = match others {
            Others::Nobody => {
                self.panel.set_visible(false);
                return None;
            }
            Others::Word(word) => (word, Vec::new(), 0),
            Others::Riders {
                title,
                rows,
                hidden,
            } => {
                let shown = nearest(rows, room);
                let left_out = rows.len() - shown.len();
                (title, shown, hidden + left_out)
            }
        };
        self.panel.set_visible(true);
        self.title.set_text(title);
        while self.rows.len() < rows.len() {
            let row = RowView::new(&mut self.grid);
            self.rows.push(row);
        }
        for (k, view) in self.rows.iter_mut().enumerate() {
            view.show(rows.get(k).copied());
        }
        self.grid.set_visible(!rows.is_empty());
        self.more.set_visible(hidden > 0);
        if hidden > 0 {
            self.more.set_text(&trn!("hud.more", hidden));
        }
        Some(rows.len())
    }
}

/// A rider's mark on the profile: an upright line from the bottom to its
/// place, and a dot there.
struct Mark {
    line: Gd<Line2D>,
    dot: Gd<Line2D>,
}

impl Mark {
    fn new(color: Color, dot_wide: f32) -> Self {
        let mut line = Line2D::new_alloc();
        line.set_width(2.0);
        line.set_default_color(color);
        let mut dot = Line2D::new_alloc();
        dot.set_width(dot_wide);
        dot.set_default_color(color);
        dot.set_begin_cap_mode(godot::classes::line_2d::LineCapMode::ROUND);
        dot.set_end_cap_mode(godot::classes::line_2d::LineCapMode::ROUND);
        Self { line, dot }
    }

    fn add_to(&self, area: &mut Gd<Control>) {
        area.add_child(&self.line);
        area.add_child(&self.dot);
    }

    /// On top of what the area holds.
    fn raise(&self, area: &mut Gd<Control>) {
        let last = area.get_child_count() - 1;
        area.move_child(&self.line, last);
        area.move_child(&self.dot, last);
    }

    fn put(&mut self, at: Vector2) {
        let mut points = PackedVector2Array::new();
        points.push(Vector2::new(at.x, PROFILE_HEIGHT));
        points.push(at);
        self.line.set_points(&points);
        let mut dot = PackedVector2Array::new();
        dot.push(at);
        dot.push(at + Vector2::new(0.01, 0.0));
        self.dot.set_points(&dot);
    }

    fn set_visible(&mut self, shown: bool) {
        self.line.set_visible(shown);
        self.dot.set_visible(shown);
    }
}

/// A thin upright line between the parts of the band.
fn divider() -> Gd<ColorRect> {
    let mut line = ColorRect::new_alloc();
    line.set_color(rgba(SOFT, 70));
    line.set_custom_minimum_size(Vector2::new(1.0, 0.0));
    line.set_mouse_filter(MouseFilter::IGNORE);
    line
}

pub struct HudView {
    pub layer: Gd<CanvasLayer>,
    dark: Gd<ColorRect>,
    band: Gd<PanelContainer>,
    west: Figures,
    east: Figures,
    line: Figures,
    power: Gd<Label>,
    per_kg: Gd<Label>,
    brake: Gd<PanelContainer>,
    brake_text: Gd<Label>,
    warm_up: Gd<PanelContainer>,
    warm_up_text: Gd<Label>,
    others: OthersView,
    asleep: Gd<PanelContainer>,
    asleep_text: Gd<Label>,
    place: Gd<PanelContainer>,
    place_text: Gd<Label>,
    profile: Gd<PanelContainer>,
    profile_area: Gd<Control>,
    /// Where the rider is on it, and the others.
    profile_here: Mark,
    profile_others: Vec<Mark>,
    profile_caption: Gd<Label>,
    profile_source: Gd<Label>,
    /// The profile's lines, drawn once for a route and a width: what they
    /// were drawn from, and the lines themselves (the HUD outlives a
    /// ride, and the next route has a profile of its own).
    profile_drawn: Option<(Pieces, i32)>,
    profile_lines: Vec<Gd<Control>>,
    map: Gd<PanelContainer>,
    map_area: Gd<Control>,
    /// The map's lines, drawn once for a route: what from, and them.
    map_drawn: Option<(Plan, Gd<Control>)>,
    map_here: [Gd<Line2D>; 2],
    map_others: Vec<Gd<Line2D>>,
    /// Looking a route over: where along it a click or a drag on the
    /// profile asked to go, from 0 to 1.
    seek: Rc<Cell<Option<f32>>>,
    bottom: Gd<PanelContainer>,
    bottom_text: Gd<Label>,
    session: SessionView,
}

/// A session's strip, and its count of the last seconds.
struct SessionView {
    panel: Gd<PanelContainer>,
    step: Gd<Label>,
    target: Gd<Label>,
    cadence: Gd<Label>,
    /// What the trainer does, in ERG.
    erg: Gd<Label>,
    left: Gd<Label>,
    next: Gd<Label>,
    area: Gd<Control>,
    /// Its blocks, drawn once for a session and a width.
    drawn: Option<(Vec<Block>, i32)>,
    blocks: Option<Gd<Control>>,
    /// What is behind the rider, darker; where they are.
    done: Gd<ColorRect>,
    here: Gd<ColorRect>,
    count: Gd<PanelContainer>,
    count_text: Gd<Label>,
}

impl SessionView {
    fn new(root: &mut Gd<Control>) -> Self {
        let mut panel = panel(205);
        let mut column = VBoxContainer::new_alloc();
        column.add_theme_constant_override("separation", 4);
        column.set_mouse_filter(MouseFilter::IGNORE);
        let mut top = HBoxContainer::new_alloc();
        top.add_theme_constant_override("separation", 22);
        top.set_mouse_filter(MouseFilter::IGNORE);
        let step = label(19, rgb(TEXT), true);
        let mut gap = Control::new_alloc();
        gap.set_h_size_flags(godot::classes::control::SizeFlags::EXPAND_FILL);
        gap.set_mouse_filter(MouseFilter::IGNORE);
        let mut target = label(30, rgb(TEXT), true);
        target.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        let mut cadence = label(19, rgb(TEXT), true);
        cadence.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        let mut erg = label(19, rgb(TEXT), true);
        erg.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        let mut left = label(30, rgb(TEXT), true);
        left.set_custom_minimum_size(Vector2::new(96.0, 0.0));
        left.set_horizontal_alignment(godot::global::HorizontalAlignment::RIGHT);
        top.add_child(&step);
        top.add_child(&gap);
        top.add_child(&target);
        top.add_child(&cadence);
        top.add_child(&erg);
        top.add_child(&left);
        let mut area = Control::new_alloc();
        area.set_custom_minimum_size(Vector2::new(0.0, STRIP_HEIGHT));
        area.set_mouse_filter(MouseFilter::IGNORE);
        area.set_clip_contents(true);
        let mut done = ColorRect::new_alloc();
        done.set_color(Color::from_rgba(0.0, 0.0, 0.0, 0.45));
        done.set_mouse_filter(MouseFilter::IGNORE);
        let mut here = ColorRect::new_alloc();
        here.set_color(Color::WHITE);
        here.set_mouse_filter(MouseFilter::IGNORE);
        area.add_child(&done);
        area.add_child(&here);
        let next = label(15, rgb(SOFT), false);
        column.add_child(&top);
        column.add_child(&area);
        column.add_child(&next);
        panel.add_child(&column);
        panel.set_visible(false);
        root.add_child(&panel);
        // The last seconds, large in the middle.
        let mut count = panel_round();
        let mut count_text = label(84, rgb(TEXT), true);
        count_text.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
        count.add_child(&count_text);
        count.set_visible(false);
        root.add_child(&count);
        Self {
            panel,
            step,
            target,
            cadence,
            erg,
            left,
            next,
            area,
            drawn: None,
            blocks: None,
            done,
            here,
            count,
            count_text,
        }
    }

    /// Shows `strip` `width` wide; how high it is.
    fn show(&mut self, strip: &Strip, width: f32) -> Vector2 {
        self.panel.set_custom_minimum_size(Vector2::new(width, 0.0));
        self.step.set_text(&strip.step);
        let colour = |held: Option<bool>| match held {
            Some(true) => rgb(HELD),
            Some(false) => rgb(NOT_HELD),
            None => rgb(TEXT),
        };
        self.target.set_text(&strip.target);
        self.target
            .add_theme_color_override("font_color", colour(strip.held));
        match &strip.cadence {
            Some((words, held)) => {
                self.cadence.set_text(words);
                self.cadence
                    .add_theme_color_override("font_color", colour(Some(*held)));
                self.cadence.set_visible(true);
            }
            None => self.cadence.set_visible(false),
        }
        match &strip.erg {
            Some((words, held)) => {
                self.erg.set_text(words);
                self.erg
                    .add_theme_color_override("font_color", colour(*held));
                self.erg.set_visible(true);
            }
            None => self.erg.set_visible(false),
        }
        self.left.set_text(&strip.left);
        let under = strip.note.as_ref().or(strip.next.as_ref());
        self.next.set_text(under.map_or("", String::as_str));
        self.next.add_theme_color_override(
            "font_color",
            rgb(if strip.note.is_some() { ACCENT } else { SOFT }),
        );
        let inner = (width - 40.0).max(100.0);
        let key = (strip.blocks.clone(), inner as i32);
        if self.drawn.as_ref() != Some(&key) {
            if let Some(mut old) = self.blocks.take() {
                old.queue_free();
            }
            let holder = blocks_drawn(&strip.blocks, inner, STRIP_HEIGHT);
            self.area.add_child(&holder);
            self.area.move_child(&holder, 0);
            self.blocks = Some(holder);
            self.drawn = Some(key);
        }
        let x = inner * strip.here.clamp(0.0, 1.0);
        self.done.set_position(Vector2::ZERO);
        self.done.set_size(Vector2::new(x, STRIP_HEIGHT));
        self.here.set_position(Vector2::new(x - 1.5, 0.0));
        self.here.set_size(Vector2::new(3.0, STRIP_HEIGHT));
        let wanted = self.panel.get_combined_minimum_size();
        self.panel.set_size(wanted);
        wanted
    }
}

/// A panel of ink, round: what the count is written on.
fn panel_round() -> Gd<PanelContainer> {
    let mut look = style(rgba(INK, 200), 60, 14.0);
    look.set_content_margin(Side::LEFT, 40.0);
    look.set_content_margin(Side::RIGHT, 40.0);
    let mut panel = PanelContainer::new_alloc();
    panel.add_theme_stylebox_override("panel", &look);
    panel.set_mouse_filter(MouseFilter::IGNORE);
    panel
}

/// A session's steps as blocks `width` wide and `height` high, each in
/// the colour of its zone (a free step grey), all under one control.
pub fn blocks_drawn(blocks: &[Block], width: f32, height: f32) -> Gd<Control> {
    let mut holder = Control::new_alloc();
    holder.set_mouse_filter(MouseFilter::IGNORE);
    for block in blocks {
        let (x0, x1) = (width * block.from, width * block.to);
        let top = |h: f32| height - 2.0 - h.clamp(0.0, 1.0) * (height - 4.0);
        let mut shape = PackedVector2Array::new();
        shape.push(Vector2::new(x0, height));
        shape.push(Vector2::new(x0, top(block.start)));
        shape.push(Vector2::new(x1, top(block.end)));
        shape.push(Vector2::new(x1, height));
        let mut fill = Polygon2D::new_alloc();
        fill.set_polygon(&shape);
        let colour = match block.zone {
            Some(zone) => POWER_ZONES[usize::from(zone.clamp(1, 7) - 1)],
            None => 0x6b6f8a,
        };
        fill.set_color(rgba(colour, 230));
        holder.add_child(&fill);
        // A thin gap between blocks.
        let mut gap = ColorRect::new_alloc();
        gap.set_color(rgba(INK, 255));
        gap.set_position(Vector2::new(x1 - 0.5, 0.0));
        gap.set_size(Vector2::new(1.0, height));
        gap.set_mouse_filter(MouseFilter::IGNORE);
        holder.add_child(&gap);
    }
    holder
}

impl HudView {
    pub fn new() -> Self {
        let mut layer = CanvasLayer::new_alloc();
        let mut root = Control::new_alloc();
        root.set_anchors_preset(LayoutPreset::FULL_RECT);
        root.set_mouse_filter(MouseFilter::IGNORE);
        root.set_theme(&theme());
        layer.add_child(&root);
        let mut dark = ColorRect::new_alloc();
        dark.set_anchors_preset(LayoutPreset::FULL_RECT);
        dark.set_color(Color::from_rgba(0.0, 0.0, 0.0, 0.0));
        dark.set_mouse_filter(MouseFilter::IGNORE);
        root.add_child(&dark);

        // The band: the legs and the heart, the power, the speed and the
        // slope; under them the rest.
        let mut band = panel(215);
        let mut column = VBoxContainer::new_alloc();
        column.add_theme_constant_override("separation", 6);
        column.set_mouse_filter(MouseFilter::IGNORE);
        let mut top = HBoxContainer::new_alloc();
        top.add_theme_constant_override("separation", 26);
        top.set_mouse_filter(MouseFilter::IGNORE);
        let west = Figures::new(34, 26);
        let east = Figures::new(34, 26);
        let mut middle = VBoxContainer::new_alloc();
        middle.add_theme_constant_override("separation", -6);
        middle.set_mouse_filter(MouseFilter::IGNORE);
        let mut power_row = HBoxContainer::new_alloc();
        power_row.add_theme_constant_override("separation", 6);
        power_row.set_alignment(godot::classes::box_container::AlignmentMode::CENTER);
        power_row.set_mouse_filter(MouseFilter::IGNORE);
        let mut power = label(58, rgb(TEXT), true);
        power.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
        let mut watts = label(22, rgb(ACCENT), true);
        watts.set_text("W");
        watts.set_vertical_alignment(godot::global::VerticalAlignment::BOTTOM);
        power_row.add_child(&power);
        power_row.add_child(&watts);
        let mut per_kg = label(17, rgb(SOFT), true);
        per_kg.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
        middle.add_child(&power_row);
        middle.add_child(&per_kg);
        middle.set_custom_minimum_size(Vector2::new(170.0, 0.0));
        top.add_child(&west.row);
        top.add_child(&divider());
        top.add_child(&middle);
        top.add_child(&divider());
        top.add_child(&east.row);
        column.add_child(&top);
        let mut rule = ColorRect::new_alloc();
        rule.set_color(rgba(SOFT, 60));
        rule.set_custom_minimum_size(Vector2::new(0.0, 1.0));
        column.add_child(&rule);
        let mut line = Figures::new(22, 34);
        line.row
            .set_alignment(godot::classes::box_container::AlignmentMode::CENTER);
        column.add_child(&line.row);
        band.add_child(&column);
        root.add_child(&band);
        line.show(&[]);

        let mut brake = panel(215);
        let brake_text = label(22, rgb(ACCENT), true);
        brake.add_child(&brake_text);
        brake.set_visible(false);
        root.add_child(&brake);

        let mut warm_up = panel(215);
        let warm_up_text = label(18, rgb(TEXT), true);
        warm_up.add_child(&warm_up_text);
        warm_up.set_visible(false);
        root.add_child(&warm_up);

        let others = OthersView::new();
        root.add_child(&others.panel);

        let mut asleep = panel(215);
        let asleep_text = label(15, rgb(0xf4a261), false);
        asleep.add_child(&asleep_text);
        asleep.set_visible(false);
        root.add_child(&asleep);

        // The road sign: pale, a red border, rounded.
        let mut sign = StyleBoxFlat::new_gd();
        sign.set_bg_color(rgb(0xf7f2e6));
        sign.set_border_width_all(3);
        sign.set_border_color(rgb(0xc0392b));
        sign.set_corner_radius_all(8);
        sign.set_content_margin(Side::LEFT, 26.0);
        sign.set_content_margin(Side::RIGHT, 26.0);
        sign.set_content_margin(Side::TOP, 8.0);
        sign.set_content_margin(Side::BOTTOM, 8.0);
        let mut place = PanelContainer::new_alloc();
        place.add_theme_stylebox_override("panel", &sign);
        place.set_mouse_filter(MouseFilter::IGNORE);
        let place_text = label(28, rgb(INK), true);
        place.add_child(&place_text);
        place.set_visible(false);
        root.add_child(&place);

        // The profile, across the bottom.
        let mut profile = panel(190);
        let mut column = VBoxContainer::new_alloc();
        column.add_theme_constant_override("separation", 4);
        column.set_mouse_filter(MouseFilter::IGNORE);
        let mut captions = HBoxContainer::new_alloc();
        captions.set_mouse_filter(MouseFilter::IGNORE);
        let profile_caption = label(14, rgb(TEXT), false);
        let mut gap = Control::new_alloc();
        gap.set_h_size_flags(godot::classes::control::SizeFlags::EXPAND_FILL);
        gap.set_mouse_filter(MouseFilter::IGNORE);
        let profile_source = label(11, rgb(0x9a958a), false);
        captions.add_child(&profile_caption);
        captions.add_child(&gap);
        captions.add_child(&profile_source);
        let mut profile_area = Control::new_alloc();
        profile_area.set_custom_minimum_size(Vector2::new(0.0, PROFILE_HEIGHT));
        profile_area.set_mouse_filter(MouseFilter::IGNORE);
        // A click on the profile, or a drag along it, while a route is
        // looked over: there.
        let seek: Rc<Cell<Option<f32>>> = Rc::default();
        {
            let (seek, area) = (seek.clone(), profile_area.clone());
            profile_area
                .signals()
                .gui_input()
                .connect(move |event: Gd<InputEvent>| {
                    let held = if let Ok(click) = event.clone().try_cast::<InputEventMouseButton>()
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
                        let width = area.get_size().x.max(1.0);
                        seek.set(Some((mouse.get_position().x / width).clamp(0.0, 1.0)));
                    }
                });
        }
        let profile_here = Mark::new(rgb(ACCENT), 11.0);
        profile_here.add_to(&mut profile_area);
        column.add_child(&captions);
        column.add_child(&profile_area);
        profile.add_child(&column);
        profile.set_visible(false);
        root.add_child(&profile);

        // The map, in the top right corner.
        let mut map = panel(190);
        let mut map_area = Control::new_alloc();
        map_area.set_custom_minimum_size(Vector2::new(MAP_SIDE, MAP_SIDE));
        map_area.set_mouse_filter(MouseFilter::IGNORE);
        // The rider: a white ring round a coral dot.
        let map_here = [
            dot(Vector2::ZERO, 10.0, Color::WHITE),
            dot(Vector2::ZERO, 7.5, rgb(ACCENT)),
        ];
        for d in &map_here {
            map_area.add_child(d);
        }
        map.add_child(&map_area);
        map.set_visible(false);
        root.add_child(&map);

        let mut bottom = panel(190);
        let mut bottom_text = label(14, rgb(0xe6dfd2), false);
        bottom_text.set_autowrap_mode(AutowrapMode::OFF);
        bottom.add_child(&bottom_text);
        root.add_child(&bottom);
        let session = SessionView::new(&mut root);
        Self {
            layer,
            dark,
            band,
            west,
            east,
            line,
            power,
            per_kg,
            brake,
            brake_text,
            warm_up,
            warm_up_text,
            others,
            asleep,
            asleep_text,
            place,
            place_text,
            profile,
            profile_area,
            profile_here,
            profile_others: Vec::new(),
            profile_caption,
            profile_source,
            profile_drawn: None,
            profile_lines: Vec::new(),
            map,
            map_area,
            map_drawn: None,
            map_here,
            map_others: Vec::new(),
            seek,
            bottom,
            bottom_text,
            session,
        }
    }

    /// Shows what `hud` says, laid out in a picture `size` big.
    pub fn show(&mut self, hud: &Hud, size: Vector2) {
        self.dark
            .set_color(Color::from_rgba(0.0, 0.0, 0.0, hud.dark));
        let band = &hud.band;
        self.west.show(&band.west);
        self.east.show(&band.east);
        self.line.show(&band.line);
        self.power.set_text(&band.power.value);
        self.power
            .add_theme_color_override("font_color", rgb(zone_colour(band.power.zone)));
        self.per_kg.set_text(&band.per_kg);
        let fit = |panel: &mut Gd<PanelContainer>| {
            let wanted = panel.get_combined_minimum_size();
            panel.set_size(wanted);
            wanted
        };
        let centred = |panel: &mut Gd<PanelContainer>, y: f32| {
            let wanted = fit(panel);
            panel.set_position(Vector2::new((size.x - wanted.x) / 2.0, y));
            wanted
        };
        let band_size = centred(&mut self.band, 18.0);
        let under_band = 18.0 + band_size.y + 12.0;

        let mut under = under_band;
        // A warm-up's laps, or where a route is looked over from.
        let line = hud
            .warm_up
            .as_ref()
            .or(hud.inspect.as_ref())
            .or(hud.test.as_ref());
        self.warm_up.set_visible(line.is_some());
        if let Some(text) = line {
            self.warm_up_text.set_text(text);
            under += centred(&mut self.warm_up, under).y + 10.0;
        }
        // The profile takes clicks only while a route is looked over.
        self.profile_area
            .set_mouse_filter(if hud.inspect.is_some() {
                MouseFilter::STOP
            } else {
                MouseFilter::IGNORE
            });
        self.brake.set_visible(hud.brake.is_some());
        if let Some(text) = &hud.brake {
            self.brake_text.set_text(text);
            under += centred(&mut self.brake, under).y + 10.0;
        }
        self.place.set_visible(hud.place.is_some());
        if let Some(name) = &hud.place {
            self.place_text.set_text(name);
            centred(&mut self.place, under + 8.0);
        }

        // The map in the top right corner, beside the band where there is
        // room, else under it; who the others are under it.
        let mut right = under_band;
        self.map.set_visible(hud.map.is_some());
        if let Some(map) = &hud.map {
            self.draw_map(map);
            let wanted = fit(&mut self.map);
            let beside = (size.x + band_size.x) / 2.0 + 16.0 <= size.x - wanted.x - MARGIN;
            let y = if beside { 18.0 } else { under_band };
            self.map
                .set_position(Vector2::new(size.x - wanted.x - MARGIN, y));
            right = right.max(y + wanted.y + 10.0);
        }

        // From the bottom up: the profile, where the power comes from or
        // the keys, the controllers.
        let mut floor = size.y - MARGIN;
        self.profile.set_visible(hud.profile.is_some());
        if let Some(profile) = &hud.profile {
            let width = (size.x - 2.0 * MARGIN).max(200.0);
            self.profile
                .set_custom_minimum_size(Vector2::new(width, 0.0));
            self.draw_profile(profile, width - 40.0);
            let wanted = fit(&mut self.profile);
            floor -= wanted.y;
            self.profile.set_position(Vector2::new(MARGIN, floor));
            floor -= 10.0;
        }
        // A session's strip above it, its count in the middle.
        self.session.panel.set_visible(hud.session.is_some());
        let count = hud.session.as_ref().and_then(|strip| strip.count);
        self.session.count.set_visible(count.is_some());
        if let Some(strip) = &hud.session {
            let width = (size.x - 2.0 * MARGIN).max(200.0);
            let wanted = self.session.show(strip, width);
            floor -= wanted.y;
            self.session.panel.set_position(Vector2::new(MARGIN, floor));
            floor -= 10.0;
            if let Some(n) = count {
                self.session.count_text.set_text(&n.to_string());
                let wanted = fit(&mut self.session.count);
                self.session.count.set_position(Vector2::new(
                    (size.x - wanted.x) / 2.0,
                    size.y * 0.36 - wanted.y / 2.0,
                ));
            }
        }
        // Who the others are, under the map: as many rows as there is
        // room for above the profile, the nearest to the rider.
        let mut room = usize::MAX;
        while let Some(shown) = self.others.show(&hud.others, room) {
            let wanted = fit(&mut self.others.panel);
            if right + wanted.y <= floor || shown == 0 {
                self.others
                    .panel
                    .set_position(Vector2::new(size.x - wanted.x - MARGIN, right));
                break;
            }
            room = shown - 1;
        }
        self.bottom.set_visible(hud.bottom.is_some());
        if let Some(text) = &hud.bottom {
            self.bottom_text.set_text(text);
            let wanted = fit(&mut self.bottom);
            floor -= wanted.y;
            self.bottom
                .set_position(Vector2::new((size.x - wanted.x) / 2.0, floor));
        }
        // What to do about the devices, one above the other.
        let hints: Vec<&str> = [&hud.controllers_asleep, &hud.heart_silent]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        self.asleep.set_visible(!hints.is_empty());
        if !hints.is_empty() {
            self.asleep_text.set_text(&hints.join("\n"));
            let wanted = fit(&mut self.asleep);
            self.asleep.set_position(Vector2::new(
                (size.x - wanted.x) / 2.0,
                floor - 10.0 - wanted.y,
            ));
        }
    }

    /// Where a click on the profile asked to go, since the last time.
    pub fn take_seek(&mut self) -> Option<f32> {
        self.seek.take()
    }

    /// The map: its lines drawn again for another route, the riders on
    /// it every frame, the rider over the others.
    fn draw_map(&mut self, map: &Map) {
        let size = Vector2::new(MAP_SIDE, MAP_SIDE);
        if self.map_drawn.as_ref().map(|(drawn, _)| drawn) != Some(&map.plan) {
            if let Some((_, mut lines)) = self.map_drawn.take() {
                lines.queue_free();
            }
            let lines = plan(&map.plan, size, MAP_LINE, false);
            self.map_area.add_child(&lines);
            self.map_area.move_child(&lines, 0);
            self.map_drawn = Some((map.plan.clone(), lines));
        }
        let at = place(size, MAP_LINE + 6.0);
        while self.map_others.len() < map.others.len() {
            let other = dot(Vector2::ZERO, 6.5, rgb(OTHERS));
            self.map_area.add_child(&other);
            self.map_others.push(other);
            let last = self.map_area.get_child_count() - 1;
            for here in &self.map_here {
                self.map_area.move_child(here, last);
            }
        }
        for (k, other) in self.map_others.iter_mut().enumerate() {
            match map.others.get(k) {
                Some(p) => {
                    other.set_position(at(*p));
                    other.set_visible(true);
                }
                None => other.set_visible(false),
            }
        }
        for here in &mut self.map_here {
            here.set_position(at(map.here));
        }
    }

    /// The profile `width` wide: its lines drawn again for another route
    /// or another width, the rider's mark every frame.
    fn draw_profile(&mut self, profile: &Profile, width: f32) {
        let at = |(x, y): (f32, f32)| {
            Vector2::new(width * x, PROFILE_HEIGHT - 3.0 - y * (PROFILE_HEIGHT - 8.0))
        };
        let key = (profile.pieces.clone(), width as i32);
        if self.profile_drawn.as_ref() != Some(&key) {
            for mut line in self.profile_lines.drain(..) {
                line.queue_free();
            }
            // The ground under the line, then the line: pale where the
            // road is paved, the colour of sand where it is not.
            let mut ground = PackedVector2Array::new();
            ground.push(Vector2::new(0.0, PROFILE_HEIGHT));
            for (points, _) in &profile.pieces {
                for p in points {
                    ground.push(at(*p));
                }
            }
            ground.push(Vector2::new(width, PROFILE_HEIGHT));
            // All of it under one control, freed at once.
            let mut holder = Control::new_alloc();
            holder.set_mouse_filter(MouseFilter::IGNORE);
            let mut fill = Polygon2D::new_alloc();
            fill.set_polygon(&ground);
            fill.set_color(Color::from_rgba8(0x55, 0x58, 0x7a, 150));
            fill.set_antialiased(true);
            holder.add_child(&fill);
            self.profile_area.add_child(&holder);
            self.profile_lines.push(holder.clone());
            for (points, paved) in &profile.pieces {
                let mut line = Line2D::new_alloc();
                line.set_width(2.0);
                line.set_antialiased(true);
                line.set_default_color(if *paved { rgb(0xf4efe6) } else { rgb(0xe9b85c) });
                let mut drawn = PackedVector2Array::new();
                for p in points {
                    drawn.push(at(*p));
                }
                line.set_points(&drawn);
                holder.add_child(&line);
            }
            // The marks on top, the rider's over the others'.
            for mark in &self.profile_others {
                mark.raise(&mut self.profile_area);
            }
            self.profile_here.raise(&mut self.profile_area);
            self.profile_drawn = Some(key);
        }
        // The others: white.
        while self.profile_others.len() < profile.others.len() {
            let mark = Mark::new(Color::WHITE, 9.0);
            mark.add_to(&mut self.profile_area);
            self.profile_others.push(mark);
            self.profile_here.raise(&mut self.profile_area);
        }
        for (k, mark) in self.profile_others.iter_mut().enumerate() {
            match profile.others.get(k) {
                Some(p) => {
                    mark.put(at(*p));
                    mark.set_visible(true);
                }
                None => mark.set_visible(false),
            }
        }
        self.profile_here.put(at(profile.here));
        self.profile_caption.set_text(&profile.caption);
        self.profile_source.set_visible(profile.source.is_some());
        if let Some(source) = &profile.source {
            self.profile_source.set_text(source);
        }
    }
}
