//! What the game sounds like, made here as it plays (no recording): the
//! tyres on what the road is made of, the freewheel that ticks when the
//! legs stop, the chain when they turn;
//! the rain, the thunder of a strike after its flash (as far as it struck,
//! at the speed of sound), the air of the place, and in a tunnel the echo
//! of it all; and a session's beeps before its steps (`session.rs`). Each frame says what is heard ([`Heard`]); the mix follows
//! it smoothly, a sample at a time, as stereo the shell plays
//! (`crates/godot`'s `sound.rs`). The settings say how loud
//! (`config::Sound`): nothing at all when the sound is off. The wind of
//! the rider's speed is left out for now: as noise it hurt the ears (the
//! owner's word of 2026-11-23); it comes back softer, once heard: the
//! softer ones to choose from are [`WindTone::SOFT`], which only the
//! samples to listen to play ([`Mixer::wind`]).

use rustine_world::Surface;

/// Samples a second.
pub const RATE: f32 = 44_100.0;
/// How fast thunder comes, metres a second.
pub const SPEED_OF_SOUND: f32 = 343.0;
/// The wheel's radius, metres (`rider::WHEEL_RADIUS`), and how many times
/// a turn of it the freewheel's pawls click.
const WHEEL_M: f32 = 0.34;
const CLICKS_A_TURN: f32 = 36.0;
/// How many teeth of the chainring the chain goes over a turn.
const TEETH: f32 = 50.0;
/// How loud the rain is, as hard as it falls.
const RAIN: f32 = 0.12;
/// How long the levels take to follow what is heard, seconds.
const FOLLOW_S: f32 = 0.08;

/// What is heard now.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Heard {
    /// The world goes on: not paused, not a still photo.
    pub running: bool,
    /// A ride: the bike is heard (the menus fly over the world, silently).
    pub on_bike: bool,
    pub speed_mps: f32,
    /// The legs turn the cranks.
    pub pedalling: bool,
    pub cadence_rpm: f32,
    pub surface: Surface,
    /// How hard it rains, 0 to 1, where the camera is.
    pub rain: f32,
    /// How far into a tunnel the camera is, 0 to 1: no rain, an echo.
    pub sheltered: f32,
    /// A strike of lightning that flashed this frame, how far, metres.
    pub struck: Option<f32>,
    /// What a session sounds this frame.
    pub cue: Option<crate::session::Cue>,
}

/// How loud each part is, 0 to 1, as the settings say.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    pub general: f32,
    /// The tyres, the freewheel, the chain.
    pub bike: f32,
    /// The rain, the thunder, the air.
    pub world: f32,
    /// A session's beeps.
    pub cues: f32,
}

impl Levels {
    pub const OFF: Self = Self {
        general: 0.0,
        bike: 0.0,
        world: 0.0,
        cues: 0.0,
    };
}

/// A number that follows another, a sample at a time.
#[derive(Debug, Clone, Copy, Default)]
struct Follows {
    now: f32,
    to: f32,
}

impl Follows {
    fn step(&mut self, k: f32) -> f32 {
        self.now += (self.to - self.now) * k;
        self.now
    }
}

/// A filter that lets what is under `hz` through.
#[derive(Debug, Clone, Copy, Default)]
struct Low {
    y: f32,
}

impl Low {
    fn of(hz: f32) -> f32 {
        1.0 - (-std::f32::consts::TAU * hz / RATE).exp()
    }

    fn step(&mut self, x: f32, a: f32) -> f32 {
        self.y += a * (x - self.y);
        self.y
    }
}

/// How much louder noise through a [`Low`] of `a` is to be made to keep
/// its level.
fn kept(a: f32) -> f32 {
    ((2.0 - a) / a).sqrt()
}

/// A short sound that dies away: a click, a stone, a drop.
#[derive(Debug, Clone, Copy, Default)]
struct Grain {
    amp: f32,
    /// What it loses a sample, as a factor.
    fade: f32,
    /// A tone (radians a sample), or noise when none.
    tone: Option<f32>,
    phase: f32,
}

