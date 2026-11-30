//! Going by another cyclist: whoever comes up behind someone goes round
//! them, as riders do on a track or a road, and never through them.
//!
//! The rider's game moves the rider. The player steers aside (the Zwift
//! Ride's paddles, or Left and Right); where they do not, whatever they
//! ride with, the game does it for them, and brings them back to the line
//! they were on once they are by. On the track, by the outside, up the
//! banking, as the track's rules have it (the FFC's: never by the inside
//! of a rider along the bottom), and down it only where there is no room
//! left above; on a road, on the left, and on the right only where the
//! road has no room left. Those who come up behind the rider are theirs to
//! steer: the others' own games, the pacers (`company.rs`). The ghosts are
//! seen through, and ridden through.

/// Another cyclist on the rider's track or road: how far ahead of the
/// rider (positive) or behind, metres, the line they ride (metres from
/// the track's inner edge or the road's left edge), and their speed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Near {
    pub gap_m: f32,
    pub lateral_m: f32,
    pub speed_mps: f32,
}

/// Two lines nearer than this, metres, and two riders touch: shoulders
/// and bars.
pub const ROOM_M: f32 = 0.75;
/// How far aside of someone the rider goes by, metres.
pub const ASIDE_M: f32 = 0.9;
/// A bike's length, metres: nearer than this behind someone, the wheels
/// overlap.
const BIKE_M: f32 = 1.9;
/// How far ahead someone is gone round: a bike's length, and what the
/// rider closes in on them over this many seconds.
const LOOK_S: f32 = 2.0;
/// Closing in slower than this, metres a second, is riding along behind
/// (in their wheel), not catching them.
const CLOSING_MPS: f32 = 0.2;
/// How far past someone the rider goes before coming back to their line,
/// metres.
const PASSED_M: f32 = 2.5;
/// Slower than this, metres a second, nobody goes round anybody: standing
/// on the line, setting off.
const MOVING_MPS: f32 = 1.0;
/// The paddles or the keys pressed less than this steer nothing.
const STEERED: f32 = 0.1;
/// Back on the line it came from within this, metres: done.
const BACK_M: f32 = 0.05;

/// Which way the rider goes round someone, where there is room: up the
/// banking, or to the left of a road.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Up,
    Left,
}

impl Side {
    /// The way along the lines: up the track is further from its inner
    /// edge, left on a road nearer its left edge.
    fn sign(self) -> f32 {
        match self {
            Side::Up => 1.0,
            Side::Left => -1.0,
        }
    }
}

/// The rider's own going round: none, or the game taking them round
/// someone.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Passing {
    /// The line the game took the rider from, which it brings them back
    /// to, and the one it takes them by on.
    aside: Option<(f32, f32)>,
}

impl Passing {
    /// Whether the game is taking the rider round someone, or back.
    pub fn aside(&self) -> bool {
        self.aside.is_some()
    }

    /// The line the game steers the rider to for this step, or none where
    /// the player's own steering counts: the rider on `line` at `speed`,
    /// `steer` what the player asks (-1 to 1, towards the lower lines or
    /// the higher), `near` the others, `room` the lines there are,
    /// `side` the way round.
    pub fn line(
        &mut self,
        steer: f32,
        line: f32,
        speed: f32,
        near: &[Near],
        room: (f32, f32),
        side: Side,
    ) -> Option<f32> {
        if speed < MOVING_MPS {
            self.aside = None;
            return None;
        }
        let ahead = Ahead { near, speed };
        let steered = steer.abs() >= STEERED;
        let touching = ahead.on(line, 0.0).any(|o| o.gap_m < BIKE_M);
        // The player steers round, or away: theirs to do, unless their
        // wheel is already in someone's.
        if steered && !touching {
            self.aside = None;
            return None;
        }
        let way = if steered { steer.signum() } else { side.sign() };
        if let Some((from, by)) = self.aside {
            // Someone else on the line it goes by on: further round.
            let by = if ahead.on(by, 0.0).next().is_some() {
                ahead.by(line, room, way)
            } else {
                by
            };
            // Far enough past them all: back.
            if ahead.on(from, PASSED_M).next().is_none() {
                if (line - from).abs() < BACK_M {
                    self.aside = None;
                    return None;
                }
                self.aside = Some((from, by));
                return Some(from);
            }
            self.aside = Some((from, by));
            return Some(by);
        }
        if ahead.on(line, 0.0).next().is_some() {
            let by = ahead.by(line, room, way);
            self.aside = Some((line, by));
            return Some(by);
        }
        None
    }
}

