//! What keeps a trainer holding a power (ERG) from stalling the legs: a
//! trainer that holds 250 W makes the pedals as hard as it takes at any
//! cadence, so legs that slow down get a harder pedal still, until they
//! stop (the "spiral of death"). The [`Guard`] asks for the power only
//! once the legs turn (50 rpm), lets it go when they slow under 45 rpm for
//! two seconds (the trainer back on a flat road) until they turn at
//! 65 rpm again, and brings a big rise in over three seconds rather than
//! at once (or only the power taken up from the road, [`Guard::at_once`]:
//! a session's next step, announced, comes at once, the trainer taking a
//! second or two to get there anyway). No Bluetooth here: it says what to
//! wish, and is tested.

/// The cadence the power is first asked from, rpm.
pub const ENGAGE_RPM: f32 = 50.0;
/// Under this cadence for [`DROP_S`], the power is let go…
pub const DROP_RPM: f32 = 45.0;
pub const DROP_S: f64 = 2.0;
/// …until the legs turn this fast again.
pub const RESUME_RPM: f32 = 65.0;
/// How long a big rise takes to come in, seconds.
pub const RAMP_S: f64 = 3.0;

/// Where the legs are with the power asked.
#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    /// Not asked yet: the legs have not turned fast enough.
    Waiting { resume: bool },
    /// Asked; since when the legs have been slow, if they are.
    Holding { slow_since: Option<f64> },
}

/// The guard of one ride in ERG.
#[derive(Debug, Clone, PartialEq)]
pub struct Guard {
    /// A rise bigger than this comes in over [`RAMP_S`], watts.
    ramp_over_w: u16,
    /// Only from the road: a change while a power is held comes at once.
    at_once: bool,
    state: State,
    /// The power last asked, and a rise on its way: from, to, since when.
    asked: Option<u16>,
    ramp: Option<(u16, u16, f64)>,
}

/// What the guard says to do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// Ask the trainer to hold this power.
    Power(u16),
    /// Ask nothing of it but the road: the legs are to turn first
    /// (`stalled`: they slowed down while it held a power).
    Road { stalled: bool },
}

impl Guard {
    /// A guard that brings a rise of more than `ramp_over_w` in gently.
    pub fn new(ramp_over_w: u16) -> Self {
        Self {
            ramp_over_w,
            at_once: false,
            state: State::Waiting { resume: false },
            asked: None,
            ramp: None,
        }
    }

    /// The same, but a power is brought in gently only from the road: a
    /// change of it while one is held comes at once.
    pub fn at_once(mut self) -> Self {
        self.at_once = true;
        self
    }

    /// What to ask of the trainer now, for a power `wanted` (none: the
    /// road), the legs at `cadence_rpm` (none: not known, as if still), at
    /// `now_s` on any clock in seconds.
    pub fn hold(&mut self, wanted: Option<u16>, cadence_rpm: Option<f32>, now_s: f64) -> Hold {
        let Some(wanted) = wanted else {
            self.state = State::Waiting { resume: false };
            self.asked = None;
            self.ramp = None;
            return Hold::Road { stalled: false };
        };
        let rpm = cadence_rpm.unwrap_or(0.0);
        match self.state {
            State::Waiting { resume } => {
                let from = if resume { RESUME_RPM } else { ENGAGE_RPM };
                if rpm < from {
                    return Hold::Road { stalled: resume };
                }
                self.state = State::Holding { slow_since: None };
                // From the road, a power comes in gently too.
                self.asked = None;
                self.ramp = None;
            }
            State::Holding { slow_since } => {
                if rpm < DROP_RPM {
                    let since = slow_since.unwrap_or(now_s);
                    if now_s - since >= DROP_S {
                        self.state = State::Waiting { resume: true };
                        self.asked = None;
                        self.ramp = None;
                        return Hold::Road { stalled: true };
                    }
                    self.state = State::Holding {
                        slow_since: Some(since),
                    };
                } else {
                    self.state = State::Holding { slow_since: None };
                }
            }
        }
        Hold::Power(self.ramped(wanted, now_s))
    }

