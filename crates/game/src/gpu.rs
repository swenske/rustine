//! The graphics cards of a computer, and the one the game draws with.
//!
//! Godot takes its card only from its command line (`--gpu-index N`, the
//! card's place in the list of what it draws with, [`Driver`]: Vulkan's,
//! or under Direct3D 12 Windows' own, in another order), before it opens
//! a window: a
//! game whose settings name a card ([`Video::gpu`]) starts itself again
//! at once on it, before any window ([`start`], done by `crates/godot`'s
//! `start.rs`), and waits for that game to end. Without a card named, the
//! card is Godot's choice: a dedicated one first. A card whose game drew
//! nothing (it could not start on it) is let go: a trial is marked
//! before that game starts ([`mark_trial`]) and taken off once it has
//! drawn ([`end_trial`]); one still marked when it ends, or at the next
//! start, undoes the choice.
//!
//! [`Video::gpu`]: crate::config::Video::gpu

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

/// Godot's option that names the card.
pub const OPTION: &str = "--gpu-index";

/// Godot's option that names what it draws with.
pub const DRIVER_OPTION: &str = "--rendering-driver";

/// What Godot draws with. Each lists the computer's cards its own way,
/// and Godot's number for a card is its place in that list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Driver {
    Vulkan,
    /// Windows' own, which Godot has there beside Vulkan.
    Direct3d12,
}

impl Driver {
    /// Godot's word for it: on its command line, in a project's
    /// settings, and when it says what it draws with.
    pub fn word(self) -> &'static str {
        match self {
            Self::Vulkan => "vulkan",
            Self::Direct3d12 => "d3d12",
        }
    }

    pub fn of_word(word: &str) -> Option<Self> {
        [Self::Vulkan, Self::Direct3d12]
            .into_iter()
            .find(|driver| driver.word() == word)
    }

    /// What a project draws with on Windows, as its file says
    /// (`godot/project.godot`'s `rendering_device/driver.windows`): none
    /// where it does not say, or says something else.
    pub fn of_project(project: &str) -> Option<Self> {
        project.lines().find_map(|line| {
            let (key, said) = line.split_once('=')?;
            (key.trim() == "rendering_device/driver.windows")
                .then(|| Self::of_word(said.trim().trim_matches('"')))?
        })
    }

    /// Those a game may draw with on this system: Direct3D 12 is
    /// Windows' own.
    pub fn offered() -> &'static [Self] {
        if cfg!(windows) {
            &[Self::Vulkan, Self::Direct3d12]
        } else {
            &[Self::Vulkan]
        }
    }

    /// What a game draws with on this system when nothing else says:
    /// what its project says for Windows, Vulkan elsewhere.
    pub fn of_system(project: &str) -> Self {
        Self::of_project(project)
            .filter(|driver| Self::offered().contains(driver))
            .unwrap_or(Self::Vulkan)
    }
}

/// What a command line says of what Godot is to draw with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    Nothing,
    Driver(Driver),
    /// Something that has no list of cards to choose in (OpenGL).
    Other,
}

/// What a command line (the program left out) says of it: Godot's words
/// only, `--rendering-driver X` or `--rendering-driver=X`, the last one.
pub fn driver_said(args: &[OsString]) -> Said {
    let mut said = Said::Nothing;
    let mut words = godots(args).filter_map(|arg| arg.to_str());
    while let Some(word) = words.next() {
        let named = match word.strip_prefix(DRIVER_OPTION) {
            Some("") => words.next(),
            Some(joined) => joined.strip_prefix('='),
            None => None,
        };
        if let Some(named) = named {
            said = Driver::of_word(named).map_or(Said::Other, Said::Driver);
        }
    }
    said
}

/// A card, as its driver says: its maker's and its own PCI numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GpuId {
    pub vendor: u32,
    pub device: u32,
}

/// What a card is, as what lists it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A card of its own (in a laptop, the powerful one).
    Discrete,
    /// Part of the processor.
    Integrated,
    Virtual,
    /// The processor drawing (Mesa's llvmpipe, which any Linux has).
    Cpu,
    Other,
}

/// Whether what draws the picture, as its driver names it, is a processor
/// and no graphics card (Mesa's llvmpipe, SwiftShader, Windows' own basic
/// one): too slow for what the full picture asks of a card besides.
pub fn software(name: &str) -> bool {
    let name = name.to_lowercase();
    [
        "llvmpipe",
        "lavapipe",
        "swiftshader",
        "softpipe",
        "microsoft basic render driver",
    ]
    .iter()
    .any(|processor| name.contains(processor))
}

