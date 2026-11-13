//! Captures (`rustine_game::screenshot`): `--screenshot` and its friends.

use std::sync::atomic::Ordering;

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use rustine_game::screenshot::Shots;

use crate::Args;

/// The captures of this run, as a resource.
#[derive(Resource, Deref, DerefMut)]
struct Plan(Shots);

pub struct ScreenshotPlugin;

impl Plugin for ScreenshotPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, plan).add_systems(Last, take);
    }
}

fn plan(mut commands: Commands, args: Res<Args>) {
    if let Some(shots) = Shots::of(&args) {
        commands.insert_resource(Plan(shots));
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
    if let Some(path) = plan.due(now) {
        let saved = plan.saved();
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path))
            .observe(move |_: On<ScreenshotCaptured>| {
                saved.fetch_add(1, Ordering::SeqCst);
            });
    }
    if plan.finished(now) {
        exit.write(AppExit::Success);
    }
}
