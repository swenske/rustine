//! How what lives moves (`life.rs` says what lives where, and what it
//! looks like): along a line and back, legs and wings that swing, birds
//! that circle, what crosses the sky. A game shell draws each thing from
//! a handful of shared meshes and asks these where its parts are, every
//! frame; `t` is the game's clock in seconds, `dt` a frame's.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use glam::{Quat, Vec3};

use crate::environment;
use crate::life::{Craft, DOG_AHEAD, EMPTY_S, HIP, Mover, PROMENADE_M, Path, dice, in_the_sky};
use crate::ride::looking_to;
use crate::rider::WHEEL_RADIUS;
use crate::velodrome;

/// Something that goes along a line, to its end and back, keeping to its
/// right of it.
#[derive(Debug, Clone)]
pub struct Traveller {
    pub path: Arc<Path>,
    /// Metres along the line.
    pub s: f32,
    /// Metres a second; negative on the way back.
    pub speed: f32,
    /// How far to its right of the line it keeps.
    pub right: f32,
}

impl Traveller {
    /// `dt` seconds later: where it is, and how it is turned (facing the
    /// way it goes).
    pub fn step(&mut self, dt: f32) -> (Vec3, Quat) {
        let length = self.path.length();
        let mut s = self.s + self.speed * dt;
        if self.path.closed() {
            s = s.rem_euclid(length);
        } else if s < 0.0 || s > length {
            // At an end of the line: about turn.
            s = s.clamp(0.0, length);
            self.speed = -self.speed;
        }
        self.s = s;
        let (position, along) = self.path.sample(s);
        let forward = if self.speed < 0.0 { -along } else { along };
        let right = Vec3::new(-forward.z, 0.0, forward.x).normalize_or(Vec3::X);
        (position + right * self.right, looking_to(forward, Vec3::Y))
    }
}

/// A leg, or a pair of them: swings from where it hangs.
#[derive(Debug, Clone, Copy)]
pub struct Swing {
    /// Radians a second.
    pub rate: f32,
    pub reach: f32,
    pub phase: f32,
}

impl Swing {
    pub fn at(&self, t: f32) -> Quat {
        Quat::from_rotation_x(self.reach * (t * self.rate + self.phase).sin())
    }
}

/// A wing: beats around the body's long axis, a few beats then a glide.
#[derive(Debug, Clone, Copy)]
pub struct Flap {
    pub side: f32,
    pub rate: f32,
    pub phase: f32,
}

impl Flap {
    pub fn at(&self, t: f32) -> Quat {
        let beat = (t * self.rate + self.phase).sin();
        let glide = (t * 0.7 + self.phase).sin().max(0.0);
        Quat::from_rotation_z(self.side * (0.15 + 0.6 * beat * (1.0 - glide)))
    }
}

/// A bird that turns around a place in the sky.
#[derive(Debug, Clone, Copy)]
pub struct Circling {
    pub centre: Vec3,
    pub radius: f32,
    /// Radians a second.
    pub turn: f32,
    pub phase: f32,
}

impl Circling {
    /// Where it is, along the circle the way it turns, leaning into it.
    pub fn at(&self, t: f32) -> (Vec3, Quat) {
        let a = self.phase + t * self.turn;
        let offset = Vec3::new(a.cos(), 0.0, a.sin()) * self.radius;
        let lift = Vec3::Y * (1.5 * (a * 2.3).sin());
        let tangent = Vec3::new(-a.sin(), 0.0, a.cos()) * self.turn.signum();
        let rotation =
            looking_to(tangent, Vec3::Y) * Quat::from_rotation_z(-0.3 * self.turn.signum());
        (self.centre + offset + lift, rotation)
    }
}

/// Somebody who walks along a line, alone or with a dog; some run.
#[derive(Debug, Clone)]
pub struct Walker {
    /// Which of the walkers' meshes (`life::torso`, `life::leg`).
    pub look: u32,
    pub traveller: Traveller,
    /// Each leg: where it hangs from, and how it swings.
    pub legs: [(Vec3, Swing); 2],
    pub dog: Option<Dog>,
    /// Out for a run: nothing in hand.
    pub runs: bool,
}

/// A walker's dog.
#[derive(Debug, Clone, Copy)]
pub struct Dog {
    /// Which of the dogs' meshes (`life::dog_body`, `life::dog_legs`).
    pub look: u32,
    /// Where it trots, from the walker.
    pub at: Vec3,
    /// Its legs: where they hang from the dog, how they swing.
    pub legs: [(Vec3, Swing); 2],
}

