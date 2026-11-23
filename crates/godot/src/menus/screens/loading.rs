//! The loading screen: the route's travel poster in the middle, as tall as
//! the screen allows, the same blurred and dimmed behind it; how far the
//! route has got, a thin orange line along the top of the poster's band;
//! the step under it, and the way back; on its right, what the route
//! holds (`rustine_game::facts`). A route without a poster has the
//! one the game draws in the series' colours: its name, its line seen from
//! above, its distance, its climb and its profile in the band.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use godot::builtin::{Color, PackedByteArray, PackedVector2Array, Side, Vector2};
use godot::classes::canvas_item::TextureFilter;
use godot::classes::control::{LayoutPreset, MouseFilter};
use godot::classes::line_2d::{LineCapMode, LineJointMode};
use godot::classes::text_server::AutowrapMode;
use godot::classes::texture_rect::{ExpandMode, StretchMode};
use godot::classes::{
    ColorRect, Control, HBoxContainer, Image, ImageTexture, Label, Line2D, Polygon2D, ProgressBar,
    Shader, ShaderMaterial, TextureRect,
};
use godot::global::HorizontalAlignment;
use godot::obj::{Gd, NewAlloc, NewGd};
use godot::prelude::ToGodot;
use rustine_game::i18n::{number, t};
use rustine_game::map::Plan;
use rustine_game::tr;

use super::super::Action;
use super::super::ui::{Actions, button, rgb, row, strong, style, text};
use super::{Context, LIVE, Live, Shown};

/// The series' colours (`assets/posters/`).
const SAND: u32 = 0xe9dfc8;
const INK: u32 = 0x2a2b44;
const CORAL: u32 = 0xe8704f;
const ORANGE: u32 = 0xf4a261;
const PAPER: u32 = 0xfaf3e6;

/// A poster's width over its height: A2, as the series is drawn.
const RATIO: f32 = 1320.0 / 1867.0;
/// Where its band starts, from its top: the line of how far the route has
/// got runs there.
const BAND: f32 = 0.8543;

thread_local! {
    /// The last poster read, not read again while its route loads.
    static READ: RefCell<Option<(PathBuf, Gd<ImageTexture>)>> = const { RefCell::new(None) };
}

/// Lets the poster go, while Godot is still there to take it back: what a
/// thread keeps is let go when the library is unloaded, after Godot has
/// stopped, which a texture cannot be then (a panic at every close).
pub fn forget() {
    READ.with_borrow_mut(|read| *read = None);
}

/// A poster's picture, from its file: with its mipmaps, which blur it
/// behind itself.
fn picture(path: &Path) -> Option<Gd<ImageTexture>> {
    READ.with_borrow_mut(|read| {
        if let Some((of, texture)) = read.as_ref()
            && of == path
        {
            return Some(texture.clone());
        }
        let bytes = std::fs::read(path).ok()?;
        let mut image = Image::new_gd();
        if image.load_webp_from_buffer(&PackedByteArray::from(bytes.as_slice()))
            != godot::global::Error::OK
        {
            tracing::warn!("a poster that does not read: {}", path.display());
            return None;
        }
        image.generate_mipmaps();
        let texture = ImageTexture::create_from_image(&image)?;
        *read = Some((path.to_path_buf(), texture.clone()));
        Some(texture)
    })
}

/// The poster blurred and dimmed, all over the screen behind it.
fn behind(texture: &Gd<ImageTexture>) -> Gd<TextureRect> {
    let mut shader = Shader::new_gd();
    shader.set_code(
        "shader_type canvas_item;
void fragment() {
    vec3 sum = vec3(0.0);
    for (int x = -1; x <= 1; x++) {
        for (int y = -1; y <= 1; y++) {
            sum += textureLod(TEXTURE, UV + vec2(float(x), float(y)) * 0.012, 4.5).rgb;
        }
    }
    COLOR = vec4(sum / 9.0 * 0.42, 1.0);
}",
    );
    let mut material = ShaderMaterial::new_gd();
    material.set_shader(&shader);
    let mut rect = TextureRect::new_alloc();
    rect.set_texture(texture);
    rect.set_expand_mode(ExpandMode::IGNORE_SIZE);
    rect.set_stretch_mode(StretchMode::KEEP_ASPECT_COVERED);
    rect.set_anchors_preset(LayoutPreset::FULL_RECT);
    rect.set_mouse_filter(MouseFilter::IGNORE);
    rect.set_texture_filter(TextureFilter::LINEAR_WITH_MIPMAPS);
    rect.set_material(&material);
    rect
}

/// Points in a unit square, to lay out once the sheet's size is known.
type Shape = Vec<(f32, f32)>;