impl Grain {
    fn new(amp: f32, lasts_s: f32, tone_hz: Option<f32>) -> Self {
        Self {
            amp,
            fade: (-1.0 / (lasts_s * RATE)).exp(),
            tone: tone_hz.map(|hz| std::f32::consts::TAU * hz / RATE),
            phase: 0.0,
        }
    }

    fn step(&mut self, noise: f32) -> f32 {
        if self.amp < 1e-5 {
            return 0.0;
        }
        let x = match self.tone {
            Some(step) => {
                self.phase += step;
                self.phase.sin()
            }
            None => noise,
        };
        let out = x * self.amp;
        self.amp *= self.fade;
        out
    }
}

/// Thunder on its way, then rolling.
#[derive(Debug, Clone, Copy)]
struct Rumble {
    /// Seconds until it is heard; below zero, since when.
    wait_s: f32,
    amp: f32,
    /// How long it rolls, seconds.
    rolls_s: f32,
    /// A near strike cracks.
    crack: f32,
}

/// A delay that feeds back into itself, a little dulled each time round.
#[derive(Debug, Clone)]
struct Comb {
    line: Vec<f32>,
    at: usize,
    dulled: f32,
}

/// A delay that lets every pitch through, smearing it in time.
#[derive(Debug, Clone)]
struct Pass {
    line: Vec<f32>,
    at: usize,
}

/// An echo, as a tunnel gives it: four combs and two all-passes a side
/// (Schroeder's), their delays a side apart.
#[derive(Debug, Clone)]
struct Echo {
    combs: [Vec<Comb>; 2],
    passes: [Vec<Pass>; 2],
}

impl Echo {
    fn new() -> Self {
        let combs = |spread: usize| {
            [1116, 1188, 1277, 1356]
                .map(|n| Comb {
                    line: vec![0.0; n + spread],
                    at: 0,
                    dulled: 0.0,
                })
                .to_vec()
        };
        let passes = |spread: usize| {
            [556, 441]
                .map(|n| Pass {
                    line: vec![0.0; n + spread],
                    at: 0,
                })
                .to_vec()
        };
        Self {
            combs: [combs(0), combs(23)],
            passes: [passes(0), passes(23)],
        }
    }

    fn step(&mut self, x: f32, side: usize) -> f32 {
        let mut out = 0.0;
        for comb in &mut self.combs[side] {
            let y = comb.line[comb.at];
            comb.dulled = y * 0.8 + comb.dulled * 0.2;
            comb.line[comb.at] = x + comb.dulled * 0.78;
            comb.at = (comb.at + 1) % comb.line.len();
            out += y;
        }
        out *= 0.25;
        for pass in &mut self.passes[side] {
            let delayed = pass.line[pass.at];
            let y = -out + delayed;
            pass.line[pass.at] = out + delayed * 0.5;
            pass.at = (pass.at + 1) % pass.line.len();
            out = y;
        }
        out
    }
}

/// A wind of the rider's speed: how loud at 50 km/h, and the lowest and
/// highest of the band it is heard in, standing and at 50 km/h, hertz.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindTone {
    pub name: &'static str,
    pub level: f32,
    pub hz: (f32, f32),
}

impl WindTone {
    /// Softer winds than the one that hurt the ears (0.42, up to 1600 Hz):
    /// low, rushing past rather than hissing, for the owner to choose.
    pub const SOFT: [Self; 3] = [
        Self {
            name: "a-tres-doux",
            level: 0.025,
            hz: (110.0, 320.0),
        },
        Self {
            name: "b-doux",
            level: 0.04,
            hz: (140.0, 480.0),
        },
        Self {
            name: "c-present",
            level: 0.058,
            hz: (160.0, 650.0),
        },
    ];
}

