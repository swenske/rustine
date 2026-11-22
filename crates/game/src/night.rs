//! What lights the night where the picture is made without rays: which of
//! a route's street lamps and lit windows, and which cars and walkers'
//! torches, have one of the handful of lights, where each light is, which way it looks and
//! how strong it is. The game shell makes the lights once and puts them
//! where [`Lighting::wanted`] says, every frame.
//!
//! A route has hundreds of lamps and lit windows: only the nearest have a
//! light, moved from one to the next as the rider goes (`nearest`).

use glam::{Affine3A, Vec3};

use crate::daylight::{Daylight, EVENING};

/// Where a route's lights are: the heads of its street lamps, and in front
/// of its lit windows (with the darkness they are lit from,
/// `daylight::Lamp`), and the fires on its beaches (`lake.rs`). Made with
/// the route's world, gone with it.
#[derive(Default)]
pub struct Nightscape {
    pub lamps: Vec<Vec3>,
    pub windows: Vec<(Vec3, f32)>,
    pub fires: Vec<Vec3>,
}

/// How many of each have a light at once.
pub const LAMPS: usize = 14;
pub const WINDOWS: usize = 10;
pub const CARS: usize = 6;
pub const TORCHES: usize = 3;

/// What a light made once is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shines {
    StreetLamp(usize),
    Window(usize),
    /// The nearest fire on a beach, lit at night in dry weather.
    Fire,
    Headlights(usize),
    /// A walker's torch, out in the country.
    Torch(usize),
    BikeFront,
    BikeRear,
}

/// The `count` of `spots` nearest to `from` and no further than `within`,
/// nearest first.
pub fn nearest(
    spots: impl Iterator<Item = Vec3>,
    from: Vec3,
    within: f32,
    count: usize,
) -> Vec<Vec3> {
    let mut near: Vec<(f32, Vec3)> = spots
        .map(|at| (at.distance_squared(from), at))
        .filter(|(d, _)| *d <= within * within)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter().take(count).map(|(_, at)| at).collect()
}

/// How strong each light is at full night, lumens: under the night's
/// moon (some 1500 lux, `Daylight::at`) and exposure, a pool of light
/// under a lamp, on the road in front of a car or a bike, and on the
/// pavement in front of a window, each brighter than the moonlit ground.
const STREET_LAMP_LM: f32 = 900_000.0;
const WINDOW_LM: f32 = 30_000.0;
const FIRE_LM: f32 = 60_000.0;
const HEADLIGHTS_LM: f32 = 2_000_000.0;
const TORCH_LM: f32 = 160_000.0;
const BIKE_FRONT_LM: f32 = 600_000.0;
const BIKE_REAR_LM: f32 = 1_500.0;
const BRAKING_LM: f32 = 6_000.0;

/// How much stronger the lights shine in a tunnel by day than at night.
const TUNNEL_BY_DAY: f32 = 2.0;

/// Where a car's headlights shine from, in its own frame: a game shell
/// moves a car's place by as much as its own are elsewhere
/// (`vehicles::Vehicle::headlight`).
pub const HEADLIGHTS_FROM: Vec3 = Vec3::new(0.0, 0.66, -2.2);

/// What lights the night this frame.
pub struct Lighting {
    /// From 0, by day, to 1, at full night (or deep in a tunnel).
    strength: f32,
    /// How much stronger than at night the lights shine: in a tunnel by
    /// day, under a camera that has not opened up for the night.
    boost: f32,
    lamps: Vec<Vec3>,
    windows: Vec<Vec3>,
    fire: Option<Vec3>,
    /// The cars that have a light: where it comes from, and where they
    /// look.
    cars: Vec<(Vec3, Vec3)>,
    /// The same, of the torches that have one.
    torches: Vec<(Vec3, Vec3)>,
    bike: Affine3A,
    braking: bool,
}

/// Which way an object looks: its -Z.
fn forward(at: &Affine3A) -> Vec3 {
    -(at.matrix3 * Vec3::Z).normalize()
}

