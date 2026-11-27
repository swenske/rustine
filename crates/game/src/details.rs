//! The technical details a player may show in a corner, under the frames
//! a second (`config::Video::details`): how long a frame takes and what it
//! draws, how much memory and processor the game takes, and, riding
//! together, how long a word takes to the server and back and how many
//! positions go and come; and the Bluetooth: its adapter, what it last
//! said, each device connected with what it says of itself, how the
//! trainer is driven and how much each says a second. Small, for who
//! wants to know, or to tell.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

use crate::devices::{Devices, Seen};
use crate::i18n::{number, t};
use crate::presence::{Link, Talk};
use crate::tr;

/// How often the game's memory and processor are measured, seconds.
const EVERY_S: f64 = 1.0;

/// The game as the system sees it: its memory and its share of the
/// processor, measured now and then on a thread of its own: asking the
/// system takes it milliseconds (Windows goes through every process to
/// answer for one), which a frame has not; asked on the frames' own
/// thread, it made one frame a second several times as long as the
/// others, the very thing these details are there to show.
pub struct Machine {
    /// What the thread last measured, none where the system will not
    /// say; and what [`Machine::step`] last read of it.
    measured: Arc<Mutex<Measured>>,
    memory_bytes: Option<u64>,
    cpu_pct: Option<f32>,
    /// The thread, told to stop and waited for when this goes.
    over: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Measured {
    memory_bytes: Option<u64>,
    cpu_pct: Option<f32>,
}

impl Default for Machine {
    fn default() -> Self {
        Self::new()
    }
}

impl Machine {
    pub fn new() -> Self {
        let measured = Arc::new(Mutex::new(Measured::default()));
        let over = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new()
            .name("details".into())
            .spawn({
                let (measured, over) = (measured.clone(), over.clone());
                move || measure(&measured, &over)
            })
            .ok();
        Self {
            measured,
            memory_bytes: None,
            cpu_pct: None,
            over,
            thread,
        }
    }

    /// What was last measured: nothing is asked of the system here.
    pub fn step(&mut self) {
        if let Ok(measured) = self.measured.lock() {
            self.memory_bytes = measured.memory_bytes.or(self.memory_bytes);
            self.cpu_pct = measured.cpu_pct.or(self.cpu_pct);
        }
    }
}

impl Drop for Machine {
    /// Its thread is over before this is: none of the game runs once
    /// the game is gone.
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

/// Measures the game every `EVERY_S` until it is `over`.
fn measure(measured: &Mutex<Measured>, over: &AtomicBool) {
    let (Ok(mut system), Ok(pid)) = (System::new(), sysinfo::get_current_pid()) else {
        return;
    };
    let mut first = true;
    while !over.load(Ordering::Relaxed) {
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing().with_memory().with_cpu(),
        );
        if let (Some(process), Ok(mut measured)) = (system.process(pid), measured.lock()) {
            measured.memory_bytes = Some(process.memory());
            // A share of one core, which the first measure cannot say.
            if !first {
                measured.cpu_pct = Some(process.cpu_usage() / cores() as f32);
            }
        }
        first = false;
        std::thread::park_timeout(Duration::from_secs_f64(EVERY_S));
    }
}

/// The processor's cores the game may run on.
fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

/// What the game shell measures of its frames.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Frames {
    /// How long from a frame to the next, and how much of it the game's
    /// own work took (what it does of its own each frame, before Godot
    /// draws), milliseconds.
    pub frame_ms: f64,
    pub own_ms: f64,
    /// How long Godot took to get the picture ready before drawing it
    /// (what moved, what is in view), milliseconds.
    pub setup_ms: f64,
    pub draw_calls: u64,
    pub primitives: u64,
    pub video_bytes: u64,
    /// How long the graphics card took to draw the last frame, and the
    /// processor to tell it what to draw, milliseconds: once measured.
    pub gpu_ms: Option<f64>,
    pub render_ms: f64,
    /// The pipelines compiled since the start (a frame that compiles one
    /// can stutter).
    pub pipelines: u64,
}

/// A size in bytes, as people read it.
fn bytes(n: u64) -> String {
    let mb = n as f64 / (1024.0 * 1024.0);
    if mb >= 1000.0 {
        tr!("details.gb", n = number(mb / 1024.0, 1))
    } else {
        tr!("details.mb", n = number(mb, 0))
    }
}

/// The lines it says.
pub fn lines(frames: &Frames, machine: &Machine, talk: Option<&Talk>) -> Vec<String> {
    let mut lines = vec![tr!(
        "details.frame",
        ms = number(frames.frame_ms, 1),
        own = number(frames.own_ms, 1),
        calls = frames.draw_calls,
        triangles = number(frames.primitives as f64 / 1000.0, 0)
    )];
    if let Some(gpu) = frames.gpu_ms {
        lines.push(tr!(
            "details.gpu",
            gpu = number(gpu, 1),
            render = number(frames.render_ms, 1),
            pipelines = frames.pipelines
        ));
    }
    if let Some(memory) = machine.memory_bytes {
        lines.push(tr!(
            "details.memory",
            ram = bytes(memory),
            video = bytes(frames.video_bytes)
        ));
    }
    if let Some(pct) = machine.cpu_pct {
        lines.push(tr!(
            "details.cpu",
            pct = number(f64::from(pct), 0),
            cores = cores()
        ));
    }
    if let Some(talk) = talk {
        lines.push(match (talk.link, talk.latency_ms) {
            (Link::Online, Some(ms)) => tr!("details.server", ms = number(f64::from(ms), 0)),
            (Link::Online, None) => t("details.server_online").to_string(),
            _ => t("details.server_trying").to_string(),
        });
        lines.push(tr!(
            "details.positions",
            sent = number(f64::from(talk.sent_per_s), 0),
            heard = number(f64::from(talk.heard_per_s), 0),
            riders = talk.riders
        ));
    }
    lines
}

