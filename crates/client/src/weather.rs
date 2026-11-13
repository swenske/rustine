//! The weather: fine, hazy, overcast, foggy or rainy.
//!
//! A ride's weather is drawn when it starts, then changes now and then
//! (every fifteen to thirty minutes of riding), going from one to the next
//! over a minute; the settings can hold it to one. Elsewhere (the menus)
//! it is fine.
//!
//! What it changes, blended: how much of the sun gets through, how grey
//! the sky is, how many clouds there are (more layers of them shown), how
//! far one sees through the haze, the light around, and the rain, a
//! curtain of streaks around the camera. `daylight.rs` puts it together
//! with the hour.
//!
//! As with the hour, nothing here changes a material: where rays are
//! traced, that would have their world made again. Clouds and rain are
//! shown or hidden.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;

use crate::config::{Config, WeatherChoice};
use crate::geometry::{BevyMesh, FlatMesh, rgb};
use crate::life::dice;
use crate::scene::MainCamera;
use crate::{Args, Screen};

/// The kinds of weather.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Fine,
    Hazy,
    Overcast,
    Fog,
    Rain,
}

impl Kind {
    #[cfg(test)]
    pub const ALL: [Self; 5] = [
        Self::Fine,
        Self::Hazy,
        Self::Overcast,
        Self::Fog,
        Self::Rain,
    ];

    /// What it does.
    pub fn conditions(self) -> Conditions {
        let (sun, grey, cover, seeing_m, around, rain) = match self {
            Self::Fine => (1.0, 0.0, 0.0, None, 1.0, 0.0),
            Self::Hazy => (0.7, 0.3, 0.45, Some(2600.0), 1.1, 0.0),
            Self::Overcast => (0.25, 0.75, 1.0, Some(1800.0), 1.35, 0.0),
            Self::Fog => (0.3, 0.8, 0.5, Some(260.0), 1.3, 0.0),
            Self::Rain => (0.18, 0.85, 1.0, Some(900.0), 1.3, 1.0),
        };
        Conditions {
            sun,
            grey,
            cover,
            seeing_m: seeing_m.unwrap_or(FAR_M),
            around,
            rain,
        }
    }

    /// Where the weather may go from here: fine weather does not turn to
    /// rain at once, nor fog to fine.
    fn next(self, roll: f32) -> Self {
        let choices: &[Self] = match self {
            Self::Fine => &[Self::Hazy, Self::Hazy, Self::Fog],
            Self::Hazy => &[Self::Fine, Self::Overcast, Self::Fine],
            Self::Overcast => &[Self::Rain, Self::Hazy, Self::Rain],
            Self::Fog => &[Self::Hazy, Self::Overcast, Self::Hazy],
            Self::Rain => &[Self::Overcast, Self::Overcast, Self::Hazy],
        };
        choices[((roll * choices.len() as f32) as usize).min(choices.len() - 1)]
    }

    /// The weather a ride starts with: fine more often than not.
    fn first(roll: f32) -> Self {
        match roll {
            r if r < 0.45 => Self::Fine,
            r if r < 0.65 => Self::Hazy,
            r if r < 0.80 => Self::Overcast,
            r if r < 0.88 => Self::Fog,
            _ => Self::Rain,
        }
    }

    pub fn from_choice(choice: WeatherChoice) -> Option<Self> {
        match choice {
            WeatherChoice::Changing => None,
            WeatherChoice::Fine => Some(Self::Fine),
            WeatherChoice::Hazy => Some(Self::Hazy),
            WeatherChoice::Overcast => Some(Self::Overcast),
            WeatherChoice::Fog => Some(Self::Fog),
            WeatherChoice::Rain => Some(Self::Rain),
        }
    }
}

/// How far one sees in fine weather, metres: the route's own haze then.
pub const FAR_M: f32 = 1.0e6;

/// What the weather does, each from 0 to 1 unless said.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conditions {
    /// The share of the sun (or the moon) that gets through.
    pub sun: f32,
    /// How grey the sky is.
    pub grey: f32,
    /// How many clouds: 0 the few of fine weather, 1 overcast.
    pub cover: f32,
    /// How far one sees, metres.
    pub seeing_m: f32,
    /// The light around, as a share of a fine day's (more under clouds).
    pub around: f32,
    /// How hard it rains.
    pub rain: f32,
}