/// The mix: what is heard, and the state of each of its sounds.
#[derive(Debug, Clone)]
pub struct Mixer {
    /// The wind of the rider's speed, when there is one (none in the game
    /// for now).
    pub wind: Option<WindTone>,
    wind_level: Follows,
    wind_hz: Follows,
    wind_low: [[Low; 2]; 2],
    seed: u32,
    t: f64,
    heard: Heard,
    levels: Levels,
    // How loud each is, following what is heard.
    run: Follows,
    hiss: Follows,
    crunch: Follows,
    crunch_rate: Follows,
    ground: Follows,
    coast: Follows,
    chain: Follows,
    rain: Follows,
    air: Follows,
    wet: Follows,
    // Their filters, a side each.
    hiss_low: [[Low; 2]; 2],
    ground_low: Low,
    chain_low: [Low; 2],
    rain_low: [[Low; 2]; 2],
    air_low: [Low; 2],
    grain_low: [Low; 2],
    brown: f32,
    thunder_low: Low,
    crack_low: Low,
    // What ticks, beats, falls and rolls.
    click_phase: f32,
    chain_phase: f32,
    click: Grain,
    stones: [Grain; 4],
    drops: [Grain; 4],
    rumbles: Vec<Rumble>,
    echo: Echo,
    /// The freewheel's clicks so far.
    clicks: u64,
    /// A session's beeps ringing, and those to come after them (a pause
    /// before each, seconds).
    beeps: Vec<Grain>,
    to_beep: Vec<(f32, Grain)>,
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new(0x5eed)
    }
}

impl Mixer {
    pub fn new(seed: u32) -> Self {
        Self {
            wind: None,
            wind_level: Follows::default(),
            wind_hz: Follows {
                now: 120.0,
                to: 120.0,
            },
            wind_low: Default::default(),
            seed: seed.max(1),
            t: 0.0,
            heard: Heard::default(),
            levels: Levels::OFF,
            run: Follows::default(),
            hiss: Follows::default(),
            crunch: Follows::default(),
            crunch_rate: Follows::default(),
            ground: Follows::default(),
            coast: Follows::default(),
            chain: Follows::default(),
            rain: Follows::default(),
            air: Follows::default(),
            wet: Follows::default(),
            hiss_low: Default::default(),
            ground_low: Low::default(),
            chain_low: Default::default(),
            rain_low: Default::default(),
            air_low: Default::default(),
            grain_low: Default::default(),
            brown: 0.0,
            thunder_low: Low::default(),
            crack_low: Low::default(),
            click_phase: 0.0,
            chain_phase: 0.0,
            click: Grain::default(),
            stones: [Grain::default(); 4],
            drops: [Grain::default(); 4],
            rumbles: Vec::new(),
            echo: Echo::new(),
            clicks: 0,
            beeps: Vec::new(),
            to_beep: Vec::new(),
        }
    }

    /// What is heard now, and how loud the settings want it.
    pub fn hear(&mut self, heard: Heard, levels: Levels) {
        self.heard = heard;
        self.levels = levels;
        let v = heard.speed_mps.max(0.0);
        let bike = if heard.on_bike { levels.bike } else { 0.0 };
        let world = levels.world;
        self.run.to = if heard.running { levels.general } else { 0.0 };
        let rolling = (v / 12.0).min(1.2);
        let (hiss, crunch, rate, ground) = match heard.surface {
            Surface::Paved => (0.09, 0.0, 0.0, 0.0),
            Surface::Gravel => (0.04, 0.3, 30.0 + 28.0 * v, 0.12),
            Surface::Track => (0.03, 0.2, 18.0 + 14.0 * v, 0.09),
            Surface::Path => (0.03, 0.16, 12.0 + 10.0 * v, 0.07),
        };
        let moving = if v > 0.3 { 1.0 } else { 0.0 };
        self.hiss.to = bike * hiss * rolling;
        self.crunch.to = bike * crunch * moving;
        self.crunch_rate.to = rate;
        self.ground.to = bike * ground * rolling;
        self.coast.to = if !heard.pedalling && v > 0.6 {
            bike * 0.07
        } else {
            0.0
        };
        self.chain.to = if heard.pedalling && v > 0.5 {
            bike * 0.02
        } else {
            0.0
        };
        if let Some(wind) = self.wind {
            // Growing with the speed, gently; its band rising with it.
            let fast = (v / 13.9).min(1.3);
            self.wind_level.to = bike * wind.level * fast.powf(1.5);
            self.wind_hz.to = wind.hz.0 + (wind.hz.1 - wind.hz.0) * fast.min(1.0);
        }
        let open = 1.0 - heard.sheltered.clamp(0.0, 1.0);
        self.rain.to = world * RAIN * heard.rain.clamp(0.0, 1.0) * open;
        self.air.to = world * 0.012 * (0.5 + 0.5 * open);
        self.wet.to = 0.35 * heard.sheltered.clamp(0.0, 1.0);
        // A session's beeps: short and low as it counts down, longer and
        // higher as a step starts, two going up when it is over.
        if let Some(cue) = heard.cue
            && levels.cues > 0.0
        {
            let amp = 0.35 * levels.cues;
            match cue {
                crate::session::Cue::Count(_) => {
                    self.to_beep.push((0.0, Grain::new(amp, 0.07, Some(880.0))))
                }
                crate::session::Cue::Go => self
                    .to_beep
                    .push((0.0, Grain::new(amp, 0.22, Some(1320.0)))),
                crate::session::Cue::Done => {
                    self.to_beep.push((0.0, Grain::new(amp, 0.15, Some(990.0))));
                    self.to_beep
                        .push((0.18, Grain::new(amp, 0.3, Some(1320.0))));
                }
            }
        }
        if let Some(far_m) = heard.struck
            && heard.running
            && world > 0.0
        {
            let far_m = far_m.max(100.0);
            self.rumbles.push(Rumble {
                wait_s: far_m / SPEED_OF_SOUND,
                amp: world * 0.5 * (1000.0 / far_m).min(1.0).powf(0.8),
                rolls_s: 1.2 + far_m / 1500.0,
                crack: if far_m < 1400.0 { 0.5 } else { 0.15 },
            });
        }
    }

