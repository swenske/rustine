//! The game's notifications, while it waits in the notification area
//! (`rustine_game::away` words them): the system's own, on a thread of
//! their own, what to show passed as plain data, a click passed back
//! (where it opens the game). On Windows a toast (WinRT, under the name
//! `rustine_game::registry` gives it); on Linux the desktop's
//! notifications (freedesktop's Desktop Notifications, over D-Bus:
//! `notify/desktop.rs`). Where neither is there, there are none.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use godot::classes::image::Interpolation;
use godot::classes::{Image, Texture2D};
use godot::prelude::*;
use rustine_game::away::{Note, Opens};
use tracing::{info, warn};

#[cfg(target_os = "linux")]
mod desktop;
#[cfg(windows)]
mod toast;

/// The side of the picture the notifications show, in pixels.
const PICTURE: i32 = 128;

pub struct Notifier {
    show: Sender<Note>,
    clicked: Receiver<Opens>,
}

impl Notifier {
    /// The system's notifications, if it shows them: their picture written
    /// first, as a file.
    pub fn new() -> Option<Self> {
        let icon = picture_file();
        let (show, shown) = channel();
        let (click, clicked) = channel();
        match start(icon, shown, click) {
            Ok(()) => {
                info!("notifications: the system's");
                Some(Self { show, clicked })
            }
            Err(why) => {
                info!("notifications: none ({why})");
                None
            }
        }
    }

    /// Shows a notification.
    pub fn show(&self, note: Note) {
        info!(title = note.title, "notifications: one shown");
        let _ = self.show.send(note);
    }

    /// What a click on one asked since the last frame.
    pub fn clicked(&self) -> Option<Opens> {
        self.clicked.try_recv().ok()
    }
}

#[cfg(target_os = "linux")]
fn start(icon: Option<PathBuf>, shown: Receiver<Note>, click: Sender<Opens>) -> Result<(), String> {
    desktop::start(icon, shown, click)
}

#[cfg(windows)]
fn start(icon: Option<PathBuf>, shown: Receiver<Note>, click: Sender<Opens>) -> Result<(), String> {
    toast::start(icon, shown, click)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn start(_: Option<PathBuf>, _: Receiver<Note>, _: Sender<Opens>) -> Result<(), String> {
    Err("not on this system".into())
}

/// The game's picture, written where the notifications find it (again
/// at each start: a new version may bring a new one).
fn picture_file() -> Option<PathBuf> {
    let path = rustine_game::away::icon_path()?;
    let mut image: Gd<Image> = try_load::<Texture2D>("res://icon.png").ok()?.get_image()?;
    image
        .resize_ex(PICTURE, PICTURE)
        .interpolation(Interpolation::LANCZOS)
        .done();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let saved = image.save_png(path.to_string_lossy().as_ref());
    if saved != godot::global::Error::OK {
        warn!("notifications: their picture not written: {saved:?}");
        return None;
    }
    Some(path)
}
