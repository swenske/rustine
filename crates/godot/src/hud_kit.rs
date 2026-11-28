//! What the HUD's elements are drawn with: panels in ink, words in the
//! menus' look, a figure (its name above its value and unit), chips,
//! lines, arcs and dots, a country's flag. Nothing here takes the mouse.

use godot::builtin::{Color, PackedVector2Array, Side, Vector2};
use godot::classes::control::MouseFilter;
use godot::classes::line_2d::{LineCapMode, LineJointMode};
use godot::classes::texture_rect::{ExpandMode, StretchMode};
use godot::classes::{
    BoxContainer, ColorRect, Control, HBoxContainer, Label, Line2D, PanelContainer, StyleBoxFlat,
    TextureRect, VBoxContainer,
};
use godot::meta::ToGodot;
use godot::obj::{Gd, Inherits, NewAlloc, NewGd};
use rustine_game::hud::Figure;
use rustine_game::hud_road::Steep;

use crate::flags;
use crate::menus::ui::{INK, SOFT, STRONG, TEXT, rgb, rgba, zone_colour};

/// How see-through the elements' panels are, 0 to 255.
pub const PANEL_ALPHA: u8 = 214;
/// Words on a colour: the ink of the deepest panels.
pub const ON_COLOUR: u32 = 0x1d1f30;

/// The colours of the profile's steepness, as the maps of climbs paint
/// them: going down blue, then green, yellow, orange, red.
pub fn steep_colour(steep: Steep) -> u32 {
    match steep {
        Steep::Down => 0x8ecae6,
        Steep::Flat => 0x6cc58a,
        Steep::Climb => 0xf2cc4b,
        Steep::Steep => 0xf4a261,
        Steep::Wall => 0xf0565a,
    }
}

/// Nothing of it takes the mouse.
pub fn quiet<T: Inherits<Control>>(mut control: Gd<T>) -> Gd<T> {
    control.upcast_mut().set_mouse_filter(MouseFilter::IGNORE);
    control
}

/// A panel of ink, round-cornered, `alpha` see-through.
pub fn panel(alpha: u8, pad: (f32, f32)) -> Gd<PanelContainer> {
    let mut look = StyleBoxFlat::new_gd();
    look.set_bg_color(rgba(INK, alpha));
    look.set_corner_radius_all(18);
    look.set_content_margin(Side::LEFT, pad.0);
    look.set_content_margin(Side::RIGHT, pad.0);
    look.set_content_margin(Side::TOP, pad.1);
    look.set_content_margin(Side::BOTTOM, pad.1);
    let mut panel = PanelContainer::new_alloc();
    panel.add_theme_stylebox_override("panel", &look);
    quiet(panel)
}

/// A panel of one colour, as round as said.
pub fn patch(color: Color, radius: i32, pad: (f32, f32)) -> Gd<PanelContainer> {
    let mut look = StyleBoxFlat::new_gd();
    look.set_bg_color(color);
    look.set_corner_radius_all(radius);
    look.set_content_margin(Side::LEFT, pad.0);
    look.set_content_margin(Side::RIGHT, pad.0);
    look.set_content_margin(Side::TOP, pad.1);
    look.set_content_margin(Side::BOTTOM, pad.1);
    let mut panel = PanelContainer::new_alloc();
    panel.add_theme_stylebox_override("panel", &look);
    quiet(panel)
}

/// A panel with a coloured rim, the rider's own row.
pub fn rimmed(fill: Color, rim: Color, radius: i32) -> Gd<PanelContainer> {
    let mut look = StyleBoxFlat::new_gd();
    look.set_bg_color(fill);
    look.set_border_width_all(2);
    look.set_border_color(rim);
    look.set_corner_radius_all(radius);
    look.set_content_margin(Side::LEFT, 12.0);
    look.set_content_margin(Side::RIGHT, 12.0);
    let mut panel = PanelContainer::new_alloc();
    panel.add_theme_stylebox_override("panel", &look);
    quiet(panel)
}