/// The poster the game draws: what changes with the screen's size.
struct Drawn {
    kicker: Gd<Label>,
    name: Gd<Label>,
    facts: Gd<Label>,
    band: Gd<ColorRect>,
    lines: Vec<(Gd<Line2D>, Shape)>,
    start: Option<(Gd<Line2D>, (f32, f32))>,
    sun: Gd<Polygon2D>,
    profile: Option<(Gd<Polygon2D>, Shape)>,
}

/// The loading screen, laid out once its size is known.
pub struct Poster {
    pub root: Gd<Control>,
    pub footer: Gd<HBoxContainer>,
    sheet: Gd<Control>,
    words: Gd<Label>,
    /// What the route holds, beside the poster.
    facts: Option<Gd<godot::classes::VBoxContainer>>,
    drawn: Option<Drawn>,
    placed: Option<Vector2>,
}

impl Poster {
    pub fn new(context: &Context, actions: &Actions) -> Self {
        let l = &context.menus.loading;
        let mut root = Control::new_alloc();
        root.set_anchors_preset(LayoutPreset::FULL_RECT);
        root.set_mouse_filter(MouseFilter::IGNORE);
        let texture = l.poster.as_deref().and_then(picture);
        // Behind: the poster blurred, or ink.
        match &texture {
            Some(texture) => root.add_child(&behind(texture)),
            None => {
                let mut ink = ColorRect::new_alloc();
                ink.set_color(rgb(INK).darkened(0.35));
                ink.set_anchors_preset(LayoutPreset::FULL_RECT);
                ink.set_mouse_filter(MouseFilter::IGNORE);
                root.add_child(&ink);
            }
        }
        let mut sheet = Control::new_alloc();
        sheet.set_mouse_filter(MouseFilter::IGNORE);
        let drawn = match texture {
            Some(texture) => {
                let mut shown = TextureRect::new_alloc();
                shown.set_texture(&texture);
                shown.set_expand_mode(ExpandMode::IGNORE_SIZE);
                shown.set_stretch_mode(StretchMode::SCALE);
                shown.set_anchors_preset(LayoutPreset::FULL_RECT);
                shown.set_mouse_filter(MouseFilter::IGNORE);
                shown.set_texture_filter(TextureFilter::LINEAR_WITH_MIPMAPS);
                sheet.add_child(&shown);
                None
            }
            None => Some(drawn(&mut sheet, context)),
        };
        // How far: a thin line along the top of the band.
        let mut progress = ProgressBar::new_alloc();
        progress.set_min(0.0);
        progress.set_max(1.0);
        if let Shown::Share(done) = context.live(Live::Loading) {
            progress.set_value(done);
        }
        progress.set_meta(LIVE, &Live::Loading.key().to_variant());
        progress.set_show_percentage(false);
        progress.add_theme_stylebox_override(
            "background",
            &style(Color::from_rgba8(250, 243, 230, 40), 0, 0.0),
        );
        progress.add_theme_stylebox_override("fill", &style(rgb(ORANGE), 0, 0.0));
        progress.set_mouse_filter(MouseFilter::IGNORE);
        progress.set_anchor(Side::LEFT, 0.0);
        progress.set_anchor(Side::RIGHT, 1.0);
        progress.set_anchor(Side::TOP, BAND);
        progress.set_anchor(Side::BOTTOM, BAND);
        progress.set_offset(Side::TOP, -2.5);
        progress.set_offset(Side::BOTTOM, 2.5);
        sheet.add_child(&progress);
        root.add_child(&sheet);
        // The step, under the poster.
        let shown = match context.live(Live::LoadingWords) {
            Shown::Words(words) => words,
            Shown::Share(_) => String::new(),
        };
        let mut words = text(&shown, 18, PAPER);
        words.set_meta(LIVE, &Live::LoadingWords.key().to_variant());
        words.set_horizontal_alignment(HorizontalAlignment::CENTER);
        words.set_mouse_filter(MouseFilter::IGNORE);
        root.add_child(&words);
        // What it holds, a line each under a word in orange, an orange
        // stroke before each.
        let facts = (!l.facts.is_empty()).then(|| {
            let mut column = super::super::ui::column(14);
            column.set_mouse_filter(MouseFilter::IGNORE);
            let mut title = strong(t("loading.facts_title"), 15, ORANGE);
            title.set_mouse_filter(MouseFilter::IGNORE);
            column.add_child(&title);
            for fact in &l.facts {
                let mut line = row();
                line.add_theme_constant_override("separation", 12);
                let mut stroke = ColorRect::new_alloc();
                stroke.set_color(Color::from_rgba8(244, 162, 97, 160));
                stroke.set_custom_minimum_size(Vector2::new(2.0, 0.0));
                stroke.set_mouse_filter(MouseFilter::IGNORE);
                line.add_child(&stroke);
                let mut said = text(fact, 17, PAPER);
                said.set_h_size_flags(godot::classes::control::SizeFlags::EXPAND_FILL);
                said.set_mouse_filter(MouseFilter::IGNORE);
                line.add_child(&said);
                column.add_child(&line);
            }
            root.add_child(&column);
            column
        });
        // The way back, bottom left; the last line, bottom right.
        let mut back = row();
        back.add_child(&button(
            t("common.back"),
            true,
            actions,
            Action::StopLoading,
        ));
        back.set_anchors_preset(LayoutPreset::BOTTOM_LEFT);
        back.set_offset(Side::LEFT, 40.0);
        back.set_offset(Side::TOP, -76.0);
        back.set_offset(Side::BOTTOM, -28.0);
        root.add_child(&back);
        let mut footer = row();
        footer.add_theme_constant_override("separation", 14);
        footer.set_anchors_preset(LayoutPreset::BOTTOM_RIGHT);
        footer.set_offset(Side::RIGHT, -40.0);
        footer.set_offset(Side::TOP, -56.0);
        footer.set_offset(Side::BOTTOM, -28.0);
        footer.set_h_grow_direction(godot::classes::control::GrowDirection::BEGIN);
        root.add_child(&footer);
        Self {
            root,
            footer,
            sheet,
            words,
            facts,
            drawn,
            placed: None,
        }
    }

