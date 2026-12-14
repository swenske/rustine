//! Rustine in Godot: the engine draws the world, shows the menus and makes
//! the game a program; `rustine-game` decides everything else, and this
//! crate passes between the two.
//!
//! What Godot sees of it is the `RustineGame` node, at the root of the
//! project's main scene (`godot/main.tscn`). Nothing of Godot ever goes to
//! another thread: the game crate's threads hand over plain data, taken in
//! on the main thread each frame.
//!
//! "The Bevy game", in what is said here, is the game up to 0.26, which
//! this one replaced and whose look it took (tag `v0.26.0`, `crates/client`).

#[cfg(target_os = "android")]
mod android;
mod big_screen;
mod clocks;
mod company;
mod convert;
mod course;
mod falling;
mod flags;
mod fps;
mod game;
mod gpus;
mod hud;
mod hud_devices;
mod hud_end;
mod hud_figures;
mod hud_histogram;
mod hud_inspect;
mod hud_kit;
mod hud_map;
mod hud_menu;
mod hud_power;
mod hud_riders;
mod hud_session;
mod lake;
mod lap_board;
mod life;
mod light;
mod log;
mod menus;
mod mesh;
mod night;
mod notify;
mod painted;
mod photo;
mod rider;
mod rotors;
mod rush;
mod scenery;
mod sky;
mod smoke;
mod sound;
mod start;
mod together;
mod traffic;
mod tray;
mod video;
mod world;

mod entry {
    //! The one thing godot-rust cannot do without `unsafe`: say that this
    //! library is a Godot extension (and, on Android, a Java library).
    #![allow(unsafe_code)]

    use godot::prelude::*;

    struct Rustine;

    #[gdextension]
    unsafe impl ExtensionLibrary for Rustine {
        /// From Godot's first steps, before its window and what draws in
        /// it: the graphics card is chosen then (`start.rs`).
        fn min_level() -> InitLevel {
            InitLevel::Core
        }

        fn on_stage_init(stage: InitStage) {
            if stage == InitStage::Core {
                crate::start::at_core();
            }
        }
    }

    /// On Android, the game's Java part loads this library first
    /// (`RustineAndroid.java`), and Java hands it its machine here: the
    /// one other thing that needs `unsafe`, to say that the library is a
    /// Java one too, and to take the machine as Android gives it.
    #[cfg(target_os = "android")]
    #[unsafe(no_mangle)]
    pub extern "system" fn JNI_OnLoad(
        vm: *mut jni::sys::JavaVM,
        _reserved: *mut std::ffi::c_void,
    ) -> jni::sys::jint {
        // SAFETY: Android calls this with its own machine, never null.
        let vm = unsafe { jni::JavaVM::from_raw(vm) };
        crate::android::loaded(&vm);
        jni::sys::JNI_VERSION_1_6
    }
}
