//! The look of the menus: ink panels over the world, warm white words, a
//! coral accent, paper for what is chosen; Ubuntu (egui's, as the Bevy
//! game had it), bolder for what heads a page. The frames a screen is
//! drawn in: the bar of an account's pages ([`Shell`]) or a panel in the
//! middle ([`Panel`]). What the player does goes into a queue of
//! [`Action`]s, taken in every frame; what can have the focus carries a
//! key ([`FOCUS`]) for it to be given back when a page is built again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use godot::builtin::{Color, GString, PackedByteArray, Side, Vector2};
use godot::classes::control::{FocusMode, LayoutPreset, MouseFilter, SizeFlags};
use godot::classes::text_edit::LineWrappingMode;
use godot::classes::text_server::AutowrapMode;
use godot::classes::{
    Button, CenterContainer, CheckBox, ColorRect, Control, Font, FontFile, FontVariation,
    HBoxContainer, Label, LineEdit, LinkButton, MarginContainer, Node, PanelContainer,
    ScrollContainer, Shader, ShaderMaterial, StyleBoxEmpty, StyleBoxFlat, TextEdit, Theme,
    VBoxContainer,
};
use godot::meta::ToGodot;
use godot::obj::{Gd, Inherits, NewAlloc, NewGd};

use rustine_game::i18n::t;
use rustine_game::trn;

use super::Action;

/// The panels: ink.
pub const INK: u32 = 0x2b2d42;
/// Darker, under a field or a chart.
pub const DEEP: u32 = 0x1d1f30;
/// Words, on ink.
pub const TEXT: u32 = 0xf4efe6;
/// What is said in passing.
pub const SOFT: u32 = 0xb8b2a6;
/// Lines between rows, and the rim of a field.
pub const LINE: u32 = 0x4a4d66;
pub const ACCENT: u32 = 0xe76f51;
/// What waits to be seen: a red dot.
pub const BADGE: u32 = 0xe5383b;
/// What is chosen: paper, with ink words.
pub const PAPER: u32 = 0xfbf5ea;
pub const ERROR: u32 = 0xff8f7a;
/// Where what is found on the bike shows.
pub const FOUND: u32 = 0x6cc5b0;
/// A button that is not the page's main one.
pub const QUIET: u32 = 0x3d405a;
/// The zones of power, 1 to 7, as cycling's tools paint them: grey, blue,
/// green, yellow, orange, red, purple; light enough to read on ink.
pub const POWER_ZONES: [u32; 7] = [
    0xb8b2a6, 0x5fa8e8, 0x6cc58a, 0xf2cc4b, 0xf4a261, 0xf0565a, 0xb98cf0,
];
/// The zones of the heart, 1 to 5: grey, blue, green, orange, red.
pub const HEART_ZONES: [u32; 5] = [0xb8b2a6, 0x5fa8e8, 0x6cc58a, 0xf4a261, 0xf0565a];

/// The colour of a figure in a zone; words' colour out of any.
pub fn zone_colour(zone: Option<rustine_game::zones::Zone>) -> u32 {
    use rustine_game::zones::Zone;
    let pick = |palette: &[u32], k: u8| palette[usize::from(k.clamp(1, palette.len() as u8) - 1)];
    match zone {
        Some(Zone::Power(k)) => pick(&POWER_ZONES, k),
        Some(Zone::Heart(k)) => pick(&HEART_ZONES, k),
        None => TEXT,
    }
}
pub const QUIET_HOVER: u32 = 0x4a4d6a;

/// The meta a control that can have the focus carries: its key, the same
/// when the page is built again.
pub const FOCUS: &str = "rustine_focus";
/// The meta of what a page gives the focus to first: the road picked,
/// else its main button ([`PRIMARY`]).
pub const FIRST: &str = "rustine_first";
pub const PRIMARY: &str = "rustine_primary";
/// The meta of a field a page gives the focus to as it is built, for the
/// keyboard to type in at once: a code asked.
pub const AT_ONCE: &str = "rustine_at_once";
/// The meta of the place a page keeps for the devices: they show there
/// rather than in the corner.
pub const DEVICES_SLOT: &str = "rustine_devices";

/// The width a page's content keeps to on a wide screen.
const PAGE_WIDTH: f32 = 1480.0;
/// The panel in the middle.
const PANEL_WIDTH: f32 = 500.0;

pub fn rgb(hex: u32) -> Color {
    let [_, r, g, b] = papered(hex).to_be_bytes();
    Color::from_rgba8(r, g, b, 255)
}

thread_local! {
    /// Whether the page being made is laid on paper, the Accueil's
    /// (`splash.rs`): its colours are then those of [`papered`].
    static ON_PAPER: Cell<bool> = const { Cell::new(false) };
}

/// While it lives, what is made is laid on paper: ink words on cream,
/// fields of paper rimmed with ink, buttons of a darker cream.
pub struct OnPaper(bool);

impl OnPaper {
    pub fn begin() -> Self {
        Self(ON_PAPER.replace(true))
    }
}

impl Drop for OnPaper {
    fn drop(&mut self) {
        ON_PAPER.set(self.0);
    }
}

pub fn on_paper() -> bool {
    ON_PAPER.get()
}

