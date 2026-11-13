//! The look of the menus, the Bevy game's: warm paper, dark ink, a coral
//! accent, egui's fonts; the card every screen is drawn in, and what it is
//! made of. What the player does with it goes into a queue of
//! [`Action`]s, taken in every frame.

use std::cell::RefCell;
use std::rc::Rc;

use godot::builtin::{Color, GString, PackedByteArray, Vector2};
use godot::classes::control::{LayoutPreset, SizeFlags};
use godot::classes::text_server::AutowrapMode;
use godot::classes::{
    Button, CheckBox, Control, FontFile, HBoxContainer, Label, LineEdit, LinkButton,
    PanelContainer, ScrollContainer, StyleBoxFlat, Theme, VBoxContainer,
};
use godot::obj::{Gd, NewAlloc, NewGd};

use super::Action;

pub const PAPER: u32 = 0xfbf5ea;
pub const INK: u32 = 0x2b2d42;
pub const ACCENT: u32 = 0xe76f51;
pub const MUTED: u32 = 0x8d867a;
pub const ERROR: u32 = 0xc0392b;
/// Where what is found on the bike shows.
pub const FOUND: u32 = 0x2a9d8f;

pub fn rgb(hex: u32) -> Color {
    let [_, r, g, b] = hex.to_be_bytes();
    Color::from_rgba8(r, g, b, 255)
}

/// What the player did, waiting to be taken in.
pub type Actions = Rc<RefCell<Vec<Action>>>;

fn font(bytes: &[u8]) -> Gd<FontFile> {
    let mut font = FontFile::new_gd();
    font.set_data(&PackedByteArray::from(bytes));
    font
}

fn panel_style(fill: u32, radius: i32, margin: f32) -> Gd<StyleBoxFlat> {
    let mut style = StyleBoxFlat::new_gd();
    style.set_bg_color(rgb(fill));
    style.set_corner_radius_all(radius);
    style.set_content_margin_all(margin);
    style
}

fn button_style(fill: u32) -> Gd<StyleBoxFlat> {
    let mut style = panel_style(fill, 10, 9.0);
    style.set_content_margin(godot::builtin::Side::LEFT, 16.0);
    style.set_content_margin(godot::builtin::Side::RIGHT, 16.0);
    style
}

/// The menus' theme: egui's Ubuntu Light (and its symbols), ink on
/// paper, rounded widgets.
pub fn theme() -> Gd<Theme> {
    let mut light = font(epaint_default_fonts::UBUNTU_LIGHT);
    let mut fallbacks = godot::builtin::Array::new();
    fallbacks
        .push(&font(epaint_default_fonts::NOTO_EMOJI_REGULAR).upcast::<godot::classes::Font>());
    fallbacks.push(&font(epaint_default_fonts::EMOJI_ICON).upcast::<godot::classes::Font>());
    light.set_fallbacks(&fallbacks);
    let mut theme = Theme::new_gd();
    theme.set_default_font(&light);
    theme.set_default_font_size(18);
    for class in [
        "Label",
        "Button",
        "LinkButton",
        "CheckBox",
        "LineEdit",
        "OptionButton",
    ] {
        theme.set_color("font_color", class, rgb(INK));
    }
    theme.set_color("font_hover_color", "Button", rgb(INK));
    theme.set_color("font_pressed_color", "Button", rgb(INK));
    theme.set_color("font_disabled_color", "Button", rgb(MUTED));
    theme.set_color("font_color", "LinkButton", rgb(ACCENT));
    theme.set_color("font_hover_color", "LinkButton", rgb(ACCENT));
    theme.set_stylebox("normal", "Button", &button_style(0xf0e6d4));
    theme.set_stylebox("hover", "Button", &button_style(0xe8dcc6));
    theme.set_stylebox("pressed", "Button", &button_style(0xdfd0b6));
    theme.set_stylebox("disabled", "Button", &button_style(0xf3ede2));
    theme.set_stylebox("focus", "Button", &godot::classes::StyleBoxEmpty::new_gd());
    // Boxes to tick are drawn bare, as egui draws them.
    for name in [
        "normal",
        "hover",
        "pressed",
        "disabled",
        "focus",
        "hover_pressed",
    ] {
        theme.set_stylebox(name, "CheckBox", &godot::classes::StyleBoxEmpty::new_gd());
    }
    // Each a style of its own: a `Gd` shares the one it was cloned from.
    let field = |border: u32| {
        let mut style = panel_style(0xfffdf8, 10, 8.0);
        style.set_content_margin(godot::builtin::Side::LEFT, 10.0);
        style.set_border_width_all(1);
        style.set_border_color(rgb(border));
        style
    };
    theme.set_stylebox("normal", "LineEdit", &field(0xd9cfbf));
    theme.set_stylebox("focus", "LineEdit", &field(ACCENT));
    theme.set_color("caret_color", "LineEdit", rgb(INK));
    theme.set_color("font_placeholder_color", "LineEdit", rgb(0xb9b1a2));
    theme.set_color("selection_color", "LineEdit", rgb(ACCENT));
    theme
}

/// A label in a size and a colour, wrapping within its width.
pub fn text(content: &str, size: i32, color: u32) -> Gd<Label> {
    let mut label = Label::new_alloc();
    label.set_text(content);
    label.add_theme_font_size_override("font_size", size);
    label.add_theme_color_override("font_color", rgb(color));
    label.set_autowrap_mode(AutowrapMode::WORD_SMART);
    label
}

