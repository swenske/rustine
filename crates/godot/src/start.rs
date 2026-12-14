//! What the game does before Godot opens its window (the extension's
//! Core level, `lib.rs`): where its settings name a graphics card, or
//! another way to draw than the game's own (`rustine_game::gpu`), it
//! starts itself again so, waits for that game to end, and ends with it.
//! If that game drew nothing (it could not start so), what it tried is
//! let go, Direct3D 12 first, then the card, and the start is decided
//! again; in the end this one goes on, as Godot starts it, and says what
//! was let go on the video page.
//!
//! Before all that, the game takes its turn as the one game of the
//! computer (`rustine_game::instance`): a game started while another runs
//! asks that one to show itself and ends here, before its log, before it
//! tries a card.

use std::ffi::OsString;
use std::sync::OnceLock;

use godot::classes::window::Mode;
use godot::classes::{Engine, Os, ProjectSettings};
use godot::meta::ToGodot;
use godot::obj::{EngineEnum, Singleton};
use rustine_game::args::Args;
use rustine_game::config::{Config, Video};
use rustine_game::gpu::{self, Driver, Start, Trial, Undone, Wish};
use rustine_game::instance::{self, Instance};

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
    /// Direct3D 12 could not draw, and the game is back on Vulkan: for
    /// the video page too.
    pub driver_undone: bool,
    /// How it took its turn as the one game of the computer, for the log.
    pub alone: Option<String>,
}

static STARTED: OnceLock<Started> = OnceLock::new();

/// This game as the others see it, where it hears them: none in a demo,
/// a capture, or where there is no lock to take.
static INSTANCE: OnceLock<Instance> = OnceLock::new();

/// Where this game hears what other games, and the installer, ask of it.
pub fn instance() -> Option<&'static Instance> {
    INSTANCE.get()
}

/// What happened before the window.
pub fn started() -> &'static Started {
    STARTED.get_or_init(Started::default)
}

/// How many times a start is decided at most: a trial that drew nothing
/// lets go of what to draw with, the next one of the card, and then
/// nothing is left to try.
const TURNS: usize = 3;

/// Before the window: drawing with what the settings say, on the card
/// they name, if they say either.
pub fn at_core() {
    // The editor, and Godot's runs without a window (an import, an
    // export), draw with what Godot takes.
    if Engine::singleton().is_editor_hint() {
        return;
    }
    // Android gives the game folders of its own, and runs it once, on its
    // one screen, drawing as Godot draws there.
    if cfg!(target_os = "android") {
        let os = Os::singleton();
        rustine_game::folders::given(
            os.get_user_data_dir().to_string().into(),
            os.get_cache_dir().to_string().into(),
        );
        let _ = STARTED.set(Started::default());
        return;
    }
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let game = crate::game::command_line();
    let mut started = Started::default();
    let mut said = Vec::new();
    if one_at_a_time(&args, &game) {
        match instance::start(!game.tray) {
            instance::Start::Alone(held) => {
                started.alone = Some(
                    if held.holds() {
                        "one game at a time: this one"
                    } else {
                        "one game at a time: under the lock of the game that started this one"
                    }
                    .to_string(),
                );
                let _ = INSTANCE.set(held);
            }
            instance::Start::Another => {
                // Said where a console is; nowhere else, without a fuss.
                use std::io::Write;
                let said = if game.tray {
                    "Rustine is open already"
                } else {
                    "Rustine is open already: it was asked to come to the front"
                };
                let _ = writeln!(std::io::stdout(), "{said}");
                end(0);
            }
            instance::Start::Unknown(why) => {
                started.alone = Some(format!("one game at a time: no lock to take ({why})"));
            }
        }
    }
    let mut config = Config::load();
    let by_itself = driver();
    for _ in 0..TURNS {
        let wish = Wish {
            card: config.video.gpu,
            driver: config.video.driver.driver(by_itself),
            by_itself,
        };
        let start = gpu::start(&args, wish, gpu::tried(), |driver| {
            crate::gpus::list(driver).unwrap_or_default()
        });
        let (trial, why) = match start {
            Start::AsIs => break,
            Start::Missing => {
                said.push("the graphics card the settings name is not here: Godot's choice".into());
                break;
            }
            Start::Undo => (
                gpu::end_trial(),
                "the last game started so drew nothing".to_string(),
            ),
            Start::Again { driver, card, args } => {
                gpu::mark_trial(&Trial {
                    card: card.as_ref().map(|(_, name)| name.clone()),
                    driver,
                });
                let again = gpu::again(&args).and_then(|mut game| {
                    // It runs under this one's lock, this one waiting.
                    if let Some(held) = INSTANCE.get() {
                        held.adopt(&mut game);
                    }
                    game.status()
                });
                match again {
                    // It drew, and is over: so is this one.
                    Ok(status) if !gpu::still_mine() => end(status.code().unwrap_or(1)),
                    Ok(status) => (
                        gpu::end_trial(),
                        format!("the game started again ended ({status}) before it drew"),
                    ),
                    Err(why) => {
                        gpu::end_trial();
                        said.push(format!("could not start again: {why}"));
                        break;
                    }
                }
            }
        };
        // What it tried is let go, and the start decided again.
        let video = &mut config.video;
        let undone = trial.and_then(|trial| {
            let undone = trial.let_go(&mut video.driver, &mut video.gpu, by_itself)?;
            Some((trial, undone))
        });
        let Some((trial, undone)) = undone else {
            break;
        };
        let _ = config.save();
        match undone {
            Undone::Driver => {
                said.push(format!("{why}: {} let go for Vulkan", trial.driver.label()));
                started.driver_undone = true;
            }
            Undone::Card(name) => {
                said.push(format!("{why}: {name} let go for the card Godot takes"));
                started.undone = Some(name);
            }
        }
    }
    started.said = (!said.is_empty()).then(|| said.join("; "));
    let _ = STARTED.set(started);
    // Godot reads its window's mode after this: a demo, which has no
    // Accueil, on the whole screen from its first picture, rather than a
    // window that fills it once the game is there (`video::window`). The
    // Accueil is a window.
    // Started with the computer, to go straight to the notification
    // area: its window never shows.
    if game.tray {
        ProjectSettings::singleton().set_setting(
            "display/window/size/mode",
            &Mode::MINIMIZED.ord().to_variant(),
        );
    } else if whole_screen_at_once(&config.video, &game) {
        ProjectSettings::singleton().set_setting(
            "display/window/size/mode",
            &Mode::FULLSCREEN.ord().to_variant(),
        );
    }
}