/// A colour of the ink pages as a page laid on paper has it: light and
/// dark swap, what stands out darker to be read on cream.
fn papered(hex: u32) -> u32 {
    if !on_paper() {
        return hex;
    }
    match hex {
        TEXT => INK,
        SOFT => 0x55566a,
        INK | DEEP => PAPER,
        PAPER | LINE => INK,
        QUIET => 0xe8d2a8,
        QUIET_HOVER => 0xdfc596,
        0x55587a => 0xd4b984,
        ERROR => 0xb3261e,
        FOUND => 0x1f7a68,
        0xf2937b => 0x9c3d27,
        0x8a8798 | 0x7d7a8c => 0x8f8878,
        other => other,
    }
}

/// Whether the window's picture is kept as the light is (handed to a
/// screen in its high dynamic range): what is laid over it is then mixed
/// as light mixes, and a colour meant to be see-through is made as much
/// so as shows what it always showed ([`seen`]).
static AS_LIGHT: AtomicBool = AtomicBool::new(false);

/// Says whether the window's picture is kept as the light is; whether
/// that changed: what was made with the colours before is to be made
/// again.
pub fn as_light(on: bool) -> bool {
    AS_LIGHT.swap(on, Ordering::Relaxed) != on
}

pub fn is_light() -> bool {
    AS_LIGHT.load(Ordering::Relaxed)
}

/// A colour of the menus, `alpha` see-through as a file keeps colours:
/// as it was chosen, by eye, whatever the window mixes it as.
pub fn rgba(hex: u32, alpha: u8) -> Color {
    let [_, r, g, b] = papered(hex).to_be_bytes();
    seen(Color::from_rgba8(r, g, b, alpha))
}

/// A colour laid over the picture, as see-through as shows what it shows
/// in a window that mixes as a file keeps colours
/// (`rustine_game::opacity`).
pub fn seen(colour: Color) -> Color {
    if !is_light() {
        return colour;
    }
    Color::from_rgba(
        colour.r,
        colour.g,
        colour.b,
        rustine_game::opacity::in_light(colour.a, [colour.r, colour.g, colour.b]),
    )
}

/// What the player did, waiting to be taken in.
pub type Actions = Rc<RefCell<Vec<Action>>>;

fn font(bytes: &[u8]) -> Gd<FontFile> {
    let mut font = FontFile::new_gd();
    font.set_data(&PackedByteArray::from(bytes));
    font
}

/// The symbols and the emoji, after Ubuntu.
fn fallbacks() -> godot::builtin::Array<Gd<Font>> {
    let mut fallbacks = godot::builtin::Array::new();
    fallbacks.push(&font(epaint_default_fonts::NOTO_EMOJI_REGULAR).upcast::<Font>());
    fallbacks.push(&font(epaint_default_fonts::EMOJI_ICON).upcast::<Font>());
    fallbacks
}

/// Ubuntu Light made heavier: `strength` 0 is the light one, 1 bold.
fn weighted(strength: f32) -> Gd<FontVariation> {
    let mut base = font(epaint_default_fonts::UBUNTU_LIGHT);
    base.set_fallbacks(&fallbacks());
    let mut variation = FontVariation::new_gd();
    variation.set_base_font(&base);
    variation.set_variation_embolden(strength);
    variation.set_fallbacks(&fallbacks());
    variation
}

/// The theme's heavy labels and buttons ([`theme`]): titles, tabs,
/// figures, the main buttons.
pub const STRONG: &str = "Strong";
pub const STRONG_BUTTON: &str = "StrongButton";

pub fn style(fill: Color, radius: i32, margin: f32) -> Gd<StyleBoxFlat> {
    let mut style = StyleBoxFlat::new_gd();
    style.set_bg_color(fill);
    style.set_corner_radius_all(radius);
    style.set_content_margin_all(margin);
    style
}

fn button_style(fill: Color) -> Gd<StyleBoxFlat> {
    let mut style = style(fill, 10, 9.0);
    style.set_content_margin(Side::LEFT, 16.0);
    style.set_content_margin(Side::RIGHT, 16.0);
    style
}

/// Where the focus is: a coral ring around it.
pub fn focus_ring(radius: i32) -> Gd<StyleBoxFlat> {
    let mut ring = StyleBoxFlat::new_gd();
    ring.set_draw_center(false);
    ring.set_border_width_all(3);
    ring.set_border_color(rgb(ACCENT));
    ring.set_corner_radius_all(radius);
    ring.set_expand_margin_all(3.0);
    ring
}

