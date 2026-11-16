//! What the rider sees while riding (`rustine_game::hud::Hud`), laid out
//! as the Bevy game lays it out: dark panels in the corners, the place
//! just entered as a road sign, the route's profile, the bottom line, and
//! the picture going dark at the end of a road.

use godot::builtin::{Color, PackedVector2Array, Side, Vector2};
use godot::classes::control::{LayoutPreset, MouseFilter};
use godot::classes::{
    CanvasLayer, ColorRect, Control, HBoxContainer, Label, Line2D, PanelContainer, StyleBoxFlat,
    VBoxContainer,
};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::hud::{Figure, Hud, Others, Profile};

/// What the panels are laid on, and how far from the edges.
const MARGIN: f32 = 24.0;
const PROFILE: Vector2 = Vector2::new(430.0, 54.0);

/// A profile's line, as [`Profile::pieces`] gives it.
type Pieces = Vec<(Vec<(f32, f32)>, bool)>;

fn rgb(hex: u32) -> Color {
    let [_, r, g, b] = hex.to_be_bytes();
    Color::from_rgba8(r, g, b, 255)
}

fn ink() -> Color {
    rgb(0x2b2d42)
}

fn accent() -> Color {
    rgb(0xe76f51)
}

/// A dark panel, as see-through as the Bevy game's (`alpha` of 255).
fn panel(alpha: u8) -> Gd<PanelContainer> {
    let mut style = StyleBoxFlat::new_gd();
    style.set_bg_color(Color::from_rgba8(0x2b, 0x2d, 0x42, alpha));
    style.set_corner_radius_all(14);
    style.set_content_margin_all(12.0);
    style.set_content_margin(Side::LEFT, 18.0);
    style.set_content_margin(Side::RIGHT, 18.0);
    let mut panel = PanelContainer::new_alloc();
    panel.add_theme_stylebox_override("panel", &style);
    panel.set_mouse_filter(MouseFilter::IGNORE);
    panel
}

fn label(size: i32, color: Color) -> Gd<Label> {
    let mut label = Label::new_alloc();
    label.add_theme_font_size_override("font_size", size);
    label.add_theme_color_override("font_color", color);
    label
}

/// A figure's three labels: its name above, its value and unit below.
struct Slot {
    root: Gd<VBoxContainer>,
    name: Gd<Label>,
    value: Gd<Label>,
    unit: Gd<Label>,
}

impl Slot {
    fn new() -> Self {
        let mut root = VBoxContainer::new_alloc();
        let name = label(13, rgb(0xb8b2a6));
        let mut row = HBoxContainer::new_alloc();
        // As far apart as the Bevy game's menus put things.
        row.add_theme_constant_override("separation", 10);
        let value = label(40, Color::WHITE);
        let unit = label(16, rgb(0xe6dfd2));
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
        self.unit.set_text(&figure.unit);
        self.root.set_visible(true);
    }
}

/// A panel of figures in a row.
struct Figures {
    panel: Gd<PanelContainer>,
    row: Gd<HBoxContainer>,
    slots: Vec<Slot>,
    /// The brakes, after the figures (on the left only).
    brake: Gd<Label>,
}

impl Figures {
    fn new(parent: &mut Gd<CanvasLayer>) -> Self {
        let mut panel = panel(200);
        let mut row = HBoxContainer::new_alloc();
        row.add_theme_constant_override("separation", 26);
        let mut brake = label(26, accent());
        brake.set_visible(false);
        row.add_child(&brake);
        panel.add_child(&row);
        parent.add_child(&panel);
        Self {
            panel,
            row,
            slots: Vec::new(),
            brake,
        }
    }

    fn show(&mut self, figures: &[Figure], brake: Option<&str>) {
        while self.slots.len() < figures.len() {
            let slot = Slot::new();
            self.row.add_child(&slot.root);
            // The brakes stay last.
            let last = self.row.get_child_count() - 1;
            self.row.move_child(&self.brake, last);
            self.slots.push(slot);
        }
        for (k, slot) in self.slots.iter_mut().enumerate() {
            match figures.get(k) {
                Some(figure) => slot.show(figure),
                None => slot.root.set_visible(false),
            }
        }
        match brake {
            Some(text) => {
                self.brake.set_text(text);
                self.brake.set_visible(true);
            }
            None => self.brake.set_visible(false),
        }
    }
}

