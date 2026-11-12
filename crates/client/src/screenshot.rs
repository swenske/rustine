//! `--screenshot <file>`: save one frame after a delay, then quit. Used to
//! check how the game looks without sitting in front of it. With
//! `--screenshots <n>`, that many frames in a row: a picture says nothing of
//! what flickers, the difference between two frames of a still scene does.
//! `--screenshots-every <s>` spaces them out, for what wavers more slowly.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};

use crate::Args;

#[derive(Resource)]
struct Plan {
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

pub struct ScreenshotPlugin;

impl Plugin for ScreenshotPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, plan).add_systems(Last, take);
    }
}

fn plan(mut commands: Commands, args: Res<Args>) {
    if let Some(path) = &args.screenshot {
        commands.insert_resource(Plan {
            path: path.clone(),
            at: args.screenshot_after,
            wanted: args.screenshots.max(1),
            requested: 0,
            every: args.screenshots_every.max(0.0),
            saved: Arc::new(AtomicU32::new(0)),
            saved_at: None,
            frames: 0,
        });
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

fn take(
    mut commands: Commands,
    time: Res<Time<Real>>,
    plan: Option<ResMut<Plan>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut plan) = plan else { return };
    let now = time.elapsed_secs();
    if plan.requested == 0 && now >= plan.at / 2.0 {
        plan.frames += 1;
    }
    // One frame at each turn of the loop, unless they are to be spaced
    // out: the frames of a burst follow one another.
    if plan.requested < plan.wanted && now >= plan.at + plan.every * plan.requested as f32 {
        if plan.requested == 0 {
            // How fast it went, for whoever reads the log of a capture.
            let seconds = (plan.at / 2.0).max(0.001);
            info!(
                "{} frames in the last {:.1} s before the capture: {:.1} a second",
                plan.frames,
                seconds,
                plan.frames as f32 / seconds
            );
        }
        let path = numbered(&plan.path, plan.requested, plan.wanted);
        plan.requested += 1;
        let saved = plan.saved.clone();
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path))
            .observe(move |_: On<ScreenshotCaptured>| {
                saved.fetch_add(1, Ordering::SeqCst);
            });
    }
    if plan.saved.load(Ordering::SeqCst) >= plan.wanted {
        let saved_at = *plan.saved_at.get_or_insert(now);
        // Give the files a moment to be written.
        if now - saved_at > 1.0 {
            exit.write(AppExit::Success);
        }
    }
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