/// The menus' theme: Ubuntu a little heavier than light (light words on
/// ink want it), warm white on ink, rounded widgets, a ring where the
/// focus is.
pub fn theme() -> Gd<Theme> {
    let mut theme = Theme::new_gd();
    theme.set_default_font(&weighted(0.35));
    theme.set_default_font_size(18);
    let bold = weighted(0.9);
    theme.set_type_variation(STRONG, "Label");
    theme.set_font("font", STRONG, &bold);
    theme.set_type_variation(STRONG_BUTTON, "Button");
    theme.set_font("font", STRONG_BUTTON, &bold);
    for class in [
        "Label",
        "Button",
        "LinkButton",
        "CheckBox",
        "LineEdit",
        "OptionButton",
        "PopupMenu",
    ] {
        theme.set_color("font_color", class, rgb(TEXT));
    }
    for name in ["font_hover_color", "font_pressed_color", "font_focus_color"] {
        theme.set_color(name, "Button", rgb(TEXT));
        theme.set_color(name, "CheckBox", rgb(TEXT));
        theme.set_color(name, "OptionButton", rgb(TEXT));
    }
    theme.set_color("font_disabled_color", "Button", rgb(0x8a8798));
    theme.set_color("font_disabled_color", "CheckBox", rgb(0x8a8798));
    theme.set_color("font_color", "LinkButton", rgb(ACCENT));
    theme.set_color("font_hover_color", "LinkButton", rgb(0xf2937b));
    theme.set_color("font_focus_color", "LinkButton", rgb(0xf2937b));
    for class in ["Button", "OptionButton"] {
        theme.set_stylebox("normal", class, &button_style(rgb(QUIET)));
        theme.set_stylebox("hover", class, &button_style(rgb(QUIET_HOVER)));
        theme.set_stylebox("pressed", class, &button_style(rgb(0x55587a)));
        theme.set_stylebox("disabled", class, &button_style(rgba(QUIET, 120)));
        theme.set_stylebox("focus", class, &focus_ring(10));
    }
    theme.set_stylebox("focus", "LinkButton", &focus_ring(4));
    // Boxes to tick are drawn bare, with the ring around them when they
    // have the focus.
    for name in ["normal", "hover", "pressed", "disabled", "hover_pressed"] {
        theme.set_stylebox(name, "CheckBox", &StyleBoxEmpty::new_gd());
    }
    theme.set_stylebox("focus", "CheckBox", &focus_ring(6));
    // Each a style of its own: a `Gd` shares the one it was cloned from.
    let field = |border: u32| {
        let mut style = style(rgb(DEEP), 10, 8.0);
        style.set_content_margin(Side::LEFT, 10.0);
        style.set_border_width_all(1);
        style.set_border_color(rgb(border));
        style
    };
    // A field of several lines looks like one of a line.
    for class in ["LineEdit", "TextEdit"] {
        theme.set_stylebox("normal", class, &field(LINE));
        theme.set_stylebox("focus", class, &field(ACCENT));
        theme.set_stylebox("read_only", class, &field(LINE));
        theme.set_color("font_color", class, rgb(TEXT));
        theme.set_color("font_readonly_color", class, rgb(SOFT));
        theme.set_color("caret_color", class, rgb(TEXT));
        theme.set_color("font_placeholder_color", class, rgb(0x7d7a8c));
        theme.set_color("selection_color", class, rgba(ACCENT, 140));
    }
    theme.set_stylebox("panel", "PopupMenu", &style(rgb(DEEP), 8, 6.0));
    theme.set_color("font_hover_color", "PopupMenu", rgb(PAPER));
    theme.set_stylebox("hover", "PopupMenu", &style(rgb(QUIET), 6, 4.0));
    // Thin bars, of the colour of the lines.
    for class in ["VScrollBar", "HScrollBar"] {
        theme.set_stylebox("scroll", class, &style(rgba(DEEP, 120), 4, 2.0));
        theme.set_stylebox("grabber", class, &style(rgb(LINE), 4, 3.0));
        theme.set_stylebox("grabber_highlight", class, &style(rgb(SOFT), 4, 3.0));
        theme.set_stylebox("grabber_pressed", class, &style(rgb(SOFT), 4, 3.0));
    }
    theme.set_color("font_color", "TooltipLabel", rgb(TEXT));
    theme.set_stylebox("panel", "TooltipPanel", &style(rgb(DEEP), 6, 8.0));
    theme
}

/// Gives a control its key, for the focus to come back to it.
pub fn keyed<T: Inherits<Control>>(mut control: Gd<T>, key: &str) -> Gd<T> {
    control
        .upcast_mut::<Control>()
        .set_meta(FOCUS, &key.to_variant());
    control
}

/// A label in a size and a colour, wrapping within its width.
pub fn text(content: &str, size: i32, color: u32) -> Gd<Label> {
    let mut label = Label::new_alloc();
    label.set_text(content);
    label.add_theme_font_size_override("font_size", size);
    label.add_theme_color_override("font_color", rgb(color));
    label.set_autowrap_mode(AutowrapMode::WORD_SMART);
    label.set_mouse_filter(MouseFilter::IGNORE);
    label
}

/// A label on one line, for a row: it keeps its width.
pub fn word(content: &str, size: i32, color: u32) -> Gd<Label> {
    let mut label = text(content, size, color);
    label.set_autowrap_mode(AutowrapMode::OFF);
    label
}

/// A heavy label: a title, a figure, the head of a column.
pub fn strong(content: &str, size: i32, color: u32) -> Gd<Label> {
    let mut label = word(content, size, color);
    label.set_theme_type_variation(STRONG);
    label
}

/// What waits to be seen: a red dot, the count in it when there is one
/// (`None`: something new).
pub fn badge(count: Option<usize>) -> Gd<PanelContainer> {
    let mut dot = PanelContainer::new_alloc();
    let mut look = StyleBoxFlat::new_gd();
    look.set_bg_color(rgb(BADGE));
    look.set_corner_radius_all(64);
    let (across, down) = if count.is_some() {
        (6.0, 0.0)
    } else {
        (5.0, 5.0)
    };
    look.set_content_margin(Side::LEFT, across);
    look.set_content_margin(Side::RIGHT, across);
    look.set_content_margin(Side::TOP, down);
    look.set_content_margin(Side::BOTTOM, down);
    dot.add_theme_stylebox_override("panel", &look);
    dot.set_mouse_filter(MouseFilter::IGNORE);
    if let Some(count) = count {
        let shown = if count > 99 {
            "99+".to_string()
        } else {
            count.to_string()
        };
        let mut label = strong(&shown, 13, 0xffffff);
        label.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
        label.set_custom_minimum_size(Vector2::new(10.0, 0.0));
        dot.add_child(&label);
    }
    dot
}

