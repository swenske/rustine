//! What a ride saw that its samples do not say (`rustine_net::activity::
//! Souvenir`): a rainbow, a shooting star, lightning, falling snow, the
//! night. The game says it with the ride (`recorder.rs`, a line of the
//! journal as soon as it is seen), once each; the server counts the rides
//! that saw each as souvenirs among what the rider achieves, as said.
//!
//! What the game shell does: tell [`Watch::frame`] what the picture shows
//! each frame of a ride that is kept, and hand the recorder what it says
//! was seen.

use rustine_net::activity::Souvenir;

/// How strong a rainbow is to be seen (its strength in the sky, from 0
/// to 1, times how well the sun's height shows it).
const RAINBOW: f32 = 0.35;
/// How dark the night is to count (`Daylight::night`), and how long it is
/// ridden in, seconds.
const DARK: f32 = 0.85;
const NIGHT_S: f32 = 600.0;

/// What the picture shows in a frame of a ride.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Seen {
    /// The rainbow's strength, as seen.
    pub rainbow: f32,
    /// A shooting star crosses the sky the camera shows.
    pub shooting_star: bool,
    /// Lightning flashes.
    pub lightning: bool,
    /// Snow falls around the rider.
    pub snow: bool,
    /// How dark the night is, from 0 (day) to 1.
    pub night: f32,
}

/// What a ride has seen so far.
#[derive(Debug, Clone, Default)]
pub struct Watch {
    said: Vec<Souvenir>,
    /// Seconds ridden in the dark.
    dark_s: f32,
}

impl Watch {
    /// A frame of `dt` seconds of the ride: what it saw for the first
    /// time.
    pub fn frame(&mut self, seen: &Seen, dt: f32) -> Vec<Souvenir> {
        if seen.night >= DARK {
            self.dark_s += dt;
        }
        let now = [
            (Souvenir::Rainbow, seen.rainbow >= RAINBOW),
            (Souvenir::ShootingStar, seen.shooting_star),
            (Souvenir::Storm, seen.lightning),
            (Souvenir::Snowfall, seen.snow),
            (Souvenir::Night, self.dark_s >= NIGHT_S),
        ];
        let mut new = Vec::new();
        for (souvenir, yes) in now {
            if yes && !self.said.contains(&souvenir) {
                self.said.push(souvenir);
                new.push(souvenir);
            }
        }
        new
    }

    /// What it saw, in the order it saw it.
    pub fn said(&self) -> &[Souvenir] {
        &self.said
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_seen_once_and_the_night_takes_ten_minutes() {
        let mut watch = Watch::default();
        assert!(watch.frame(&Seen::default(), 1.0).is_empty());
        let faint = Seen {
            rainbow: 0.2,
            ..Seen::default()
        };
        assert!(watch.frame(&faint, 1.0).is_empty(), "too faint to be seen");
        let bright = Seen {
            rainbow: 0.8,
            lightning: true,
            ..Seen::default()
        };
        assert_eq!(
            watch.frame(&bright, 1.0),
            [Souvenir::Rainbow, Souvenir::Storm]
        );
        assert!(watch.frame(&bright, 1.0).is_empty(), "once each");
        // Dusk is not the night; ten minutes of the dark are.
        let dusk = Seen {
            night: 0.5,
            ..Seen::default()
        };
        assert!(watch.frame(&dusk, 900.0).is_empty());
        let dark = Seen {
            night: 1.0,
            ..Seen::default()
        };
        assert!(watch.frame(&dark, 590.0).is_empty());
        assert_eq!(watch.frame(&dark, 20.0), [Souvenir::Night]);
        assert_eq!(
            watch.said(),
            [Souvenir::Rainbow, Souvenir::Storm, Souvenir::Night]
        );
    }
}
