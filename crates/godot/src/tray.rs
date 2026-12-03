//! The game's icon in the notification area, from the Accueil on: a left
//! click brings the game to the front, a right click opens a menu of the
//! system's (open Rustine, switch user, quit it). Godot's status
//! indicator on Windows; on Linux, where Godot 4.7 draws none, the
//! desktop's (`sni.rs`), where it shows one. With the icon,
//! the window's cross no longer quits by itself: the game hears it
//! ([`Ask::Cross`]), and goes to the notification area as the settings
//! say (`game.rs`' `cross`, `rustine_game::tray`).
//!
//! What the icon and the cross ask is only noted (`Rc<Cell<…>>`), and the
//! game does it in its own frame (`take`): a callback that reached into
//! the game's node while Godot had it busy would panic (the window's
//! notifications do come then: hence its signal, not the node's
//! `on_notification`).

use std::cell::Cell;
use std::rc::Rc;

use godot::classes::display_server::Feature;
use godot::classes::image::Interpolation;
use godot::classes::{
    DisplayServer, Image, ImageTexture, NativeMenu, Node3D, StatusIndicator, Texture2D,
};
use godot::prelude::*;
use rustine_game::i18n::{self, Lang, t};
use tracing::{info, warn};

#[cfg(target_os = "linux")]
mod sni;

/// What the icon asks of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// To the front, out of the taskbar if it was minimized, or back
    /// from the notification area.
    Show,
    /// To the front, back to who rides ("Changer d'utilisateur").
    Switch,
    Quit,
    /// The window's cross (Alt+F4 on the whole screen).
    Cross,
}

/// The menu's lines, in its order: each with its text's key.
const ITEMS: [(&str, Ask); 3] = [
    ("tray.open", Ask::Show),
    ("tray.switch", Ask::Switch),
    ("tray.quit", Ask::Quit),
];
/// The icon's side, in pixels: the system draws it smaller still.
const ICON: i32 = 32;

pub struct Tray {
    icon: Icon,
    /// What the cross, and Godot's icon, asked.
    asked: Rc<Cell<Option<Ask>>>,
    /// The language the menu's lines are in.
    language: Lang,
}

/// Who draws the icon.
enum Icon {
    /// Godot's status indicator, and a menu of the system's (Windows).
    Godot {
        _indicator: Gd<StatusIndicator>,
        menu: Rid,
    },
    /// The desktop's, through D-Bus (Linux).
    #[cfg(target_os = "linux")]
    Desktop(sni::Icon),
}

impl Tray {
    /// The icon, under the game's node; none where neither Godot nor the
    /// desktop has one. `at_login`: the game started with the computer,
    /// perhaps before the desktop's panel, which then shows the icon once
    /// it is there.
    pub fn new(parent: &mut Gd<Node3D>, at_login: bool) -> Option<Self> {
        let asked: Rc<Cell<Option<Ask>>> = Rc::new(Cell::new(None));
        let ds = DisplayServer::singleton();
        let icon = if ds.has_feature(Feature::STATUS_INDICATOR) {
            godot_icon(parent, &asked)
        } else {
            desktop_icon(&ds.get_name().to_string(), at_login)?
        };
        // The cross, heard rather than obeyed.
        match parent.get_window() {
            Some(window) => {
                parent.get_tree().set_auto_accept_quit(false);
                let to = asked.clone();
                window
                    .signals()
                    .close_requested()
                    .connect(move || to.set(Some(Ask::Cross)));
            }
            None => warn!("notification area: no window to hear the cross of"),
        }
        info!("notification area: the game's icon is there");
        Some(Self {
            icon,
            asked,
            language: i18n::language(),
        })
    }

    /// What the icon asked since the last frame; the menu's lines in
    /// the language chosen meanwhile.
    pub fn take(&mut self) -> Option<Ask> {
        let language = i18n::language();
        if language != self.language {
            self.language = language;
            match &self.icon {
                Icon::Godot { menu, .. } => {
                    let mut native = NativeMenu::singleton();
                    for (index, (key, _)) in ITEMS.into_iter().enumerate() {
                        native.set_item_text(*menu, index as i32, t(key));
                    }
                }
                #[cfg(target_os = "linux")]
                Icon::Desktop(icon) => icon.lines(lines()),
            }
        }
        match &self.icon {
            #[cfg(target_os = "linux")]
            Icon::Desktop(icon) => self.asked.take().or_else(|| icon.take()),
            _ => self.asked.take(),
        }
    }

