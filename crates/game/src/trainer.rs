//! The trainer's resistance: what the game asks of it, from the road
//! under the rider and the virtual gear (`rustine_hub::control` does the
//! asking).
//!
//! Nothing is asked unless the player turned it on in the settings
//! (`config::Trainer`), or ticked ERG for the session they ride, and
//! never in a demo or with simulated power: the trainer is then only
//! read, as before.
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
//! - A session ridden in ERG (`session.rs`): the power its step asks,
//!   held whatever the cadence, as long as the legs turn
//!   (`rustine_hub::erg::Guard`); a road meanwhile (the road's grade as
//!   the settings say, else a flat one), and as the settings say once the
//!   session is over.

use rustine_hub::control::Wish;
use rustine_hub::erg::Hold;
use rustine_proto::zwift::trainer::{FIRST_GEAR, GEAR_RATIOS, gear_ratio};
use rustine_world::Route;

use crate::config::{Config, DEFAULT_WEIGHT_KG};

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

/// How far ahead of the rider the trainer is asked the road, metres: as
/// far as the rider goes, at `speed_mps`, in the time the trainer takes
/// to change (`config::Trainer::anticipation_ms`, measured by
/// `latency.rs`).
pub fn ahead_m(config: &Config, speed_mps: f32) -> f64 {
    let ms = config
        .trainer
        .anticipation_ms
        .min(crate::latency::MOST_MS as u16);
    f64::from(speed_mps.max(0.0)) * f64::from(ms) / 1000.0
}

/// What is wanted of the trainer while its delay is measured on its page
/// (`latency.rs`): the grade the measure says, felt as it is (the
/// difficulty left out), where the trainer is driven by the road
/// already (`wish.control`, the settings' box ticked), never holding a
/// power. Nothing else is written for it: the player asked for it.
pub fn measuring(wish: Wish, felt_pct: f32) -> Wish {
    if wish.control && wish.power_w.is_none() {
        Wish {
            grade_pct: felt_pct.clamp(STEEPEST_DOWN_PCT, STEEPEST_UP_PCT),
            ..wish
        }
    } else {
        wish
    }
}

/// The bike's share of what the trainer's physics moves, kg: as the
/// game's own.
const BIKE_KG: f32 = 8.0;
/// Whether a session may be ridden in ERG: on a trainer that says it
/// holds a power asked (`holds_power`), never in a demo nor with
/// simulated power.
pub fn erg_offered(holds_power: bool, demo: bool, simulate_power: bool) -> bool {
    holds_power && !demo && !simulate_power
}

/// What is wanted of the trainer, for the road's `grade` under the rider
/// (rise over run; 0 outside a ride), the gear, and what a session ridden
/// in ERG asks now (`erg`, none outside one). The feed writes it only
/// where `control` is true: while the settings' box is ticked (it is at
/// first) or a session is ridden in ERG, and never in a demo (`demo`) nor
/// with simulated power (`simulate_power`). That rule stays.
pub fn wish(
    config: &Config,
    demo: bool,
    simulate_power: bool,
    grade: f32,
    gear: Gear,
    erg: Option<Hold>,
) -> Wish {
    let road = Wish {
        control: config.trainer.resistance && !demo && !simulate_power,
        grade_pct: felt_grade_pct(grade, config.trainer.difficulty_pct),
        gear_ratio: gear_ratio(gear.0),
        rider_kg: config.weight_kg.unwrap_or(DEFAULT_WEIGHT_KG),
        bike_kg: BIKE_KG,
        // Virtual gears only where the rider wants them: else FTMS, and
        // the gears on the bike.
        ftms_only: !config.trainer.virtual_gears(),
        power_w: None,
    };
    match erg.filter(|_| !demo && !simulate_power) {
        None => road,
        Some(Hold::Power(watts)) => Wish {
            control: true,
            power_w: Some(watts),
            ..road
        },
        // The trainer is the session's until it is over: a flat road
        // where the settings ask none.
        Some(Hold::Road { .. }) => Wish {
            control: true,
            grade_pct: if road.control { road.grade_pct } else { 0.0 },
            ..road
        },
    }
}

