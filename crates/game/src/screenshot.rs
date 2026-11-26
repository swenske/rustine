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
//! it was measured on ([`Shots::about`]). The same line says how the run
//! began ([`Run`]): how long the game took to be there and its route to
//! be ready, and, of all the frames since, the longest and those long
//! enough to be felt. A graphics card makes ready what it draws the first
//! time it draws it, which the mean of the last frames never shows; it is
//! what tells a first start from the next ones, and one way of drawing
//! from another.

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
    /// How the run began, and all its frames since.
    run: Run,
}

/// A frame this long is felt, milliseconds: twenty frames a second.
const FELT_MS: f64 = 50.0;

/// How a run began and went on, before its capture: how long the game
/// took to be there (seconds from its start to its first frame) and its
/// route to be ready; and all the frames drawn since, but while a route
/// was getting ready: how many, the longest, how many are felt, and the
/// pipelines the graphics card was given since the start.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Run {
    began_s: Option<f32>,
    ready_s: f32,
    frames: u32,
    longest_ms: f64,
    felt: u32,
    pipelines: u64,
}

impl Run {
    fn add(&mut self, frame: &Frames) {
        self.frames += 1;
        self.longest_ms = self.longest_ms.max(frame.frame_ms);
        if frame.frame_ms > FELT_MS {
            self.felt += 1;
        }
        self.pipelines = self.pipelines.max(frame.pipelines);
    }