/// A label on one line, for a row: it keeps its width.
pub fn word(content: &str, size: i32, color: u32) -> Gd<Label> {
    let mut label = text(content, size, color);
    label.set_autowrap_mode(AutowrapMode::OFF);
    label
}

/// A button that queues `action` when clicked.
pub fn button(caption: &str, enabled: bool, actions: &Actions, action: Action) -> Gd<Button> {
    let mut button = Button::new_alloc();
    button.set_text(caption);
    button.set_disabled(!enabled);
    let actions = actions.clone();
    button
        .signals()
        .pressed()
        .connect(move || actions.borrow_mut().push(action.clone()));
    button
}

/// The screen's main button: coral, full width.
pub fn primary(caption: &str, enabled: bool, actions: &Actions, action: Action) -> Gd<Button> {
    let mut b = button(caption, enabled, actions, action);
    // Each a style of its own: a `Gd` shares the one it was cloned from.
    let style = |fill: u32| {
        let mut style = button_style(fill);
        style.set_content_margin(godot::builtin::Side::TOP, 11.0);
        style.set_content_margin(godot::builtin::Side::BOTTOM, 11.0);
        style
    };
    for (name, fill) in [
        ("normal", ACCENT),
        ("hover", 0xd9604a),
        ("pressed", 0xd9604a),
        ("disabled", 0xeab3a6),
    ] {
        b.add_theme_stylebox_override(name, &style(fill));
    }
    for name in [
        "font_color",
        "font_hover_color",
        "font_pressed_color",
        "font_disabled_color",
    ] {
        b.add_theme_color_override(name, Color::WHITE);
    }
    b.set_h_size_flags(SizeFlags::EXPAND_FILL);
    b
}

/// A link that queues `action`.
pub fn link(caption: &str, size: i32, actions: &Actions, action: Action) -> Gd<LinkButton> {
    let mut link = LinkButton::new_alloc();
    link.set_text(caption);
    link.add_theme_font_size_override("font_size", size);
    let actions = actions.clone();
    link.signals()
        .pressed()
        .connect(move || actions.borrow_mut().push(action.clone()));
    link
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
    let actions = actions.clone();
    check
        .signals()
        .toggled()
        .connect(move |on: bool| actions.borrow_mut().push(action(on)));
    check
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
    actions: &Actions,
    typed: impl Fn(String) -> Action + 'static,
    submit: Option<Action>,
) -> Gd<LineEdit> {
    parent.add_child(&text(label, 14, MUTED));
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
    parent.add_child(&edit);
    edit
}

/// A row of things side by side.
pub fn row() -> Gd<HBoxContainer> {
    let mut row = HBoxContainer::new_alloc();
    row.add_theme_constant_override("separation", 10);
    row
}

/// The card a screen is drawn in, on the left of the picture: the name
/// of the game, a title, a subtitle, what the screen holds (scrolling on
/// a small screen), and a last line (the footer's).
pub struct Card {
    pub root: Gd<PanelContainer>,
    pub body: Gd<VBoxContainer>,
    pub footer: Gd<HBoxContainer>,
    scroll: Gd<ScrollContainer>,
}

impl Card {
    pub fn new(title: &str, subtitle: &str) -> Self {
        let mut style = panel_style(PAPER, 18, 32.0);
        style.set_shadow_color(Color::from_rgba8(0, 0, 0, 60));
        style.set_shadow_size(28);
        style.set_shadow_offset(Vector2::new(0.0, 8.0));
        let mut root = PanelContainer::new_alloc();
        root.add_theme_stylebox_override("panel", &style);
        let mut column = VBoxContainer::new_alloc();
        column.add_theme_constant_override("separation", 6);
        column.set_custom_minimum_size(Vector2::new(440.0, 0.0));
        let mut name = text("Rustine", 16, ACCENT);
        name.add_theme_constant_override("outline_size", 0);
        column.add_child(&name);
        column.add_child(&text(title, 30, INK));
        if !subtitle.is_empty() {
            column.add_child(&text(subtitle, 18, MUTED));
        }
        let mut scroll = ScrollContainer::new_alloc();
        scroll.set_horizontal_scroll_mode(godot::classes::scroll_container::ScrollMode::DISABLED);
        scroll.set_custom_minimum_size(Vector2::new(440.0, 0.0));
        let mut body = VBoxContainer::new_alloc();
        body.add_theme_constant_override("separation", 10);
        body.set_h_size_flags(SizeFlags::EXPAND_FILL);
        scroll.add_child(&body);
        column.add_child(&scroll);
        let mut footer = HBoxContainer::new_alloc();
        footer.add_theme_constant_override("separation", 14);
        column.add_child(&footer);
        root.add_child(&column);
        Self {
            root,
            body,
            footer,
            scroll,
        }
    }

    /// Lays the card out in a picture `size` big, left of the middle, once
    /// filled: a long form on a small screen scrolls rather than leaving
    /// it.
    pub fn place(&mut self, size: Vector2) {
        let room = (size.y - 240.0).max(160.0);
        let wanted = self.body.get_combined_minimum_size().y;
        self.scroll
            .set_custom_minimum_size(Vector2::new(440.0, wanted.min(room)));
        let wanted = self.root.get_combined_minimum_size();
        self.root.set_size(wanted);
        self.root
            .set_position(Vector2::new(72.0, ((size.y - wanted.y) / 2.0).max(8.0)));
    }
}

/// The root the menus hang from: the whole picture.
pub fn full() -> Gd<Control> {
    let mut root = Control::new_alloc();
    root.set_anchors_preset(LayoutPreset::FULL_RECT);
    root.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
    root
}
