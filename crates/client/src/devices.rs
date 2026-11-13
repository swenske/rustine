//! The bike's devices (`rustine_game::devices`): started with the game,
//! drained every frame, let go when it ends.

use bevy::app::{AppExit, OnAppExitSystems};
use bevy::prelude::*;

use crate::Args;

/// The devices, as a resource.
#[derive(Resource, Default, Deref, DerefMut)]
pub struct Devices(pub rustine_game::devices::Devices);

pub struct DevicesPlugin;

impl Plugin for DevicesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Devices>()
            .add_systems(Startup, start)
            .add_systems(PreUpdate, drain)
            .add_systems(Last, stop.in_set(OnAppExitSystems));
    }
}

/// The game ends: the trainer is handed back and every device let go
/// now, while the game waits for it, rather than whenever what is left
/// of the game goes.
fn stop(mut exits: MessageReader<AppExit>, mut devices: ResMut<Devices>) {
    if exits.read().next().is_some() {
        devices.stop();
    }
}

fn start(args: Res<Args>, mut devices: ResMut<Devices>) {
    devices.start(!args.no_bluetooth, args.adapter);
}

fn drain(time: Res<Time<Real>>, mut devices: ResMut<Devices>) {
    devices.drain(time.elapsed_secs_f64());
}