    /// `wanted`, a big rise brought in over [`RAMP_S`] (from the road,
    /// from a little under it).
    fn ramped(&mut self, wanted: u16, now_s: f64) -> u16 {
        if let Some((from, to, since)) = self.ramp {
            let share = ((now_s - since) / RAMP_S).clamp(0.0, 1.0);
            let w = (f64::from(from) + (f64::from(to) - f64::from(from)) * share).round() as u16;
            self.asked = Some(w);
            if to == wanted {
                if share >= 1.0 {
                    self.ramp = None;
                }
                return w;
            }
            // Another power asked: from where the rise got to.
            self.ramp = None;
        }
        if self.at_once && self.asked.is_some() {
            self.asked = Some(wanted);
            return wanted;
        }
        let from = self.asked.unwrap_or(0);
        if wanted > from.saturating_add(self.ramp_over_w) {
            let start = match self.asked {
                Some(asked) => asked,
                None => wanted.saturating_sub(self.ramp_over_w),
            };
            self.ramp = Some((start, wanted, now_s));
            self.asked = Some(start);
            return start;
        }
        self.asked = Some(wanted);
        wanted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_power_is_asked_once_the_legs_turn() {
        let mut guard = Guard::new(50);
        let road = Hold::Road { stalled: false };
        assert_eq!(guard.hold(Some(150), Some(30.0), 0.0), road);
        assert_eq!(guard.hold(Some(150), None, 0.5), road);
        // From the road, gently: from 50 W under.
        assert_eq!(guard.hold(Some(150), Some(55.0), 1.0), Hold::Power(100));
        assert_eq!(guard.hold(Some(150), Some(55.0), 4.0), Hold::Power(150));
        // Nothing asked: the road, and from the start again.
        assert_eq!(guard.hold(None, Some(90.0), 5.0), road);
        assert_eq!(guard.hold(Some(150), Some(30.0), 6.0), road);
    }

    #[test]
    fn slow_legs_let_the_power_go_until_they_turn_again() {
        let mut guard = Guard::new(50);
        assert_eq!(guard.hold(Some(200), Some(90.0), 0.0), Hold::Power(150));
        assert_eq!(guard.hold(Some(200), Some(90.0), 3.0), Hold::Power(200));
        // A moment slow: held still.
        assert_eq!(guard.hold(Some(200), Some(40.0), 4.0), Hold::Power(200));
        assert_eq!(guard.hold(Some(200), Some(70.0), 4.5), Hold::Power(200));
        // Two seconds under 45 rpm: let go.
        assert_eq!(guard.hold(Some(200), Some(40.0), 5.0), Hold::Power(200));
        assert_eq!(guard.hold(Some(200), Some(38.0), 6.0), Hold::Power(200));
        let stalled = Hold::Road { stalled: true };
        assert_eq!(guard.hold(Some(200), Some(35.0), 7.0), stalled);
        // 55 rpm is not enough to take it again; 65 is, gently.
        assert_eq!(guard.hold(Some(200), Some(55.0), 8.0), stalled);
        assert_eq!(guard.hold(Some(200), Some(66.0), 9.0), Hold::Power(150));
        assert_eq!(guard.hold(Some(200), Some(80.0), 10.5), Hold::Power(175));
        assert_eq!(guard.hold(Some(200), Some(80.0), 12.0), Hold::Power(200));
    }

    #[test]
    fn a_big_rise_comes_in_over_three_seconds_a_fall_at_once() {
        let mut guard = Guard::new(50);
        assert_eq!(guard.hold(Some(150), Some(90.0), 0.0), Hold::Power(100));
        assert_eq!(guard.hold(Some(150), Some(90.0), 3.0), Hold::Power(150));
        // A small rise: at once.
        assert_eq!(guard.hold(Some(180), Some(90.0), 4.0), Hold::Power(180));
        // A big one: over three seconds.
        assert_eq!(guard.hold(Some(300), Some(90.0), 5.0), Hold::Power(180));
        assert_eq!(guard.hold(Some(300), Some(90.0), 6.5), Hold::Power(240));
        assert_eq!(guard.hold(Some(300), Some(90.0), 8.0), Hold::Power(300));
        // Down: at once.
        assert_eq!(guard.hold(Some(120), Some(90.0), 9.0), Hold::Power(120));
        // Changed in the middle of a rise: from where it got to.
        assert_eq!(guard.hold(Some(260), Some(90.0), 10.0), Hold::Power(120));
        assert_eq!(guard.hold(Some(400), Some(90.0), 11.5), Hold::Power(190));
        assert_eq!(guard.hold(Some(400), Some(90.0), 14.5), Hold::Power(400));
    }

    #[test]
    fn a_session_s_steps_come_at_once_but_from_the_road() {
        let mut guard = Guard::new(50).at_once();
        // Taken up from the road: gently.
        assert_eq!(guard.hold(Some(150), Some(90.0), 0.0), Hold::Power(100));
        assert_eq!(guard.hold(Some(150), Some(90.0), 1.5), Hold::Power(125));
        // The next step, during the rise or after it: at once.
        assert_eq!(guard.hold(Some(300), Some(90.0), 2.0), Hold::Power(300));
        assert_eq!(guard.hold(Some(120), Some(90.0), 3.0), Hold::Power(120));
        assert_eq!(guard.hold(Some(320), Some(90.0), 4.0), Hold::Power(320));
        // Let go and taken up again: gently again.
        assert_eq!(guard.hold(Some(320), Some(30.0), 5.0), Hold::Power(320));
        let stalled = Hold::Road { stalled: true };
        assert_eq!(guard.hold(Some(320), Some(30.0), 7.0), stalled);
        assert_eq!(guard.hold(Some(320), Some(70.0), 8.0), Hold::Power(270));
        assert_eq!(guard.hold(Some(320), Some(70.0), 11.0), Hold::Power(320));
    }
}
