//! Android: what the game's Java part (`RustineAndroid`, a Godot plugin
//! of the package, `crates/godot/android/`) hands over as it loads this
//! library, before Godot loads it as its extension (`lib.rs`'s
//! `JNI_OnLoad`): Java's machine, with which btleplug reaches the
//! Bluetooth through its own Java, which the package carries. Then, once
//! Godot is there, what the game asks that plugin through it: the
//! tablet's name, what the Bluetooth lacks and the way to give it; and
//! the system's gesture back, which would end the game, made Escape.

use std::cell::Cell;
use std::sync::OnceLock;

use godot::classes::{Engine, Input, InputEventKey, Node, Object, Time};
use godot::global::Key;
use godot::obj::{Gd, NewGd, Singleton};
use tracing::{info, warn};

use crate::menus::devices::Lack;

/// What came of btleplug's start, said once the log is there.
static BLUETOOTH: OnceLock<Result<(), String>> = OnceLock::new();

/// The game's Java, as Godot names it.
const PLUGIN: &str = "RustineAndroid";

/// How often the Java is asked what the Bluetooth lacks, ms.
const LACK_EVERY_MS: u64 = 1000;

/// Within this, ms, a gesture back is the one before, heard again.
const BACK_ONCE_MS: u64 = 250;

thread_local! {
    /// What the Bluetooth lacked, and when it was asked (Godot's main
    /// thread only).
    static LACKED: Cell<Option<(u64, Option<Lack>)>> = const { Cell::new(None) };
    /// When the last gesture back was heard.
    static BACK_AT: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Java loaded the library: btleplug starts, on this thread of Java's,
/// whose classes are the package's. Nothing of Godot's is there yet.
pub fn loaded(vm: &jni::JavaVM) {
    let started = vm
        .attach_current_thread(btleplug::platform::init)
        .map_err(|e| e.to_string());
    if started.is_ok() {
        rustine_hub::ble::ready();
    }
    let _ = BLUETOOTH.set(started);
}

/// The game is there (`node`, its root): says in the log how the
/// Bluetooth started, names the tablet for the account's trusted devices,
/// and hears the gesture back.
pub fn ready(node: &Gd<Node>) {
    match BLUETOOTH.get() {
        Some(Ok(())) => info!("android: Bluetooth through btleplug's Java"),
        Some(Err(why)) => warn!("android: no Bluetooth ({why})"),
        None => warn!("android: no Bluetooth (the game's Java did not load the library)"),
    }
    match plugin().map(|mut java| java.call("deviceName", &[]).to::<String>()) {
        Some(name) => {
            info!("android: the tablet is {name}");
            rustine_game::menus::mfa::tablet_named(&name);
        }
        None => warn!("android: the game's Java is not there"),
    }
    // Back, as Escape: a step back in the menus, the question whether to
    // end a ride; never the game gone at a swipe. Godot hears it twice,
    // as the key goes down and up: once is one step.
    node.get_tree().set_quit_on_go_back(false);
    if let Some(window) = node.get_window() {
        window.signals().go_back_requested().connect(|| {
            let now = Time::singleton().get_ticks_msec();
            if BACK_AT.get().is_some_and(|at| now < at + BACK_ONCE_MS) {
                return;
            }
            BACK_AT.set(Some(now));
            for pressed in [true, false] {
                let mut key = InputEventKey::new_gd();
                key.set_keycode(Key::ESCAPE);
                key.set_physical_keycode(Key::ESCAPE);
                key.set_pressed(pressed);
                Input::singleton().parse_input_event(&key);
            }
        });
    }
}

/// What the Bluetooth lacks, as the Java last said (asked once a second).
pub fn lack() -> Option<Lack> {
    let now = Time::singleton().get_ticks_msec();
    if let Some((at, lack)) = LACKED.get()
        && now < at + LACK_EVERY_MS
    {
        return lack;
    }
    let said = plugin()
        .map(|mut java| java.call("bluetooth", &[]).to::<String>())
        .unwrap_or_default();
    let lack = match said.as_str() {
        "none" => Some(Lack::Adapter),
        "denied" => Some(Lack::Permission),
        "off" => Some(Lack::Off),
        _ => None,
    };
    if LACKED.get().is_none_or(|(_, was)| was != lack) {
        info!("android: the Bluetooth lacks {lack:?}");
    }
    LACKED.set(Some((now, lack)));
    lack
}

/// The player's button: Android asks them again for what the Bluetooth
/// lacks (or shows the game's settings, where it asks no more).
pub fn fix_bluetooth() {
    if let Some(mut java) = plugin() {
        java.call("fixBluetooth", &[]);
    }
    // Asked again at the next frame, and every second after.
    LACKED.set(None);
}

fn plugin() -> Option<Gd<Object>> {
    let engine = Engine::singleton();
    engine
        .has_singleton(PLUGIN)
        .then(|| engine.get_singleton(PLUGIN))
        .flatten()
}
