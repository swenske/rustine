//! Riders' pictures, round: the one their account has (`Avatars`, made
//! into a texture once), else the first letter of their name on a colour
//! of their own; and a rider as a button that opens their card.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use godot::builtin::{Color, PackedByteArray, Side, Vector2};
use godot::classes::canvas_item::ClipChildrenMode;
use godot::classes::control::{LayoutPreset, MouseFilter, SizeFlags};
use godot::classes::texture_rect::{ExpandMode, StretchMode};
use godot::classes::{
    Button, Control, HBoxContainer, Image, ImageTexture, Label, Panel, TextureRect,
};
use godot::global::{HorizontalAlignment, VerticalAlignment};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::tr;
use rustine_net::social::Rider;

use super::super::Action;
use super::super::ui::{Actions, QUIET_HOVER, button, rgb, style};
use super::Context;

thread_local! {
    /// The textures made of the pictures, by user name, with the picture
    /// they were made of.
    static TEXTURES: RefCell<HashMap<String, (usize, Gd<ImageTexture>)>> =
        RefCell::new(HashMap::new());
}

/// Lets the pictures go, while Godot is still there to take them back:
/// what a thread keeps is let go when the library is unloaded, after
/// Godot has stopped, which a texture cannot be then.
pub fn forget() {
    TEXTURES.with_borrow_mut(HashMap::clear);
}

/// The texture of a rider's picture, made once.
fn texture(username: &str, png: &Arc<Vec<u8>>) -> Option<Gd<ImageTexture>> {
    let made_of = Arc::as_ptr(png) as usize;
    TEXTURES.with_borrow_mut(|textures| {
        if let Some((of, texture)) = textures.get(username)
            && *of == made_of
        {
            return Some(texture.clone());
        }
        let mut image = Image::new_gd();
        if image.load_png_from_buffer(&PackedByteArray::from(png.as_slice()))
            != godot::global::Error::OK
        {
            return None;
        }
        let texture = ImageTexture::create_from_image(&image)?;
        textures.insert(username.to_string(), (made_of, texture.clone()));
        Some(texture)
    })
}

/// A colour of a rider's own, from their user name.
fn colour_of(username: &str) -> Color {
    const COLOURS: [u32; 8] = [
        0xe76f51, 0x2a9d8f, 0x3a86ff, 0x6a4c93, 0xef476f, 0x80b918, 0xf4a261, 0x264653,
    ];
    let sum = username
        .bytes()
        .fold(0usize, |sum, b| sum * 31 + usize::from(b));
    rgb(COLOURS[sum % COLOURS.len()])
}

/// `username`'s picture in a circle `size` across, else the first letter
/// of `name`.
pub fn avatar(context: &Context, username: &str, name: &str, size: f32) -> Gd<Control> {
    let picture = context
        .menus
        .avatars
        .png(username)
        .and_then(|png| texture(username, png));
    circle(username, name, size, picture)
}

/// A rider this computer remembers, for their card: the picture kept for
/// it, else the first letter of their name.
pub fn remembered(rider: &rustine_game::riders::Rider, size: f32) -> Gd<Control> {
    // Their server's name with theirs: the same name may be someone
    // else's on another server.
    let key = format!("{} {}", rider.server, rider.username);
    let picture = rider.picture.as_ref().and_then(|png| texture(&key, png));
    circle(&rider.username, rider.name(), size, picture)
}

