//! The devices of the bike, in a corner of the menus: how many of the
//! kinds the rider rides with are found (the trainer, and as the
//! settings say the controllers and a heart rate monitor), and which.
//! Changed in place every frame, never a reason to build a page again.

use godot::builtin::{Rect2, Side, Vector2};
use godot::classes::control::MouseFilter;
use godot::classes::{Label, PanelContainer, VBoxContainer};
use godot::obj::{Gd, NewAlloc};
use rustine_game::devices::{Devices, Uses};
use rustine_game::i18n::t;

use super::ui::{ACCENT, FOUND, INK, SOFT, TEXT, column, rgb, rgba, row, strong, style, word};

/// What the corner was last told to show: how many kinds are found,
/// their names, the status, a silent heart rate monitor, what the rider
/// rides with.
type Shown = (usize, [Option<String>; 3], String, bool, Uses);

pub struct DevicesView {
    pub root: Gd<PanelContainer>,
    count: Gd<Label>,
    ring: Gd<PanelContainer>,
    lines: [Gd<Label>; 3],
    status: Gd<Label>,
    shown: Option<Shown>,
}

impl DevicesView {
    pub fn new() -> Self {
        let mut root = PanelContainer::new_alloc();
        let mut look = style(rgba(INK, 235), 16, 14.0);
        look.set_content_margin(Side::LEFT, 18.0);
        look.set_content_margin(Side::RIGHT, 18.0);
        root.add_theme_stylebox_override("panel", &look);
        root.set_mouse_filter(MouseFilter::IGNORE);
        let mut inside = row();
        inside.add_theme_constant_override("separation", 16);
        let mut ring = PanelContainer::new_alloc();
        let mut count = strong("0/3", 18, TEXT);
        count.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
        count.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        count.set_custom_minimum_size(Vector2::new(46.0, 46.0));
        ring.add_child(&count);
        ring.set_v_size_flags(godot::classes::control::SizeFlags::SHRINK_CENTER);
        inside.add_child(&ring);
        let mut text: Gd<VBoxContainer> = column(1);
        text.add_child(&strong(&t("devices.title").to_uppercase(), 14, TEXT));
        let lines = [word("", 14, SOFT), word("", 14, SOFT), word("", 14, SOFT)];
        for line in &lines {
            text.add_child(line);
        }
        let status = word("", 12, SOFT);
        text.add_child(&status);
        inside.add_child(&text);
        root.add_child(&inside);
        Self {
            root,
            count,
            ring,
            lines,
            status,
            shown: None,
        }
    }

    /// Shows what the devices are, in the place a page keeps for them
    /// (`slot`), else in the bottom right corner of a picture `size` big.
    pub fn show(
        &mut self,
        devices: &Devices,
        uses: Uses,
        size: Vector2,
        slot: Option<Rect2>,
        visible: bool,
    ) {
        self.root.set_visible(visible);
        if !visible {
            return;
        }
        let names = [
            devices.trainer.clone(),
            (!devices.controllers.is_empty()).then(|| devices.controllers.join(", ")),
            devices.heart_strap.clone(),
        ];
        // A heart rate monitor that gives none: said on its line, and what
        // to do in place of the status.
        let silent = devices.heart_silent && devices.heart_strap.is_some();
        let status = if devices.heart_silent {
            t("devices.heart_silent_hint").to_string()
        } else {
            devices.status.clone()
        };
        let now = (devices.found(), names, status, silent, uses);
        if self.shown.as_ref() != Some(&now) {
            let (found, names, status, silent, uses) = &now;
            // A kind the rider does not ride with has its line only when
            // one is there all the same.
            let wanted = [
                true,
                uses.controllers || names[1].is_some(),
                uses.heart || names[2].is_some() || devices.heart_silent,
            ];
            let of = wanted.iter().filter(|wanted| **wanted).count();
            self.count.set_text(&format!("{found}/{of}"));
            let all_there = *found == of && !devices.heart_silent;
            let mut look = style(rgba(INK, 0), 23, 0.0);
            look.set_border_width_all(3);
            look.set_border_color(rgb(if all_there { FOUND } else { ACCENT }));
            self.ring.add_theme_stylebox_override("panel", &look);
            for (line, wanted) in self.lines.iter_mut().zip(wanted) {
                line.set_visible(wanted);
            }
            let kinds = [
                t("devices.trainer"),
                t("devices.controllers"),
                t("devices.heart"),
            ];
            for (k, ((line, kind), name)) in self.lines.iter_mut().zip(kinds).zip(names).enumerate()
            {
                match name {
                    Some(name) if k == 2 && *silent => {
                        line.set_text(&format!(
                            "● {kind} · {name} · {}",
                            t("devices.heart_silent")
                        ));
                        line.add_theme_color_override("font_color", rgb(ACCENT));
                    }
                    Some(name) => {
                        line.set_text(&format!("● {kind} · {name}"));
                        line.add_theme_color_override("font_color", rgb(FOUND));
                    }
                    None => {
                        line.set_text(&format!("{kind} · {}", t("devices.not_found")));
                        line.add_theme_color_override("font_color", rgb(SOFT));
                    }
                }
            }
            self.status.set_text(status);
            self.shown = Some(now);
        }
        let wanted = self.root.get_combined_minimum_size();
        match slot {
            Some(slot) => {
                self.root
                    .set_size(Vector2::new(slot.size.x.max(wanted.x), wanted.y));
                self.root.set_position(slot.position);
            }
            None => {
                self.root.set_size(wanted);
                self.root.set_position(Vector2::new(
                    size.x - wanted.x - 24.0,
                    size.y - wanted.y - 40.0,
                ));
            }
        }
    }
}