impl Conditions {
    pub fn blend(self, to: Self, t: f32) -> Self {
        if t <= 0.0 {
            return self;
        }
        if t >= 1.0 {
            return to;
        }
        let t = t * t * (3.0 - 2.0 * t);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            sun: mix(self.sun, to.sun),
            grey: mix(self.grey, to.grey),
            cover: mix(self.cover, to.cover),
            // Through the log of it: from 4 km to 250 m is not linear.
            seeing_m: mix(self.seeing_m.ln(), to.seeing_m.ln()).exp(),
            around: mix(self.around, to.around),
            rain: mix(self.rain, to.rain),
        }
    }
}

/// How long the weather holds, seconds of riding, at least and at most;
/// and how long it takes to turn.
const HOLDS_S: (f32, f32) = (15.0 * 60.0, 30.0 * 60.0);
const TURNS_S: f32 = 60.0;

/// The weather now.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Weather {
    pub kind: Kind,
    /// Turning to another, and how far along, 0 to 1.
    pub turning: Option<(Kind, f32)>,
    /// Seconds left before it turns.
    left_s: f32,
    /// What the dice say next.
    roll: u32,
    pub conditions: Conditions,
}

impl Default for Weather {
    fn default() -> Self {
        Self::of(Kind::Fine, 0)
    }
}

impl Weather {
    fn of(kind: Kind, roll: u32) -> Self {
        Self {
            kind,
            turning: None,
            left_s: hold(roll),
            roll,
            conditions: kind.conditions(),
        }
    }

    /// Moves the weather on by `dt` seconds of riding: it holds, then
    /// turns to the next.
    fn tick(&mut self, dt: f32) {
        match self.turning {
            Some((to, t)) => {
                let t = t + dt / TURNS_S;
                if t >= 1.0 {
                    self.kind = to;
                    self.turning = None;
                    self.roll = self.roll.wrapping_add(1);
                    self.left_s = hold(self.roll);
                } else {
                    self.turning = Some((to, t));
                }
            }
            None => {
                self.left_s -= dt;
                if self.left_s <= 0.0 {
                    let to = self.kind.next(dice(self.roll, 91));
                    self.turning = Some((to, 0.0));
                }
            }
        }
        self.conditions = match self.turning {
            Some((to, t)) => self.kind.conditions().blend(to.conditions(), t),
            None => self.kind.conditions(),
        };
    }
}

fn hold(roll: u32) -> f32 {
    HOLDS_S.0 + dice(roll, 92) * (HOLDS_S.1 - HOLDS_S.0)
}

/// The rain: streaks in a box around the camera, two boxes high, which
/// fall through it.
#[derive(Component)]
pub struct RainCurtain;

/// A layer of clouds, shown from this cover on.
#[derive(Component)]
pub struct CloudLayer(pub f32);

/// The rain's box, metres: across, and high.
const RAIN_BOX: Vec2 = Vec2::new(36.0, 14.0);
const RAIN_STREAKS: u32 = 2600;
/// How fast it falls, m/s.
const RAIN_FALLS: f32 = 9.0;

fn rain_mesh() -> Mesh {
    let mut m = FlatMesh::new();
    let color = rgb(0xb9c3cf);
    for n in 0..RAIN_STREAKS {
        let at = Vec3::new(
            (dice(n, 101) - 0.5) * RAIN_BOX.x,
            dice(n, 102) * RAIN_BOX.y * 2.0,
            (dice(n, 103) - 0.5) * RAIN_BOX.x,
        );
        let long = 0.45 + dice(n, 104) * 0.35;
        let (a, b) = (at, at + Vec3::new(0.04, long, 0.02));
        let w = 0.008;
        m.quad_both(
            a - Vec3::X * w,
            a + Vec3::X * w,
            b + Vec3::X * w,
            b - Vec3::X * w,
            Vec3::Z,
            color,
        );
        m.quad_both(
            a - Vec3::Z * w,
            a + Vec3::Z * w,
            b + Vec3::Z * w,
            b - Vec3::Z * w,
            Vec3::X,
            color,
        );
    }
    m.build_painted()
}

pub struct WeatherPlugin;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Weather>()
            .add_systems(Startup, spawn_rain)
            .add_systems(Update, (change, show).chain());
    }
}

fn spawn_rain(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        RainCurtain,
        Mesh3d(meshes.add(rain_mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
            ..default()
        })),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        NotShadowReceiver,
    ));
}

/// What the settings, or the command line, hold the weather to.
fn held(args: &Args, config: &Config) -> Option<Kind> {
    args.weather
        .and_then(Kind::from_choice)
        .or_else(|| Kind::from_choice(config.ambiance.weather))
}

