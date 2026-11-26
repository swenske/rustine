//! What the game does before Godot opens its window (the extension's
//! Core level, `lib.rs`): where its settings name a graphics card, it
//! starts itself again on that card (`rustine_game::gpu`), waits for that
//! game to end, and ends with it. If that game drew nothing (it could
//! not start on the card), the choice is undone and this one goes on, on
//! the card Godot takes, and says so on the video page.

use std::ffi::OsString;
use std::sync::OnceLock;

use godot::classes::Engine;
use godot::obj::Singleton;
use rustine_game::config::Config;
use rustine_game::gpu::{self, Driver, Start};

/// The game's project, as Godot reads it: what the game draws with on
/// Windows is said there, once, for Godot and for the game.
const PROJECT: &str = include_str!("../../../godot/project.godot");

/// What the game draws with on this system when nothing else says.
pub fn driver() -> Driver {
    Driver::of_system(PROJECT)
}

/// What happened before the window, said once the game is there.
#[derive(Debug, Default)]
pub struct Started {
    /// For the log, which is not there yet.
    pub said: Option<String>,
    /// The card whose choice was undone, for the video page.
    pub undone: Option<String>,
}

static STARTED: OnceLock<Started> = OnceLock::new();

/// What happened before the window.
pub fn started() -> &'static Started {
    STARTED.get_or_init(Started::default)
}

/// Before the window: on the card the settings name, if they name one.
pub fn at_core() {
    // The editor, and Godot's runs without a window (an import, an
    // export), draw with what Godot takes.
    if Engine::singleton().is_editor_hint() {
        return;
    }
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let mut config = Config::load();
    let wanted = config.video.gpu;
    let tried = wanted.is_some() && gpu::tried();
    let start = gpu::start(&args, wanted, driver(), tried, |driver| {
        crate::gpus::list(driver).unwrap_or_default()
    });
    let started = match start {
        Start::AsIs => return,
        Start::Missing => Started {
            said: Some("the graphics card the settings name is not here: Godot's choice".into()),
            undone: None,
        },
        Start::Undo => undo(&mut config, "the last game started on it drew nothing"),
        Start::Again { index, name, args } => {
            gpu::mark_trial(&name);
            let ended = gpu::again(&args).and_then(|mut game| game.status());
            match ended {
                // It drew, and is over: so is this one.
                Ok(status) if !gpu::still_mine() => end(status.code().unwrap_or(1)),
                Ok(status) => undo(
                    &mut config,
                    &format!("the game started on #{index} ended ({status}) before it drew"),
                ),
                Err(why) => {
                    gpu::end_trial();
                    Started {
                        said: Some(format!("could not start again on {name}: {why}")),
                        undone: None,
                    }
                }
            }
        }
    };
    let _ = STARTED.set(started);
}

/// Ends this process, which never opened a window, with the code of the
/// game it started. From here Godot cannot be taken down as it takes
/// itself down, and on the way out it would say so on the console, an
/// error for each kind of thing still there ("Pages in use exist at exit
/// in PagedAllocator…"): it prints no more errors first.
fn end(code: i32) -> ! {
    Engine::singleton().set_print_error_messages(false);
    std::process::exit(code)
}

/// The card the settings name could not draw: Godot's choice again.
fn undo(config: &mut Config, why: &str) -> Started {
    let name = gpu::end_trial().unwrap_or_default();
    config.video.gpu = None;
    let _ = config.save();
    Started {
        said: Some(format!("{why}: {name} let go for the card Godot takes")),
        undone: Some(name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_says_what_the_game_draws_with_on_windows() {
        // Read from the project's own file: a line written another way,
        // which Godot would still read, must not quietly mean Vulkan here.
        assert!(Driver::of_project(PROJECT).is_some());
    }
}