/// The same pinned to the top right corner of `control`: a count over
/// its edge, a dot just inside it.
pub fn pin_badge(control: &mut Gd<impl Inherits<Control>>, count: Option<usize>) {
    let (right, top) = if count.is_some() {
        (8.0, -4.0)
    } else {
        (-5.0, 7.0)
    };
    // Said to a screen reader, which sees no dot.
    let said = match count {
        Some(n) => trn!("a11y.waiting", n),
        None => t("a11y.new").to_string(),
    };
    control
        .upcast_mut::<Control>()
        .set_accessibility_description(&said);
    let mut dot = badge(count);
    dot.set_anchor(Side::LEFT, 1.0);
    dot.set_anchor(Side::RIGHT, 1.0);
    dot.set_offset(Side::LEFT, right);
    dot.set_offset(Side::RIGHT, right);
    dot.set_offset(Side::TOP, top);
    dot.set_h_grow_direction(godot::classes::control::GrowDirection::BEGIN);
    control.upcast_mut::<Control>().add_child(&dot);
}

/// A button that queues `action` when clicked.
pub fn button(caption: &str, enabled: bool, actions: &Actions, action: Action) -> Gd<Button> {
    let mut button = Button::new_alloc();
    button.set_text(caption);
    button.set_disabled(!enabled);
    button.set_focus_mode(FocusMode::ALL);
    let key = format!("{action:?}");
    let actions = actions.clone();
    button
        .signals()
        .pressed()
        .connect(move || actions.borrow_mut().push(action.clone()));
    keyed(button, &key)
}

/// Colours a button: its fill in each state, its words in all.
pub fn paint(button: &mut Gd<Button>, fill: u32, hover: u32, words: Color) {
    paint_sized(button, fill, hover, words, (16.0, 11.0));
}

/// A small button among others of a choice, lit once chosen.
pub fn chip(caption: &str, lit: bool, actions: &Actions, action: Action) -> Gd<Button> {
    let mut chip = button(caption, true, actions, action);
    chip.add_theme_font_size_override("font_size", 16);
    if lit {
        paint_sized(&mut chip, PAPER, PAPER, rgb(INK), (12.0, 5.0));
    } else {
        paint_sized(&mut chip, QUIET, QUIET_HOVER, rgb(TEXT), (12.0, 5.0));
    }
    chip
}

/// [`paint`], `margins` across and down around the words.
fn paint_sized(button: &mut Gd<Button>, fill: u32, hover: u32, words: Color, margins: (f32, f32)) {
    let style = |fill: Color| {
        let mut style = button_style(fill);
        style.set_content_margin(Side::LEFT, margins.0);
        style.set_content_margin(Side::RIGHT, margins.0);
        style.set_content_margin(Side::TOP, margins.1);
        style.set_content_margin(Side::BOTTOM, margins.1);
        style
    };
    for (name, colour) in [
        ("normal", rgb(fill)),
        ("hover", rgb(hover)),
        ("pressed", rgb(hover)),
        ("disabled", rgba(fill, 110)),
    ] {
        button.add_theme_stylebox_override(name, &style(colour));
    }
    for name in [
        "font_color",
        "font_hover_color",
        "font_pressed_color",
        "font_focus_color",
        "font_disabled_color",
    ] {
        button.add_theme_color_override(name, words);
    }
}

/// The page's main button: coral, bold, full width.
pub fn primary(caption: &str, enabled: bool, actions: &Actions, action: Action) -> Gd<Button> {
    let mut b = button(caption, enabled, actions, action);
    paint(&mut b, ACCENT, 0xd9604a, Color::WHITE);
    b.set_theme_type_variation(STRONG_BUTTON);
    b.add_theme_font_size_override("font_size", 19);
    b.set_h_size_flags(SizeFlags::EXPAND_FILL);
    b.set_meta(PRIMARY, &true.to_variant());
    b
}

/// A link that queues `action`.
pub fn link(caption: &str, size: i32, actions: &Actions, action: Action) -> Gd<LinkButton> {
    let mut link = LinkButton::new_alloc();
    link.set_text(caption);
    link.add_theme_font_size_override("font_size", size);
    link.set_focus_mode(FocusMode::ALL);
    let key = format!("{action:?}");
    let actions = actions.clone();
    link.signals()
        .pressed()
        .connect(move || actions.borrow_mut().push(action.clone()));
    keyed(link, &key)
}

/// A box to tick, queuing `action(ticked)`.
pub fn check(
    caption: &str,
    ticked: bool,
    actions: &Actions,
    action: impl Fn(bool) -> Action + 'static,
) -> Gd<CheckBox> {
    let mut check = CheckBox::new_alloc();
    check.set_text(caption);
    check.set_pressed_no_signal(ticked);
    check.set_focus_mode(FocusMode::ALL);
    let actions = actions.clone();
    check
        .signals()
        .toggled()
        .connect(move |on: bool| actions.borrow_mut().push(action(on)));
    keyed(check, &format!("check {caption}"))
}