pub fn label(size: i32, color: u32, strong: bool) -> Gd<Label> {
    let mut label = Label::new_alloc();
    label.add_theme_font_size_override("font_size", size);
    label.add_theme_color_override("font_color", rgb(color));
    if strong {
        label.set_theme_type_variation(STRONG);
    }
    quiet(label)
}

/// A label of a few words in capitals, as the HUD names what it shows.
pub fn caption(words: &str, size: i32) -> Gd<Label> {
    let mut label = label(size, SOFT, true);
    label.set_text(words);
    label
}

pub fn row(separation: i32) -> Gd<HBoxContainer> {
    let mut row = HBoxContainer::new_alloc();
    row.add_theme_constant_override("separation", separation);
    quiet(row)
}

pub fn column(separation: i32) -> Gd<VBoxContainer> {
    let mut column = VBoxContainer::new_alloc();
    column.add_theme_constant_override("separation", separation);
    quiet(column)
}

/// A box's children in its middle.
pub fn centred<T: Inherits<BoxContainer>>(mut container: Gd<T>) -> Gd<T> {
    container
        .upcast_mut()
        .set_alignment(godot::classes::box_container::AlignmentMode::CENTER);
    container
}

/// What takes the room left in a row or a column.
pub fn spring() -> Gd<Control> {
    let mut gap = Control::new_alloc();
    gap.set_h_size_flags(godot::classes::control::SizeFlags::EXPAND_FILL);
    gap.set_v_size_flags(godot::classes::control::SizeFlags::EXPAND_FILL);
    quiet(gap)
}

/// An empty control `w` × `h`, to draw in.
pub fn area(w: f32, h: f32) -> Gd<Control> {
    let mut area = Control::new_alloc();
    area.set_custom_minimum_size(Vector2::new(w, h));
    area.set_size(Vector2::new(w, h));
    quiet(area)
}

/// A thin line between the parts of a panel: upright, or across.
pub fn rule(upright: bool) -> Gd<ColorRect> {
    let mut line = ColorRect::new_alloc();
    line.set_color(rgba(SOFT, 70));
    line.set_custom_minimum_size(if upright {
        Vector2::new(1.0, 0.0)
    } else {
        Vector2::new(0.0, 1.0)
    });
    quiet(line)
}

/// A rectangle of colour `w` × `h`.
pub fn swatch(color: Color, w: f32, h: f32) -> Gd<ColorRect> {
    let mut rect = ColorRect::new_alloc();
    rect.set_color(color);
    rect.set_custom_minimum_size(Vector2::new(w, h));
    quiet(rect)
}

/// A chip: words of ink on a colour, rounded.
pub struct Chip {
    pub root: Gd<PanelContainer>,
    look: Gd<StyleBoxFlat>,
    pub words: Gd<Label>,
}

impl Chip {
    pub fn new(size: i32) -> Self {
        let mut look = StyleBoxFlat::new_gd();
        look.set_corner_radius_all(999);
        look.set_content_margin(Side::LEFT, 10.0);
        look.set_content_margin(Side::RIGHT, 10.0);
        look.set_content_margin(Side::TOP, 1.0);
        look.set_content_margin(Side::BOTTOM, 1.0);
        let mut root = PanelContainer::new_alloc();
        root.add_theme_stylebox_override("panel", &look);
        let words = label(size, ON_COLOUR, true);
        root.add_child(&words);
        Self {
            root: quiet(root),
            look,
            words,
        }
    }

    pub fn show(&mut self, words: &str, fill: u32) {
        self.words.set_text(words);
        self.look.set_bg_color(rgb(fill));
    }
}

/// A figure: its name above, its value and unit beside each other.
pub struct Slot {
    pub root: Gd<VBoxContainer>,
    name: Gd<Label>,
    value: Gd<Label>,
    unit: Gd<Label>,
    /// Its mean since the start, for a figure that has one.
    mean: Option<Gd<Label>>,
}

