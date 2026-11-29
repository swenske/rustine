//! Looking a route over rather than riding it: the rider is set along the
//! road, played forward at a chosen pace or paused, moved by hand a few
//! metres or to any place of its profile. Its pace is a ride's (1×: as a
//! rider rides the road there, at the power a route's time is told at,
//! `overview::pace_mps`), or two, three or five times as fast. Round a
//! loop, it counts the laps as a ride does: one more each time the line
//! is crossed going on, one less going back. Nothing of it is kept, nobody
//! is met, and the trainer is left alone (`trainer::wish`, as in a demo).

use crate::tr;

/// The paces it can play at: so many times a ride's.
pub const PACES: [u8; 4] = [1, 2, 3, 5];
/// How far a step by hand goes, metres, and with Shift.
pub const STEP_M: f64 = 10.0;
pub const LONG_STEP_M: f64 = 100.0;

/// What is asked of an inspection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ask {
    /// Play, or pause.
    Toggle,
    Faster,
    Slower,
    /// That pace of [`PACES`], playing.
    Pace(usize),
    /// Forward (or back) so many metres.
    By(f64),
    /// To that share of the road, from 0 to 1.
    To(f64),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Inspection {
    pub playing: bool,
    pace: usize,
    laps: u32,
}

/// Where `at` metres is on a road `length` long: round a loop, between the
/// ends of a road that has ends.
fn on_the_road(at: f64, length: f64, closed: bool) -> f64 {
    if closed {
        at.rem_euclid(length.max(1.0))
    } else {
        at.clamp(0.0, (length - 0.5).max(0.0))
    }
}

impl Inspection {
    /// The laps done round a loop.
    pub fn laps(&self) -> u32 {
        self.laps
    }

    /// From `at` to `to` metres (not yet put on the road): round a loop,
    /// over its line one way or the other.
    fn going(&mut self, to: f64, length: f64, closed: bool) -> f64 {
        if closed {
            let turns = (to / length.max(1.0)).floor();
            if turns >= 1.0 {
                self.laps += turns as u32;
            } else if turns < 0.0 {
                self.laps = self.laps.saturating_sub((-turns) as u32);
            }
        }
        on_the_road(to, length, closed)
    }

    /// The pace taken, of [`PACES`].
    pub fn pace(&self) -> usize {
        self.pace
    }

    /// How fast it goes where a ride goes at `ridden_mps`.
    pub fn speed_mps(&self, ridden_mps: f32) -> f32 {
        if self.playing {
            ridden_mps * f32::from(PACES[self.pace])
        } else {
            0.0
        }
    }

    /// Takes in what was asked, with the rider `at` metres along a road
    /// `length` long: where the rider is now.
    pub fn ask(&mut self, ask: Ask, at: f64, length: f64, closed: bool) -> f64 {
        match ask {
            Ask::Toggle => self.playing = !self.playing,
            Ask::Faster => self.pace = (self.pace + 1).min(PACES.len() - 1),
            Ask::Slower => self.pace = self.pace.saturating_sub(1),
            Ask::Pace(pace) => {
                self.pace = pace.min(PACES.len() - 1);
                self.playing = true;
            }
            Ask::By(by) => return self.going(at + by, length, closed),
            Ask::To(share) => return on_the_road(share.clamp(0.0, 1.0) * length, length, closed),
        }
        at
    }

    /// Where the rider is `dt` seconds later, from `at` metres where a
    /// ride goes at `ridden_mps`: playing, at its pace; at the end of a
    /// road that has ends, it stops there.
    pub fn advance(&mut self, at: f64, length: f64, closed: bool, ridden_mps: f32, dt: f32) -> f64 {
        if !self.playing {
            return at;
        }
        let next = self.going(
            at + f64::from(self.speed_mps(ridden_mps) * dt),
            length,
            closed,
        );
        if !closed && next >= length - 0.5 {
            self.playing = false;
        }
        next
    }
}

/// A pace's words, "2×".
pub fn pace_words(pace: usize) -> String {
    tr!("hud.inspect_pace", n = PACES[pace.min(PACES.len() - 1)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_plays_at_its_pace_and_stops_at_the_end_of_a_road() {
        let mut look = Inspection::default();
        // Paused at first: nothing moves.
        assert_eq!(look.advance(100.0, 1000.0, false, 9.0, 1.0), 100.0);
        look.ask(Ask::Toggle, 100.0, 1000.0, false);
        // 1×: as a ride goes.
        let at = look.advance(100.0, 1000.0, false, 9.0, 1.0);
        assert!((at - 109.0).abs() < 0.01, "{at}");
        look.ask(Ask::Faster, at, 1000.0, false);
        assert_eq!(look.speed_mps(9.0), 18.0);
        // A pace taken from the bar plays.
        look.ask(Ask::Toggle, at, 1000.0, false);
        look.ask(Ask::Pace(3), at, 1000.0, false);
        assert!(look.playing);
        assert_eq!(look.speed_mps(9.0), 45.0);
        assert_eq!(pace_words(look.pace()), "5×");
        // The end of a road with ends: there, and paused.
        assert!(look.advance(990.0, 1000.0, false, 9.0, 10.0) < 1000.0);
        assert!(!look.playing);
        // Round a loop.
        look.ask(Ask::Pace(0), 0.0, 1000.0, true);
        let round = look.advance(990.0, 1000.0, true, 9.0, 2.0);
        assert!((round - 8.0).abs() < 0.01, "{round}");
    }

    #[test]
    fn it_goes_where_it_is_asked() {
        let mut look = Inspection::default();
        assert_eq!(look.ask(Ask::By(STEP_M), 100.0, 1000.0, false), 110.0);
        assert_eq!(look.ask(Ask::By(-LONG_STEP_M), 50.0, 1000.0, false), 0.0);
        assert_eq!(look.ask(Ask::By(-LONG_STEP_M), 50.0, 1000.0, true), 950.0);
        assert_eq!(look.ask(Ask::To(0.25), 0.0, 1000.0, false), 250.0);
        // The paces end somewhere.
        for _ in 0..10 {
            look.ask(Ask::Slower, 0.0, 1000.0, false);
        }
        assert_eq!(look.pace(), 0);
        for _ in 0..10 {
            look.ask(Ask::Faster, 0.0, 1000.0, false);
        }
        assert_eq!(look.pace(), PACES.len() - 1);
        assert!(!look.playing);
    }

    #[test]
    fn round_a_loop_it_counts_the_laps() {
        let mut look = Inspection::default();
        look.ask(Ask::Toggle, 0.0, 1000.0, true);
        // Over the line in two seconds, twice.
        let at = look.advance(990.0, 1000.0, true, 8.33, 2.0);
        assert_eq!(look.laps(), 1);
        let at = look.advance(at + 990.0, 1000.0, true, 8.33, 2.0);
        assert_eq!(look.laps(), 2);
        // Back over the line by hand, then on again.
        let at = look.ask(Ask::By(-LONG_STEP_M), at, 1000.0, true);
        assert_eq!(look.laps(), 1);
        look.ask(Ask::By(LONG_STEP_M), at, 1000.0, true);
        assert_eq!(look.laps(), 2);
        // Never fewer than none; a road with ends has none.
        let mut back = Inspection::default();
        back.ask(Ask::By(-LONG_STEP_M), 50.0, 1000.0, true);
        assert_eq!(back.laps(), 0);
        back.ask(Ask::By(LONG_STEP_M), 950.0, 1000.0, false);
        assert_eq!(back.laps(), 0);
    }
}