/// A field to type in, with its label above: each change queues
/// `typed(text)`, Enter queues `submit`.
#[allow(clippy::too_many_arguments)]
pub fn field(
    parent: &mut Gd<VBoxContainer>,
    label: &str,
    value: &str,
    secret: bool,
    hint: &str,
    key: &str,
    actions: &Actions,
    typed: impl Fn(String) -> Action + 'static,
    submit: Option<Action>,
) -> Gd<LineEdit> {
    parent.add_child(&text(label, 14, SOFT));
    let edit = line_edit(value, secret, hint, key, actions, typed, submit);
    parent.add_child(&edit);
    edit
}

/// The line typed in of a field.
fn line_edit(
    value: &str,
    secret: bool,
    hint: &str,
    key: &str,
    actions: &Actions,
    typed: impl Fn(String) -> Action + 'static,
    submit: Option<Action>,
) -> Gd<LineEdit> {
    let mut edit = LineEdit::new_alloc();
    edit.set_text(value);
    edit.set_secret(secret);
    edit.set_placeholder(hint);
    edit.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let changes = actions.clone();
    edit.signals()
        .text_changed()
        .connect(move |text: GString| changes.borrow_mut().push(typed(text.to_string())));
    if let Some(submit) = submit {
        let enters = actions.clone();
        edit.signals()
            .text_submitted()
            .connect(move |_: GString| enters.borrow_mut().push(submit.clone()));
    }
    keyed(edit, key)
}

/// A password's field, with its label above and an eye beside it that
/// queues `toggle`: what is typed shows as dots, or as it is (`shown`),
/// to see what the keyboard gave. The eye takes the mouse only: Tab and
/// Enter go from the field to the form's button as they always did.
#[allow(clippy::too_many_arguments)]
pub fn password_field(
    parent: &mut Gd<VBoxContainer>,
    label: &str,
    value: &str,
    shown: bool,
    hint: &str,
    key: &str,
    actions: &Actions,
    typed: impl Fn(String) -> Action + 'static,
    submit: Option<Action>,
    toggle: Action,
) -> Gd<LineEdit> {
    parent.add_child(&text(label, 14, SOFT));
    let mut row = HBoxContainer::new_alloc();
    row.add_theme_constant_override("separation", 8);
    let edit = line_edit(value, !shown, hint, key, actions, typed, submit);
    row.add_child(&edit);
    let mut eye = Button::new_alloc();
    eye.set_flat(true);
    eye.set_focus_mode(FocusMode::NONE);
    eye.set_custom_minimum_size(Vector2::new(46.0, 40.0));
    let words = if shown {
        t("common.hide_password")
    } else {
        t("common.show_password")
    };
    eye.set_tooltip_text(words);
    eye.set_accessibility_name(words);
    eye.add_child(&eye_drawn(!shown));
    let actions = actions.clone();
    eye.signals()
        .pressed()
        .connect(move || actions.borrow_mut().push(toggle.clone()));
    row.add_child(&eye);
    parent.add_child(&row);
    edit
}

/// An eye, open, or struck through where what it would show is hidden
/// as dots: drawn in lines, in the middle of a button 46 × 40.
fn eye_drawn(struck: bool) -> Gd<Control> {
    use crate::hud_kit::{dot, line};
    let mut area = Control::new_alloc();
    area.set_mouse_filter(MouseFilter::IGNORE);
    let (cx, cy, half, open) = (23.0, 20.0, 13.0, 7.5);
    let lid = |sign: f32| -> Vec<Vector2> {
        (0..=16)
            .map(|k| {
                let a = k as f32 / 16.0;
                let x = cx - half + 2.0 * half * a;
                Vector2::new(x, cy + sign * open * (std::f32::consts::PI * a).sin())
            })
            .collect()
    };
    let colour = rgb(SOFT);
    area.add_child(&line(&lid(-1.0), 2.0, colour));
    area.add_child(&line(&lid(1.0), 2.0, colour));
    area.add_child(&dot(Vector2::new(cx, cy), 3.5, colour));
    if struck {
        area.add_child(&line(
            &[
                Vector2::new(cx - 11.0, cy + 10.0),
                Vector2::new(cx + 11.0, cy - 10.0),
            ],
            2.0,
            colour,
        ));
    }
    area
}

/// A field of several lines to write in (`height` pixels high), with its
/// label above: each change queues `typed(text)`. Read only (no
/// `typed`), it shows a long text that scrolls.
#[allow(clippy::too_many_arguments)]
pub fn text_area(
    parent: &mut Gd<VBoxContainer>,
    label: &str,
    value: &str,
    hint: &str,
    key: &str,
    height: f32,
    actions: &Actions,
    typed: Option<Box<dyn Fn(String) -> Action>>,
) -> Gd<TextEdit> {
    if !label.is_empty() {
        parent.add_child(&text(label, 14, SOFT));
    }
    let mut edit = TextEdit::new_alloc();
    edit.set_text(value);
    edit.set_placeholder(hint);
    edit.set_line_wrapping_mode(LineWrappingMode::BOUNDARY);
    edit.set_custom_minimum_size(Vector2::new(0.0, height));
    edit.set_h_size_flags(SizeFlags::EXPAND_FILL);
    match typed {
        Some(typed) => {
            let changes = actions.clone();
            let read = edit.clone();
            edit.signals().text_changed().connect(move || {
                changes
                    .borrow_mut()
                    .push(typed(read.get_text().to_string()))
            });
        }
        None => {
            edit.set_editable(false);
            edit.add_theme_font_size_override("font_size", 13);
        }
    }
    let edit = keyed(edit, key);
    parent.add_child(&edit);
    edit
}