/// How many walkers' and dogs' meshes there are to choose from.
pub const WALKER_LOOKS: u32 = 6;
pub const DOG_LOOKS: u32 = 4;

impl Walker {
    pub fn new(k: u32, path: Arc<Path>) -> Self {
        // Some go for a run, without a dog.
        let runs = dice(k, 16) < 0.25;
        let pace = if runs {
            2.5 + 0.8 * dice(k, 11)
        } else {
            1.1 + 0.4 * dice(k, 11)
        };
        let (stride, reach) = if runs { (3.1, 0.85) } else { (4.6, 0.5) };
        let traveller = Traveller {
            s: dice(k, 12) * path.length(),
            speed: if dice(k, 13) < 0.5 { pace } else { -pace },
            right: 0.0,
            path,
        };
        let legs = [(-0.09, 0.0), (0.09, PI)].map(|(side, phase)| {
            (
                Vec3::new(side, HIP, 0.0),
                Swing {
                    rate: pace * stride,
                    reach,
                    phase,
                },
            )
        });
        let with_dog = dice(k, 14) < 0.4;
        let dog = (with_dog && !runs).then(|| {
            let look = (dice(k, 15) * DOG_LOOKS as f32) as u32 % DOG_LOOKS;
            let legs = [(-0.2, 0.0), (0.2, PI)].map(|(z, phase)| {
                (
                    Vec3::new(0.0, 0.3, z),
                    Swing {
                        rate: pace * 9.0,
                        reach: 0.45,
                        phase,
                    },
                )
            });
            Dog {
                look,
                at: DOG_AHEAD,
                legs,
            }
        });
        Self {
            look: k % WALKER_LOOKS,
            traveller,
            legs,
            dog,
            runs,
        }
    }
}

/// A bird: how it circles, how big it is, and its two wings.
#[derive(Debug, Clone, Copy)]
pub struct Bird {
    pub circling: Circling,
    pub scale: f32,
    pub wings: [Flap; 2],
}

/// A flight of birds that turns over a place.
pub fn flock(k: u32, centre: Vec3) -> Vec<Bird> {
    let count = 4 + (dice(k, 31) * 6.0) as u32;
    let turn = if dice(k, 32) < 0.5 { 1.0 } else { -1.0 } * (0.25 + 0.2 * dice(k, 33));
    (0..count)
        .map(|bird| {
            let seed = k.wrapping_mul(97).wrapping_add(bird);
            let circling = Circling {
                centre: centre + Vec3::Y * (dice(seed, 34) * 9.0 - 4.0),
                radius: 9.0 + dice(seed, 35) * 22.0,
                turn: turn * (0.85 + 0.3 * dice(seed, 36)),
                phase: dice(seed, 37) * TAU,
            };
            let rate = 7.0 + 5.0 * dice(seed, 38);
            let phase = dice(seed, 39) * TAU;
            Bird {
                circling,
                scale: 1.25,
                wings: [1.0, -1.0].map(|side| Flap { side, rate, phase }),
            }
        })
        .collect()
}

/// A bird of prey, alone, gliding round high up: it only now and then
/// beats its wings.
pub fn raptor(k: u32, centre: Vec3) -> Bird {
    let circling = Circling {
        centre,
        radius: 35.0 + dice(k, 141) * 35.0,
        turn: if dice(k, 142) < 0.5 { 0.12 } else { -0.12 },
        phase: dice(k, 143) * TAU,
    };
    let phase = dice(k, 144) * TAU;
    Bird {
        circling,
        scale: 3.2,
        wings: [1.0, -1.0].map(|side| Flap {
            side,
            rate: 1.4,
            phase,
        }),
    }
}

/// A paraglider in a thermal: round a wide circle, slowly, banked, rising
/// and sinking by some fifteen metres over a couple of minutes.
pub fn paraglider(k: u32, centre: Vec3) -> Circling {
    Circling {
        centre: centre + Vec3::Y * 15.0 * (dice(k, 171) - 0.5),
        radius: 55.0 + dice(k, 172) * 55.0,
        turn: if dice(k, 173) < 0.5 { 0.07 } else { -0.07 },
        phase: dice(k, 174) * TAU,
    }
}

