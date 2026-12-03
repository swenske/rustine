//! The game on its way to the notification area, frame by frame, as the
//! window's cross asks where the game has an icon there (`crates/godot`'s
//! `tray.rs`): first a word that it goes ("Rustine se range…"), drawn;
//! then its devices let go (the trainer handed back, as when the game
//! ends: the Feed takes up to a few seconds, under that word), its sound
//! and its world with them; then, a couple of frames later for the
//! graphics card to take its memory back, its window out of sight and
//! nothing drawn. The devices are always let go before the window goes:
//! the game is never away with a trainer it drives.

/// Frames a step waits for what the one before put up to be drawn.
const DRAWN: u8 = 2;

/// Where the game is on its way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Going {
    /// In sight.
    #[default]
    Here,
    /// The word that it goes is up, for so many frames.
    Saying(u8),
    /// Its devices and its world are let go, for so many frames.
    LetGo(u8),
    /// In the notification area.
    Away,
}

/// What the game shell does in this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Puts up the word that the game goes.
    Say,
    /// Lets the devices go, the sound and the world.
    LetGo,
    /// Takes the word down, the window out of sight, and draws nothing.
    Hide,
}

impl Going {
    /// The cross was pressed: on its way, unless it is already.
    pub fn start(&mut self) {
        if *self == Self::Here {
            *self = Self::Saying(0);
        }
    }

    /// A frame of the game: what to do in it, if anything.
    pub fn frame(&mut self) -> Option<Step> {
        let (next, step) = match *self {
            Self::Here | Self::Away => return None,
            Self::Saying(0) => (Self::Saying(1), Some(Step::Say)),
            Self::Saying(n) if n < DRAWN => (Self::Saying(n + 1), None),
            Self::Saying(_) => (Self::LetGo(0), Some(Step::LetGo)),
            Self::LetGo(n) if n < DRAWN => (Self::LetGo(n + 1), None),
            Self::LetGo(_) => (Self::Away, Some(Step::Hide)),
        };
        *self = next;
        step
    }

    /// Back in sight, from wherever it was on its way; whether its devices
    /// had been let go (to be looked for again).
    pub fn back(&mut self) -> bool {
        let let_go = matches!(self, Self::LetGo(_) | Self::Away);
        *self = Self::Here;
        let_go
    }

    /// Whether it is on its way, or away.
    pub fn going(&self) -> bool {
        *self != Self::Here
    }

    pub fn away(&self) -> bool {
        *self == Self::Away
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The steps of a way to the notification area, frame by frame.
    fn steps(going: &mut Going) -> Vec<Option<Step>> {
        let mut steps = Vec::new();
        while !going.away() && steps.len() < 20 {
            steps.push(going.frame());
        }
        steps
    }

    #[test]
    fn the_devices_go_before_the_window_and_each_step_is_drawn() {
        let mut going = Going::default();
        assert_eq!(going.frame(), None);
        going.start();
        let all = steps(&mut going);
        let said: Vec<Step> = all.iter().flatten().copied().collect();
        assert_eq!(said, [Step::Say, Step::LetGo, Step::Hide]);
        // Frames between each step, for what it put up to be drawn.
        let at = |step| all.iter().position(|s| *s == Some(step)).unwrap();
        assert!(at(Step::LetGo) > at(Step::Say) + 1);
        assert!(at(Step::Hide) > at(Step::LetGo) + 1);
        // Away, nothing more; pressed again, nothing either.
        assert_eq!(going.frame(), None);
        going.start();
        assert!(going.away() && going.frame().is_none());
    }

    #[test]
    fn called_back_on_its_way_it_says_what_was_let_go() {
        let mut going = Going::default();
        going.start();
        going.frame();
        assert!(going.going() && !going.away());
        // Before the devices went: nothing to look for again.
        assert!(!going.back());
        assert_eq!(going, Going::Here);
        going.start();
        while going.frame() != Some(Step::LetGo) {}
        // Their devices went, the window did not: they are to come back.
        assert!(going.back());
        going.start();
        steps(&mut going);
        assert!(going.back() && !going.going());
    }
}
