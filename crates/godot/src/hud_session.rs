//! A session's strip on the HUD (`rustine_game::session::Strip`): its
//! steps in the colours of their zones, where the rider is, what is asked
//! now and next, how much is left, whether the trainer holds the power;
//! and the last seconds before a step changes, large in the middle. The
//! HUD places it over what stands at the bottom of the screen.

use godot::builtin::{Color, PackedVector2Array, Side, Vector2};
use godot::classes::control::MouseFilter;
use godot::classes::{
    ColorRect, Control, HBoxContainer, Label, PanelContainer, Polygon2D, VBoxContainer,
};
use godot::obj::{Gd, NewAlloc};
use rustine_game::session::{Block, Strip};

use crate::hud_kit::{label, panel};
use crate::menus::ui::{ACCENT, INK, POWER_ZONES, SOFT, TEXT, rgb, rgba, style};

/// A session's strip: its blocks' height; what is held, and what not.
const STRIP_HEIGHT: f32 = 46.0;
const HELD: u32 = 0x6cc58a;
const NOT_HELD: u32 = 0xf4a261;

/// A session's strip, and its count of the last seconds.
pub struct SessionView {
    pub panel: Gd<PanelContainer>,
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
    pub count: Gd<PanelContainer>,
    pub count_text: Gd<Label>,
}

impl SessionView {
    pub fn new(root: &mut Gd<Control>) -> Self {
        let mut panel = panel(205, (20.0, 12.0));
        let mut column = VBoxContainer::new_alloc();
        column.add_theme_constant_override("separation", 4);
        column.set_mouse_filter(MouseFilter::IGNORE);
        let mut top = HBoxContainer::new_alloc();
        top.add_theme_constant_override("separation", 22);
        top.set_mouse_filter(MouseFilter::IGNORE);
        let step = label(19, TEXT, true);
        let mut gap = Control::new_alloc();
        gap.set_h_size_flags(godot::classes::control::SizeFlags::EXPAND_FILL);
        gap.set_mouse_filter(MouseFilter::IGNORE);
        let mut target = label(30, TEXT, true);
        target.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        let mut cadence = label(19, TEXT, true);
        cadence.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        let mut erg = label(19, TEXT, true);
        erg.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        let mut left = label(30, TEXT, true);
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
        let next = label(15, SOFT, false);
        column.add_child(&top);
        column.add_child(&area);
        column.add_child(&next);
        panel.add_child(&column);
        panel.set_visible(false);
        root.add_child(&panel);
        // The last seconds, large in the middle.
        let mut count = panel_round();
        let mut count_text = label(84, TEXT, true);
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
    pub fn show(&mut self, strip: &Strip, width: f32) -> Vector2 {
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
