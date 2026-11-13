//! Updates (`rustine_game::update`): checked for at start, followed every
//! frame, and the game closed once an unattended update has started the
//! new one.

use bevy::prelude::*;

pub use rustine_game::update::{Offer, Stage};

use crate::Args;

/// The updater, as a resource.
#[derive(Resource, Deref, DerefMut)]
pub struct Updater(pub rustine_game::update::Updater);

pub struct UpdatePlugin;

impl Plugin for UpdatePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Updater(rustine_game::update::Updater::new()))
            .add_systems(Startup, start)
            .add_systems(Update, follow);
    }
}

fn start(args: Res<Args>, mut updater: ResMut<Updater>) {
    #[cfg(debug_assertions)]
    if let Some(stage) = args
        .preview
        .as_deref()
        .and_then(rustine_game::update::preview)
    {
        updater.stage = stage;
        return;
    }
    let check = !(args.no_update || args.demo || args.screenshot.is_some());
    updater.start(check, args.unattended_update);
}

fn follow(mut updater: ResMut<Updater>, mut exit: MessageWriter<AppExit>) {
    if updater.follow() {
        exit.write(AppExit::Success);
    }
}