/// Draws a ride's weather when it starts, moves it on during the ride;
/// fine weather in the menus.
fn change(
    time: Res<Time>,
    args: Res<Args>,
    config: Res<Config>,
    screen: Res<State<Screen>>,
    mut weather: ResMut<Weather>,
    mut riding: Local<bool>,
) {
    let ride = *screen.get() == Screen::Ride;
    if ride && !*riding {
        // A new ride: its own dice.
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(7, |d| d.subsec_nanos() ^ d.as_secs() as u32);
        let kind = held(&args, &config).unwrap_or_else(|| Kind::first(dice(seed, 90)));
        *weather = Weather::of(kind, seed);
    } else if !ride {
        if weather.kind != Kind::Fine || weather.turning.is_some() {
            *weather = Weather::default();
        }
    } else if let Some(kind) = held(&args, &config) {
        if weather.kind != kind || weather.turning.is_some() {
            *weather = Weather::of(kind, weather.roll);
        }
    } else {
        weather.tick(time.delta_secs());
    }
    *riding = ride;
}

/// Shows the clouds the weather has, and the rain around the camera.
fn show(
    time: Res<Time>,
    weather: Res<Weather>,
    camera: Query<&Transform, (With<MainCamera>, Without<RainCurtain>)>,
    mut rain: Query<(&mut Transform, &mut Visibility), With<RainCurtain>>,
    mut layers: Query<(&CloudLayer, &mut Visibility), Without<RainCurtain>>,
    mut fallen: Local<f32>,
) {
    let c = weather.conditions;
    for (layer, mut visibility) in &mut layers {
        let wanted = if c.cover >= layer.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != wanted {
            *visibility = wanted;
        }
    }
    let Ok(camera) = camera.single() else {
        return;
    };
    *fallen = (*fallen + time.delta_secs() * RAIN_FALLS) % RAIN_BOX.y;
    for (mut transform, mut visibility) in &mut rain {
        let wanted = if c.rain > 0.4 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != wanted {
            *visibility = wanted;
        }
        // Two boxes high, the lower one around the camera, falling by one
        // box and again.
        transform.translation = camera.translation - Vec3::Y * (RAIN_BOX.y * 0.75 + *fallen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fine_weather_is_the_game_as_it_was() {
        let fine = Kind::Fine.conditions();
        assert_eq!(
            (fine.sun, fine.grey, fine.cover, fine.rain),
            (1.0, 0.0, 0.0, 0.0)
        );
        assert_eq!(fine.seeing_m, FAR_M);
        assert_eq!(Weather::default().kind, Kind::Fine);
    }

    #[test]
    fn the_weather_holds_then_turns_over_a_minute() {
        let mut weather = Weather::of(Kind::Fine, 3);
        let holds = weather.left_s;
        assert!((HOLDS_S.0..=HOLDS_S.1).contains(&holds));
        weather.tick(holds - 1.0);
        assert!(weather.turning.is_none());
        weather.tick(2.0);
        let (to, _) = weather.turning.unwrap();
        // Fine weather does not turn to rain at once.
        assert_ne!(to, Kind::Rain);
        weather.tick(TURNS_S / 2.0);
        let halfway = weather.conditions;
        assert!(halfway.sun < 1.0 && halfway.sun > to.conditions().sun);
        weather.tick(TURNS_S);
        assert_eq!(weather.kind, to);
        assert!(weather.turning.is_none());
    }

    #[test]
    fn blends_go_from_one_to_the_other() {
        let (fine, fog) = (Kind::Fine.conditions(), Kind::Fog.conditions());
        assert_eq!(fine.blend(fog, 0.0), fine);
        let all = fine.blend(fog, 1.0);
        assert!((all.seeing_m - fog.seeing_m).abs() < 1.0);
        let half = fine.blend(fog, 0.5);
        assert!(half.seeing_m < 20_000.0 && half.seeing_m > fog.seeing_m);
    }

    #[test]
    fn rides_start_fine_more_often_than_not() {
        let fine = (0..1000)
            .filter(|n| Kind::first(dice(*n, 90)) == Kind::Fine)
            .count();
        assert!((350..550).contains(&fine), "{fine}");
        for kind in Kind::ALL {
            for roll in [0.0, 0.5, 0.99] {
                assert_ne!(kind.next(roll), kind);
            }
        }
    }
}
