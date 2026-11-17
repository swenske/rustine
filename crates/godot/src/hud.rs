//! What the rider sees while riding (`rustine_game::hud::Hud`): a band at
//! the top, the power large in its middle between the legs and the heart
//! and the speed and the slope, distance, time, height and gear under it;
//! the brakes and the place just entered under the band, a road sign; the
//! route seen from above in the top right corner, with the rider and the
//! others on it, and who the others are under it; the route's profile
//! across the bottom, the keys above it; the picture going dark at the
//! end of a road. In the menus' look (`menus::ui`).

use std::cell::Cell;
use std::rc::Rc;

use godot::builtin::{Color, PackedVector2Array, Side, Vector2};
use godot::classes::control::{LayoutPreset, MouseFilter};
use godot::classes::text_server::AutowrapMode;
use godot::classes::{
    CanvasLayer, ColorRect, Control, HBoxContainer, InputEvent, InputEventMouse,
    InputEventMouseButton, InputEventMouseMotion, Label, Line2D, PanelContainer, Polygon2D,
    StyleBoxFlat, VBoxContainer,
};
use godot::global::{MouseButton, MouseButtonMask};
use godot::obj::{EngineBitfield, Gd, NewAlloc, NewGd};
use rustine_game::hud::{Figure, Hud, Map, Others, Profile};
use rustine_game::map::Plan;

use crate::menus::screens::map::{dot, place, plan};
use crate::menus::ui::{ACCENT, INK, SOFT, STRONG, TEXT, rgb, rgba, style, theme};

/// How far from the edges.
const MARGIN: f32 = 24.0;
/// The profile's height, and how far it keeps from the sides.
const PROFILE_HEIGHT: f32 = 64.0;
/// The map's side, and how wide its line is.
const MAP_SIDE: f32 = 190.0;
const MAP_LINE: f32 = 2.5;
/// The others, on the map.
const OTHERS: u32 = 0x8ecae6;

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

        let mut others = panel(200);
        let others_text = label(16, rgb(TEXT), false);
        others.add_child(&others_text);
        others.set_visible(false);
        root.add_child(&others);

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
        let mut profile_mark = Line2D::new_alloc();
        profile_mark.set_width(2.0);
        profile_mark.set_default_color(rgb(ACCENT));
        let mut profile_dot = Line2D::new_alloc();
        profile_dot.set_width(11.0);
        profile_dot.set_default_color(rgb(ACCENT));
        profile_dot.set_begin_cap_mode(godot::classes::line_2d::LineCapMode::ROUND);
        profile_dot.set_end_cap_mode(godot::classes::line_2d::LineCapMode::ROUND);
        profile_area.add_child(&profile_mark);
        profile_area.add_child(&profile_dot);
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
            dot(Vector2::ZERO, 7.5, Color::WHITE),
            dot(Vector2::ZERO, 5.5, rgb(ACCENT)),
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
            map,
            map_area,
            map_drawn: None,
            map_here,
            map_others: Vec::new(),
            seek,
            bottom,
            bottom_text,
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
        let line = hud.warm_up.as_ref().or(hud.inspect.as_ref());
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

        let others = match &hud.others {
            Others::Nobody => None,
            Others::Word(word) => Some(word.clone()),
            Others::Riders { title, rows, more } => {
                let mut text = title.clone();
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
            let wanted = fit(&mut self.others);
            self.others
                .set_position(Vector2::new(size.x - wanted.x - MARGIN, right));
        }

        // From the bottom up: the profile, the keys, the controllers.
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
        self.bottom_text.set_text(&hud.bottom);
        let wanted = fit(&mut self.bottom);
        floor -= wanted.y;
        self.bottom
            .set_position(Vector2::new((size.x - wanted.x) / 2.0, floor));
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
            let other = dot(Vector2::ZERO, 4.5, rgb(OTHERS));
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
            holder.add_child(&fill);
            self.profile_area.add_child(&holder);
            self.profile_lines.push(holder.clone());
            for (points, paved) in &profile.pieces {
                let mut line = Line2D::new_alloc();
                line.set_width(2.0);
                line.set_default_color(if *paved { rgb(0xf4efe6) } else { rgb(0xe9b85c) });
                let mut drawn = PackedVector2Array::new();
                for p in points {
                    drawn.push(at(*p));
                }
                line.set_points(&drawn);
                holder.add_child(&line);
            }
            // The rider's mark on top.
            let last = self.profile_area.get_child_count() - 1;
            self.profile_area.move_child(&self.profile_mark, last);
            self.profile_area.move_child(&self.profile_dot, last);
            self.profile_drawn = Some(key);
        }
        let mark = at(profile.here);
        let mut points = PackedVector2Array::new();
        points.push(Vector2::new(mark.x, PROFILE_HEIGHT));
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
