//! A ride ended with the mouse: "Terminer", shown while the mouse's
//! pointer is (it hides after a few seconds still, and so does the
//! button), in the first corner of the screen the HUD leaves free. A
//! click asks whether the ride is to end, as Escape or the Ride's B do.

use std::cell::Cell;
use std::rc::Rc;

use godot::builtin::{Side, Vector2};
use godot::classes::control::{CursorShape, FocusMode, MouseFilter};
use godot::classes::{Button, Control, StyleBoxFlat};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::hud_layout::{Frame, MARGIN_X, MARGIN_Y};
use rustine_game::i18n::t;

use crate::hud_kit::PANEL_ALPHA;
use crate::menus::ui::{INK, TEXT, rgb, rgba};

/// How far from what stands in a corner the button keeps, in the HUD's
/// units.
const CLEAR: f32 = 12.0;

pub struct EndView {
    button: Gd<Button>,
    clicked: Rc<Cell<bool>>,
}

impl EndView {
    /// The button, under `parent`, hidden at first.
    pub fn new(parent: &mut Gd<Control>) -> Self {
        let clicked: Rc<Cell<bool>> = Rc::default();
        let mut button = Button::new_alloc();
        button.set_text(&format!("✕  {}", t("hud.end")));
        button.set_focus_mode(FocusMode::NONE);
        button.set_mouse_filter(MouseFilter::STOP);
        button.set_default_cursor_shape(CursorShape::POINTING_HAND);
        button.add_theme_font_size_override("font_size", 20);
        button.add_theme_color_override("font_color", rgb(TEXT));
        button.add_theme_color_override("font_hover_color", rgb(TEXT));
        button.add_theme_color_override("font_pressed_color", rgb(TEXT));
        for (state, alpha) in [("normal", PANEL_ALPHA), ("hover", 250), ("pressed", 250)] {
            let mut look = StyleBoxFlat::new_gd();
            look.set_bg_color(rgba(INK, alpha));
            look.set_corner_radius_all(999);
            look.set_content_margin(Side::LEFT, 20.0);
            look.set_content_margin(Side::RIGHT, 20.0);
            look.set_content_margin(Side::TOP, 8.0);
            look.set_content_margin(Side::BOTTOM, 8.0);
            button.add_theme_stylebox_override(state, &look);
        }
        let held = clicked.clone();
        button.signals().pressed().connect(move || held.set(true));
        button.set_visible(false);
        parent.add_child(&button);
        Self { button, clicked }
    }

    /// Shows it (`shown`: the mouse's pointer is) on a screen `units` big
    /// in the HUD's units, each unit `scale` pixels, in the first corner
    /// clear of the elements' `frames`: top right, top left, bottom right,
    /// bottom left; its frame, when shown.
    pub fn show(
        &mut self,
        shown: bool,
        units: Vector2,
        scale: f32,
        frames: &[Frame],
    ) -> Option<Frame> {
        self.button.set_visible(shown);
        if !shown {
            return None;
        }
        let size = self.button.get_combined_minimum_size();
        self.button.set_size(size);
        let (w, h) = (size.x + CLEAR, size.y + CLEAR);
        let at = |x: f32, y: f32| Frame {
            x,
            y,
            w: size.x,
            h: size.y,
            scale: 1.0,
            inner: (size.x, size.y),
        };
        let (right, bottom) = (units.x - MARGIN_X - size.x, units.y - MARGIN_Y - size.y);
        let corners = [
            at(right, MARGIN_Y),
            at(MARGIN_X, MARGIN_Y),
            at(right, bottom),
            at(MARGIN_X, bottom),
        ];
        let clear = |frame: &Frame| {
            !frames.iter().any(|f| {
                f.x < frame.x + w
                    && frame.x - CLEAR < f.x + f.w
                    && f.y < frame.y + h
                    && frame.y - CLEAR < f.y + f.h
            })
        };
        // Where none is free, under what stands at the top right.
        let frame = corners.into_iter().find(clear).unwrap_or_else(|| {
            let under = frames
                .iter()
                .filter(|f| f.x + f.w > right && f.y < units.y / 2.0)
                .map(|f| f.y + f.h + CLEAR)
                .fold(MARGIN_Y, f32::max);
            at(right, under)
        });
        self.button
            .set_position(Vector2::new(frame.x, frame.y) * scale);
        self.button.set_scale(Vector2::splat(scale));
        Some(frame)
    }

    /// Whether it was clicked, since the last time.
    pub fn take_click(&mut self) -> bool {
        self.clicked.take()
    }
}
