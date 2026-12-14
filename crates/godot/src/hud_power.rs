//! The power by touch (`rustine_game::TOUCH`), where no trainer gives it:
//! "−" and "+" either side of the line that says where the power comes
//! from, at the bottom; a tap is a step, as Down and Up are on a
//! keyboard.

use std::cell::Cell;
use std::rc::Rc;

use godot::builtin::{Rect2, Side, Vector2};
use godot::classes::control::{FocusMode, MouseFilter};
use godot::classes::{Button, Control, StyleBoxFlat};
use godot::obj::{Gd, NewAlloc, NewGd};

use crate::hud_kit::PANEL_ALPHA;
use crate::menus::ui::{INK, TEXT, rgb, rgba};

/// How far from the line the buttons keep, pixels.
const GAP: f32 = 14.0;

pub struct PowerView {
    less: Gd<Button>,
    more: Gd<Button>,
    /// Taps since the last time: more less less.
    taps: Rc<Cell<i32>>,
}

impl PowerView {
    /// The buttons, under `parent`, hidden at first.
    pub fn new(parent: &mut Gd<Control>) -> Self {
        let taps: Rc<Cell<i32>> = Rc::default();
        let mut make = |words: &str, by: i32| {
            let mut button = Button::new_alloc();
            button.set_text(words);
            button.set_focus_mode(FocusMode::NONE);
            button.set_mouse_filter(MouseFilter::STOP);
            button.add_theme_font_size_override("font_size", 30);
            for state in ["font_color", "font_hover_color", "font_pressed_color"] {
                button.add_theme_color_override(state, rgb(TEXT));
            }
            for (state, alpha) in [("normal", PANEL_ALPHA), ("hover", 250), ("pressed", 250)] {
                let mut look = StyleBoxFlat::new_gd();
                look.set_bg_color(rgba(INK, alpha));
                look.set_corner_radius_all(999);
                for side in [Side::LEFT, Side::RIGHT, Side::TOP, Side::BOTTOM] {
                    look.set_content_margin(side, 6.0);
                }
                button.add_theme_stylebox_override(state, &look);
            }
            let taps = taps.clone();
            button
                .signals()
                .pressed()
                .connect(move || taps.set(taps.get() + by));
            button.set_visible(false);
            parent.add_child(&button);
            button
        };
        let less = make("−", -1);
        let more = make("+", 1);
        Self { less, more, taps }
    }

    /// Shows them (`shown`) either side of the line at the bottom
    /// (`line`, in pixels), as high as it is and at least `least` wide.
    pub fn show(&mut self, shown: bool, line: Rect2, least: f32) {
        self.less.set_visible(shown);
        self.more.set_visible(shown);
        if !shown {
            return;
        }
        let side = line.size.y.max(least);
        let size = Vector2::splat(side);
        let y = line.position.y + (line.size.y - side) / 2.0;
        self.less.set_size(size);
        self.more.set_size(size);
        self.less
            .set_position(Vector2::new(line.position.x - GAP - side, y));
        self.more
            .set_position(Vector2::new(line.position.x + line.size.x + GAP, y));
    }

    /// The taps since the last time: "+" counts one, "−" less one.
    pub fn take_taps(&mut self) -> i32 {
        self.taps.take()
    }
}
