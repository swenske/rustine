//! The sign of the bike's devices (`rustine_game::devices::Standing`):
//! waves, and beside them a green badge with how many devices are
//! connected, or a yellow triangle while something the rider rides with
//! is missing. What is missing and what to do is said to the mouse that
//! stops on it.

use godot::builtin::{Color, PackedVector2Array, Vector2};
use godot::classes::control::MouseFilter;
use godot::classes::{Control, Label, Line2D, PanelContainer, Polygon2D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::devices::Standing;
use rustine_game::i18n::t;
use rustine_game::trn;

use crate::hud_kit::{ON_COLOUR, arc, area, dot, label, line, paint, panel, patch, quiet, row};
use crate::menus::ui::{FOUND, SOFT, TEXT, rgb};

/// The triangle of a warning.
const WARNING: u32 = 0xf2cc4b;

pub struct DevicesSign {
    pub root: Gd<Control>,
    panel: Gd<PanelContainer>,
    waves: Vec<Gd<Line2D>>,
    ok: Gd<PanelContainer>,
    count: Gd<Label>,
    warning: Gd<Control>,
    shown: Option<Standing>,
}

impl DevicesSign {
    pub fn new() -> Self {
        let mut panel = panel(180, (12.0, 6.0));
        // The mouse that stops on it is told what it says.
        panel.set_mouse_filter(MouseFilter::PASS);
        let mut inside = row(10);
        // Waves from a dot, as a device that is heard.
        let mut icon = area(36.0, 30.0);
        let foot = Vector2::new(18.0, 26.0);
        let mut waves = vec![dot(foot, 3.0, rgb(TEXT))];
        for radius in [9.0, 16.0, 23.0] {
            waves.push(line(
                &arc(
                    foot,
                    radius,
                    (-135.0f32).to_radians(),
                    (-45.0f32).to_radians(),
                ),
                3.0,
                rgb(TEXT),
            ));
        }
        for wave in &waves {
            icon.add_child(wave);
        }
        inside.add_child(&icon);
        // All there: how many, on green.
        let mut ok = patch(rgb(FOUND), 13, (8.0, 0.0));
        ok.set_custom_minimum_size(Vector2::new(26.0, 26.0));
        ok.set_v_size_flags(godot::classes::control::SizeFlags::SHRINK_CENTER);
        let mut count = label(17, ON_COLOUR, true);
        count.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
        count.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        ok.add_child(&count);
        inside.add_child(&ok);
        // Something missing: a yellow triangle.
        let mut warning = area(30.0, 28.0);
        warning.set_v_size_flags(godot::classes::control::SizeFlags::SHRINK_CENTER);
        let mut triangle = Polygon2D::new_alloc();
        let mut corners = PackedVector2Array::new();
        for corner in [(1.0, 26.0), (15.0, 1.0), (29.0, 26.0)] {
            corners.push(Vector2::new(corner.0, corner.1));
        }
        triangle.set_polygon(&corners);
        triangle.set_color(rgb(WARNING));
        triangle.set_antialiased(true);
        warning.add_child(&triangle);
        let mut mark = label(17, ON_COLOUR, true);
        mark.set_text("!");
        mark.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
        mark.set_position(Vector2::new(0.0, 5.0));
        mark.set_size(Vector2::new(30.0, 22.0));
        warning.add_child(&mark);
        warning.set_visible(false);
        inside.add_child(&warning);
        panel.add_child(&inside);
        let mut root = quiet(Control::new_alloc());
        root.add_child(&panel);
        Self {
            root,
            panel,
            waves,
            ok,
            count,
            warning,
            shown: None,
        }
    }

    /// Shows how the devices stand; nothing where the game looks for
    /// none. Whether there is anything to show.
    pub fn show(&mut self, standing: Option<&Standing>) -> bool {
        let Some(standing) = standing else {
            return false;
        };
        if self.shown.as_ref() == Some(standing) {
            return true;
        }
        let all_there = standing.missing.is_empty();
        self.ok.set_visible(all_there);
        self.warning.set_visible(!all_there);
        self.count.set_text(&standing.connected.to_string());
        let colour: Color = rgb(if all_there { TEXT } else { SOFT });
        for wave in &mut self.waves {
            paint(wave, colour);
        }
        self.panel.set_tooltip_text(&if all_there {
            trn!("devices.sign_ok", standing.connected)
        } else {
            format!("{}\n{}", t("devices.sign_missing"), standing.words())
        });
        self.shown = Some(standing.clone());
        true
    }
}