impl Kind {
    /// How Godot ranks them, when no card is asked for
    /// (`RenderingDevice::initialize`).
    fn score(self) -> u8 {
        match self {
            Self::Discrete => 5,
            Self::Integrated => 4,
            Self::Virtual => 3,
            Self::Cpu => 2,
            Self::Other => 1,
        }
    }
}

/// A card of this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gpu {
    pub id: GpuId,
    /// As its driver names it: what Godot says of the card it draws with.
    pub name: String,
    pub kind: Kind,
}

/// The card Godot takes by itself, as it ranks them: the first of the
/// best kind.
pub fn automatic(gpus: &[Gpu]) -> Option<usize> {
    let best = gpus.iter().map(|gpu| gpu.kind.score()).max()?;
    gpus.iter().position(|gpu| gpu.kind.score() == best)
}

/// Where a card is in the list: Godot's number for it.
pub fn index_of(gpus: &[Gpu], id: GpuId) -> Option<usize> {
    gpus.iter().position(|gpu| gpu.id == id)
}

/// The cards of this computer, and the one Godot takes by itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cards {
    pub list: Vec<Gpu>,
    pub automatic: Option<usize>,
}

impl Cards {
    /// `drawing`: the card this game draws with, where Godot chose it (no
    /// card on its command line): that one is Godot's choice, whatever it
    /// weighed (on some systems, a player's preference for the
    /// processor's card); else its ranking says.
    pub fn new(list: Vec<Gpu>, drawing: Option<&str>) -> Self {
        let automatic = drawing
            .and_then(|name| list.iter().position(|gpu| gpu.name == name))
            .or_else(|| automatic(&list));
        Self { list, automatic }
    }

    /// The cards a player may choose among, with their places in the
    /// list: not the processor drawing, too slow to play.
    pub fn choosable(&self) -> Vec<(usize, &Gpu)> {
        self.list
            .iter()
            .enumerate()
            .filter(|(_, gpu)| gpu.kind != Kind::Cpu)
            .collect()
    }

    /// What is kept of a card chosen in the list: nothing for the one
    /// Godot takes by itself, which stays its choice.
    pub fn kept(&self, index: usize) -> Option<GpuId> {
        if self.automatic == Some(index) {
            None
        } else {
            self.list.get(index).map(|gpu| gpu.id)
        }
    }

    /// The card the settings name, if this computer has it, else the one
    /// Godot takes.
    pub fn chosen(&self, wanted: Option<GpuId>) -> Option<usize> {
        wanted
            .and_then(|id| index_of(&self.list, id))
            .or(self.automatic)
    }
}

/// Godot's words of a command line (the program left out): those before
/// a `--`, after which they are the game's.
fn godots(args: &[OsString]) -> impl Iterator<Item = &OsString> {
    args.iter().take_while(|arg| *arg != "--")
}

/// Whether a command line (the program left out) names a card already.
pub fn named(args: &[OsString]) -> bool {
    godots(args).any(|arg| {
        arg == OPTION
            || arg
                .to_str()
                .is_some_and(|arg| arg.starts_with(&format!("{OPTION}=")))
    })
}

/// Whether a command line is Godot's without a window (the editor, an
/// import, an export): no card to choose.
pub fn windowless(args: &[OsString]) -> bool {
    godots(args).any(|arg| {
        ["--headless", "-e", "--editor", "-p", "--project-manager"]
            .iter()
            .any(|word| arg == *word)
    })
}

/// A command line (the program left out) that names the card.
pub fn with_index(args: &[OsString], index: usize) -> Vec<OsString> {
    let mut with = vec![OsString::from(OPTION), OsString::from(index.to_string())];
    with.extend(without_index(args.iter().cloned()));
    with
}

/// A command line without the card it named: the settings will say.
pub fn without_index(args: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    let mut without = Vec::new();
    let mut args = args.into_iter();
    let mut theirs = false;
    while let Some(arg) = args.next() {
        if !theirs && arg == OPTION {
            args.next();
            continue;
        }
        if !theirs
            && arg
                .to_str()
                .is_some_and(|arg| arg.starts_with(&format!("{OPTION}=")))
        {
            continue;
        }
        theirs |= arg == "--";
        without.push(arg);
    }
    without
}

/// The project's folder a command line (the program left out) names
/// (`--path`, in development), where Godot has moved by the time the
/// game runs.
pub fn project(args: &[OsString]) -> Option<&OsString> {
    let mut godots = godots(args);
    godots.find(|arg| *arg == "--path")?;
    godots.next()
}

