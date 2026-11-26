//! `--screenshot <file>`: save one frame after a delay, then quit. Used to
//! check how the game looks without sitting in front of it. With
//! `--screenshots <n>`, that many frames in a row: a picture says nothing of
//! what flickers, the difference between two frames of a still scene does.
//! `--screenshots-every <s>` spaces them out, for what wavers more slowly.
//!
//! What the game shell does: ask [`Shots::due`] every frame, capture the
//! frame to the file it names, count it in [`Shots::saved`] once it is
//! on the disk, and close once [`Shots::finished`]. It also says what each
//! frame took ([`Shots::measured`]): the log of a capture then says how
//! long a frame takes the processor and the graphics card and what it
//! draws, which is how two builds, or two graphics cards, are compared;
//! `--measure <file>` adds it to a file, a line a run, each with what
//! it was measured on ([`Shots::about`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use tracing::{info, warn};

use crate::args::Args;
use crate::details::Frames;

/// The captures of this run.
pub struct Shots {
    path: PathBuf,
    at: f32,
    /// How many frames are wanted, how many were asked for, how many are
    /// captured.
    wanted: u32,
    requested: u32,
    /// Seconds between two frames: none for frames in a row.
    every: f32,
    saved: Arc<AtomicU32>,
    saved_at: Option<f32>,
    /// Frames drawn in the second half of the wait: what the machine
    /// makes of the picture once everything is loaded.
    frames: u32,
    /// What those frames took.
    tally: Tally,
    /// The file what they took is added to, and what it was measured on
    /// (the graphics card, the picture, the options).
    measure: Option<PathBuf>,
    about: String,
}

/// What the frames counted before a capture took, added up: its log says
/// their means.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Tally {
    frames: u32,
    /// From a frame to the next, and the longest of them; of which the
    /// game's own work, and the longest of it; and Godot getting the
    /// picture ready.
    frame_ms: f64,
    longest_ms: f64,
    own_ms: f64,
    own_longest_ms: f64,
    setup_ms: f64,
    render_ms: f64,
    /// The graphics card's time, over the frames it timed.
    gpu_ms: f64,
    timed: u32,
    draw_calls: u64,
    primitives: u64,
}

impl Tally {
    fn add(&mut self, frame: &Frames) {
        self.frames += 1;
        self.frame_ms += frame.frame_ms;
        self.longest_ms = self.longest_ms.max(frame.frame_ms);
        self.own_ms += frame.own_ms;
        self.own_longest_ms = self.own_longest_ms.max(frame.own_ms);
        self.setup_ms += frame.setup_ms;
        self.render_ms += frame.render_ms;
        if let Some(gpu) = frame.gpu_ms {
            self.gpu_ms += gpu;
            self.timed += 1;
        }
        self.draw_calls += frame.draw_calls;
        self.primitives += frame.primitives;
    }

    /// A frame of them, on average, and the longest: none where none
    /// was measured; the graphics card's time only where it said it.
    /// What the processor does of a frame, one thing after the other:
    /// the game's own work, Godot getting the picture ready, then telling
    /// the graphics card what to draw; what is left of the frame is
    /// Godot's and the driver's, and the wait for the card where it is
    /// the card that is behind.
    fn said(&self) -> Option<String> {
        if self.frames == 0 {
            return None;
        }
        let frames = f64::from(self.frames);
        let card = match self.timed {
            0 => String::new(),
            timed => format!(
                ", {:.2} ms for the graphics card to draw it",
                self.gpu_ms / f64::from(timed)
            ),
        };
        Some(format!(
            "a frame of those: {:.2} ms (the longest {:.1}), of which {:.2} ms the game's own \
             work (the longest {:.1}), {:.2} ms to get the picture ready and {:.2} ms to tell \
             the graphics card what to draw{card}; {} draw calls, {} k triangles",
            self.frame_ms / frames,
            self.longest_ms,
            self.own_ms / frames,
            self.own_longest_ms,
            self.setup_ms / frames,
            self.render_ms / frames,
            (self.draw_calls as f64 / frames).round(),
            (self.primitives as f64 / frames / 1000.0).round(),
        ))
    }
}