    /// Noise, from -1 to 1.
    fn noise(&mut self) -> f32 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// A chance, from 0 to 1.
    fn chance(&mut self) -> f32 {
        0.5 + 0.5 * self.noise()
    }

    /// The next samples, left and right, from -1 to 1.
    pub fn fill(&mut self, out: &mut [[f32; 2]]) {
        let k = 1.0 - (-1.0 / (FOLLOW_S * RATE)).exp();
        for frame in out.iter_mut() {
            *frame = self.sample(k);
        }
    }

    fn sample(&mut self, k: f32) -> [f32; 2] {
        let dt = 1.0 / RATE;
        self.t += f64::from(dt);
        let run = self.run.step(k);
        let hiss = self.hiss.step(k);
        let crunch = self.crunch.step(k);
        let crunch_rate = self.crunch_rate.step(k);
        let ground = self.ground.step(k);
        let coast = self.coast.step(k);
        let chain = self.chain.step(k);
        let rain = self.rain.step(k);
        let air = self.air.step(k);
        let wet = self.wet.step(k);
        let wind = self.wind_level.step(k);
        let wind_hz = self.wind_hz.step(k);
        let v = self.heard.speed_mps.max(0.0);
        // Its gusts: slow, from the clock (as precise after hours).
        let turn = |hz: f64| ((self.t * hz).fract() * std::f64::consts::TAU) as f32;
        let gust = 1.0 + 0.2 * turn(0.11).sin() * (turn(0.043) + 1.3).sin();

        // What both sides share: the freewheel, the stones, the drops, the
        // thunder, the chain's beat.
        let mut middle = 0.0;
        if coast > 1e-4 {
            self.click_phase += v / (std::f32::consts::TAU * WHEEL_M) * CLICKS_A_TURN * dt;
            if self.click_phase >= 1.0 {
                self.click_phase -= self.click_phase.floor();
                let amp = coast * (0.7 + 0.3 * self.chance());
                let hz = 2800.0 + 800.0 * self.chance();
                self.click = Grain::new(amp, 0.0012, Some(hz));
                self.clicks += 1;
            }
        }
        middle += self.click.step(0.0);
        let mut grains = 0.0;
        if crunch > 1e-4 && self.chance() < crunch_rate * dt {
            let amp = crunch * (0.3 + 0.7 * self.chance());
            let lasts = 0.002 + 0.004 * self.chance();
            let slot = (self.chance() * 4.0) as usize % 4;
            self.stones[slot] = Grain::new(amp, lasts, None);
        }
        if rain > 1e-4 && self.chance() < 250.0 * (rain / RAIN) * dt {
            let amp = rain * 0.5 * self.chance();
            let slot = (self.chance() * 4.0) as usize % 4;
            self.drops[slot] = Grain::new(amp, 0.001, None);
        }
        let noises: [f32; 8] = std::array::from_fn(|_| self.noise());
        for (k, (stone, drop)) in self.stones.iter_mut().zip(&mut self.drops).enumerate() {
            grains += stone.step(noises[2 * k]) + drop.step(noises[2 * k + 1]);
        }
        // Stones and drops crack in the middle of what one hears.
        let a = Low::of(3000.0);
        let b = Low::of(600.0);
        let high = self.grain_low[0].step(grains, a);
        let low = self.grain_low[1].step(grains, b);
        middle += (high - low) * 1.6;
        if ground > 1e-4 {
            let n = self.noise();
            let a = Low::of(300.0);
            middle += self.ground_low.step(n, a) * kept(a) * ground;
        }
        // The chain beats as its links go over the teeth.
        self.chain_phase = (self.chain_phase + self.heard.cadence_rpm / 60.0 * TEETH * dt).fract();
        if chain > 1e-4 {
            let beat = 0.6 + 0.4 * (std::f32::consts::TAU * self.chain_phase).sin();
            let n = self.noise();
            let (a, b) = (Low::of(1800.0), Low::of(500.0));
            let band = self.chain_low[0].step(n, a) - self.chain_low[1].step(n, b);
            middle += band * kept(a) * chain * beat;
        }
        // Thunder rolls, low; a near one cracks first.
        let mut thunder = 0.0;
        if !self.rumbles.is_empty() {
            let white = self.noise();
            self.brown = self.brown * 0.995 + white * 0.06;
            let rolling = self.thunder_low.step(self.brown, Low::of(180.0));
            let cracking = self.crack_low.step(white, Low::of(1500.0));
            for rumble in &mut self.rumbles {
                rumble.wait_s -= dt;
                if rumble.wait_s < 0.0 {
                    let since = -rumble.wait_s;
                    let swell = 1.0 - (-since / 0.06).exp();
                    let fade = (-since / rumble.rolls_s).exp();
                    thunder += rumble.amp * swell * fade * rolling * 1.2;
                    thunder += rumble.amp * rumble.crack * (-since / 0.25).exp() * cracking;
                }
            }
            self.rumbles.retain(|r| r.wait_s > -6.0 * r.rolls_s);
        }
        middle += thunder;
        // The beeps, over all of it: as loud however the world sounds.
        let mut beep = 0.0;
        for (wait, grain) in &mut self.to_beep {
            *wait -= dt;
            if *wait <= 0.0 {
                self.beeps.push(*grain);
            }
        }
        self.to_beep.retain(|(wait, _)| *wait > 0.0);
        for grain in &mut self.beeps {
            beep += grain.step(0.0);
        }
        self.beeps.retain(|grain| grain.amp >= 1e-5);

        let mut frame = [0.0; 2];
        for (side, out) in frame.iter_mut().enumerate() {
            let mut x = middle;
            if hiss > 1e-4 {
                let n = self.noise();
                let (a, b) = (Low::of(4000.0), Low::of(1200.0));
                let band = self.hiss_low[side][0].step(n, a) - self.hiss_low[side][1].step(n, b);
                x += band * hiss * 1.5;
            }
            if rain > 1e-4 {
                let n = self.noise();
                // A soft hush, between 1.2 and 5 kHz: nothing shrill.
                let (a, b) = (Low::of(5000.0), Low::of(1200.0));
                let band = self.rain_low[side][0].step(n, a) - self.rain_low[side][1].step(n, b);
                x += band * rain * 1.4;
            }
            if air > 1e-5 {
                let n = self.noise();
                let a = Low::of(400.0);
                x += self.air_low[side].step(n, a) * kept(a) * air;
            }
            if wind > 1e-5 {
                // Twice low-passed: a rush past the ears, nothing shrill.
                let n = self.noise();
                let a = Low::of(wind_hz);
                let one = self.wind_low[side][0].step(n, a);
                let two = self.wind_low[side][1].step(one, a);
                x += two * kept(a) * 1.6 * wind * gust;
            }
            let echo = self.echo.step(x, side);
            *out = soft((x + echo * wet) * run + beep * self.levels.general);
        }
        frame
    }