/// The others as the rider closes in on them.
struct Ahead<'a> {
    near: &'a [Near],
    speed: f32,
}

impl Ahead<'_> {
    /// Those the rider would ride into on `line`: ahead within a bike and
    /// what the rider closes in over [`LOOK_S`], their wheel overlapped or
    /// caught; and those up to `behind` metres behind, alongside.
    fn on(&self, line: f32, behind: f32) -> impl Iterator<Item = &Near> + '_ {
        let speed = self.speed;
        self.near.iter().filter(move |o| {
            let closing = speed - o.speed_mps;
            let reach = BIKE_M + closing.max(0.0) * LOOK_S;
            (o.lateral_m - line).abs() < ROOM_M
                && o.gap_m > -behind
                && o.gap_m < reach
                && (o.gap_m < BIKE_M || closing > CLOSING_MPS)
        })
    }

    /// The line to go by on from `line`: aside of whoever is in the way
    /// (and of whoever is beside them), `way` first, the other way where
    /// there is no room; where there is none either way, as far as the
    /// room goes `way`.
    fn by(&self, line: f32, room: (f32, f32), way: f32) -> f32 {
        let round = |way: f32| {
            let mut by = line;
            for _ in 0..=self.near.len() {
                let lines = self.on(by, PASSED_M).map(|o| o.lateral_m);
                let next = if way > 0.0 {
                    lines.reduce(f32::max).map(|l| l + ASIDE_M)
                } else {
                    lines.reduce(f32::min).map(|l| l - ASIDE_M)
                };
                match next {
                    Some(next) => by = next,
                    None => return (room.0..=room.1).contains(&by).then_some(by),
                }
            }
            None
        };
        round(way)
            .or_else(|| round(-way))
            .unwrap_or(if way > 0.0 { room.1 } else { room.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACK: (f32, f32) = (0.35, 6.4);

    fn near(gap_m: f32, lateral_m: f32, speed_mps: f32) -> Near {
        Near {
            gap_m,
            lateral_m,
            speed_mps,
        }
    }

    #[test]
    fn nobody_near_nothing_to_do() {
        let mut passing = Passing::default();
        assert_eq!(passing.line(0.0, 0.6, 12.0, &[], TRACK, Side::Up), None);
        // Someone ahead going as fast, in their wheel: riding along.
        let along = [near(2.2, 0.6, 12.0)];
        assert_eq!(passing.line(0.0, 0.6, 12.0, &along, TRACK, Side::Up), None);
        // Someone faster, or on another line, or far ahead.
        for other in [
            near(3.0, 0.6, 14.0),
            near(3.0, 1.5, 9.0),
            near(30.0, 0.6, 9.0),
        ] {
            assert_eq!(
                passing.line(0.0, 0.6, 12.0, &[other], TRACK, Side::Up),
                None
            );
        }
        // Standing on the line beside one another.
        assert_eq!(
            passing.line(0.0, 0.6, 0.0, &[near(0.5, 0.6, 0.0)], TRACK, Side::Up),
            None
        );
        assert!(!passing.aside());
    }

    #[test]
    fn caught_up_the_rider_goes_by_the_outside_then_back() {
        let mut passing = Passing::default();
        let mut gap = 4.0;
        let mut line = 0.6;
        let (mut highest, mut lines) = (line, Vec::new());
        // Two metres a second faster than the one ahead on the same line.
        for _ in 0..200 {
            let others = [near(gap, 0.6, 10.0)];
            let wanted = passing.line(0.0, line, 12.0, &others, TRACK, Side::Up);
            if let Some(wanted) = wanted {
                // Steered there at once, for the test.
                line = wanted;
            }
            // Never in their wheel or beside them on their line.
            if (-PASSED_M..BIKE_M).contains(&gap) {
                assert!((line - 0.6).abs() >= ROOM_M, "{gap} {line}");
            }
            highest = highest.max(line);
            lines.push((gap, line));
            gap -= 2.0 * 0.05;
        }
        assert!((highest - (0.6 + ASIDE_M)).abs() < 1e-4, "{highest}");
        // Back on its line once by, and done.
        assert!((line - 0.6).abs() < 1e-4, "{line}");
        assert!(!passing.aside());
        let back = lines
            .iter()
            .find(|(_, l)| (*l - 0.6).abs() < 1e-4 && *l < highest);
        assert!(back.is_some());
    }

    #[test]
    fn the_player_who_steers_round_is_left_to_it() {
        let mut passing = Passing::default();
        let ahead = [near(3.0, 0.6, 10.0)];
        assert_eq!(passing.line(1.0, 0.6, 12.0, &ahead, TRACK, Side::Up), None);
        assert_eq!(passing.line(-1.0, 0.6, 12.0, &ahead, TRACK, Side::Up), None);
        // But a wheel already in someone's: taken round, the way steered
        // where there is room.
        let touching = [near(1.0, 2.0, 10.0)];
        assert_eq!(
            passing.line(-1.0, 2.0, 12.0, &touching, TRACK, Side::Up),
            Some(2.0 - ASIDE_M)
        );
        assert_eq!(
            passing.line(0.0, 2.0, 12.0, &touching, TRACK, Side::Up),
            Some(2.0 - ASIDE_M)
        );
    }

    #[test]
    fn round_a_group_and_where_there_is_room() {
        let mut passing = Passing::default();
        // Two side by side: by the outside of both.
        let two = [near(3.0, 0.6, 10.0), near(3.5, 1.4, 10.0)];
        assert_eq!(
            passing.line(0.0, 0.6, 12.0, &two, TRACK, Side::Up),
            Some(1.4 + ASIDE_M)
        );
        // At the top of the track: by the inside, the only way.
        let mut passing = Passing::default();
        let top = [near(3.0, 6.2, 10.0)];
        assert_eq!(
            passing.line(0.0, 6.2, 12.0, &top, TRACK, Side::Up),
            Some(6.2 - ASIDE_M)
        );
        // On a road, on the left; on the right at its left edge.
        let road = (0.3, 3.7);
        let mut passing = Passing::default();
        let ahead = [near(3.0, 3.0, 8.0)];
        assert_eq!(
            passing.line(0.0, 3.0, 10.0, &ahead, road, Side::Left),
            Some(3.0 - ASIDE_M)
        );
        let mut passing = Passing::default();
        let ahead = [near(3.0, 0.5, 8.0)];
        assert_eq!(
            passing.line(0.0, 0.5, 10.0, &ahead, road, Side::Left),
            Some(0.5 + ASIDE_M)
        );
        // A path with no room either way: as far as it goes.
        let mut passing = Passing::default();
        assert_eq!(
            passing.line(
                0.0,
                0.8,
                10.0,
                &[near(3.0, 0.8, 8.0)],
                (0.5, 1.1),
                Side::Left
            ),
            Some(0.5)
        );
    }

    #[test]
    fn someone_new_on_the_line_gone_by_on_is_gone_round_too() {
        let mut passing = Passing::default();
        let first = [near(3.0, 0.6, 10.0)];
        assert_eq!(
            passing.line(0.0, 0.6, 12.0, &first, TRACK, Side::Up),
            Some(1.5)
        );
        let both = [near(1.0, 0.6, 10.0), near(3.0, 1.5, 10.0)];
        assert_eq!(
            passing.line(0.0, 1.5, 12.0, &both, TRACK, Side::Up),
            Some(1.5 + ASIDE_M)
        );
    }
}
