//! The icon on a Linux desktop, where Godot 4.7 draws none: a
//! StatusNotifierItem (freedesktop's, KDE's first) on D-Bus, which
//! Cinnamon, KDE, Xfce, MATE and GNOME with its AppIndicator extension
//! show. It lives on a thread of its own (ksni's); what it is asked comes
//! to the game as plain data (`mpsc`), taken in the game's frame. Where no
//! desktop shows one, there is no icon: the window's cross ends the game.

use std::sync::mpsc::{Receiver, Sender, channel};

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::StandardItem;
use tracing::info;

use super::{Ask, ITEMS};

/// The icon's picture at one size: its side in pixels, and its pixels
/// in ARGB, each byte in turn (as the item's `IconPixmap` says them).
pub struct Picture {
    pub side: i32,
    pub argb: Vec<u8>,
}

impl Picture {
    /// From pixels in RGBA, each byte in turn (Godot's `RGBA8`).
    pub fn of_rgba(side: i32, rgba: &[u8]) -> Self {
        let argb = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, a]| [a, r, g, b])
            .collect();
        Self { side, argb }
    }
}

/// What the desktop shows, and where what it is asked goes.
struct Item {
    to: Sender<Ask>,
    /// The menu's lines, in the order of [`ITEMS`].
    lines: Vec<String>,
    pictures: Vec<ksni::Icon>,
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        "rustine".into()
    }

    fn title(&self) -> String {
        "Rustine".into()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.pictures.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: "Rustine".into(),
            ..Default::default()
        }
    }

    /// A left click: the game to the front.
    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        let _ = self.to.send(Ask::Show);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        ITEMS
            .iter()
            .zip(&self.lines)
            .map(|(&(_, ask), line)| {
                StandardItem {
                    // An underscore marks a key to the desktop: none here.
                    label: line.replace('_', "__"),
                    activate: Box::new(move |item: &mut Self, _token| {
                        let _ = item.to.send(ask);
                    }),
                    ..Default::default()
                }
                .into()
            })
            .collect()
    }
}

/// The icon on the desktop, while the game is there.
pub struct Icon {
    handle: Handle<Item>,
    asked: Receiver<Ask>,
}

impl Icon {
    /// The icon put up, with the menu's lines; none where no desktop
    /// shows one (said why). `at_login`: the desktop's panel may not be
    /// there yet: the icon waits for it.
    pub fn new(pictures: Vec<Picture>, lines: Vec<String>, at_login: bool) -> Result<Self, String> {
        let (to, asked) = channel();
        let pictures = pictures
            .into_iter()
            .map(|p| ksni::Icon {
                width: p.side,
                height: p.side,
                data: p.argb,
            })
            .collect();
        let item = Item {
            to,
            lines,
            pictures,
        };
        let handle = item
            .assume_sni_available(at_login)
            .spawn()
            .map_err(|e| e.to_string())?;
        info!("notification area: a StatusNotifierItem of the desktop's");
        Ok(Self { handle, asked })
    }

    /// What the desktop asked since the last frame.
    pub fn take(&self) -> Option<Ask> {
        self.asked.try_recv().ok()
    }

    /// The menu's lines in another language.
    pub fn lines(&self, lines: Vec<String>) {
        self.handle.update(|item| item.lines = lines);
    }

    /// The icon taken down, now rather than when the game's connection to
    /// the bus goes.
    pub fn forget(&self) {
        self.handle.shutdown().wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_said_in_argb() {
        let picture = Picture::of_rgba(1, &[0x10, 0x20, 0x30, 0xff, 1, 2, 3, 4]);
        assert_eq!(picture.argb, [0xff, 0x10, 0x20, 0x30, 4, 1, 2, 3]);
    }
}