    /// How many times the freewheel has clicked.
    pub fn clicks(&self) -> u64 {
        self.clicks
    }
}

/// A sample kept between -1 and 1, gently past 0.8.
fn soft(x: f32) -> f32 {
    let size = x.abs();
    if size <= 0.8 {
        x
    } else {
        x.signum() * (0.8 + 0.2 * ((size - 0.8) / 0.2).tanh())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Levels = Levels {
        general: 1.0,
        bike: 1.0,
        world: 1.0,
        cues: 1.0,
    };

    #[test]
    fn a_session_beeps_as_loud_as_its_line_says() {
        let loudest = |levels: Levels, cue| {
            let mut mixer = Mixer::new(7);
            let heard = Heard {
                running: true,
                cue: Some(cue),
                ..Heard::default()
            };
            mixer.hear(heard, levels);
            let mut out = vec![[0.0f32; 2]; (0.6 * RATE) as usize];
            mixer.fill(&mut out);
            out.iter().map(|f| f[0].abs()).fold(0.0, f32::max)
        };
        use crate::session::Cue;
        // Nothing else to hear: the beeps alone.
        let quiet = Levels {
            bike: 0.0,
            world: 0.0,
            ..ALL
        };
        assert!(loudest(quiet, Cue::Count(3)) > 0.1);
        assert!(loudest(quiet, Cue::Done) > 0.1);
        assert_eq!(loudest(Levels { cues: 0.0, ..quiet }, Cue::Go), 0.0);
        assert_eq!(loudest(Levels::OFF, Cue::Go), 0.0);
    }

    fn riding(speed_mps: f32, pedalling: bool, surface: Surface) -> Heard {
        Heard {
            running: true,
            on_bike: true,
            speed_mps,
            pedalling,
            cadence_rpm: if pedalling { 90.0 } else { 0.0 },
            surface,
            ..Heard::default()
        }
    }

    /// What `seconds` of it sound like, after a second to settle.
    fn played(mixer: &mut Mixer, heard: Heard, levels: Levels, seconds: f32) -> Vec<[f32; 2]> {
        mixer.hear(heard, levels);
        let mut settle = vec![[0.0; 2]; RATE as usize];
        mixer.fill(&mut settle);
        let mut out = vec![[0.0; 2]; (seconds * RATE) as usize];
        mixer.fill(&mut out);
        out
    }

    fn loudness(samples: &[[f32; 2]]) -> f32 {
        let sum: f32 = samples.iter().map(|[l, r]| l * l + r * r).sum();
        (sum / (2 * samples.len().max(1)) as f32).sqrt()
    }

    #[test]
    fn nothing_is_heard_with_the_sound_off_nor_when_the_world_stands_still() {
        let mut mixer = Mixer::default();
        let heard = Heard {
            rain: 1.0,
            struck: Some(800.0),
            ..riding(10.0, false, Surface::Gravel)
        };
        let out = played(&mut mixer, heard, Levels::OFF, 1.0);
        assert!(out.iter().all(|[l, r]| *l == 0.0 && *r == 0.0));
        let mut mixer = Mixer::default();
        let still = Heard {
            running: false,
            ..heard
        };
        assert!(loudness(&played(&mut mixer, still, ALL, 1.0)) < 1e-4);
    }

    #[test]
    fn the_tyres_grow_with_the_speed() {
        let bike = Levels { world: 0.0, ..ALL };
        let slow = loudness(&played(
            &mut Mixer::default(),
            riding(4.0, true, Surface::Paved),
            bike,
            1.0,
        ));
        let fast = loudness(&played(
            &mut Mixer::default(),
            riding(12.0, true, Surface::Paved),
            bike,
            1.0,
        ));
        assert!(fast > 1.6 * slow, "{slow} then {fast}");
    }

    #[test]
    fn the_freewheel_ticks_when_the_legs_stop() {
        let mut mixer = Mixer::default();
        played(&mut mixer, riding(8.0, true, Surface::Paved), ALL, 1.0);
        assert_eq!(mixer.clicks(), 0, "not while pedalling");
        played(&mut mixer, riding(8.0, false, Surface::Paved), ALL, 1.0);
        // Two seconds of coasting (one to settle): 36 clicks a turn of the
        // wheel, the level coming up over the first.
        let turns = 8.0 / (std::f32::consts::TAU * WHEEL_M);
        let expected = 2.0 * turns * CLICKS_A_TURN;
        let clicks = mixer.clicks() as f32;
        assert!(
            (clicks - expected).abs() < 0.05 * expected,
            "{clicks} for {expected}"
        );
    }

    #[test]
    fn stones_are_louder_than_asphalt() {
        let paved = loudness(&played(
            &mut Mixer::default(),
            riding(4.0, true, Surface::Paved),
            Levels { world: 0.0, ..ALL },
            1.0,
        ));
        let gravel = loudness(&played(
            &mut Mixer::default(),
            riding(4.0, true, Surface::Gravel),
            Levels { world: 0.0, ..ALL },
            1.0,
        ));
        assert!(gravel > 1.3 * paved, "{paved} then {gravel}");
    }

    #[test]
    fn thunder_comes_as_late_as_the_strike_was_far() {
        let world = Levels { bike: 0.0, ..ALL };
        let mut mixer = Mixer::default();
        let calm = Heard {
            running: true,
            ..Heard::default()
        };
        mixer.hear(calm, world);
        let mut settle = vec![[0.0; 2]; RATE as usize];
        mixer.fill(&mut settle);
        let quiet = loudness(&settle);
        // 1715 m away: five seconds.
        mixer.hear(
            Heard {
                struck: Some(1715.0),
                ..calm
            },
            world,
        );
        mixer.hear(calm, world);
        let mut before = vec![[0.0; 2]; (4.5 * RATE) as usize];
        mixer.fill(&mut before);
        let mut after = vec![[0.0; 2]; (2.0 * RATE) as usize];
        mixer.fill(&mut after);
        assert!(loudness(&before) < 2.0 * quiet, "nothing before it comes");
        assert!(loudness(&after) > 5.0 * quiet, "then it rolls");
    }

    #[test]
    fn the_rain_is_heard_as_hard_as_it_falls_but_not_in_a_tunnel() {
        let world = Levels { bike: 0.0, ..ALL };
        let rain = |rain: f32, sheltered: f32| {
            let heard = Heard {
                running: true,
                rain,
                sheltered,
                ..Heard::default()
            };
            loudness(&played(&mut Mixer::default(), heard, world, 1.0))
        };
        assert!(rain(1.0, 0.0) > 2.5 * rain(0.2, 0.0));
        assert!(rain(1.0, 1.0) < 0.2 * rain(1.0, 0.0));
    }

    #[test]
    fn a_tunnel_echoes_and_its_echo_dies_away() {
        // A click, then silence: what comes back of it.
        let mut echo = Echo::new();
        let heard: Vec<f32> = (0..(1.5 * RATE) as usize)
            .map(|k| echo.step(if k == 0 { 1.0 } else { 0.0 }, 0))
            .collect();
        let energy = |from_s: f32, to_s: f32| -> f32 {
            heard[(from_s * RATE) as usize..(to_s * RATE) as usize]
                .iter()
                .map(|x| x * x)
                .sum()
        };
        assert!(energy(0.05, 0.25) > 1e-3, "it comes back");
        assert!(energy(1.0, 1.2) < 0.1 * energy(0.05, 0.25), "and dies away");
        assert!(heard.iter().all(|x| x.abs() < 1.0));
    }

    #[test]
    fn whatever_happens_the_samples_stay_in_bounds() {
        let mut mixer = Mixer::default();
        for (k, surface) in [
            Surface::Paved,
            Surface::Gravel,
            Surface::Track,
            Surface::Path,
        ]
        .into_iter()
        .enumerate()
        {
            let heard = Heard {
                rain: 1.0,
                sheltered: 0.5,
                struck: Some(150.0 + 400.0 * k as f32),
                ..riding(25.0, k % 2 == 0, surface)
            };
            for [l, r] in played(&mut mixer, heard, ALL, 0.5) {
                assert!(l.is_finite() && r.is_finite());
                assert!(l.abs() <= 1.0 && r.abs() <= 1.0);
            }
        }
    }

    /// What it sounds like, as WAV files to listen to: run with
    /// `SOUND_SAMPLES=dir cargo test -p rustine-game sound -- --ignored`.
    #[test]
    #[ignore]
    fn samples_to_listen_to() {
        let Ok(dir) = std::env::var("SOUND_SAMPLES") else {
            return;
        };
        std::fs::create_dir_all(&dir).unwrap();
        let scenes: [(&str, Heard, f32); 7] = [
            ("1-asphalte-30kmh", riding(8.3, true, Surface::Paved), 8.0),
            (
                "2-roue-libre-40kmh",
                riding(11.0, false, Surface::Paved),
                8.0,
            ),
            ("3-descente-60kmh", riding(16.7, false, Surface::Paved), 8.0),
            ("4-cailloux-20kmh", riding(5.5, true, Surface::Gravel), 8.0),
            ("5-chemin-15kmh", riding(4.2, true, Surface::Path), 8.0),
            (
                "6-pluie-orage",
                Heard {
                    rain: 0.8,
                    struck: Some(1200.0),
                    ..riding(7.0, true, Surface::Paved)
                },
                12.0,
            ),
            (
                "7-tunnel-roue-libre",
                Heard {
                    sheltered: 1.0,
                    ..riding(9.0, false, Surface::Paved)
                },
                8.0,
            ),
        ];
        for (name, heard, seconds) in scenes {
            let mut mixer = Mixer::default();
            let samples = played(&mut mixer, heard, ALL, 0.0);
            assert!(samples.is_empty());
            mixer.hear(
                Heard {
                    struck: None,
                    ..heard
                },
                ALL,
            );
            let mut out = vec![[0.0; 2]; (seconds * RATE) as usize];
            mixer.fill(&mut out);
            write_wav(&format!("{dir}/{name}.wav"), &out);
        }
        // The softer winds to choose from, at 30 km/h with the tyres, then
        // 60 km/h coasting down: each its own file.
        for tone in WindTone::SOFT {
            let mut out = Vec::new();
            for (heard, seconds) in [
                (riding(8.3, true, Surface::Paved), 6.0),
                (riding(16.7, false, Surface::Paved), 6.0),
            ] {
                let mut mixer = Mixer {
                    wind: Some(tone),
                    ..Mixer::default()
                };
                mixer.hear(heard, ALL);
                let mut part = vec![[0.0; 2]; (seconds * RATE) as usize];
                mixer.fill(&mut part);
                out.extend(part);
            }
            write_wav(&format!("{dir}/vent-{}.wav", tone.name), &out);
        }
    }

    /// Stereo samples as a WAV file of 16 bits.
    fn write_wav(path: &str, out: &[[f32; 2]]) {
        let mut wav = Vec::new();
        let data = (out.len() * 4) as u32;
        for (tag, value) in [(&b"RIFF"[..], 36 + data), (b"WAVE", 0), (b"fmt ", 16)] {
            wav.extend_from_slice(tag);
            if tag != b"WAVE" {
                wav.extend_from_slice(&value.to_le_bytes());
            }
        }
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&(RATE as u32).to_le_bytes());
        wav.extend_from_slice(&(RATE as u32 * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data.to_le_bytes());
        for [l, r] in out {
            for x in [l, r] {
                wav.extend_from_slice(&((x * 32767.0) as i16).to_le_bytes());
            }
        }
        std::fs::write(path, wav).unwrap();
    }

    #[test]
    fn a_soft_wind_grows_with_the_speed_and_stays_soft() {
        for tone in WindTone::SOFT {
            let loud = |speed: f32| {
                let mut mixer = Mixer {
                    wind: Some(tone),
                    ..Mixer::default()
                };
                let alone = Heard {
                    on_bike: true,
                    running: true,
                    speed_mps: speed,
                    ..Heard::default()
                };
                let quiet = Levels { world: 0.0, ..ALL };
                loudness(&played(&mut mixer, alone, quiet, 2.0))
            };
            let (slow, fast) = (loud(4.0), loud(14.0));
            assert!(fast > 2.0 * slow, "{}: {slow} then {fast}", tone.name);
            // A fifth at most of the one that hurt (0.42, some 0.4).
            assert!(fast < 0.08, "{}: {fast}", tone.name);
        }
    }
}
