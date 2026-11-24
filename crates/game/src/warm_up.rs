//! A warm-up on the velodrome before a route: a few laps while the route
//! gets ready behind, then the picture fades out and back in on the road.
//! The laps are kept only where the player asks (`config::WarmUp::keep`):
//! as a ride of their own, over once the road is reached; the route's is
//! recorded from there.
//!
//! The laps are counted from the finish line (a ride starts a little
//! before it), and the last one ends on it. If the route is not ready by
//! then the rider goes on lapping, told how far it is; if it cannot be
//! made ready, the track stays theirs.

use crate::i18n::t;
use crate::ride::start_m;
use crate::tr;
use crate::velodrome::{LAP_M, finish_line_m};

/// How long the picture takes to go dark, and to come back, seconds.
const FADE_S: f32 = 0.8;

/// Where the route stands, as the warm-up sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Route {
    /// On its way, this share of it (0 to 1).
    Coming(f32),
    Ready,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Lapping,
    /// The laps are done; the route is not.
    Waiting(f32),
    /// The route will not come.
    Failed,
    /// Going dark, this far (0 to 1).
    Fading(f32),
    /// Coming back on the road, this dark.
    Arriving(f32),
    Done,
}

/// What a frame of the warm-up asks of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Go on as it is.
    Ride,
    /// Now, in the dark: onto the route.
    Switch,
    /// The warm-up is over.
    Done,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WarmUp {
    laps: u32,
    phase: Phase,
}

/// The metres ridden from the start of a ride to the finish line.
fn to_the_line_m() -> f64 {
    (f64::from(finish_line_m()) - start_m()).rem_euclid(f64::from(LAP_M))
}

impl WarmUp {
    pub fn new(laps: u32) -> Self {
        Self {
            laps: laps.max(1),
            phase: Phase::Lapping,
        }
    }

    /// The lap being ridden, from 1, `distance_m` into the ride.
    pub fn lap(&self, distance_m: f64) -> u32 {
        let from_line = distance_m - to_the_line_m();
        ((from_line.max(0.0) / f64::from(LAP_M)) as u32 + 1).min(self.laps)
    }

    /// Whether the laps are done, `distance_m` into the ride.
    fn laps_done(&self, distance_m: f64) -> bool {
        distance_m >= to_the_line_m() + f64::from(self.laps) * f64::from(LAP_M)
    }

    /// A frame of `dt` seconds, `distance_m` into the ride, the route as
    /// it stands.
    pub fn step(&mut self, distance_m: f64, route: Route, dt: f32) -> Step {
        let fade = dt / FADE_S;
        self.phase = match self.phase {
            Phase::Lapping | Phase::Waiting(_) if self.laps_done(distance_m) => match route {
                Route::Ready => Phase::Fading(0.0),
                Route::Failed => Phase::Failed,
                Route::Coming(share) => Phase::Waiting(share),
            },
            Phase::Lapping | Phase::Waiting(_) if route == Route::Failed => Phase::Failed,
            Phase::Fading(dark) if dark + fade >= 1.0 => {
                self.phase = Phase::Arriving(1.0);
                return Step::Switch;
            }
            Phase::Fading(dark) => Phase::Fading(dark + fade),
            Phase::Arriving(dark) if dark - fade <= 0.0 => Phase::Done,
            Phase::Arriving(dark) => Phase::Arriving(dark - fade),
            phase => phase,
        };
        if self.phase == Phase::Done {
            Step::Done
        } else {
            Step::Ride
        }
    }

    /// How dark the picture is, 0 to 1.
    pub fn dark(&self) -> f32 {
        match self.phase {
            Phase::Fading(dark) | Phase::Arriving(dark) => dark.clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    /// Whether the rider is still on the track (the route not reached).
    pub fn on_the_track(&self) -> bool {
        !matches!(self.phase, Phase::Arriving(_) | Phase::Done)
    }

    /// What the HUD says of it, `distance_m` into the ride.
    pub fn words(&self, distance_m: f64) -> Option<String> {
        match self.phase {
            Phase::Lapping => Some(tr!(
                "hud.warm_up_lap",
                lap = self.lap(distance_m),
                of = self.laps
            )),
            Phase::Waiting(share) => Some(tr!(
                "hud.warm_up_waiting",
                share = format!("{:.0}", share * 100.0)
            )),
            Phase::Failed => Some(t("hud.warm_up_failed").to_string()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The metres ridden when `laps` laps are done.
    fn after(laps: u32) -> f64 {
        to_the_line_m() + f64::from(laps) * f64::from(LAP_M)
    }

    #[test]
    fn the_laps_are_counted_from_the_line() {
        let w = WarmUp::new(4);
        assert_eq!(to_the_line_m(), 20.0);
        assert_eq!(w.lap(0.0), 1);
        assert_eq!(w.lap(after(1) - 1.0), 1);
        assert_eq!(w.lap(after(1) + 1.0), 2);
        assert_eq!(w.lap(after(9)), 4);
        assert_eq!(
            w.words(after(2) + 5.0).unwrap(),
            "Échauffement : tour 3 sur 4"
        );
    }

    #[test]
    fn a_route_ready_comes_after_the_last_lap_in_the_dark() {
        let mut w = WarmUp::new(2);
        // Ready early: the laps go on.
        assert_eq!(w.step(100.0, Route::Ready, 0.1), Step::Ride);
        assert_eq!(w.dark(), 0.0);
        // On the line: into the dark, the switch once, then the road.
        let mut steps = Vec::new();
        for _ in 0..40 {
            steps.push(w.step(after(2), Route::Ready, 0.1));
        }
        assert_eq!(steps.iter().filter(|s| **s == Step::Switch).count(), 1);
        let switch = steps.iter().position(|s| *s == Step::Switch).unwrap();
        assert!(
            switch >= 7,
            "the switch at {switch}: the picture goes dark first"
        );
        assert_eq!(steps.last(), Some(&Step::Done));
        assert!(!w.on_the_track());
        assert_eq!(w.dark(), 0.0);
        assert!(w.words(after(2)).is_none());
    }

    #[test]
    fn a_route_not_ready_keeps_the_rider_lapping() {
        let mut w = WarmUp::new(1);
        assert_eq!(
            w.step(after(1) + 10.0, Route::Coming(0.63), 0.1),
            Step::Ride
        );
        assert_eq!(
            w.words(after(1) + 10.0).unwrap(),
            "Échauffement fini : le parcours se prépare (63 %)"
        );
        assert!(w.on_the_track());
        // Ready: on its way.
        assert_eq!(w.step(after(1) + 30.0, Route::Ready, 0.1), Step::Ride);
        assert!(w.dark() >= 0.0);
        let switched = (0..20).any(|_| w.step(after(1) + 40.0, Route::Ready, 0.1) == Step::Switch);
        assert!(switched);
    }

    #[test]
    fn a_route_that_fails_leaves_the_track_to_the_rider() {
        let mut w = WarmUp::new(3);
        assert_eq!(w.step(50.0, Route::Failed, 0.1), Step::Ride);
        assert!(w.on_the_track());
        assert_eq!(
            w.words(50.0).unwrap(),
            "Le parcours n'a pas pu être préparé : la piste reste à toi."
        );
        // And stays so.
        assert_eq!(w.step(after(5), Route::Failed, 0.1), Step::Ride);
        assert!(w.on_the_track());
    }
}
