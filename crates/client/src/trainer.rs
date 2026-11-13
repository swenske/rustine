//! The trainer (`rustine_game::trainer`): the gears shifted from the
//! Ride's shifters and the keyboard, and what is asked of the trainer,
//! every frame.

use bevy::input::keyboard::Key;
use bevy::prelude::*;

pub use rustine_game::trainer::Gear;
use rustine_game::trainer::road_grade;

use crate::config::Config;
use crate::devices::Devices;
use crate::ride::RideSession;
use crate::route::Course;
use crate::{Args, Screen};

pub struct TrainerPlugin;

impl Plugin for TrainerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (shift, wish).chain());
    }
}

/// Shifts with the Ride's shifters and the keyboard, during a ride and
/// on a trainer that has gears; presses elsewhere are let go.
fn shift(
    screen: Res<State<Screen>>,
    keys: Res<ButtonInput<Key>>,
    codes: Res<ButtonInput<KeyCode>>,
    mut devices: ResMut<Devices>,
) {
    let mut by = 0;
    let plus = Key::Character("+".into());
    let minus = Key::Character("-".into());
    if keys.just_pressed(plus) || codes.just_pressed(KeyCode::NumpadAdd) {
        by += 1;
    }
    if keys.just_pressed(minus) || codes.just_pressed(KeyCode::NumpadSubtract) {
        by -= 1;
    }
    devices.shift(by, *screen.get() == Screen::Ride);
}

/// Tells the feed what is wanted of the trainer, every frame: it writes
/// only what changed, and only once the player asked for it.
fn wish(
    config: Res<Config>,
    args: Res<Args>,
    screen: Res<State<Screen>>,
    course: Res<Course>,
    session: Res<RideSession>,
    devices: Res<Devices>,
) {
    let riding = *screen.get() == Screen::Ride;
    let grade = match &course.route {
        Some(route) if riding => road_grade(route, session.road_m()),
        _ => 0.0,
    };
    devices.wish(rustine_game::trainer::wish(
        &config,
        args.demo,
        args.simulate_power,
        grade,
        devices.gear,
    ));
}