    /// What it says: nothing where the game never said when it began.
    fn said(&self) -> Option<String> {
        let began = self.began_s?;
        Some(format!(
            "the game was there in {began:.1} s and its route in {:.1} s more; of the {} \
             frames since, the longest {:.0} ms and {} over {FELT_MS:.0} ms; {} pipelines \
             compiled",
            self.ready_s, self.frames, self.longest_ms, self.felt, self.pipelines,
        ))
    }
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
            run: Run::default(),
        })
    }

    /// The game is there: its first frame comes `seconds` after it
    /// started. Said once.
    pub fn began(&mut self, seconds: f32) {
        self.run.began_s.get_or_insert(seconds);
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

    /// What the frame at `now` took, asked of every frame until one is
    /// captured: before [`Shots::due`]. `loading` (so many seconds so
    /// far): a route is getting ready, which is no frame of the run's.
    pub fn measured(&mut self, now: f32, loading: Option<f32>, frame: impl FnOnce() -> Frames) {
        if self.requested > 0 {
            return;
        }
        if let Some(seconds) = loading {
            self.run.ready_s = seconds;
            return;
        }
        let frame = frame();
        self.run.add(&frame);
        if self.counted(now) {
            self.tally.add(&frame);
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
            let run = self.run.said();
            if let Some(run) = &run {
                info!("{run}");
            }
            if let Some(file) = &self.measure {
                let line = format!(
                    "{}; {:.1} frames a second; {}{}\n",
                    self.about,
                    self.frames as f32 / seconds,
                    said.as_deref().unwrap_or("nothing measured"),
                    run.map(|run| format!("; {run}")).unwrap_or_default(),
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

/// A picture kept as the light is (linear, each pixel four numbers: red,
/// green, blue and how opaque) made what a file and an ordinary screen
/// hold: eight bits a number, the colours along sRGB's curve. A window
/// whose picture goes to a screen in its high dynamic range is read so:
/// brighter than white is white here, and what is no number is black.
///
/// Along the curve first, and only then to eight bits: the other way
/// round, the darkest two thirds of the steps fall on a handful of
/// values, and a night is bands.
pub fn srgb8(linear: &[f32]) -> Vec<u8> {
    let byte = |v: f32| (v * 255.0).round() as u8;
    let curve = |v: f32| {
        // A comparison with what is no number is false: it stays 0.
        let v = if v > 0.0 { v.min(1.0) } else { 0.0 };
        byte(if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        })
    };
    // A pixel cut short at the end is left out.
    let (pixels, _) = linear.as_chunks::<4>();
    pixels
        .iter()
        .flat_map(|&[red, green, blue, opaque]| {
            let opaque = if opaque > 0.0 { opaque.min(1.0) } else { 0.0 };
            [curve(red), curve(green), curve(blue), byte(opaque)]
        })
        .collect()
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
            // The second run says when it began, and waited for a route.
            if card == "another" {
                shots.began(2.4);
                shots.began(9.9);
                shots.measured(0.0, Some(6.5), Frames::default);
            }
            shots.measured(5.0, None, || Frames {
                frame_ms: 8.0,
                own_ms: 5.0,
                render_ms: 1.0,
                draw_calls: 10,
                primitives: 3000,
                pipelines: 41,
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
        // The same, and how the run began: said once, the route's wait
        // no frame of it.
        assert!(lines[1].starts_with("another, 1600x900; "), "{kept}");
        assert!(
            lines[1].ends_with(
                "3 k triangles; the game was there in 2.4 s and its route in 6.5 s more; of \
                 the 1 frames since, the longest 8 ms and 0 over 50 ms; 41 pipelines compiled"
            ),
            "{kept}"
        );
    }

    #[test]
    fn a_run_says_its_longest_frame_and_those_that_are_felt() {
        let mut run = Run::default();
        // Nothing said of a run that never said when it began.
        assert_eq!(run.said(), None);
        run.began_s = Some(3.25);
        run.ready_s = 12.0;
        for (frame_ms, pipelines) in [(4.0, 10), (180.0, 60), (4.0, 60), (51.0, 61), (50.0, 61)] {
            run.add(&Frames {
                frame_ms,
                pipelines,
                ..Frames::default()
            });
        }
        assert_eq!(
            run.said().as_deref(),
            Some(
                "the game was there in 3.2 s and its route in 12.0 s more; of the 5 frames \
                 since, the longest 180 ms and 2 over 50 ms; 61 pipelines compiled"
            )
        );
    }

    #[test]
    fn a_picture_kept_as_the_light_is_becomes_a_file_s() {
        // Black, white, and the middle grey of a screen, which is a fifth
        // of white's light; how opaque goes straight.
        assert_eq!(
            srgb8(&[0.0, 1.0, 0.2159, 1.0, 0.5, 0.5, 0.5, 0.5]),
            [0, 255, 128, 255, 188, 188, 188, 128]
        );
        // Brighter than white is white, less than nothing and what is no
        // number are black; a pixel cut short is left out.
        assert_eq!(
            srgb8(&[4.0, -1.0, f32::NAN, 2.0, 0.3, 0.3]),
            [255, 0, 0, 255]
        );
        // The dark is where it counts: a thousandth of white's light is
        // the third step of a file, and each of the first steps is told
        // from the next. Brought to eight bits before the curve, all of
        // them under a five-hundredth would be black.
        assert_eq!(srgb8(&[0.001, 0.0003, 0.0006, 1.0])[..3], [3, 1, 2]);
        let dark: Vec<f32> = (0..64)
            .flat_map(|k| [k as f32 / 64.0 * 0.02, 0.0, 0.0, 1.0])
            .collect();
        let reds: Vec<u8> = srgb8(&dark).chunks(4).map(|pixel| pixel[0]).collect();
        assert!(reds.windows(2).all(|pair| pair[1] >= pair[0]));
        let mut steps = reds.clone();
        steps.dedup();
        assert!(steps.len() > 30, "{steps:?}");
        // And it gives back what a file's colour was made from.
        for said in [1u8, 17, 64, 128, 200, 254] {
            let v = f32::from(said) / 255.0;
            let light = if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            };
            assert_eq!(srgb8(&[light, light, light, 1.0])[0], said);
        }
    }

    #[test]
    fn only_the_frames_before_the_capture_are_measured() {
        let args = <Args as clap::Parser>::parse_from(["rustine", "--screenshot", "shot.png"]);
        let mut shots = Shots::of(&args).expect("a capture is asked for");
        let frame = || Frames {
            own_ms: 5.0,
            ..Frames::default()
        };
        // The first half of the wait (8 s) is the world settling: a
        // frame of the run, not one of those its mean is made of.
        shots.measured(1.0, None, frame);
        assert_eq!((shots.tally.frames, shots.run.frames), (0, 1));
        shots.measured(5.0, None, frame);
        assert_eq!((shots.tally.frames, shots.run.frames), (1, 2));
        // While a route gets ready, no frame is asked for.
        shots.measured(5.0, Some(2.0), || {
            panic!("no frame of a route getting ready")
        });
        assert_eq!((shots.tally.frames, shots.run.frames), (1, 2));
        assert_eq!(shots.run.ready_s, 2.0);
        // Once a frame is captured, no more.
        assert!(shots.due(8.5).is_some());
        shots.measured(8.6, None, frame);
        assert_eq!((shots.tally.frames, shots.run.frames), (1, 2));
    }
}