/// Where a slot says its figure's mean.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mean {
    /// It has none.
    No,
    /// On a line under the value, as the power's.
    Under,
    /// On the name's line, at its right: where a slot has no room for
    /// another line.
    Beside,
}

impl Slot {
    /// `size`: the value's; `named`: its name's; centred or not.
    pub fn new(size: i32, named: i32, centre: bool) -> Self {
        Self::with_mean(size, named, centre, Mean::No)
    }

    /// The same, saying the figure's mean where `mean` says.
    pub fn with_mean(size: i32, named: i32, centre: bool, mean: Mean) -> Self {
        let mut root = column(-2);
        let mut name = label(named, SOFT, true);
        let mut line = row(5);
        let value = label(size, TEXT, true);
        let mut unit = label((size * 2 / 5).max(14), SOFT, false);
        unit.set_vertical_alignment(godot::global::VerticalAlignment::BOTTOM);
        line.add_child(&value);
        line.add_child(&unit);
        if centre {
            name.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
            line = centred(line);
        }
        let mean = match mean {
            Mean::No => {
                root.add_child(&name);
                root.add_child(&line);
                None
            }
            Mean::Under => {
                root.add_child(&name);
                root.add_child(&line);
                let mut under = label((size * 3 / 10).max(15), SOFT, false);
                if centre {
                    under.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
                }
                root.add_child(&under);
                Some(under)
            }
            Mean::Beside => {
                let mut head = row(8);
                name.set_h_size_flags(godot::classes::control::SizeFlags::EXPAND_FILL);
                head.add_child(&name);
                let beside = label(named, SOFT, false);
                head.add_child(&beside);
                root.add_child(&head);
                root.add_child(&line);
                Some(beside)
            }
        };
        Self {
            root,
            name,
            value,
            unit,
            mean,
        }
    }

    pub fn show(&mut self, figure: &Figure) {
        self.name.set_text(&figure.name);
        self.value.set_text(&figure.value);
        tint(&mut self.value, rgb(zone_colour(figure.zone)));
        self.unit.set_text(&figure.unit);
        self.unit.set_visible(!figure.unit.is_empty());
        if let Some(mean) = &mut self.mean {
            mean.set_text(figure.mean.as_deref().unwrap_or(""));
            mean.set_visible(figure.mean.is_some());
        }
    }
}

/// A line through `points`, `width` wide.
pub fn line(points: &[Vector2], width: f32, color: Color) -> Gd<Line2D> {
    let mut line = Line2D::new_alloc();
    line.set_width(width);
    line.set_default_color(color);
    line.set_antialiased(true);
    line.set_joint_mode(LineJointMode::ROUND);
    line.set_begin_cap_mode(LineCapMode::ROUND);
    line.set_end_cap_mode(LineCapMode::ROUND);
    let mut drawn = PackedVector2Array::new();
    for p in points {
        drawn.push(*p);
    }
    line.set_points(&drawn);
    line
}

/// The HUD is told again at every frame what it shows, and most of it is
/// what it showed the frame before. Godot takes no notice of that for a
/// text, a place or a size, but a line's points or colour, a label's
/// colour and a panel's look it takes as new each time: the line is cut
/// into triangles again and sent to the graphics card, the words laid
/// out and drawn again. Some thirty of those a frame on a long route
/// took a fifth of a frame on an integrated card (issue #6's measures).
/// So what follows tells Godot only what has changed.
///
/// A label's colour.
pub fn tint(label: &mut Gd<Label>, colour: Color) {
    if !label.has_theme_color_override("font_color")
        || label.get_theme_color("font_color") != colour
    {
        label.add_theme_color_override("font_color", colour);
    }
}

