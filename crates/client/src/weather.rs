//! The weather (`rustine_game::weather`): drawn when a ride starts, turning
//! during it; the clouds it has shown, and the rain around the camera.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;

pub use rustine_game::weather::*;

use crate::config::Config;
use crate::geometry::BevyMesh;
use crate::life::dice;
use crate::scene::MainCamera;
use crate::{Args, Screen};

/// The weather now, as a resource.
#[derive(Resource, Debug, Clone, Copy, Default, Deref, DerefMut)]
pub struct Weather(pub rustine_game::weather::Weather);

/// The rain: streaks in a box around the camera, two boxes high, which
/// fall through it.
#[derive(Component)]
pub struct RainCurtain;

/// A layer of clouds, shown from this cover on.
#[derive(Component)]
pub struct CloudLayer(pub f32);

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
        Mesh3d(meshes.add(rain().build_painted())),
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
        *weather = Weather(rustine_game::weather::Weather::of(kind, seed));
    } else if !ride {
        if weather.kind != Kind::Fine || weather.turning.is_some() {
            *weather = Weather::default();
        }
    } else if let Some(kind) = held(&args, &config) {
        if weather.kind != kind || weather.turning.is_some() {
            *weather = Weather(rustine_game::weather::Weather::of(kind, weather.roll));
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
