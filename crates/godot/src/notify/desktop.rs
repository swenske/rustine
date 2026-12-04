//! The desktop's notifications on Linux: freedesktop's Desktop
//! Notifications, `org.freedesktop.Notifications` on the session's bus
//! (zbus, as the icon's `tray/sni.rs`), on a thread of its own with a
//! runtime of its own. Each one carries the `default` action, which a
//! click on it invokes: heard (`ActionInvoked`), and passed back.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use futures::StreamExt;
use rustine_game::away::{Note, Opens};
use rustine_game::i18n::t;
use tracing::warn;
use zbus::zvariant::Value;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// The thread that shows them, once the desktop said it does
/// (`GetServerInformation`, within a few seconds).
pub fn start(
    icon: Option<PathBuf>,
    shown: Receiver<Note>,
    click: Sender<Opens>,
) -> Result<(), String> {
    let (ready, said) = std::sync::mpsc::channel();
    let icon = icon
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    std::thread::Builder::new()
        .name("notifications".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(e) => {
                    let _ = ready.send(Err(e.to_string()));
                    return;
                }
            };
            runtime.block_on(serve(icon, shown, click, ready));
        })
        .map_err(|e| e.to_string())?;
    said.recv_timeout(Duration::from_secs(5))
        .map_err(|_| "the desktop did not answer".to_string())?
}

async fn serve(
    icon: String,
    shown: Receiver<Note>,
    click: Sender<Opens>,
    ready: Sender<Result<(), String>>,
) {
    let proxy = match connect().await {
        Ok(proxy) => proxy,
        Err(e) => {
            let _ = ready.send(Err(e.to_string()));
            return;
        }
    };
    let mut invoked = match proxy.receive_signal("ActionInvoked").await {
        Ok(stream) => stream,
        Err(e) => {
            let _ = ready.send(Err(e.to_string()));
            return;
        }
    };
    let _ = ready.send(Ok(()));
    // What the game asks, from its own thread, passed on as it comes.
    let (to, mut asks) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for note in shown {
            if to.send(note).is_err() {
                return;
            }
        }
    });
    let mut on_screen: HashMap<u32, Opens> = HashMap::new();
    loop {
        tokio::select! {
            note = asks.recv() => {
                let Some(note) = note else { return };
                match show(&proxy, &icon, &note).await {
                    Ok(id) => {
                        on_screen.insert(id, note.opens);
                    }
                    Err(e) => warn!("notifications: {e}"),
                }
            }
            Some(signal) = invoked.next() => {
                if let Ok((id, action)) = signal.body().deserialize::<(u32, String)>()
                    && action == "default"
                    && let Some(opens) = on_screen.get(&id)
                {
                    let _ = click.send(*opens);
                }
            }
        }
    }
}

/// The desktop's notifications, where it shows them.
async fn connect() -> zbus::Result<zbus::Proxy<'static>> {
    let bus = zbus::Connection::session().await?;
    let proxy = zbus::Proxy::new_owned(bus, NAME, PATH, NAME).await?;
    // Nobody answers where nothing shows them.
    let _: (String, String, String, String) = proxy.call("GetServerInformation", &()).await?;
    Ok(proxy)
}

/// One shown: its number, which its action comes back with.
async fn show(proxy: &zbus::Proxy<'_>, icon: &str, note: &Note) -> zbus::Result<u32> {
    let actions = vec!["default", t("tray.open")];
    let hints: HashMap<&str, Value> = HashMap::new();
    proxy
        .call(
            "Notify",
            &(
                "Rustine",
                0u32,
                icon,
                note.title.as_str(),
                escaped(&note.body),
                actions,
                hints,
                -1i32,
            ),
        )
        .await
}

/// A text as a body that may be read as markup says it.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_says_what_markup_would_take() {
        assert_eq!(escaped("Léa & Yann <3"), "Léa &amp; Yann &lt;3");
    }
}