/// Left and Right stay in a row of tabs: its ends lead nowhere (Godot
/// would find something further, out of the row).
pub fn end_stops(row: &Gd<HBoxContainer>) {
    let focusable: Vec<Gd<Control>> = row
        .get_children()
        .iter_shared()
        .filter_map(|child| child.try_cast::<Control>().ok())
        .filter(|control| control.get_focus_mode() == FocusMode::ALL)
        .collect();
    let here = godot::builtin::NodePath::from(".");
    if let Some(mut first) = focusable.first().cloned() {
        first.set_focus_neighbor(Side::LEFT, &here);
    }
    if let Some(mut last) = focusable.last().cloned() {
        last.set_focus_neighbor(Side::RIGHT, &here);
    }
}

/// A row of things side by side.
pub fn row() -> Gd<HBoxContainer> {
    let mut row = HBoxContainer::new_alloc();
    row.add_theme_constant_override("separation", 10);
    row
}

/// A column of things.
pub fn column(separation: i32) -> Gd<VBoxContainer> {
    let mut column = VBoxContainer::new_alloc();
    column.add_theme_constant_override("separation", separation);
    column
}

/// What pushes the rest of a row to its end.
pub fn spring() -> Gd<Control> {
    let mut spring = Control::new_alloc();
    spring.set_h_size_flags(SizeFlags::EXPAND_FILL);
    spring.set_mouse_filter(MouseFilter::IGNORE);
    spring
}

/// An ink panel, `alpha` see-through, around `inside`.
pub fn boxed(inside: &Gd<impl Inherits<Node>>, alpha: u8, margin: f32) -> Gd<PanelContainer> {
    let mut panel = PanelContainer::new_alloc();
    let mut look = style(rgba(INK, alpha), 16, margin);
    look.set_content_margin(Side::LEFT, margin + 6.0);
    look.set_content_margin(Side::RIGHT, margin + 6.0);
    panel.add_theme_stylebox_override("panel", &look);
    panel.add_child(inside);
    panel
}

/// How far the focus ring is drawn outside what has the focus.
const RING_OUT: i32 = 3;

/// A column that scrolls when it is longer than its room (the wheel, a
/// finger, the focus it follows), with no bar beside it. What scrolls is
/// cut at its edges, and the focus ring, drawn outside what has the
/// focus, was cut with it on a button at an edge (the top of a card
/// chosen, the owner's report of 2026-12-14): the column keeps room for
/// the ring all round, and the scroll reaches as far out of its place,
/// so that the column is where it was. Its room, as a size asked of
/// what this gives, is the column's.
pub fn scrolled(inside: &Gd<impl Inherits<Control>>) -> Gd<MarginContainer> {
    use godot::classes::scroll_container::ScrollMode;
    let room = RING_OUT + 1;
    let mut kept = MarginContainer::new_alloc();
    kept.set_mouse_filter(MouseFilter::IGNORE);
    // As the column would be in the scroll: as high as its room if it
    // asks for it.
    let column: Gd<Control> = inside.clone().upcast();
    kept.set_h_size_flags(column.get_h_size_flags());
    kept.set_v_size_flags(column.get_v_size_flags());
    kept.add_child(&column);
    let mut scroll = ScrollContainer::new_alloc();
    scroll.set_horizontal_scroll_mode(ScrollMode::DISABLED);
    scroll.set_vertical_scroll_mode(ScrollMode::SHOW_NEVER);
    scroll.set_follow_focus(true);
    scroll.set_v_size_flags(SizeFlags::EXPAND_FILL);
    scroll.set_h_size_flags(SizeFlags::EXPAND_FILL);
    scroll.add_child(&kept);
    let mut place = MarginContainer::new_alloc();
    place.set_mouse_filter(MouseFilter::IGNORE);
    place.set_v_size_flags(SizeFlags::EXPAND_FILL);
    place.set_h_size_flags(SizeFlags::EXPAND_FILL);
    for side in ["left", "top", "right", "bottom"] {
        let name = format!("margin_{side}");
        kept.add_theme_constant_override(&name, room);
        place.add_theme_constant_override(&name, -room);
    }
    place.add_child(&scroll);
    place
}

/// The world behind the menus, blurred and dimmed with ink: the pages
/// read on it as on frosted glass.
pub fn backdrop() -> Gd<ColorRect> {
    let mut shader = Shader::new_gd();
    shader.set_code(
        "shader_type canvas_item;
uniform sampler2D screen : hint_screen_texture, filter_linear_mipmap;
uniform vec4 tint : source_color;
// The window's picture kept as the light is: the screen read and the
// tint are light then, and are mixed as a file keeps colours all the
// same, which is how the ink was chosen.
uniform bool as_light = false;
// (`light` is a shader's own word.)
vec3 as_kept(vec3 l) {
    l = max(l, vec3(0.0));
    return mix(l * 12.92, 1.055 * pow(l, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, l));
}
vec3 as_lit(vec3 k) {
    return mix(k / 12.92, pow((k + 0.055) / 1.055, vec3(2.4)), step(0.04045, k));
}
void fragment() {
    vec2 px = SCREEN_PIXEL_SIZE * 6.0;
    vec3 sum = vec3(0.0);
    for (int x = -1; x <= 1; x++) {
        for (int y = -1; y <= 1; y++) {
            sum += textureLod(screen, SCREEN_UV + vec2(float(x), float(y)) * px, 3.0).rgb;
        }
    }
    vec3 world = sum / 9.0;
    if (as_light) {
        COLOR = vec4(as_lit(mix(as_kept(world), as_kept(tint.rgb), tint.a)), 1.0);
    } else {
        COLOR = vec4(mix(world, tint.rgb, tint.a), 1.0);
    }
}",
    );
    let mut material = ShaderMaterial::new_gd();
    material.set_shader(&shader);
    // The shader mixes it as a file keeps colours: as see-through as said.
    let [_, r, g, b] = INK.to_be_bytes();
    material.set_shader_parameter("tint", &Color::from_rgba8(r, g, b, 115).to_variant());
    material.set_shader_parameter("as_light", &is_light().to_variant());
    let mut rect = ColorRect::new_alloc();
    rect.set_anchors_preset(LayoutPreset::FULL_RECT);
    rect.set_mouse_filter(MouseFilter::IGNORE);
    rect.set_material(&material);
    rect
}

