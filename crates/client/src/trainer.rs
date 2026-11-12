//! The trainer's resistance: what the game asks of it, from the road
//! under the rider and the virtual gear (`rustine_hub::control` does the
//! asking).
//!
//! Nothing is asked unless the player turned it on in the settings
//! (`config::Trainer`), and never in a demo or with simulated power: the
//! trainer is then only read, as before.
//!
//! - The road: its grade over a dozen metres around the rider (a trainer
//!   is not to jolt at every point of a route), times the difficulty, and
//!   within what a trainer can do; flat on the track, in the menus, and
//!   once a ride is over.
//! - The gears: Zwift's 24, from gear 12, on a trainer that speaks Zwift's
//!   protocol, shifted with the Ride's shifters (left easier, right
//!   harder) or `+` and `-`. The game's speed does not come from them but
//!   from the power, as ever: a gear changes how the power is made, not
//!   how fast it goes.

use bevy::input::keyboard::Key;
use bevy::prelude::*;
use rustine_hub::control::Wish;
use rustine_proto::zwift::trainer::{FIRST_GEAR, GEAR_RATIOS, gear_ratio};
use rustine_world::Route;

use crate::config::Config;
use crate::devices::Devices;
use crate::ride::RideSession;
use crate::route::Course;
use crate::ui::DEFAULT_WEIGHT_KG;
use crate::{Args, Screen};

/// The virtual gear, counted from 1 (the easiest): kept from one ride to
/// the next, from gear 12 when the game starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gear(pub usize);

impl Default for Gear {
    fn default() -> Self {
        Self(FIRST_GEAR)
    }
}

impl Gear {
    pub const COUNT: usize = GEAR_RATIOS.len();

    /// `by` gears harder (easier when negative), within the range.
    pub fn shifted(self, by: i32) -> Self {
        Self(
            self.0
                .saturating_add_signed(by as isize)
                .clamp(1, Self::COUNT),
        )
    }
}

/// The steepest climb and descent a trainer is asked for, percent.
const STEEPEST_UP_PCT: f32 = 20.0;
const STEEPEST_DOWN_PCT: f32 = -10.0;

/// The grade a trainer is asked for, percent, for the road's (rise over
/// run) and the difficulty (percent).
pub fn felt_grade_pct(grade: f32, difficulty_pct: u8) -> f32 {
    let scale = f32::from(difficulty_pct.min(100)) / 100.0;
    (grade * 100.0 * scale).clamp(STEEPEST_DOWN_PCT, STEEPEST_UP_PCT)
}

/// Where the road's grade is looked at, metres from the rider.
const AROUND_M: [f64; 5] = [-6.0, -3.0, 0.0, 3.0, 6.0];

/// The road's grade around a place, rise over run.
pub fn road_grade(route: &Route, distance_m: f64) -> f32 {
    let sum: f32 = AROUND_M
        .iter()
        .map(|d| route.along(distance_m + d).grade)
        .sum();
    sum / AROUND_M.len() as f32
}

/// The bike's share of what the trainer's physics moves, kg: as the
/// game's own.
const BIKE_KG: f32 = 8.0;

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
    let mut by = devices.take_shifts();
    let plus = Key::Character("+".into());
    let minus = Key::Character("-".into());
    if keys.just_pressed(plus) || codes.just_pressed(KeyCode::NumpadAdd) {
        by += 1;
    }
    if keys.just_pressed(minus) || codes.just_pressed(KeyCode::NumpadSubtract) {
        by -= 1;
    }
    if by != 0 && *screen.get() == Screen::Ride && devices.gears() {
        devices.gear = devices.gear.shifted(by);
    }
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
        Some(route) if riding => road_grade(route, session.motion.distance_m),
        _ => 0.0,
    };
    devices.wish(Wish {
        control: config.trainer.resistance && !args.demo && !args.simulate_power,
        grade_pct: felt_grade_pct(grade, config.trainer.difficulty_pct),
        gear_ratio: gear_ratio(devices.gear.0),
        rider_kg: config.weight_kg.unwrap_or(DEFAULT_WEIGHT_KG),
        bike_kg: BIKE_KG,
        ftms_only: false,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_the_road_at_first_and_within_reason() {
        // 6 % at the default difficulty: 3 %.
        assert!((felt_grade_pct(0.06, 50) - 3.0).abs() < 1e-4);
        // All of it, none of it.
        assert!((felt_grade_pct(0.06, 100) - 6.0).abs() < 1e-4);
        assert_eq!(felt_grade_pct(0.06, 0), 0.0);
        // Descents too, and never steeper than a trainer is asked.
        assert!((felt_grade_pct(-0.08, 50) + 4.0).abs() < 1e-4);
        assert_eq!(felt_grade_pct(0.35, 100), STEEPEST_UP_PCT);
        assert_eq!(felt_grade_pct(-0.30, 100), STEEPEST_DOWN_PCT);
        // A difficulty past 100 is 100.
        assert_eq!(felt_grade_pct(0.06, 250), felt_grade_pct(0.06, 100));
    }

    #[test]
    fn gears_stay_within_the_range() {
        let first = Gear::default();
        assert_eq!(first, Gear(12));
        assert_eq!(first.shifted(1), Gear(13));
        assert_eq!(first.shifted(-2), Gear(10));
        assert_eq!(Gear(24).shifted(1), Gear(24));
        assert_eq!(Gear(1).shifted(-1), Gear(1));
        assert_eq!(Gear(3).shifted(-10), Gear(1));
        assert_eq!(Gear::COUNT, 24);
    }
}