    /// The menu let go while Godot is there (the icon goes with the
    /// game's node), or the desktop's icon taken down.
    pub fn forget(&self) {
        match &self.icon {
            Icon::Godot { menu, .. } => NativeMenu::singleton().free_menu(*menu),
            #[cfg(target_os = "linux")]
            Icon::Desktop(icon) => icon.forget(),
        }
    }
}

/// The game's picture, `side` pixels a side.
fn picture(side: i32) -> Option<Gd<Image>> {
    match try_load::<Texture2D>("res://icon.png") {
        Ok(texture) => texture.get_image().map(|mut image| {
            image
                .resize_ex(side, side)
                .interpolation(Interpolation::LANCZOS)
                .done();
            image
        }),
        Err(e) => {
            warn!("notification area: no icon: {e}");
            None
        }
    }
}

/// Godot's status indicator, under the game's node.
fn godot_icon(parent: &mut Gd<Node3D>, asked: &Rc<Cell<Option<Ask>>>) -> Icon {
    let mut indicator = StatusIndicator::new_alloc();
    indicator.set_name("Tray");
    indicator.set_tooltip("Rustine");
    if let Some(small) = picture(ICON).and_then(|image| ImageTexture::create_from_image(&image)) {
        indicator.set_icon(&small);
    }
    // No menu of the indicator's own: Godot opens it at any click,
    // downwards, under the flyout of the hidden icons. The system's,
    // opened by the right button only, where Windows opens its own.
    let mut native = NativeMenu::singleton();
    let menu = native.create_menu();
    for (key, ask) in ITEMS {
        let to = asked.clone();
        let callback = Callable::from_fn("tray_item", move |_args: &[&Variant]| {
            to.set(Some(ask));
            Variant::nil()
        });
        native.add_item_ex(menu, t(key)).callback(&callback).done();
    }
    let to = asked.clone();
    indicator
        .signals()
        .pressed()
        .connect(move |button: i64, at: Vector2i| {
            // 1 the left button, 2 the right one.
            if button == 2 {
                NativeMenu::singleton().popup(menu, above(at));
            } else {
                to.set(Some(Ask::Show));
            }
        });
    parent.add_child(&indicator);
    Icon::Godot {
        _indicator: indicator,
        menu,
    }
}

/// The desktop's icon, where it shows one; `drawn_on`, Godot's name for
/// what it draws on, said where there is none.
#[cfg(target_os = "linux")]
fn desktop_icon(drawn_on: &str, at_login: bool) -> Option<Icon> {
    use godot::classes::image::Format;
    let pictures = [22, 32, 48, 64]
        .into_iter()
        .filter_map(|side| {
            let mut image = picture(side)?;
            image.convert(Format::RGBA8);
            Some(sni::Picture::of_rgba(side, image.get_data().as_slice()))
        })
        .collect();
    match sni::Icon::new(pictures, lines(), at_login) {
        Ok(icon) => Some(Icon::Desktop(icon)),
        Err(why) => {
            info!("notification area: {drawn_on}, no icon for the game there ({why})");
            None
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn desktop_icon(drawn_on: &str, _at_login: bool) -> Option<Icon> {
    info!("notification area: {drawn_on} has no icon for the game there");
    None
}

/// The menu's lines, in the language of the game.
#[cfg(target_os = "linux")]
fn lines() -> Vec<String> {
    ITEMS.iter().map(|(key, _)| t(key).to_string()).collect()
}

/// Where the menu opens for its foot to be at the pointer, as Windows'
/// own do: Godot opens it downwards from where it is told. Its lines are
/// 22 points high, with 8 of margins, at the screen's density.
fn above(at: Vector2i) -> Vector2i {
    let display = DisplayServer::singleton();
    let screen = display.get_screen_from_rect(Rect2::new(
        Vector2::new(at.x as f32, at.y as f32),
        Vector2::new(1.0, 1.0),
    ));
    let dpi = display.screen_get_dpi_ex().screen(screen).done();
    let tall = ((ITEMS.len() as i32 * 22 + 8) as f32 * dpi as f32 / 96.0).round() as i32;
    Vector2i::new(at.x, at.y - tall)
}