/// A command line whose project's folder is `dir`.
pub fn with_project(args: &[OsString], dir: &Path) -> Vec<OsString> {
    let mut with = args.to_vec();
    if let Some(k) = godots(args).position(|arg| arg == "--path")
        && k + 1 < with.len()
    {
        with[k + 1] = dir.as_os_str().to_owned();
    }
    with
}

/// The game again, with `args` (the program left out), from where it was
/// started: Godot has moved into the project's folder (`--path`), from
/// where the shell's `PWD` says if it leads there; else the folder is
/// given whole.
pub fn again(args: &[OsString]) -> std::io::Result<Command> {
    let mut command = Command::new(std::env::current_exe()?);
    let Some(path) = project(args) else {
        command.args(args);
        return Ok(command);
    };
    let here = std::env::current_dir()?;
    let leads_here = |dir: &PathBuf| dir.join(path).canonicalize().ok() == here.canonicalize().ok();
    match std::env::var_os("PWD")
        .map(PathBuf::from)
        .filter(leads_here)
    {
        Some(dir) => command.current_dir(dir).args(args),
        None => command.args(with_project(args, &here)),
    };
    Ok(command)
}

/// How a game starts, before Godot opens its window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// On the card Godot takes, or the one its command line names.
    AsIs,
    /// Again, on the card the settings name: with that command line.
    Again {
        index: usize,
        name: String,
        args: Vec<OsString>,
    },
    /// The last game started on the card the settings name drew
    /// nothing: the choice is to be undone, and the game goes on as is.
    Undo,
    /// The card the settings name is not on this computer now (taken
    /// out): the game goes on as is, the choice kept.
    Missing,
}

/// How a game started with `args` (the program left out) starts, its
/// settings naming `wanted`; it draws with what its command line says,
/// else with `driver`; `tried`: a trial is still marked. The cards are
/// listed only where they are needed, as what the game will draw with
/// lists them: the card's number is its place in that list.
pub fn start(
    args: &[OsString],
    wanted: Option<GpuId>,
    driver: Driver,
    tried: bool,
    gpus: impl FnOnce(Driver) -> Vec<Gpu>,
) -> Start {
    let Some(wanted) = wanted else {
        return Start::AsIs;
    };
    if named(args) || windowless(args) {
        return Start::AsIs;
    }
    let driver = match driver_said(args) {
        Said::Nothing => driver,
        Said::Driver(driver) => driver,
        // No card to choose where Godot draws with something else.
        Said::Other => return Start::AsIs,
    };
    if tried {
        return Start::Undo;
    }
    let gpus = gpus(driver);
    match index_of(&gpus, wanted) {
        Some(index) => Start::Again {
            index,
            name: gpus[index].name.clone(),
            args: with_index(args, index),
        },
        None => Start::Missing,
    }
}

/// The mark of a game started on a card, beside the settings.
fn trial() -> Option<PathBuf> {
    ProjectDirs::from("", "", "Rustine").map(|dirs| dirs.config_dir().join("gpu-trial"))
}

/// A game is about to start on the card `name`, by this one, which says
/// who it is: another game may start a trial meanwhile (the button that
/// starts the game again), and this one is not to take it for its own.
pub fn mark_trial(name: &str) {
    if let Some(path) = trial() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, format!("{}\n{name}", std::process::id()));
    }
}

/// Whether a trial is still marked: a game started on a card that has
/// not drawn yet.
pub fn tried() -> bool {
    trial().is_some_and(|path| path.exists())
}

/// Whether the trial marked is this game's own.
pub fn still_mine() -> bool {
    trial()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .is_some_and(|said| said.lines().next() == Some(&std::process::id().to_string()))
}

/// The game has drawn, or the trial is over: the mark goes. The name of
/// the card it was on, if one was marked.
pub fn end_trial() -> Option<String> {
    let path = trial()?;
    let said = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(path);
    Some(
        said.split_once('\n')
            .map_or(said.as_str(), |(_, name)| name)
            .to_string(),
    )
}