/// A line's colour.
pub fn paint(line: &mut Gd<Line2D>, colour: Color) {
    if line.get_default_color() != colour {
        line.set_default_color(colour);
    }
}

/// A panel's look: `make`s it, for Godot, only when what it is made from
/// (`key`) is no longer what it was made from.
pub fn dressed(panel: &mut Gd<PanelContainer>, key: i64, make: impl FnOnce() -> Gd<StyleBoxFlat>) {
    let key = key.to_variant();
    if panel.has_meta(DRESSED) && panel.get_meta(DRESSED) == key {
        return;
    }
    panel.set_meta(DRESSED, &key);
    panel.add_theme_stylebox_override("panel", &make());
}

/// Where a panel keeps what its look was made from.
const DRESSED: &str = "dressed";

/// Puts `points` on a line made before, if they are not its points.
pub fn redraw(line: &mut Gd<Line2D>, points: &[Vector2]) {
    if line.get_points().as_slice() == points {
        return;
    }
    let mut drawn = PackedVector2Array::new();
    for p in points {
        drawn.push(*p);
    }
    line.set_points(&drawn);
}

/// The points of an arc round `centre`, from `from` to `to` (radians,
/// clockwise on the screen from the right).
pub fn arc(centre: Vector2, radius: f32, from: f32, to: f32) -> Vec<Vector2> {
    let steps = (((to - from).abs() / 0.06).ceil() as usize).max(2);
    (0..=steps)
        .map(|k| {
            let a = from + (to - from) * k as f32 / steps as f32;
            centre + Vector2::new(a.cos(), a.sin()) * radius
        })
        .collect()
}

/// A round dot at `at`: drawn once around its own middle, and put there.
pub fn dot(at: Vector2, radius: f32, color: Color) -> Gd<Line2D> {
    let mut dot = line(
        &[Vector2::ZERO, Vector2::new(0.01, 0.0)],
        radius * 2.0,
        color,
    );
    dot.set_begin_cap_mode(LineCapMode::ROUND);
    dot.set_end_cap_mode(LineCapMode::ROUND);
    dot.set_position(at);
    dot
}

/// Moves a dot made by [`dot`]: it is put elsewhere, not drawn again.
pub fn move_dot(dot: &mut Gd<Line2D>, at: Vector2) {
    if dot.get_position() != at {
        dot.set_position(at);
    }
}

/// A country's flag, `h` high, as the names over the riders have it.
pub struct Flag {
    pub root: Gd<TextureRect>,
    country: Option<String>,
    /// Whether the country said has a flag to show.
    shows: bool,
}

impl Flag {
    pub fn new(w: f32, h: f32) -> Self {
        let mut root = TextureRect::new_alloc();
        root.set_expand_mode(ExpandMode::IGNORE_SIZE);
        root.set_stretch_mode(StretchMode::KEEP_ASPECT_CENTERED);
        root.set_custom_minimum_size(Vector2::new(w, h));
        Self {
            root: quiet(root),
            country: None,
            shows: false,
        }
    }

    /// Whether it shows a flag now.
    pub fn shows(&self) -> bool {
        self.shows
    }

    pub fn show(&mut self, country: Option<&str>) {
        let country = country.map(str::to_string);
        if self.country == country {
            return;
        }
        let flag = country.as_deref().and_then(flags::flag);
        self.shows = flag.is_some();
        match flag {
            Some(flag) => self.root.set_texture(&flag),
            None => self
                .root
                .set_texture(None::<&Gd<godot::classes::Texture2D>>),
        }
        self.country = country;
    }
}

/// Seconds as minutes and seconds ("3:56"), or hours ("1:02:03").
pub fn clock(seconds: f32) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Takes away every child of `node`.
pub fn empty(node: &mut Gd<impl Inherits<godot::classes::Node>>) {
    for mut child in node.upcast_ref().get_children().iter_shared() {
        node.upcast_mut().remove_child(&child);
        child.queue_free();
    }
}