/// The frame of an account's pages: the bar at the top (filled by the
/// page's builder), the page under it, a thin line at the foot.
pub struct Shell {
    pub root: Gd<Control>,
    pub bar: Gd<HBoxContainer>,
    /// What the page holds: scrolling, unless the page scrolls what it
    /// wants itself.
    pub body: Gd<VBoxContainer>,
    pub footer: Gd<HBoxContainer>,
    margins: Gd<MarginContainer>,
    /// The page keeps to the left of the screen (the locker: the rider
    /// stands on the right).
    left: bool,
}

impl Shell {
    pub fn new(scrolls: bool, left: bool) -> Self {
        let mut root = Control::new_alloc();
        root.set_anchors_preset(LayoutPreset::FULL_RECT);
        root.set_mouse_filter(MouseFilter::IGNORE);
        let mut whole = column(0);
        whole.set_anchors_preset(LayoutPreset::FULL_RECT);
        whole.set_mouse_filter(MouseFilter::IGNORE);
        // The bar, across the screen.
        let mut bar_panel = PanelContainer::new_alloc();
        let mut look = style(rgba(INK, 235), 0, 10.0);
        look.set_content_margin(Side::LEFT, 28.0);
        look.set_content_margin(Side::RIGHT, 28.0);
        bar_panel.add_theme_stylebox_override("panel", &look);
        let mut bar = row();
        bar.add_theme_constant_override("separation", 8);
        bar.set_custom_minimum_size(Vector2::new(0.0, 48.0));
        bar_panel.add_child(&bar);
        whole.add_child(&bar_panel);
        // The page.
        let mut margins = MarginContainer::new_alloc();
        margins.set_v_size_flags(SizeFlags::EXPAND_FILL);
        margins.set_mouse_filter(MouseFilter::IGNORE);
        let mut body = column(18);
        body.set_h_size_flags(SizeFlags::EXPAND_FILL);
        body.set_v_size_flags(SizeFlags::EXPAND_FILL);
        if scrolls {
            margins.add_child(&scrolled(&body));
        } else {
            margins.add_child(&body);
        }
        // In a holder that takes no notice of how wide the page wants to
        // be: a page wider than the screen goes past its right edge, and
        // never pushes the bar's last buttons ("Quitter") off it.
        let mut holder = Control::new_alloc();
        holder.set_v_size_flags(SizeFlags::EXPAND_FILL);
        holder.set_h_size_flags(SizeFlags::EXPAND_FILL);
        holder.set_mouse_filter(MouseFilter::IGNORE);
        margins.set_anchors_preset(LayoutPreset::FULL_RECT);
        holder.add_child(&margins);
        whole.add_child(&holder);
        // The foot: on a strip of ink where the world is not blurred
        // behind it, for its words to be read on the boards.
        let mut foot = PanelContainer::new_alloc();
        let mut look = style(rgba(INK, if left { 200 } else { 0 }), 0, 6.0);
        look.set_content_margin(Side::LEFT, 28.0);
        look.set_content_margin(Side::RIGHT, 28.0);
        foot.add_theme_stylebox_override("panel", &look);
        let mut footer = row();
        footer.add_theme_constant_override("separation", 14);
        foot.add_child(&footer);
        whole.add_child(&foot);
        root.add_child(&whole);
        Self {
            root,
            bar,
            body,
            footer,
            margins,
            left,
        }
    }

    /// Lays the page out in a picture `size` big: as wide as the screen,
    /// up to a width it keeps to on a wide one; a page that wants more
    /// (the HUD's, with its picture of the screen) takes it from the
    /// margins, down to `SNUG`.
    pub fn place(&mut self, size: Vector2) {
        const SNUG: f32 = 12.0;
        let (left, right) = if self.left {
            (40.0, (size.x - 40.0 - 560.0).max(40.0))
        } else {
            let wanted = self.body.get_combined_minimum_size().x;
            let side = ((size.x - PAGE_WIDTH) / 2.0)
                .max(40.0)
                .min(((size.x - wanted) / 2.0).max(SNUG));
            (side, side)
        };
        for (side, margin) in [
            ("left", left),
            ("right", right),
            ("top", 26.0),
            ("bottom", 8.0),
        ] {
            self.margins
                .add_theme_constant_override(&format!("margin_{side}"), margin as i32);
        }
    }
}

