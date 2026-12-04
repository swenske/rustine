//! Windows' notifications: a toast each (WinRT), on a thread of their
//! own, under the name the game says of itself in the user's registry
//! (`rustine_game::registry`), without which Windows shows none. A click
//! on one, while the game runs, is heard (`Activated`) and passed back.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use rustine_game::away::{Note, Opens};
use rustine_game::registry::{APP_ID, name_notifications};
use tracing::warn;
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::core::HSTRING;

/// How many toasts are kept, that a click on them is heard.
const KEPT: usize = 16;

/// The thread that shows them, once Windows made their notifier (within
/// a few seconds; Wine makes none); the game's name said then, before any
/// is shown.
pub fn start(
    icon: Option<PathBuf>,
    shown: Receiver<Note>,
    click: Sender<Opens>,
) -> Result<(), String> {
    let (ready, said) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("notifications".into())
        .spawn(move || {
            let made = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID));
            let _ = ready.send(made.as_ref().map(|_| ()).map_err(|e| e.to_string()));
            // Said where Windows shows none as well: the uninstaller takes
            // it away all the same.
            if let Err(why) = name_notifications(icon.as_deref()) {
                warn!("notifications: the game's name not said: {why}");
            }
            let Ok(notifier) = made else { return };
            let mut kept: Vec<ToastNotification> = Vec::new();
            for note in shown {
                match toast(&note, &click) {
                    Ok(toast) => {
                        if let Err(e) = notifier.Show(&toast) {
                            warn!("notifications: {e}");
                        }
                        kept.push(toast);
                        if kept.len() > KEPT {
                            kept.remove(0);
                        }
                    }
                    Err(e) => warn!("notifications: {e}"),
                }
            }
        })
        .map_err(|e| e.to_string())?;
    said.recv_timeout(Duration::from_secs(5))
        .map_err(|_| "Windows did not answer".to_string())?
}

/// A toast that says `note`, and passes its click back.
fn toast(note: &Note, click: &Sender<Opens>) -> windows::core::Result<ToastNotification> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(text(note)))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    let (to, opens) = (click.clone(), note.opens);
    toast.Activated(&TypedEventHandler::new(move |_, _| {
        let _ = to.send(opens);
        Ok(())
    }))?;
    Ok(toast)
}

/// The toast's text: its title, and what it says in one text (a toast
/// shows three at most), its lines kept.
fn text(note: &Note) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text>\
         </binding></visual></toast>",
        escaped(&note.title),
        escaped(note.body.trim())
    )
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