impl Lighting {
    /// At this `hour`, under a sky this `grey` (`weather::Conditions`),
    /// `dark` of the way into a tunnel (0 outside it, 1 well inside), on
    /// a route that has its `nightscape` (none on the track), for a bike
    /// placed `bike` that brakes or not, among `cars` (where each is, and
    /// whether it is to be seen) and the `torches` lit (where each shines
    /// from, its walker's way).
    #[allow(clippy::too_many_arguments)]
    pub fn now(
        daylight: &Daylight,
        grey: f32,
        dark: f32,
        nightscape: Option<&Nightscape>,
        bike: Affine3A,
        braking: bool,
        cars: &[(Affine3A, bool)],
        torches: &[Affine3A],
    ) -> Self {
        // As the lamps come on (`daylight::light_up`), and growing stronger
        // as it gets dark.
        let night = (daylight.night + 0.3 * grey).min(1.0);
        let by_night = ((night - EVENING) / 0.35).clamp(0.0, 1.0);
        // In a tunnel, the bike's lamps come on and its lamps light it, as
        // at night; by day, a camera set for the day sees them fainter.
        let strength = by_night.max(dark);
        let boost = 1.0 + TUNNEL_BY_DAY * (dark - by_night).max(0.0);
        let ahead = bike.transform_point3(Vec3::new(0.0, 0.0, -20.0));
        let (lamps, windows) = match nightscape {
            Some(scape) if strength > 0.0 => (
                nearest(scape.lamps.iter().copied(), ahead, 140.0, LAMPS),
                nearest(
                    scape
                        .windows
                        .iter()
                        .filter(|(_, from)| night >= *from)
                        .map(|(at, _)| *at),
                    ahead,
                    90.0,
                    WINDOWS,
                ),
            ),
            _ => (Vec::new(), Vec::new()),
        };
        // A fire burns when its people are out (`lake::Lake::shown`), not
        // under a grey sky.
        let fire = nightscape
            .filter(|_| daylight.night > 0.55 && grey < 0.5)
            .and_then(|scape| nearest(scape.fires.iter().copied(), ahead, 160.0, 1).pop());
        // Where the cars are, and which way they look.
        let cars: Vec<(Vec3, Vec3)> = if strength > 0.0 {
            let near = nearest(
                cars.iter()
                    .filter(|(_, seen)| *seen)
                    .map(|(at, _)| Vec3::from(at.translation)),
                ahead,
                160.0,
                CARS,
            );
            cars.iter()
                .filter(|(at, _)| near.contains(&Vec3::from(at.translation)))
                .map(|(at, _)| (at.transform_point3(HEADLIGHTS_FROM), forward(at)))
                .collect()
        } else {
            Vec::new()
        };
        let torches = if strength > 0.0 {
            let near = nearest(
                torches.iter().map(|at| Vec3::from(at.translation)),
                ahead,
                120.0,
                TORCHES,
            );
            torches
                .iter()
                .filter(|at| near.contains(&Vec3::from(at.translation)))
                .map(|at| (Vec3::from(at.translation), forward(at)))
                .collect()
        } else {
            Vec::new()
        };
        Self {
            strength,
            boost,
            lamps,
            windows,
            fire,
            cars,
            torches,
            bike,
            braking,
        }
    }