impl Shots {
    /// What the command line asks for, if it asks for captures.
    pub fn of(args: &Args) -> Option<Self> {
        let path = args.screenshot.as_ref()?;
        Some(Self {
            path: path.clone(),
            at: args.screenshot_after,
            wanted: args.screenshots.max(1),
            requested: 0,
            every: args.screenshots_every.max(0.0),
            saved: Arc::new(AtomicU32::new(0)),
            saved_at: None,
            frames: 0,
            tally: Tally::default(),
            measure: args.measure.clone(),
            about: String::new(),
        })
    }

    /// What the frames are measured on, for `--measure`'s line: the
    /// graphics card, the window, the picture.
    pub fn about(&mut self, on: String) {
        self.about = on;
    }

    /// Whether a frame at `now` is one of those counted: the second half
    /// of the wait, before anything is captured.
    fn counted(&self, now: f32) -> bool {
        self.requested == 0 && now >= self.at / 2.0
    }

    /// What the frame at `now` took, asked only of a frame that is
    /// counted: before [`Shots::due`], every frame.
    pub fn measured(&mut self, now: f32, frame: impl FnOnce() -> Frames) {
        if self.counted(now) {
            self.tally.add(&frame());
        }
    }

    /// A frame at `now` (seconds since the start): where to save it, if it
    /// is one to capture. One frame at each turn of the loop, unless they
    /// are to be spaced out: the frames of a burst follow one another.
    pub fn due(&mut self, now: f32) -> Option<PathBuf> {
        if self.counted(now) {
            self.frames += 1;
        }
        if self.requested >= self.wanted || now < self.at + self.every * self.requested as f32 {
            return None;
        }
        if self.requested == 0 {
            // How fast it went, for whoever reads the log of a capture.
            let seconds = (self.at / 2.0).max(0.001);
            info!(
                "{} frames in the last {:.1} s before the capture: {:.1} a second",
                self.frames,
                seconds,
                self.frames as f32 / seconds
            );
            let said = self.tally.said();
            if let Some(said) = &said {
                info!("{said}");
            }
            if let Some(file) = &self.measure {
                let line = format!(
                    "{}; {:.1} frames a second; {}\n",
                    self.about,
                    self.frames as f32 / seconds,
                    said.as_deref().unwrap_or("nothing measured"),
                );
                if let Err(why) = add_line(file, &line) {
                    warn!("cannot add to {}: {why}", file.display());
                }
            }
        }
        let path = numbered(&self.path, self.requested, self.wanted);
        self.requested += 1;
        Some(path)
    }

    /// What counts the frames saved: one more as each reaches the disk.
    pub fn saved(&self) -> Arc<AtomicU32> {
        self.saved.clone()
    }

    /// Whether all are saved, a moment ago (the files have been given a
    /// moment to be written): the game may close.
    pub fn finished(&mut self, now: f32) -> bool {
        if self.saved.load(Ordering::SeqCst) < self.wanted {
            return false;
        }
        let saved_at = *self.saved_at.get_or_insert(now);
        now - saved_at > 1.0
    }
}

/// One more line at the end of a file, made if it is not there.
fn add_line(file: &Path, line: &str) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?
        .write_all(line.as_bytes())
}