/// How much of the road's grade the trainer follows now, percent: what
/// the settings ask while it is driven (`driven`: the feed drives it) and
/// the game asks the road of it (as [`wish`] says), else nothing: none
/// while it holds a session's power (`erg`). A ride's best times count
/// only where it was enough (`rustine_net::activity::MIN_GRADE_PCT`).
pub fn followed_pct(
    config: &Config,
    demo: bool,
    simulate_power: bool,
    driven: bool,
    erg: Option<Hold>,
) -> u8 {
    let held = matches!(erg, Some(Hold::Power(_)));
    if config.trainer.resistance && !demo && !simulate_power && driven && !held {
        config.trainer.difficulty_pct.min(100)
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_asked_of_the_trainer_once_the_player_unticked_it() {
        let mut config = Config::default();
        // On at first: asked, but never in a demo nor with simulated
        // power.
        assert!(config.trainer.resistance);
        let asked = |config: &Config, demo, simulated, erg| {
            wish(config, demo, simulated, 0.05, Gear::default(), erg)
        };
        assert!(asked(&config, false, false, None).control);
        assert!(!asked(&config, true, false, None).control);
        assert!(!asked(&config, false, true, None).control);
        assert!(!asked(&config, true, true, None).control);
        // Unticked: only read.
        config.trainer.resistance = false;
        assert!(!asked(&config, false, false, None).control);
        // But for a session ridden in ERG: the power held, and between
        // its powers a flat road, not the road's grade.
        let held = asked(&config, false, false, Some(Hold::Power(220)));
        assert!(held.control);
        assert_eq!(held.power_w, Some(220));
        let road = asked(&config, false, false, Some(Hold::Road { stalled: true }));
        assert!(road.control);
        assert_eq!((road.power_w, road.grade_pct), (None, 0.0));
        config.trainer.resistance = true;
        let road = asked(&config, false, false, Some(Hold::Road { stalled: false }));
        assert!((road.grade_pct - 2.5).abs() < 1e-4);
        // Never in a demo nor with simulated power, ERG or not.
        for erg in [Some(Hold::Power(220)), Some(Hold::Road { stalled: false })] {
            assert!(!asked(&config, true, false, erg).control);
            assert!(!asked(&config, false, true, erg).control);
        }
        assert!(erg_offered(true, false, false));
        assert!(!erg_offered(false, false, false));
        assert!(!erg_offered(true, true, false));
        assert!(!erg_offered(true, false, true));
    }

    #[test]
    fn a_measure_of_the_delay_asks_only_what_the_box_lets_be_asked() {
        let mut config = Config::default();
        let asked =
            |config: &Config, demo, erg| wish(config, demo, false, 0.0, Gear::default(), erg);
        // Ticked: the measure's grade, felt as it is whatever the
        // difficulty.
        let measured = measuring(asked(&config, false, None), crate::latency::STEP_PCT);
        assert!(measured.control);
        assert_eq!(measured.grade_pct, crate::latency::STEP_PCT);
        // Unticked, in a demo, or holding a power: nothing more.
        config.trainer.resistance = false;
        let unticked = asked(&config, false, None);
        assert_eq!(measuring(unticked, 8.0), unticked);
        config.trainer.resistance = true;
        let demo = asked(&config, true, None);
        assert_eq!(measuring(demo, 8.0), demo);
        let held = asked(&config, false, Some(Hold::Power(200)));
        assert_eq!(measuring(held, 8.0), held);
    }

    #[test]
    fn the_road_is_asked_as_far_ahead_as_the_trainer_is_late() {
        let mut config = Config::default();
        // None at first.
        assert_eq!(ahead_m(&config, 10.0), 0.0);
        config.trainer.anticipation_ms = 1200;
        assert!((ahead_m(&config, 10.0) - 12.0).abs() < 1e-9);
        assert_eq!(ahead_m(&config, -1.0), 0.0);
        // Never more than the most a measure says.
        config.trainer.anticipation_ms = 60_000;
        assert!((ahead_m(&config, 10.0) - 30.0).abs() < 1e-9);
    }

    #[test]
    fn the_grade_is_followed_only_while_the_trainer_is_driven() {
        let mut config = Config::default();
        assert_eq!(followed_pct(&config, false, false, true, None), 50);
        // Only read, in a demo, on simulated power: none of it.
        assert_eq!(followed_pct(&config, false, false, false, None), 0);
        assert_eq!(followed_pct(&config, true, false, true, None), 0);
        assert_eq!(followed_pct(&config, false, true, true, None), 0);
        // Holding a session's power: none; on its road between, as said.
        let held = Some(Hold::Power(200));
        assert_eq!(followed_pct(&config, false, false, true, held), 0);
        let road = Some(Hold::Road { stalled: false });
        assert_eq!(followed_pct(&config, false, false, true, road), 50);
        config.trainer.difficulty_pct = 80;
        assert_eq!(followed_pct(&config, false, false, true, None), 80);
        config.trainer.resistance = false;
        assert_eq!(followed_pct(&config, false, false, true, None), 0);
        assert_eq!(followed_pct(&config, false, false, true, road), 0);
    }

    #[test]
    fn virtual_gears_go_with_zwift_s_controllers_unless_said() {
        let mut config = Config::default();
        let asked = |config: &Config| wish(config, false, false, 0.0, Gear::default(), None);
        // Riding with Zwift's controllers, as at first: Zwift's protocol
        // where the trainer speaks it.
        assert!(config.trainer.virtual_gears());
        assert!(!asked(&config).ftms_only);
        // Without them: FTMS, the gears shifted on the bike.
        config.trainer.controllers = false;
        assert!(!config.trainer.virtual_gears());
        assert!(asked(&config).ftms_only);
        // Said otherwise on the trainer's page, either way.
        config.trainer.virtual_gears = Some(true);
        assert!(!asked(&config).ftms_only);
        config.trainer.controllers = true;
        config.trainer.virtual_gears = Some(false);
        assert!(asked(&config).ftms_only);
        // A file that says nothing of it follows the controllers.
        let read: Config = serde_json::from_str(r#"{"trainer":{"controllers":false}}"#).unwrap();
        assert_eq!(read.trainer.virtual_gears, None);
        assert!(!read.trainer.virtual_gears());
    }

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