pub struct HudView {
    pub layer: Gd<CanvasLayer>,
    dark: Gd<ColorRect>,
    left: Figures,
    right: Figures,
    others: Gd<PanelContainer>,
    others_text: Gd<Label>,
    asleep: Gd<PanelContainer>,
    asleep_text: Gd<Label>,
    place: Gd<PanelContainer>,
    place_text: Gd<Label>,
    profile: Gd<PanelContainer>,
    profile_area: Gd<Control>,
    profile_mark: Gd<Line2D>,
    profile_dot: Gd<Line2D>,
    profile_caption: Gd<Label>,
    profile_source: Gd<Label>,
    /// The profile's lines, drawn once for a route: what they were drawn
    /// from, and the lines themselves (the HUD outlives a ride, and the
    /// next route has a profile of its own).
    profile_drawn: Option<Pieces>,
    profile_lines: Vec<Gd<Line2D>>,
    bottom: Gd<PanelContainer>,
    bottom_text: Gd<Label>,
}

impl HudView {
    pub fn new() -> Self {
        let mut layer = CanvasLayer::new_alloc();
        let mut dark = ColorRect::new_alloc();
        dark.set_anchors_preset(LayoutPreset::FULL_RECT);
        dark.set_color(Color::from_rgba(0.0, 0.0, 0.0, 0.0));
        dark.set_mouse_filter(MouseFilter::IGNORE);
        layer.add_child(&dark);
        let left = Figures::new(&mut layer);
        let right = Figures::new(&mut layer);

        let mut others = panel(190);
        let others_text = label(16, rgb(0xe6dfd2));
        others.add_child(&others_text);
        others.set_visible(false);
        layer.add_child(&others);

        let mut asleep = panel(200);
        let asleep_text = label(15, rgb(0xf4a261));
        asleep.add_child(&asleep_text);
        asleep.set_visible(false);
        layer.add_child(&asleep);

        // The road sign: pale, a red border, rounded.
        let mut sign = StyleBoxFlat::new_gd();
        sign.set_bg_color(rgb(0xf7f2e6));
        sign.set_border_width_all(3);
        sign.set_border_color(rgb(0xc0392b));
        sign.set_corner_radius_all(8);
        sign.set_content_margin(Side::LEFT, 26.0);
        sign.set_content_margin(Side::RIGHT, 26.0);
        sign.set_content_margin(Side::TOP, 10.0);
        sign.set_content_margin(Side::BOTTOM, 10.0);
        let mut place = PanelContainer::new_alloc();
        place.add_theme_stylebox_override("panel", &sign);
        let place_text = label(28, ink());
        place.add_child(&place_text);
        place.set_visible(false);
        layer.add_child(&place);

        let mut profile = panel(170);
        let mut column = VBoxContainer::new_alloc();
        let mut profile_area = Control::new_alloc();
        profile_area.set_custom_minimum_size(PROFILE);
        let mut profile_mark = Line2D::new_alloc();
        profile_mark.set_width(2.0);
        profile_mark.set_default_color(accent());
        let mut profile_dot = Line2D::new_alloc();
        profile_dot.set_width(9.0);
        profile_dot.set_default_color(accent());
        profile_dot.set_begin_cap_mode(godot::classes::line_2d::LineCapMode::ROUND);
        profile_dot.set_end_cap_mode(godot::classes::line_2d::LineCapMode::ROUND);
        profile_area.add_child(&profile_mark);
        profile_area.add_child(&profile_dot);
        let profile_caption = label(13, rgb(0xb8b2a6));
        let profile_source = label(10, rgb(0x9a958a));
        column.add_child(&profile_area);
        column.add_child(&profile_caption);
        column.add_child(&profile_source);
        profile.add_child(&column);
        profile.set_visible(false);
        layer.add_child(&profile);

        let mut bottom = panel(190);
        let bottom_text = label(15, rgb(0xf4efe6));
        bottom.add_child(&bottom_text);
        layer.add_child(&bottom);
        Self {
            layer,
            dark,
            left,
            right,
            others,
            others_text,
            asleep,
            asleep_text,
            place,
            place_text,
            profile,
            profile_area,
            profile_mark,
            profile_dot,
            profile_caption,
            profile_source,
            profile_drawn: None,
            profile_lines: Vec::new(),
            bottom,
            bottom_text,
        }
    }

