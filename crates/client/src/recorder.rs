//! Rides kept (`rustine_game::recorder`): a journal started with a ride
//! from the menu of an account, a line a second, sent when it ends or
//! back on the menu.

use std::sync::atomic::Ordering;

use bevy::prelude::*;

use crate::config::Config;
use crate::ride::{RideOrigin, RideSession};
use crate::route::Course;
use crate::ui::Ui;
use crate::{Args, Screen};

/// The recorder, as a resource.
#[derive(Resource, Default, Deref, DerefMut)]
pub struct Recorder(pub rustine_game::recorder::Recorder);

/// A ride with an account on a server that keeps rides is kept; a demo,
/// or a try without an account, is not.
fn start(
    mut recorder: ResMut<Recorder>,
    args: Res<Args>,
    origin: Res<RideOrigin>,
    config: Res<Config>,
    ui: Res<Ui>,
    course: Res<Course>,
) {
    let keep = !args.demo && origin.0 == Screen::Menu && config.token.is_some() && ui.keeps_rides();
    recorder.start(
        keep,
        config.server.as_deref(),
        config.username.as_deref(),
        course.route.as_deref(),
    );
}

/// Writes the second that has just gone by.
fn record(mut recorder: ResMut<Recorder>, session: Res<RideSession>, course: Res<Course>) {
    recorder.record(&session, course.route.as_deref());
}

/// Back on the menu with rides the server has not taken: another try.
fn retry(recorder: Res<Recorder>, config: Res<Config>) {
    if recorder.waiting.load(Ordering::SeqCst) == 0 {
        return;
    }
    if let (Some(server), Some(token), Some(username)) =
        (&config.server, &config.token, &config.username)
    {
        recorder.send_waiting(server, token, username);
    }
}

/// The ride is over: its journal is closed, and sent.
fn finish(mut recorder: ResMut<Recorder>, config: Res<Config>) {
    recorder.finish(
        config.server.as_deref(),
        config.token.as_deref(),
        config.username.as_deref(),
    );
}

pub struct RecorderPlugin;

impl Plugin for RecorderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Recorder>()
            .add_systems(OnEnter(Screen::Ride), start.after(crate::ride::start_ride))
            .add_systems(
                Update,
                record
                    .after(crate::ride::advance)
                    .run_if(in_state(Screen::Ride)),
            )
            .add_systems(OnExit(Screen::Ride), finish)
            .add_systems(OnEnter(Screen::Menu), retry);
    }
}