/// A device as it names itself, with its maker's model and its firmware
/// where it said them.
fn named(seen: &Seen) -> String {
    let model = match (&seen.info.manufacturer, &seen.info.model) {
        (Some(maker), Some(model)) if !model.starts_with(maker.as_str()) => {
            Some(format!("{maker} {model}"))
        }
        (_, Some(model)) => Some(model.clone()),
        (Some(maker), None) => Some(maker.clone()),
        (None, None) => None,
    };
    match (model, &seen.info.firmware) {
        (Some(model), Some(firmware)) => tr!(
            "details.bt_named",
            name = seen.name,
            model = model,
            firmware = firmware
        ),
        (Some(model), None) => tr!("details.bt_model", name = seen.name, model = model),
        (None, Some(firmware)) => {
            tr!("details.bt_firmware", name = seen.name, firmware = firmware)
        }
        (None, None) => seen.name.clone(),
    }
}

/// What the details say of the Bluetooth: the adapter and what it last
/// said, then a line for the trainer (how it is driven), the controllers
/// and the heart rate monitor connected, each with how much it says a
/// second. Nothing where the game looks for no device but that.
pub fn bluetooth(devices: &Devices) -> Vec<String> {
    use rustine_hub::control::Protocol;
    use rustine_proto::DeviceKind;
    if !devices.bluetooth_on() {
        return vec![t("details.bt_off").to_string()];
    }
    let mut lines = vec![match &devices.adapter {
        Some(adapter) => tr!(
            "details.bt",
            adapter = adapter,
            status = devices.status.as_str()
        ),
        None => tr!("details.bt_starting", status = devices.status.as_str()),
    }];
    let rate = |per_s: f32| number(f64::from(per_s), 0);
    let connected = devices.connected();
    if let Some(trainer) = connected.iter().find(|seen| seen.kind.is_trainer()) {
        let name = named(trainer);
        let driven = match devices.control {
            Some(Protocol::Zwift) => tr!("details.bt_zwift", name = name),
            Some(Protocol::Ftms) => tr!("details.bt_ftms", name = name),
            Some(Protocol::Levels) => tr!("details.bt_levels", name = name),
            Some(Protocol::Fec) => tr!("details.bt_fec", name = name),
            None => tr!("details.bt_read", name = name),
        };
        lines.push(tr!(
            "details.bt_trainer",
            name = driven,
            rate = rate(devices.heard.trainer_per_s)
        ));
    }
    let controllers: Vec<String> = connected
        .iter()
        .filter(|seen| matches!(seen.kind, DeviceKind::ZwiftController(_)))
        .map(|seen| named(seen))
        .collect();
    if !controllers.is_empty() {
        lines.push(tr!(
            "details.bt_controllers",
            names = controllers.join(", "),
            rate = rate(devices.heard.controllers_per_s)
        ));
    }
    if let Some(heart) = connected
        .iter()
        .find(|seen| seen.kind == DeviceKind::HeartRate)
    {
        lines.push(tr!(
            "details.bt_heart",
            name = named(heart),
            rate = rate(devices.heard.heart_per_s)
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_that_looks_for_no_device_says_so() {
        assert_eq!(
            bluetooth(&Devices::default()),
            ["Bluetooth : coupé dans ce jeu"]
        );
    }

    #[test]
    fn it_says_what_was_measured_and_nothing_else() {
        let frames = Frames {
            frame_ms: 6.25,
            own_ms: 1.54,
            draw_calls: 1234,
            primitives: 2_100_000,
            video_bytes: 1_500 << 20,
            ..Frames::default()
        };
        let mut machine = Machine::new();
        // Nothing measured yet: nothing said of it.
        assert_eq!(
            lines(&frames, &machine, None),
            ["Image : 6,2 ms, dont 1,5 ms pour le jeu · 1234 appels · 2100 k triangles"]
        );
        // The graphics card's time once measured.
        let timed = Frames {
            gpu_ms: Some(9.04),
            render_ms: 2.5,
            pipelines: 37,
            ..frames
        };
        assert_eq!(
            lines(&timed, &machine, None)[1],
            "Carte graphique : 9,0 ms · rendu 2,5 ms · 37 shaders compilés"
        );
        machine.memory_bytes = Some(812 << 20);
        machine.cpu_pct = Some(23.4);
        let talk = Talk {
            link: Link::Online,
            latency_ms: Some(42.4),
            sent_per_s: 10.0,
            heard_per_s: 29.6,
            riders: 3,
        };
        let said = lines(&frames, &machine, Some(&talk));
        assert_eq!(said[1], "Mémoire : 812 Mo · vidéo 1,5 Go");
        assert!(said[2].starts_with("Processeur : 23 %"), "{}", said[2]);
        assert_eq!(said[3], "Serveur : 42 ms aller-retour");
        assert_eq!(
            said[4],
            "Positions : 10/s envoyées · 30/s reçues · 3 coureurs"
        );
        // Measured for real, on its own thread, the game takes some
        // memory; and that thread is over when the measuring is.
        let mut real = Machine::new();
        let asked = std::time::Instant::now();
        while real.memory_bytes.is_none() && asked.elapsed().as_secs() < 10 {
            std::thread::sleep(Duration::from_millis(20));
            real.step();
        }
        assert!(real.memory_bytes.is_some_and(|m| m > 0));
        let over = real.over.clone();
        let dropped = std::time::Instant::now();
        drop(real);
        assert!(over.load(Ordering::Relaxed));
        assert!(dropped.elapsed() < Duration::from_millis(900));
    }
}