    /// Lays the screen out in a picture `size` big: the poster as tall as
    /// it leaves room for the step and the way back.
    pub fn place(&mut self, size: Vector2) {
        if self.placed == Some(size) {
            return;
        }
        self.placed = Some(size);
        let h = (size.y * 0.8).min(size.x * 0.9 / RATIO);
        let w = h * RATIO;
        let corner = Vector2::new((size.x - w) / 2.0, size.y * 0.045);
        self.sheet.set_position(corner);
        self.sheet.set_size(Vector2::new(w, h));
        self.words
            .set_position(Vector2::new(0.0, corner.y + h + 16.0));
        self.words.set_size(Vector2::new(size.x, 30.0));
        // Right of the poster, where there is room for it.
        if let Some(facts) = &mut self.facts {
            let left = corner.x + w + 48.0;
            let wide = (size.x - left - 48.0).min(380.0);
            facts.set_visible(wide >= 200.0);
            facts.set_position(Vector2::new(left, corner.y + h * 0.32));
            facts.set_size(Vector2::new(wide.max(0.0), 0.0));
        }
        if let Some(drawn) = &mut self.drawn {
            drawn.place(Vector2::new(w, h));
        }
    }
}

/// The poster the game draws of a route that has none: sand, the route's
/// name large, its line in ink with a coral dot where it starts, a sun,
/// and the band with its numbers and its profile.
fn drawn(sheet: &mut Gd<Control>, context: &Context) -> Drawn {
    let l = &context.menus.loading;
    let mut sand = ColorRect::new_alloc();
    sand.set_color(rgb(SAND));
    sand.set_anchors_preset(LayoutPreset::FULL_RECT);
    sand.set_mouse_filter(MouseFilter::IGNORE);
    sheet.add_child(&sand);
    let (name, facts) = match &l.route {
        Some((name, length_m, climb_m)) => (
            name.clone(),
            tr!(
                "routes.detail",
                km = number(f64::from(*length_m) / 1000.0, 1),
                climb = format!("{climb_m:.0}")
            ),
        ),
        None => (t("loading.title").to_string(), String::new()),
    };
    let centred = |label: &mut Gd<Label>| {
        label.set_horizontal_alignment(HorizontalAlignment::CENTER);
        label.set_mouse_filter(MouseFilter::IGNORE);
    };
    let mut kicker = strong("RUSTINE", 14, INK);
    centred(&mut kicker);
    sheet.add_child(&kicker);
    let mut big = strong(&name.to_uppercase(), 60, INK);
    centred(&mut big);
    big.set_autowrap_mode(AutowrapMode::WORD_SMART);
    sheet.add_child(&big);
    let mut sun = Polygon2D::new_alloc();
    sun.set_color(rgb(ORANGE));
    sheet.add_child(&sun);
    let plan = l.overview.as_ref().and_then(Plan::of_overview);
    let mut lines = Vec::new();
    let mut start = None;
    if let Some(plan) = &plan {
        for (piece, _) in &plan.pieces {
            let mut line = Line2D::new_alloc();
            line.set_default_color(rgb(INK));
            line.set_joint_mode(LineJointMode::ROUND);
            line.set_begin_cap_mode(LineCapMode::ROUND);
            line.set_end_cap_mode(LineCapMode::ROUND);
            sheet.add_child(&line);
            lines.push((line, piece.clone()));
        }
        let mut dot = Line2D::new_alloc();
        dot.set_default_color(rgb(CORAL));
        dot.set_begin_cap_mode(LineCapMode::ROUND);
        dot.set_end_cap_mode(LineCapMode::ROUND);
        sheet.add_child(&dot);
        start = Some((dot, plan.start));
    }
    let mut band = ColorRect::new_alloc();
    band.set_color(rgb(INK));
    band.set_mouse_filter(MouseFilter::IGNORE);
    sheet.add_child(&band);
    let mut facts = strong(&facts, 20, PAPER);
    facts.set_mouse_filter(MouseFilter::IGNORE);
    sheet.add_child(&facts);
    // The profile: from the lowest point to the highest, along the band.
    let profile = l.overview.as_ref().filter(|o| o.points.len() > 1).map(|o| {
        let low = o.points.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        let high = o.points.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        let length = o.points.last().map_or(1.0, |p| p.0).max(1.0);
        let rise = (high - low).max(30.0);
        let shape: Vec<(f32, f32)> = o
            .points
            .iter()
            .map(|p| (p.0 / length, (p.1 - low) / rise))
            .collect();
        let mut polygon = Polygon2D::new_alloc();
        polygon.set_color(rgb(CORAL));
        sheet.add_child(&polygon);
        (polygon, shape)
    });
    Drawn {
        kicker,
        name: big,
        facts,
        band,
        lines,
        start,
        sun,
        profile,
    }
}