    /// Where the light that `shines` is, which way it looks and how
    /// strong it is, lumens; none where it is off.
    pub fn wanted(&self, shines: Shines) -> Option<(Vec3, Vec3, f32)> {
        if self.strength <= 0.0 {
            return None;
        }
        let down =
            |look: Vec3, by: f32| (look.normalize_or(Vec3::NEG_Z) - Vec3::Y * by).normalize();
        let bike = &self.bike;
        let (at, look, lumens) = match shines {
            Shines::StreetLamp(n) => self
                .lamps
                .get(n)
                .map(|at| (*at, Vec3::NEG_Y, STREET_LAMP_LM)),
            Shines::Window(n) => self.windows.get(n).map(|at| (*at, Vec3::NEG_Y, WINDOW_LM)),
            Shines::Fire => self
                .fire
                .map(|at| (at + Vec3::Y * 0.7, Vec3::NEG_Y, FIRE_LM)),
            Shines::Headlights(n) => self
                .cars
                .get(n)
                .map(|(at, look)| (*at, down(*look, 0.1), HEADLIGHTS_LM)),
            Shines::Torch(n) => self
                .torches
                .get(n)
                .map(|(at, look)| (*at, down(*look, 0.4), TORCH_LM)),
            Shines::BikeFront => Some((
                bike.transform_point3(Vec3::new(0.0, 0.86, -0.56)),
                down(forward(bike), 0.12),
                BIKE_FRONT_LM,
            )),
            Shines::BikeRear => Some((
                bike.transform_point3(Vec3::new(0.0, 0.86, 0.32)),
                -forward(bike),
                if self.braking {
                    BRAKING_LM
                } else {
                    BIKE_REAR_LM
                },
            )),
        }?;
        Some((at, look, lumens * self.strength * self.boost))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_lamps_have_the_lights() {
        let spots = [
            Vec3::new(50.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(500.0, 0.0, 0.0),
            Vec3::new(-20.0, 0.0, 0.0),
        ];
        assert_eq!(
            nearest(spots.into_iter(), Vec3::ZERO, 100.0, 2),
            [Vec3::new(5.0, 0.0, 0.0), Vec3::new(-20.0, 0.0, 0.0)]
        );
        // None too far, however few there are.
        assert_eq!(nearest(spots.into_iter(), Vec3::ZERO, 100.0, 9).len(), 3);
    }

    #[test]
    fn a_torch_shines_ahead_of_its_walker_at_night() {
        let walker = Affine3A::from_rotation_translation(
            glam::Quat::from_rotation_y(0.5),
            Vec3::new(10.0, 1.0, -20.0),
        );
        let bike = Affine3A::IDENTITY;
        let lit = Lighting::now(
            &Daylight::at(1.0),
            0.0,
            0.0,
            None,
            bike,
            false,
            &[],
            &[walker],
        );
        let (at, look, lumens) = lit.wanted(Shines::Torch(0)).unwrap();
        assert_eq!(at, Vec3::new(10.0, 1.0, -20.0));
        assert!(look.y < 0.0 && lumens > 0.0);
        assert!(look.dot(forward(&walker)) > 0.8);
        assert!(lit.wanted(Shines::Torch(1)).is_none());
        let day = Lighting::now(
            &Daylight::at(13.0),
            0.0,
            0.0,
            None,
            bike,
            false,
            &[],
            &[walker],
        );
        assert!(day.wanted(Shines::Torch(0)).is_none());
    }

    #[test]
    fn in_a_tunnel_by_day_the_lamps_light_as_at_night() {
        let scape = Nightscape {
            lamps: vec![Vec3::new(0.0, 5.0, -20.0)],
            windows: Vec::new(),
            fires: Vec::new(),
        };
        let bike = Affine3A::IDENTITY;
        let noon = Daylight::at(13.0);
        let outside = Lighting::now(&noon, 0.0, 0.0, Some(&scape), bike, false, &[], &[]);
        assert!(outside.wanted(Shines::BikeFront).is_none());
        assert!(outside.wanted(Shines::StreetLamp(0)).is_none());
        let inside = Lighting::now(&noon, 0.0, 1.0, Some(&scape), bike, false, &[], &[]);
        let night = Lighting::now(
            &Daylight::at(1.0),
            0.0,
            0.0,
            Some(&scape),
            bike,
            false,
            &[],
            &[],
        );
        for shines in [Shines::BikeFront, Shines::StreetLamp(0)] {
            let (by_day, by_night) = (
                inside.wanted(shines).unwrap().2,
                night.wanted(shines).unwrap().2,
            );
            assert!(by_day > by_night, "{by_day} {by_night}");
        }
    }
}