/// Starts the game again with the command line it had but the card it
/// named, which the settings now say; the caller quits.
pub fn start_again() -> std::io::Result<()> {
    again(&without_index(std::env::args_os().skip(1)))?
        .spawn()
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn a_processor_that_draws_is_told_from_a_graphics_card() {
        assert!(software("llvmpipe (LLVM 19.1.7, 256 bits)"));
        assert!(software("SwiftShader Device (Subzero)"));
        assert!(software("Microsoft Basic Render Driver"));
        assert!(!software("NVIDIA GeForce RTX 5080 Laptop GPU"));
        assert!(!software("AMD Radeon(TM) Graphics"));
        assert!(!software(""));
    }

    fn gpu(vendor: u32, name: &str, kind: Kind) -> Gpu {
        Gpu {
            id: GpuId { vendor, device: 1 },
            name: name.to_string(),
            kind,
        }
    }

    /// A laptop whose list starts with the processor's card, then the
    /// software one, then the dedicated one.
    fn laptop() -> Vec<Gpu> {
        vec![
            gpu(0x1002, "AMD Radeon 890M", Kind::Integrated),
            gpu(0x10005, "llvmpipe", Kind::Cpu),
            gpu(0x10de, "NVIDIA GeForce RTX 5080 Laptop GPU", Kind::Discrete),
        ]
    }

    #[test]
    fn godot_takes_the_dedicated_card_and_a_player_never_the_processor() {
        let gpus = laptop();
        assert_eq!(automatic(&gpus), Some(2));
        let cards = Cards::new(gpus.clone(), None);
        let shown: Vec<usize> = cards.choosable().iter().map(|(k, _)| *k).collect();
        assert_eq!(shown, [0, 2]);
        // The first of the best kind.
        let two = [gpus[2].clone(), gpus[2].clone()];
        assert_eq!(automatic(&two), Some(0));
        assert_eq!(automatic(&[]), None);
        // Choosing the card Godot takes leaves the choice to it.
        assert_eq!(cards.kept(2), None);
        assert_eq!(cards.kept(0), Some(gpus[0].id));
        assert_eq!(cards.chosen(None), Some(2));
        assert_eq!(cards.chosen(Some(gpus[0].id)), Some(0));
        // A card taken out: Godot's.
        let gone = GpuId {
            vendor: 0x8086,
            device: 7,
        };
        assert_eq!(cards.chosen(Some(gone)), Some(2));
        // Godot drew with the processor's card by itself: that is its
        // choice, whatever its ranking says.
        let preferred = Cards::new(gpus.clone(), Some("AMD Radeon 890M"));
        assert_eq!(preferred.automatic, Some(0));
        assert_eq!(preferred.kept(0), None);
        assert_eq!(preferred.kept(2), Some(gpus[2].id));
    }

    #[test]
    fn the_card_is_named_before_the_games_words_and_only_once() {
        let args = words(&["--path", "godot", "--", "--demo", "--gpu-index", "9"]);
        assert!(!named(&args), "after --, the game's words");
        let with = with_index(&args, 1);
        assert_eq!(
            with,
            words(&[
                "--gpu-index",
                "1",
                "--path",
                "godot",
                "--",
                "--demo",
                "--gpu-index",
                "9"
            ])
        );
        assert!(named(&with));
        assert_eq!(without_index(with.clone()), args);
        // Named again: once.
        assert_eq!(
            with_index(&with, 0)[..4],
            words(&["--gpu-index", "0", "--path", "godot"])
        );
        // The project's folder, where Godot has moved.
        assert_eq!(project(&args), Some(&OsString::from("godot")));
        assert_eq!(project(&words(&["--", "--path", "x"])), None);
        assert_eq!(
            with_project(&args, Path::new("/home/me/rustine/godot"))[..2],
            words(&["--path", "/home/me/rustine/godot"])
        );
        let joined = words(&["--gpu-index=2", "--low"]);
        assert!(named(&joined));
        assert_eq!(without_index(joined), words(&["--low"]));
    }

    /// The same laptop as Windows lists it for Direct3D 12: the most
    /// powerful card first, its own software one last.
    fn laptop_by_windows() -> Vec<Gpu> {
        vec![
            gpu(0x10de, "NVIDIA GeForce RTX 5080 Laptop GPU", Kind::Discrete),
            gpu(0x1002, "AMD Radeon(TM) 890M Graphics", Kind::Integrated),
            gpu(0x1414, "Microsoft Basic Render Driver", Kind::Cpu),
        ]
    }

    #[test]
    fn a_game_starts_again_on_the_card_its_settings_name() {
        let gpus = laptop();
        let amd = Some(gpus[0].id);
        let never = |_: Driver| -> Vec<Gpu> { panic!("listed for nothing") };
        let by_vulkan = |driver: Driver| {
            assert_eq!(driver, Driver::Vulkan);
            laptop()
        };
        let vulkan = Driver::Vulkan;
        // Nothing named, or named on the command line, or no window.
        assert_eq!(
            start(&words(&["--low"]), None, vulkan, false, never),
            Start::AsIs
        );
        let named = words(&["--gpu-index", "2"]);
        assert_eq!(start(&named, amd, vulkan, false, never), Start::AsIs);
        let headless = words(&["--headless", "--path", "godot", "--import"]);
        assert_eq!(start(&headless, amd, vulkan, false, never), Start::AsIs);
        // Named in the settings: again, on it.
        assert_eq!(
            start(&words(&["--low"]), amd, vulkan, false, by_vulkan),
            Start::Again {
                index: 0,
                name: "AMD Radeon 890M".to_string(),
                args: words(&["--gpu-index", "0", "--low"]),
            }
        );
        // Its last game drew nothing: undone.
        assert_eq!(start(&[], amd, vulkan, true, never), Start::Undo);
        // Not on this computer now.
        let gone = Some(GpuId {
            vendor: 0x8086,
            device: 7,
        });
        assert_eq!(start(&[], gone, vulkan, false, by_vulkan), Start::Missing);
    }

    #[test]
    fn a_card_is_counted_as_what_draws_counts_it() {
        let amd = Some(laptop()[0].id);
        let listed = |driver: Driver| match driver {
            Driver::Vulkan => laptop(),
            Driver::Direct3d12 => laptop_by_windows(),
        };
        // The same card, by its maker's and its own numbers, has another
        // place in Windows' list than in Vulkan's: the game that draws
        // with Direct3D 12 is given Windows' number for it, whether its
        // command line says Direct3D 12 or what it draws with otherwise.
        let asked = words(&["--rendering-driver", "d3d12", "--low"]);
        assert_eq!(
            start(&asked, amd, Driver::Vulkan, false, listed),
            Start::Again {
                index: 1,
                name: "AMD Radeon(TM) 890M Graphics".to_string(),
                args: words(&["--gpu-index", "1", "--rendering-driver", "d3d12", "--low"]),
            }
        );
        assert!(matches!(
            start(&words(&["--low"]), amd, Driver::Direct3d12, false, listed),
            Start::Again { index: 1, .. }
        ));
        // The command line wins over it.
        let vulkan = words(&["--rendering-driver=vulkan"]);
        assert!(matches!(
            start(&vulkan, amd, Driver::Direct3d12, false, listed),
            Start::Again { index: 0, .. }
        ));
        // Where Godot draws with something else, there is no card to
        // choose, and none is listed.
        let never = |_: Driver| -> Vec<Gpu> { panic!("listed for nothing") };
        let other = words(&["--rendering-driver", "opengl3"]);
        assert_eq!(
            start(&other, amd, Driver::Vulkan, false, never),
            Start::AsIs
        );
    }

    #[test]
    fn what_godot_draws_with_is_read_from_its_own_words() {
        // On a command line: both spellings, Godot's words only, the
        // last one said.
        for (args, said) in [
            (words(&["--low"]), Said::Nothing),
            (
                words(&["--rendering-driver", "d3d12"]),
                Said::Driver(Driver::Direct3d12),
            ),
            (
                words(&["--rendering-driver=vulkan", "--low"]),
                Said::Driver(Driver::Vulkan),
            ),
            (words(&["--rendering-driver", "opengl3"]), Said::Other),
            (
                words(&["--low", "--", "--rendering-driver", "d3d12"]),
                Said::Nothing,
            ),
            (
                words(&["--rendering-driver=d3d12", "--rendering-driver", "vulkan"]),
                Said::Driver(Driver::Vulkan),
            ),
            (words(&["--rendering-driver"]), Said::Nothing),
        ] {
            assert_eq!(driver_said(&args), said, "{args:?}");
        }
        // In a project's file.
        let project = |line: &str| format!("[rendering]\n\nrenderer/x=\"y\"\n{line}\n");
        assert_eq!(
            Driver::of_project(&project("rendering_device/driver.windows=\"vulkan\"")),
            Some(Driver::Vulkan)
        );
        assert_eq!(
            Driver::of_project(&project("rendering_device/driver.windows = \"d3d12\"")),
            Some(Driver::Direct3d12)
        );
        assert_eq!(Driver::of_project(&project("")), None);
        assert_eq!(
            Driver::of_project(&project("rendering_device/driver.windows=\"metal\"")),
            None
        );
        // The words are Godot's, both ways.
        for driver in [Driver::Vulkan, Driver::Direct3d12] {
            assert_eq!(Driver::of_word(driver.word()), Some(driver));
        }
        // Direct3D 12 is Windows' own: elsewhere a game draws with Vulkan
        // whatever its project says for Windows.
        let d3d12 = project("rendering_device/driver.windows=\"d3d12\"");
        assert_eq!(
            Driver::offered().contains(&Driver::Direct3d12),
            cfg!(windows)
        );
        assert_eq!(
            Driver::of_system(&d3d12) == Driver::Direct3d12,
            cfg!(windows)
        );
        assert_eq!(Driver::of_system(""), Driver::Vulkan);
    }
}
