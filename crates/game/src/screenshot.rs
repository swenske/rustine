//! `--screenshot <file>`: save one frame after a delay, then quit. Used to
//! check how the game looks without sitting in front of it. With
//! `--screenshots <n>`, that many frames in a row: a picture says nothing of
//! what flickers, the difference between two frames of a still scene does.
//! `--screenshots-every <s>` spaces them out, for what wavers more slowly.
//!
//! What the game shell does: ask [`Shots::due`] every frame, capture the
//! frame to the file it names, count it in [`Shots::saved`] once it is
//! on the disk, and close once [`Shots::finished`].

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use tracing::info;

use crate::args::Args;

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
        })
    }

    /// A frame at `now` (seconds since the start): where to save it, if it
    /// is one to capture. One frame at each turn of the loop, unless they
    /// are to be spaced out: the frames of a burst follow one another.
    pub fn due(&mut self, now: f32) -> Option<PathBuf> {
        if self.requested == 0 && now >= self.at / 2.0 {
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
}