/// Where the frame `n` of `of` goes: the file asked for when there is one
/// frame, `shot-003.png` beside it when there are several.
fn numbered(path: &Path, n: u32, of: u32) -> PathBuf {
    if of <= 1 {
        return path.to_path_buf();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let name = match path.extension() {
        Some(extension) => format!("{stem}-{n:03}.{}", extension.to_string_lossy()),
        None => format!("{stem}-{n:03}"),
    };
    path.with_file_name(name)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_frame_goes_where_it_was_asked_and_several_beside_it() {
        let asked = Path::new("shots/ride.png");
        assert_eq!(numbered(asked, 0, 1), asked);
        assert_eq!(numbered(asked, 0, 3), Path::new("shots/ride-000.png"));
        assert_eq!(numbered(asked, 2, 3), Path::new("shots/ride-002.png"));
        assert_eq!(numbered(Path::new("ride"), 1, 2), Path::new("ride-001"));
    }

    #[test]
    fn a_capture_says_what_its_frames_took_on_average() {
        let mut tally = Tally::default();
        // Nothing measured: nothing said.
        assert_eq!(tally.said(), None);
        let frame = Frames {
            frame_ms: 9.0,
            own_ms: 3.0,
            setup_ms: 0.5,
            render_ms: 2.0,
            draw_calls: 1000,
            primitives: 2_000_000,
            ..Frames::default()
        };
        tally.add(&frame);
        tally.add(&Frames {
            frame_ms: 25.0,
            own_ms: 17.0,
            setup_ms: 1.5,
            render_ms: 3.0,
            draw_calls: 1400,
            primitives: 2_400_000,
            ..Frames::default()
        });
        // The means, and the longest frame beside them: one frame in many
        // that takes several times the others is a jolt no mean shows.
        // A graphics card that never said its time is not made to.
        assert_eq!(
            tally.said().as_deref(),
            Some(
                "a frame of those: 17.00 ms (the longest 25.0), of which 10.00 ms the game's \
                 own work (the longest 17.0), 1.00 ms to get the picture ready and 2.50 ms to \
                 tell the graphics card what to draw; 1200 draw calls, 2200 k triangles"
            )
        );
        // Its time over the frames it timed, not over all of them.
        tally.add(&Frames {
            gpu_ms: Some(9.5),
            ..frame
        });
        let said = tally.said().unwrap_or_default();
        assert!(
            said.contains(", 9.50 ms for the graphics card to draw it;"),
            "{said}"
        );
    }

    #[test]
    fn each_run_adds_its_line_to_the_file_of_measures() {
        let file = std::env::temp_dir().join(format!("rustine-measures-{}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let said = file.to_string_lossy().to_string();
        for card in ["a card", "another"] {
            let args = <Args as clap::Parser>::parse_from([
                "rustine",
                "--screenshot",
                "shot.png",
                "--measure",
                &said,
            ]);
            let mut shots = Shots::of(&args).expect("a capture is asked for");
            shots.about(format!("{card}, 1600x900"));
            shots.measured(5.0, || Frames {
                frame_ms: 8.0,
                own_ms: 5.0,
                render_ms: 1.0,
                draw_calls: 10,
                primitives: 3000,
                ..Frames::default()
            });
            assert!(shots.due(5.0).is_none());
            assert!(shots.due(8.5).is_some());
        }
        let kept = std::fs::read_to_string(&file).unwrap_or_default();
        let _ = std::fs::remove_file(&file);
        let lines: Vec<&str> = kept.lines().collect();
        assert_eq!(lines.len(), 2, "{kept}");
        assert_eq!(
            lines[0],
            "a card, 1600x900; 0.5 frames a second; a frame of those: 8.00 ms (the longest \
             8.0), of which 5.00 ms the game's own work (the longest 5.0), 0.00 ms to get the \
             picture ready and 1.00 ms to tell the graphics card what to draw; 10 draw calls, \
             3 k triangles"
        );
        assert!(lines[1].starts_with("another, 1600x900; "), "{kept}");
    }

    #[test]
    fn only_the_frames_before_the_capture_are_measured() {
        let args = <Args as clap::Parser>::parse_from(["rustine", "--screenshot", "shot.png"]);
        let mut shots = Shots::of(&args).expect("a capture is asked for");
        let frame = || Frames {
            own_ms: 5.0,
            ..Frames::default()
        };
        // The first half of the wait (8 s) is the world settling.
        shots.measured(1.0, frame);
        assert_eq!(shots.tally.frames, 0);
        shots.measured(5.0, frame);
        assert_eq!(shots.tally.frames, 1);
        // Once a frame is captured, no more.
        assert!(shots.due(8.5).is_some());
        shots.measured(8.6, frame);
        assert_eq!(shots.tally.frames, 1);
    }
}
