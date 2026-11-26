//! The technical details a player may show in a corner, under the frames
//! a second (`config::Video::details`): how long a frame takes and what it
//! draws, how much memory and processor the game takes, and, riding
//! together, how long a word takes to the server and back and how many
//! positions go and come. Small, for who wants to know, or to tell.

use std::time::Instant;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::i18n::{number, t};
use crate::presence::{Link, Talk};
use crate::tr;

/// How often the game's memory and processor are measured, seconds.
const EVERY_S: f64 = 1.0;

/// The game as the system sees it: its memory and its share of the
/// processor, measured now and then.
pub struct Machine {
    /// None where the system will not say.
    system: Option<System>,
    pid: Option<Pid>,
    measured: Option<Instant>,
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
        Self {
            system: System::new().ok(),
            pid: sysinfo::get_current_pid().ok(),
            measured: None,
            memory_bytes: None,
            cpu_pct: None,
        }
    }

    /// Measured again when it is time.
    pub fn step(&mut self) {
        let (Some(pid), Some(system)) = (self.pid, self.system.as_mut()) else {
            return;
        };
        if self
            .measured
            .is_some_and(|at| at.elapsed().as_secs_f64() < EVERY_S)
        {
            return;
        }
        let first = self.measured.is_none();
        self.measured = Some(Instant::now());
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing().with_memory().with_cpu(),
        );
        if let Some(process) = system.process(pid) {
            self.memory_bytes = Some(process.memory());
            // A share of one core, which the first measure cannot say.
            if !first {
                self.cpu_pct = Some(process.cpu_usage() / cores() as f32);
            }
        }
    }
}

/// The processor's cores the game may run on.
fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

/// What the game shell measures of its frames.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Frames {
    /// How long the last frame took on the main thread, milliseconds.
    pub process_ms: f64,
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
        ms = number(frames.process_ms, 1),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_what_was_measured_and_nothing_else() {
        let frames = Frames {
            process_ms: 6.25,
            draw_calls: 1234,
            primitives: 2_100_000,
            video_bytes: 1_500 << 20,
            ..Frames::default()
        };
        let mut machine = Machine::new();
        // Nothing measured yet: nothing said of it.
        assert_eq!(
            lines(&frames, &machine, None),
            ["Image : 6,2 ms · 1234 appels · 2100 k triangles"]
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
        // Measured for real, the game takes some memory.
        machine.step();
        assert!(machine.memory_bytes.is_some_and(|m| m > 0));
    }
}
