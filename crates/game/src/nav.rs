//! The menus from the bike: the Zwift Ride's buttons as moves through a
//! page. The left controller's pad moves (held, it moves again and again),
//! A takes what has the focus, B goes back; the shifters go from one tab
//! to the next, in the menus only (in a ride they are the gears).
//!
//! The controllers say what is held, not what was pressed: a press is a
//! button held that was not in the state before, taken from every state
//! that comes (a press shorter than a frame counts), with both
//! controllers' states put together (the left one relays the right one's
//! buttons: a press is counted once).

use rustine_proto::zwift::RideButton;

/// A move through the menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    Left,
    Right,
    /// What has the focus is pressed.
    Accept,
    /// Back, or out of what is open.
    Back,
    PrevTab,
    NextTab,
}

/// A move named on the command line (`--moves`).
pub fn parse_move(name: &str) -> Result<Move, String> {
    Ok(match name.trim() {
        "up" => Move::Up,
        "down" => Move::Down,
        "left" => Move::Left,
        "right" => Move::Right,
        "a" => Move::Accept,
        "b" => Move::Back,
        "prev" => Move::PrevTab,
        "next" => Move::NextTab,
        other => return Err(format!("no such move: {other}")),
    })
}

/// How long the pad is held before it moves again, seconds.
const REPEAT_AFTER_S: f64 = 0.45;
/// And then how often.
const REPEAT_EVERY_S: f64 = 0.12;

/// The moves each button makes.
const MOVES: [(RideButton, Move); 10] = [
    (RideButton::Up, Move::Up),
    (RideButton::Down, Move::Down),
    (RideButton::Left, Move::Left),
    (RideButton::Right, Move::Right),
    (RideButton::A, Move::Accept),
    (RideButton::B, Move::Back),
    (RideButton::LeftShift1, Move::PrevTab),
    (RideButton::LeftShift2, Move::PrevTab),
    (RideButton::RightShift1, Move::NextTab),
    (RideButton::RightShift2, Move::NextTab),
];

fn bit(button: RideButton) -> u32 {
    1 << button as u32
}

/// The pad's buttons, which repeat.
fn pad() -> u32 {
    bit(RideButton::Up) | bit(RideButton::Down) | bit(RideButton::Left) | bit(RideButton::Right)
}

/// The buttons as moves.
#[derive(Debug, Default)]
pub struct Buttons {
    /// What was held at the last state.
    held: u32,
    /// The moves pressed since they were last taken.
    fresh: Vec<Move>,
    /// The pad's button held, and when it moves again.
    repeat: Option<(Move, f64)>,
}

impl Buttons {
    /// A state of the controllers, all put together, at `now` (seconds).
    pub fn feed(&mut self, held: u32, now: f64) {
        let pressed = held & !self.held;
        self.held = held;
        for (button, step) in MOVES {
            if pressed & bit(button) != 0 {
                self.fresh.push(step);
                if pad() & bit(button) != 0 {
                    self.repeat = Some((step, now + REPEAT_AFTER_S));
                }
            }
        }
        // Let go: no more repeats of it.
        if let Some((step, _)) = self.repeat {
            let still = MOVES
                .iter()
                .any(|(button, m)| *m == step && held & bit(*button) != 0);
            if !still {
                self.repeat = None;
            }
        }
    }

    /// The controllers are gone: nothing is held.
    pub fn release(&mut self) {
        self.held = 0;
        self.repeat = None;
    }

    /// The moves since the last call, and those the pad held repeats by
    /// `now`; the shifters' only `in_menus`.
    pub fn take(&mut self, now: f64, in_menus: bool) -> Vec<Move> {
        let mut moves = std::mem::take(&mut self.fresh);
        if let Some((step, next)) = &mut self.repeat {
            while *next <= now {
                moves.push(*step);
                *next += REPEAT_EVERY_S;
            }
        }
        if !in_menus {
            moves.retain(|m| !matches!(m, Move::PrevTab | Move::NextTab));
        }
        moves
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_shorter_than_a_frame_counts() {
        let mut b = Buttons::default();
        b.feed(bit(RideButton::A), 1.0);
        b.feed(0, 1.01);
        assert_eq!(b.take(1.02, true), [Move::Accept]);
        assert!(b.take(1.03, true).is_empty());
    }

    #[test]
    fn a_press_both_controllers_tell_counts_once() {
        let mut b = Buttons::default();
        // The left one relays the right one's B: the same state twice.
        b.feed(bit(RideButton::B), 1.0);
        b.feed(bit(RideButton::B), 1.0);
        assert_eq!(b.take(1.0, true), [Move::Back]);
    }

    #[test]
    fn the_pad_held_moves_again_and_again() {
        let mut b = Buttons::default();
        b.feed(bit(RideButton::Down), 0.0);
        assert_eq!(b.take(0.1, true), [Move::Down]);
        assert!(b.take(0.4, true).is_empty());
        // Past the wait, then every so often.
        assert_eq!(b.take(0.46, true), [Move::Down]);
        assert_eq!(b.take(0.70, true), [Move::Down, Move::Down]);
        // Let go: it stops.
        b.feed(0, 0.75);
        assert!(b.take(2.0, true).is_empty());
        // A, held, does not repeat.
        b.feed(bit(RideButton::A), 3.0);
        assert_eq!(b.take(5.0, true), [Move::Accept]);
    }

    #[test]
    fn the_shifters_are_tabs_in_the_menus_only() {
        let mut b = Buttons::default();
        b.feed(bit(RideButton::RightShift1), 0.0);
        b.feed(0, 0.1);
        b.feed(bit(RideButton::LeftShift2), 0.2);
        assert_eq!(b.take(0.3, true), [Move::NextTab, Move::PrevTab]);
        b.feed(0, 0.4);
        b.feed(bit(RideButton::RightShift2), 0.5);
        assert!(b.take(0.6, false).is_empty());
    }

    #[test]
    fn controllers_gone_hold_nothing() {
        let mut b = Buttons::default();
        b.feed(bit(RideButton::Up), 0.0);
        b.take(0.0, true);
        b.release();
        assert!(b.take(5.0, true).is_empty());
        // The same button pressed again is a press.
        b.feed(bit(RideButton::Up), 6.0);
        assert_eq!(b.take(6.0, true), [Move::Up]);
    }
}