    /// Shows what `hud` says, laid out in a picture `size` big.
    pub fn show(&mut self, hud: &Hud, size: Vector2) {
        self.dark
            .set_color(Color::from_rgba(0.0, 0.0, 0.0, hud.dark));
        self.left.show(&hud.left, hud.brake.as_deref());
        self.right.show(&hud.right, None);
        let at_corner = |panel: &mut Gd<PanelContainer>, x: f32, y: f32| {
            let wanted = panel.get_combined_minimum_size();
            panel.set_size(wanted);
            let x = if x < 0.0 { size.x + x - wanted.x } else { x };
            let y = if y < 0.0 { size.y + y - wanted.y } else { y };
            panel.set_position(Vector2::new(x, y));
        };
        let centred = |panel: &mut Gd<PanelContainer>, y: f32| {
            let wanted = panel.get_combined_minimum_size();
            panel.set_size(wanted);
            let y = if y < 0.0 { size.y + y - wanted.y } else { y };
            panel.set_position(Vector2::new((size.x - wanted.x) / 2.0, y));
        };
        at_corner(&mut self.left.panel, MARGIN, MARGIN);
        at_corner(&mut self.right.panel, -MARGIN, MARGIN);

        let others = match &hud.others {
            Others::Nobody => None,
            Others::Word(word) => Some(word.clone()),
            Others::Riders { rows, more } => {
                let mut text = rustine_game::i18n::t("hud.riders").to_string();
                for [name, gap, speed] in rows {
                    text.push_str(&format!("\n{name}    {gap}    {speed}"));
                }
                if let Some(more) = more {
                    text.push_str(&format!("\n{more}"));
                }
                Some(text)
            }
        };
        self.others.set_visible(others.is_some());
        if let Some(text) = others {
            self.others_text.set_text(&text);
            at_corner(&mut self.others, -MARGIN, 130.0);
        }
        self.asleep.set_visible(hud.controllers_asleep.is_some());
        if let Some(text) = &hud.controllers_asleep {
            self.asleep_text.set_text(text);
            centred(&mut self.asleep, MARGIN);
        }
        self.place.set_visible(hud.place.is_some());
        if let Some(name) = &hud.place {
            self.place_text.set_text(name);
            centred(&mut self.place, 84.0);
        }
        self.profile.set_visible(hud.profile.is_some());
        if let Some(profile) = &hud.profile {
            self.draw_profile(profile);
            at_corner(&mut self.profile, MARGIN, -72.0);
        }
        self.bottom_text.set_text(&hud.bottom);
        centred(&mut self.bottom, -20.0);
    }

    fn draw_profile(&mut self, profile: &Profile) {
        let at =
            |(x, y): (f32, f32)| Vector2::new(PROFILE.x * x, PROFILE.y - y * (PROFILE.y - 6.0));
        if self.profile_drawn.as_ref() != Some(&profile.pieces) {
            // Another route: its own line, not the last one's.
            for mut line in self.profile_lines.drain(..) {
                line.queue_free();
            }
            // Pale where the road is paved, the colour of sand where it
            // is not.
            for (points, paved) in &profile.pieces {
                let mut line = Line2D::new_alloc();
                line.set_width(2.0);
                line.set_default_color(if *paved { rgb(0xf4efe6) } else { rgb(0xe9b85c) });
                let mut drawn = PackedVector2Array::new();
                for p in points {
                    drawn.push(at(*p));
                }
                line.set_points(&drawn);
                self.profile_area.add_child(&line);
                self.profile_lines.push(line);
            }
            // The rider's mark on top.
            let last = self.profile_area.get_child_count() - 1;
            self.profile_area.move_child(&self.profile_mark, last);
            self.profile_area.move_child(&self.profile_dot, last);
            self.profile_drawn = Some(profile.pieces.clone());
        }
        let mark = at(profile.here);
        let mut points = PackedVector2Array::new();
        points.push(Vector2::new(mark.x, PROFILE.y));
        points.push(mark);
        self.profile_mark.set_points(&points);
        let mut dot = PackedVector2Array::new();
        dot.push(mark);
        dot.push(mark + Vector2::new(0.01, 0.0));
        self.profile_dot.set_points(&dot);
        self.profile_caption.set_text(&profile.caption);
        self.profile_source.set_visible(profile.source.is_some());
        if let Some(source) = &profile.source {
            self.profile_source.set_text(source);
        }
    }
}
