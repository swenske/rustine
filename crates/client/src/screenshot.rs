//! `--screenshot <file>`: save one frame after a delay, then quit. Used to
//! check how the game looks without sitting in front of it.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};

use crate::Args;

#[derive(Resource)]
struct Plan {
    path: PathBuf,
    at: f32,
    requested: bool,
    saved: Arc<AtomicBool>,
    saved_at: Option<f32>,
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
            requested: false,
            saved: Arc::new(AtomicBool::new(false)),
            saved_at: None,
        });
    }
}

fn take(
    mut commands: Commands,
    time: Res<Time<Real>>,
    plan: Option<ResMut<Plan>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut plan) = plan else { return };
    let now = time.elapsed_secs();
    if !plan.requested && now >= plan.at {
        plan.requested = true;
        let saved = plan.saved.clone();
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(plan.path.clone()))
            .observe(move |_: On<ScreenshotCaptured>| saved.store(true, Ordering::SeqCst));
    }
    if plan.saved.load(Ordering::SeqCst) {
        let saved_at = *plan.saved_at.get_or_insert(now);
        // Give the file a moment to be written.
        if now - saved_at > 1.0 {
            exit.write(AppExit::Success);
        }
    }
}
