//! The game's icon in the notification area, from the Accueil on: a left
//! click brings the game to the front, a right click opens a menu of the
//! system's (open Rustine, quit it). Where Godot has a status indicator:
//! on Windows; Godot 4.7 draws none on Linux. With the icon, the window's
//! cross no longer quits by itself: the game hears it ([`Ask::Cross`]),
//! and on the Accueil goes to the notification area (`game.rs`'
//! `put_away`).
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
use godot::classes::{DisplayServer, ImageTexture, NativeMenu, Node3D, StatusIndicator, Texture2D};
use godot::prelude::*;
use rustine_game::i18n::{self, Lang, t};
use tracing::{info, warn};

/// What the icon asks of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// To the front, out of the taskbar if it was minimized, or back
    /// from the notification area.
    Show,
    Quit,
    /// The window's cross (Alt+F4 on the whole screen).
    Cross,
}

/// The menu's lines, in its order: each with its text's key.
const ITEMS: [(&str, Ask); 2] = [("tray.open", Ask::Show), ("tray.quit", Ask::Quit)];
/// The icon's side, in pixels: the system draws it smaller still.
const ICON: i32 = 32;

pub struct Tray {
    _indicator: Gd<StatusIndicator>,
    menu: Rid,
    asked: Rc<Cell<Option<Ask>>>,
    /// The language the menu's lines are in.
    language: Lang,
}

impl Tray {
    /// The icon, under the game's node; none where Godot has no status
    /// indicator.
    pub fn new(parent: &mut Gd<Node3D>) -> Option<Self> {
        let ds = DisplayServer::singleton();
        if !ds.has_feature(Feature::STATUS_INDICATOR) {
            info!(
                "notification area: {} has no icon for the game there",
                ds.get_name()
            );
            return None;
        }
        let asked: Rc<Cell<Option<Ask>>> = Rc::new(Cell::new(None));
        let mut indicator = StatusIndicator::new_alloc();
        indicator.set_name("Tray");
        indicator.set_tooltip("Rustine");
        match try_load::<Texture2D>("res://icon.png") {
            Ok(texture) => {
                let small = texture.get_image().and_then(|mut image| {
                    image
                        .resize_ex(ICON, ICON)
                        .interpolation(Interpolation::LANCZOS)
                        .done();
                    ImageTexture::create_from_image(&image)
                });
                match small {
                    Some(small) => indicator.set_icon(&small),
                    None => indicator.set_icon(&texture),
                }
            }
            Err(e) => warn!("notification area: no icon: {e}"),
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
            _indicator: indicator,
            menu,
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
            let mut native = NativeMenu::singleton();
            for (index, (key, _)) in ITEMS.into_iter().enumerate() {
                native.set_item_text(self.menu, index as i32, t(key));
            }
        }
        self.asked.take()
    }

    /// The menu let go while Godot is there (the icon goes with the
    /// game's node).
    pub fn forget(&self) {
        NativeMenu::singleton().free_menu(self.menu);
    }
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