/// Whether this game takes its turn as the one game of the computer: not
/// Godot's runs without a window (an import, an export), nor a demo, a
/// capture or a preview, which run beside the player's game.
fn one_at_a_time(args: &[OsString], game: &Args) -> bool {
    if gpu::windowless(args) || game.demo || game.screenshot.is_some() {
        return false;
    }
    #[cfg(debug_assertions)]
    if game.preview.is_some() {
        return false;
    }
    true
}

/// Whether Godot opens on the whole screen: as the settings say where
/// the game opens on its world, a demo, but for a window of a size asked
/// and a capture's, which has its own; anywhere else on the Accueil, a
/// window.
fn whole_screen_at_once(video: &Video, args: &Args) -> bool {
    video.fullscreen && args.demo && args.size.is_none() && args.screenshot.is_none()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_screen_at_once_for_a_demo_as_the_settings_say() {
        use clap::Parser;
        let whole = Video {
            fullscreen: true,
            ..Video::default()
        };
        let window = Video {
            fullscreen: false,
            ..Video::default()
        };
        let args = |words: &[&str]| Args::parse_from([&["rustine"], words].concat());
        // The Accueil first: a window.
        assert!(!whole_screen_at_once(&whole, &args(&[])));
        assert!(whole_screen_at_once(&whole, &args(&["--demo"])));
        assert!(!whole_screen_at_once(&window, &args(&["--demo"])));
        assert!(!whole_screen_at_once(
            &whole,
            &args(&["--demo", "--size", "1280x720"])
        ));
        assert!(!whole_screen_at_once(
            &whole,
            &args(&["--demo", "--screenshot", "x.png"])
        ));
    }

    #[test]
    fn a_demo_or_a_capture_runs_beside_the_players_game() {
        use clap::Parser;
        let args = |words: &[&str]| Args::parse_from([&["rustine"], words].concat());
        let godot = |words: &[&str]| words.iter().map(OsString::from).collect::<Vec<_>>();
        assert!(one_at_a_time(&godot(&[]), &args(&[])));
        assert!(one_at_a_time(&godot(&[]), &args(&["--low"])));
        assert!(!one_at_a_time(&godot(&[]), &args(&["--demo"])));
        assert!(!one_at_a_time(
            &godot(&[]),
            &args(&["--screenshot", "x.png", "--server", "http://localhost:7425"])
        ));
        // Godot's own runs without a window: an import, while a game runs.
        assert!(!one_at_a_time(
            &godot(&["--headless", "--path", "godot", "--import"]),
            &args(&[])
        ));
    }

    #[test]
    fn the_project_says_what_the_game_draws_with_on_windows() {
        // Read from the project's own file: a line written another way,
        // which Godot would still read, must not quietly mean Vulkan here.
        assert!(Driver::of_project(PROJECT).is_some());
    }
}