/// A panel in the middle of the screen, for what comes before an account
/// (the server, logging in, asking for one) and for what stops it all (an
/// update, a route loading): the name of the game, a title, a subtitle,
/// what the screen holds (scrolling on a small screen), and a last line.
pub struct Panel {
    pub root: Gd<Control>,
    pub body: Gd<VBoxContainer>,
    pub footer: Gd<HBoxContainer>,
    scroll: Gd<MarginContainer>,
    /// How wide it is.
    width: f32,
    /// How high its body wanted to be when last placed: until it wants
    /// the same twice, its words have not been laid out at their width
    /// (a label that wraps is as high as a column of letters before), and
    /// it is not shown.
    wanted: Option<f32>,
    settled: bool,
}

impl Panel {
    pub fn new(title: &str, subtitle: &str) -> Self {
        Self::wide(title, subtitle, PANEL_WIDTH)
    }

    /// A panel `width` wide: one that holds more to read than a form.
    pub fn wide(title: &str, subtitle: &str, width: f32) -> Self {
        let mut root = CenterContainer::new_alloc();
        root.set_anchors_preset(LayoutPreset::FULL_RECT);
        root.set_mouse_filter(MouseFilter::IGNORE);
        let mut inside = column(6);
        inside.set_custom_minimum_size(Vector2::new(width, 0.0));
        // On paper, the Accueil's column says the name.
        if !on_paper() {
            let mut name = strong("Rustine", 16, ACCENT);
            name.add_theme_constant_override("outline_size", 0);
            inside.add_child(&name);
        }
        let mut title = text(title, 30, TEXT);
        title.set_theme_type_variation(STRONG);
        inside.add_child(&title);
        if !subtitle.is_empty() {
            inside.add_child(&text(subtitle, 18, SOFT));
        }
        let mut body = column(10);
        body.set_h_size_flags(SizeFlags::EXPAND_FILL);
        let mut scroll = scrolled(&body);
        scroll.set_custom_minimum_size(Vector2::new(width, 0.0));
        inside.add_child(&scroll);
        let mut footer = row();
        footer.add_theme_constant_override("separation", 14);
        inside.add_child(&footer);
        let mut panel = boxed(&inside, 232, 30.0);
        if on_paper() {
            // Laid on the Accueil's cream, no card.
            panel.add_theme_stylebox_override("panel", &StyleBoxEmpty::new_gd());
        } else {
            let mut look = style(rgba(INK, 232), 18, 30.0);
            look.set_shadow_color(Color::from_rgba8(0, 0, 0, 70));
            look.set_shadow_size(28);
            look.set_shadow_offset(Vector2::new(0.0, 8.0));
            panel.add_theme_stylebox_override("panel", &look);
        }
        root.add_child(&panel);
        // Shown once it has its size.
        root.set_modulate(Color::from_rgba(1.0, 1.0, 1.0, 0.0));
        Self {
            root: root.upcast(),
            body,
            footer,
            scroll,
            width,
            wanted: None,
            settled: false,
        }
    }

    /// Fits the panel in a picture `size` big, once filled: a long form on
    /// a small screen scrolls rather than leaving it.
    pub fn place(&mut self, size: Vector2) {
        self.fit((size.y - 260.0).max(160.0));
    }

    /// Whether it is shown: its words laid out at their width.
    pub fn is_settled(&self) -> bool {
        self.settled
    }

    /// How wide it is.
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Fits the panel in `room` of height: what it holds beyond scrolls.
    pub fn fit(&mut self, room: f32) {
        let wanted = self.body.get_combined_minimum_size().y;
        self.scroll
            .set_custom_minimum_size(Vector2::new(self.width, wanted.min(room)));
        if !self.settled && self.wanted == Some(wanted) {
            self.settled = true;
            self.root.set_modulate(Color::WHITE);
        }
        self.wanted = Some(wanted);
    }
}

/// The frame a screen is drawn in.
pub enum Frame {
    Shell(Shell),
    Panel(Panel),
    /// A route on its way: its poster (`screens/loading.rs`).
    Poster(Box<super::screens::loading::Poster>),
    /// Before an account: the Accueil, around a panel (`splash.rs`).
    Splash(Box<super::splash::Splash>),
}

impl Frame {
    pub fn root(&self) -> Gd<Control> {
        match self {
            Frame::Shell(shell) => shell.root.clone(),
            Frame::Panel(panel) => panel.root.clone(),
            Frame::Poster(poster) => poster.root.clone(),
            Frame::Splash(splash) => splash.root.clone(),
        }
    }

    pub fn footer(&mut self) -> &mut Gd<HBoxContainer> {
        match self {
            Frame::Shell(shell) => &mut shell.footer,
            Frame::Panel(panel) => &mut panel.footer,
            Frame::Poster(poster) => &mut poster.footer,
            Frame::Splash(splash) => &mut splash.panel.footer,
        }
    }

    pub fn place(&mut self, size: Vector2) {
        match self {
            Frame::Shell(shell) => shell.place(size),
            Frame::Panel(panel) => panel.place(size),
            Frame::Poster(poster) => poster.place(size),
            Frame::Splash(splash) => splash.place(size),
        }
    }

    /// Whether it is shown at its size: a panel, and the Accueil's, once
    /// its words are laid out; anything else at once.
    pub fn settled(&self) -> bool {
        match self {
            Frame::Panel(panel) => panel.settled,
            Frame::Splash(splash) => splash.panel.is_settled(),
            _ => true,
        }
    }
}

/// The root the menus hang from: the whole picture.
pub fn full() -> Gd<Control> {
    let mut root = Control::new_alloc();
    root.set_anchors_preset(LayoutPreset::FULL_RECT);
    root.set_mouse_filter(MouseFilter::IGNORE);
    root
}