/// `picture` in a circle `size` across, else the first letter of `name`,
/// on `username`'s colour.
fn circle(username: &str, name: &str, size: f32, picture: Option<Gd<ImageTexture>>) -> Gd<Control> {
    let mut circle = Panel::new_alloc();
    circle.set_accessibility_name(&tr!("a11y.picture_of", name = name));
    circle.set_custom_minimum_size(Vector2::new(size, size));
    // Round in a row or a column, whatever its height or width.
    circle.set_v_size_flags(SizeFlags::SHRINK_CENTER);
    circle.set_h_size_flags(SizeFlags::SHRINK_CENTER);
    circle.set_mouse_filter(MouseFilter::IGNORE);
    circle.add_theme_stylebox_override(
        "panel",
        &style(colour_of(username), (size / 2.0) as i32, 0.0),
    );
    // What is inside keeps to the circle.
    circle.set_clip_children_mode(ClipChildrenMode::AND_DRAW);
    match picture {
        Some(picture) => {
            let mut shown = TextureRect::new_alloc();
            shown.set_texture(&picture);
            shown.set_expand_mode(ExpandMode::IGNORE_SIZE);
            shown.set_stretch_mode(StretchMode::KEEP_ASPECT_COVERED);
            shown.set_mouse_filter(MouseFilter::IGNORE);
            circle.add_child(&shown);
            shown.set_anchors_preset(LayoutPreset::FULL_RECT);
        }
        None => {
            let initial: String = name
                .trim()
                .chars()
                .take(1)
                .flat_map(char::to_uppercase)
                .collect();
            let mut letter = Label::new_alloc();
            letter.set_text(&initial);
            letter.add_theme_font_size_override("font_size", (size * 0.5) as i32);
            letter.add_theme_color_override("font_color", Color::WHITE);
            letter.set_horizontal_alignment(HorizontalAlignment::CENTER);
            letter.set_vertical_alignment(VerticalAlignment::CENTER);
            letter.set_mouse_filter(MouseFilter::IGNORE);
            circle.add_child(&letter);
            letter.set_anchors_preset(LayoutPreset::FULL_RECT);
        }
    }
    circle.upcast()
}

/// A rider as a button: their picture, their flag, their name; a click
/// opens their card where the server keeps profiles.
pub fn rider_button(
    context: &Context,
    rider: &Rider,
    size: i32,
    colour: u32,
    actions: &Actions,
) -> Gd<Button> {
    let mut b = button("", true, actions, Action::Card(rider.username.clone()));
    b.set_accessibility_name(&rider.display_name);
    b.set_disabled(!context.menus.takes_profiles());
    b.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let bare = Color::from_rgba(0.0, 0.0, 0.0, 0.0);
    for (state, fill) in [
        ("normal", bare),
        ("hover", rgb(QUIET_HOVER)),
        ("pressed", rgb(QUIET_HOVER)),
        ("disabled", bare),
        ("focus", bare),
    ] {
        b.add_theme_stylebox_override(state, &style(fill, 8, 2.0));
    }
    let mut inside = HBoxContainer::new_alloc();
    inside.add_theme_constant_override("separation", 8);
    inside.set_mouse_filter(MouseFilter::IGNORE);
    let across = size as f32 * 1.6;
    inside.add_child(&avatar(
        context,
        &rider.username,
        &rider.display_name,
        across,
    ));
    if let Some(flag) = rider.country.as_deref().and_then(crate::flags::flag) {
        let mut picture = TextureRect::new_alloc();
        picture.set_texture(&flag);
        picture.set_expand_mode(ExpandMode::IGNORE_SIZE);
        picture.set_stretch_mode(StretchMode::KEEP_ASPECT_CENTERED);
        picture.set_custom_minimum_size(Vector2::new(21.0, 14.0));
        picture.set_mouse_filter(MouseFilter::IGNORE);
        inside.add_child(&picture);
    }
    let mut name = super::super::ui::word(&rider.display_name, size, colour);
    name.set_clip_text(true);
    name.set_text_overrun_behavior(godot::classes::text_server::OverrunBehavior::TRIM_ELLIPSIS);
    name.set_h_size_flags(SizeFlags::EXPAND_FILL);
    name.set_vertical_alignment(VerticalAlignment::CENTER);
    inside.add_child(&name);
    b.add_child(&inside);
    inside.set_anchors_preset(LayoutPreset::FULL_RECT);
    for (side, offset) in [
        (Side::LEFT, 4.0),
        (Side::TOP, 2.0),
        (Side::RIGHT, -4.0),
        (Side::BOTTOM, -2.0),
    ] {
        inside.set_offset(side, offset);
    }
    b.set_custom_minimum_size(Vector2::new(0.0, across + 4.0));
    b
}
