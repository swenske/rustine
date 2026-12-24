//! The Rustine companion, a phone's app (Android: `companion/`, in
//! Kotlin): what it asks a server and remembers, whatever draws it. The
//! app's screens are Kotlin's; what it says to a server, how it signs in
//! and what it keeps are here, made of the game's own (`rustine_game`:
//! its client, its sign-in, its secrets), so that the phone and the game
//! talk to a server the same way.
//!
//! Kotlin and Rust say two things to each other: where the app's folders
//! are, once ([`start`]), then requests and their answers, in JSON
//! ([`ask::answer`]). The native methods Kotlin calls (`android.rs`) are
//! the only `unsafe` code allowed here, on their export alone (the
//! owner's choice of 2026-12-24).

pub mod ask;
pub mod places;
pub mod push;
pub mod remote;
pub mod session;
pub mod texts;
pub mod update;
pub mod views;

#[cfg(target_os = "android")]
mod android;

use std::path::Path;

use rustine_game::{api, folders, i18n};

/// What the app says it is to a server, with its version.
pub const PROGRAM: &str = "RustineCompanion";

/// The app starts: where Android lets it keep things (`files`) and what
/// it may lose (`cache`), the phone's language (a tag, `fr-FR`) and its
/// name, as its owner would know it again among the devices their account
/// trusts. Said once, before anything is asked.
pub fn start(files: &Path, cache: &Path, language: &str, device: &str) {
    folders::given(files.to_path_buf(), cache.to_path_buf());
    api::named(PROGRAM);
    rustine_game::menus::mfa::tablet_named(device);
    // The phone's language, until an account's is known: the one it had
    // when it last ran is.
    i18n::start(Some(language));
    let kept = session::with(|session| session.kept.lang.clone());
    session::speak(kept.as_deref());
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        language = i18n::language().code(),
        "the companion starts"
    );
}