impl Drawn {
    /// Lays the poster out on a sheet `size` big.
    fn place(&mut self, size: Vector2) {
        let (w, h) = (size.x, size.y);
        let font = |label: &mut Gd<Label>, px: f32| {
            label.add_theme_font_size_override("font_size", px.round().max(8.0) as i32);
        };
        font(&mut self.kicker, h * 0.016);
        self.kicker.set_position(Vector2::new(0.0, h * 0.028));
        self.kicker.set_size(Vector2::new(w, h * 0.03));
        font(&mut self.name, h * 0.072);
        self.name.set_position(Vector2::new(w * 0.06, h * 0.07));
        self.name.set_size(Vector2::new(w * 0.88, h * 0.2));
        // The line in the middle, north up.
        let area = (
            Vector2::new(w * 0.12, h * 0.33),
            Vector2::new(w * 0.76, h * 0.47),
        );
        let side = area.1.x.min(area.1.y);
        let corner = area.0 + (area.1 - Vector2::new(side, side)) / 2.0;
        let at = |(x, y): (f32, f32)| corner + Vector2::new(x * side, y * side);
        for (line, piece) in &mut self.lines {
            let mut points = PackedVector2Array::new();
            for &p in piece.iter() {
                points.push(at(p));
            }
            line.set_points(&points);
            line.set_width(h * 0.007);
        }
        if let Some((dot, from)) = &mut self.start {
            let mut points = PackedVector2Array::new();
            points.push(at(*from));
            points.push(at(*from) + Vector2::new(0.01, 0.0));
            dot.set_points(&points);
            dot.set_width(h * 0.02);
        }
        // A sun, as on the series' posters: a hexagon.
        let middle = Vector2::new(w * 0.8, h * 0.3);
        let radius = h * 0.04;
        let mut hexagon = PackedVector2Array::new();
        for k in 0..6 {
            let a = std::f32::consts::FRAC_PI_3 * k as f32 + std::f32::consts::FRAC_PI_6;
            hexagon.push(middle + Vector2::new(a.cos(), a.sin()) * radius);
        }
        self.sun.set_polygon(&hexagon);
        // The band.
        self.band.set_position(Vector2::new(0.0, h * BAND));
        self.band.set_size(Vector2::new(w, h * (1.0 - BAND)));
        font(&mut self.facts, h * 0.024);
        self.facts.set_position(Vector2::new(w * 0.07, h * 0.9));
        self.facts.set_size(Vector2::new(w * 0.45, h * 0.05));
        if let Some((polygon, shape)) = &mut self.profile {
            let (left, right) = (w * 0.55, w * 0.93);
            let (bottom, top) = (h * 0.965, h * 0.885);
            let mut points = PackedVector2Array::new();
            points.push(Vector2::new(left, bottom));
            for &(x, y) in shape.iter() {
                points.push(Vector2::new(
                    left + x * (right - left),
                    bottom - y * (bottom - top),
                ));
            }
            points.push(Vector2::new(right, bottom));
            polygon.set_polygon(&points);
        }
    }
}
