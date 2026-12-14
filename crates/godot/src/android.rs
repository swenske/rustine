//! Android: what the game's Java part (`RustineAndroid`, a Godot plugin
//! of the package, `crates/godot/android/`) hands over as it loads this
//! library, before Godot loads it as its extension (`lib.rs`'s
//! `JNI_OnLoad`): Java's machine, with which btleplug reaches the
//! Bluetooth through its own Java, which the package carries.

use std::sync::OnceLock;

use tracing::{info, warn};

/// What came of btleplug's start, said once the log is there.
static BLUETOOTH: OnceLock<Result<(), String>> = OnceLock::new();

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

/// Says in the log how the Bluetooth started.
pub fn say() {
    match BLUETOOTH.get() {
        Some(Ok(())) => info!("android: Bluetooth through btleplug's Java"),
        Some(Err(why)) => warn!("android: no Bluetooth ({why})"),
        None => warn!("android: no Bluetooth (the game's Java did not load the library)"),
    }
}