/// A cyclist of the country turns its cranks and wheels as it goes:
/// `(crank, wheel)` angles, `dt` seconds later.
pub fn pedal(crank: f32, wheel: f32, speed: f32, dt: f32) -> (f32, f32) {
    (
        (crank + 85.0 / 60.0 * TAU * dt) % TAU,
        (wheel - speed.abs() / WHEEL_RADIUS * dt) % TAU,
    )
}

/// What flies across the sky the camera looks at, again and again.
#[derive(Debug, Clone, Copy)]
pub struct Crossing {
    /// Which crossing this is: each comes from another side.
    pub crossing: u32,
    /// What flies this time, chosen when it starts.
    pub craft: Craft,
    /// Seconds since it came over the horizon.
    pub since: f32,
    /// Where this crossing passes its middle, from the camera, and which
    /// way it flies: chosen when it starts, from where the camera looks.
    /// It goes along with the camera, as the sky does.
    pub middle: Vec3,
    pub along: Vec3,
}

impl Crossing {
    pub fn new(k: u32) -> Self {
        let craft = Craft::Light;
        Self {
            crossing: k,
            craft,
            // Not all rides start with it in the same corner of the sky,
            // none waits long for the first one, and the camera is where
            // the ride is by then.
            since: craft.flight().2 + EMPTY_S * 0.9 * dice(k, 42),
            middle: Vec3::ZERO,
            along: Vec3::X,
        }
    }

    /// `dt` seconds later, for a camera at `eye` looking `forward` with
    /// half a field of view of `half_fov` (radians, up and down), in a
    /// darkness of `night`: where it flies, how it is turned and how big
    /// it is drawn. Between two crossings it waits further than anything
    /// is drawn.
    pub fn step(
        &mut self,
        dt: f32,
        night: f32,
        eye: Vec3,
        forward: Vec3,
        half_fov: f32,
    ) -> (Vec3, Quat, f32) {
        self.since += dt;
        if self.since > self.craft.flight().2 + EMPTY_S {
            // The next one, across what the camera looks at now, from one
            // side or the other and a little askew: what flies at this
            // hour.
            self.craft = Craft::at(night);
            self.since = 0.0;
            self.crossing += 1;
            let k = self.crossing;
            let looks = forward.with_y(0.0).normalize_or(Vec3::NEG_Z);
            let across = Vec3::new(-looks.z, 0.0, looks.x);
            let side = if dice(k, 43) < 0.5 { -1.0 } else { 1.0 };
            let askew = (dice(k, 44) - 0.5) * 0.7;
            self.along = (across * side + looks * askew).normalize();
            let ahead = self.craft.flight().0;
            self.middle = looks * ahead + Vec3::Y * in_the_sky(forward.y.asin(), half_fov, ahead);
        }
        let (_, flight_m, crossing_s, scale) = self.craft.flight();
        let shown = self.since <= crossing_s;
        let travelled = (self.since / crossing_s - 0.5) * flight_m;
        let far = if shown {
            Vec3::ZERO
        } else {
            Vec3::Y * 50_000.0
        };
        (
            eye + self.middle + self.along * travelled + far,
            looking_to(self.along, Vec3::Y),
            scale,
        )
    }
}

/// A light that flashes: lit for `lit` seconds every `every`.
pub fn blinks(t: f32, every: f32, lit: f32) -> bool {
    t % every < lit
}

/// Life around the velodrome: people who stroll around it on the flat
/// ground outside it, and birds.
pub fn around_the_velodrome() -> Vec<Mover> {
    let around: Vec<Vec3> = (0..=250)
        .map(|n| {
            let (at, _) = velodrome::surface(n as f32, velodrome::WIDTH_M);
            let station = velodrome::station(n as f32);
            let out = at + station.outward * PROMENADE_M;
            Vec3::new(out.x, environment::height(out.x, out.z) + 0.03, out.z)
        })
        .collect();
    let mut movers = Vec::new();
    if let Some(path) = Path::new(around) {
        for walker in 0..7 {
            movers.push(Mover::Walker {
                seed: walker + 300,
                path: path.clone(),
                afield: false,
            });
        }
    }
    for (flight, (x, z)) in [(70.0, -60.0), (-90.0, 40.0), (20.0, 110.0)]
        .into_iter()
        .enumerate()
    {
        movers.push(Mover::Birds {
            centre: Vec3::new(x, 26.0 + flight as f32 * 7.0, z),
            white: false,
            seed: flight as u32 + 500,
        });
    }
    movers
}
