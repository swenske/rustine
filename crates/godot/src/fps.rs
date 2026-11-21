//! The frames drawn a second, when the video settings say so
//! (`config::Video::fps`), and under them the graphics card that draws
//! them: over everything (the menus, the HUD, the photo mode's panel),
//! in the top left corner during a ride, which the HUD leaves free, and
//! in the bottom left one in the menus, under whose bar the top is. A
//! picture of the photo mode, rendered apart, never has them.

use godot::builtin::{Side, Vector2};
use godot::classes::control::MouseFilter;
use godot::classes::{CanvasLayer, Engine, Label, PanelContainer, VBoxContainer};
use godot::obj::{Gd, NewAlloc, Singleton};
use rustine_game::tr;

use crate::menus::ui::{INK, SOFT, STRONG, TEXT, rgb, rgba, style, theme};

/// Above the menus and the HUD (1) and the photo mode's panel (3).
const LAYER: i32 = 4;
/// How far from the edges: the HUD's, and in the menus as high as the
/// devices' corner.
const MARGIN: f32 = 24.0;
const MENUS_BOTTOM: f32 = 40.0;
/// How often the count is written again, seconds.
const EVERY_S: f32 = 0.5;

pub struct FpsView {
    pub layer: Gd<CanvasLayer>,
    panel: Gd<PanelContainer>,
    count: Gd<Label>,
    /// Seconds since the count was written.
    since: f32,
}

fn label(size: i32, hex: u32, strong: bool) -> Gd<Label> {
    let mut label = Label::new_alloc();
    label.add_theme_font_size_override("font_size", size);
    label.add_theme_color_override("font_color", rgb(hex));
    if strong {
        label.set_theme_type_variation(STRONG);
    }
    label.set_mouse_filter(MouseFilter::IGNORE);
    label
}

impl FpsView {
    /// `gpu`: the graphics card, as its driver names it.
    pub fn new(gpu: &str) -> Self {
        let mut layer = CanvasLayer::new_alloc();
        layer.set_layer(LAYER);
        layer.set_visible(false);
        let mut look = style(rgba(INK, 190), 10, 6.0);
        look.set_content_margin(Side::LEFT, 12.0);
        look.set_content_margin(Side::RIGHT, 12.0);
        let mut panel = PanelContainer::new_alloc();
        panel.add_theme_stylebox_override("panel", &look);
        panel.set_mouse_filter(MouseFilter::IGNORE);
        panel.set_theme(&theme());
        let mut column = VBoxContainer::new_alloc();
        column.add_theme_constant_override("separation", 0);
        column.set_mouse_filter(MouseFilter::IGNORE);
        let count = label(22, TEXT, true);
        column.add_child(&count);
        if !gpu.is_empty() {
            let mut card = label(13, SOFT, false);
            card.set_text(gpu);
            column.add_child(&card);
        }
        panel.add_child(&column);
        layer.add_child(&panel);
        Self {
            layer,
            panel,
            count,
            since: EVERY_S,
        }
    }

    /// Shown or not, in the corner of a ride or of the menus, in a window
    /// of `size`; `dt` the frame's seconds.
    pub fn show(&mut self, shown: bool, riding: bool, size: Vector2, dt: f32) {
        if self.layer.is_visible() != shown {
            self.layer.set_visible(shown);
        }
        if !shown {
            // Written at once when shown again.
            self.since = EVERY_S;
            return;
        }
        self.since += dt;
        if self.since >= EVERY_S {
            self.since = 0.0;
            let fps = Engine::singleton().get_frames_per_second().round() as u32;
            self.count.set_text(&tr!("hud.fps", fps = fps));
        }
        let height = self.panel.get_combined_minimum_size().y;
        let y = if riding {
            MARGIN
        } else {
            size.y - MENUS_BOTTOM - height
        };
        let at = Vector2::new(MARGIN, y.max(0.0));
        if self.panel.get_position() != at {
            self.panel.set_position(at);
        }
    }
}
