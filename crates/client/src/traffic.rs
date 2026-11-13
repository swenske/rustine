//! Cars (`rustine_game::traffic`): spawned when a ride on a route starts,
//! and put each frame where the network's rules say.

use bevy::prelude::*;
use rustine_world::ROAD_HALF_WIDTH;

pub use rustine_game::traffic::{Car, Network, Rider, cars};

use crate::Screen;
use crate::life::{Models, Roadside, RouteLife, spawn_car};
use crate::ride::RideSession;
use crate::route::Course;
use crate::scene::RiderMaterial;

/// The other roads of the route being ridden.
#[derive(Resource, Deref)]
pub struct Traffic(Network);

/// A car, as the network moves it.
#[derive(Component, Deref, DerefMut)]
struct Driving(Car);

fn enter(
    mut commands: Commands,
    course: Res<Course>,
    models: Res<Models>,
    material: Res<RiderMaterial>,
) {
    let Some(route) = course.route.clone() else {
        return;
    };
    let roadside = Roadside::of(&route);
    let network = Network::of(route, &roadside);
    for car in cars(&network) {
        let seed = car.seed;
        spawn_car(
            &mut commands,
            &models,
            &material.0,
            (RouteLife, Driving(car)),
            seed,
        );
    }
    commands.insert_resource(Traffic(network));
}

fn leave(mut commands: Commands) {
    commands.remove_resource::<Traffic>();
}

fn drive(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    session: Res<RideSession>,
    traffic: Option<Res<Traffic>>,
    mut cars: Query<(&mut Driving, &mut Transform)>,
) {
    let Some(traffic) = traffic else {
        return;
    };
    let dt = time.delta_secs().min(0.1);
    let rider = (*screen.get() == Screen::Ride).then(|| Rider {
        d: session.road_m() as f32,
        across: session.lateral_m - ROAD_HALF_WIDTH,
        speed: session.motion.speed_mps,
    });
    let mut all: Vec<&mut Car> = cars
        .iter_mut()
        .map(|(driving, _)| &mut driving.into_inner().0)
        .collect();
    traffic.step(&mut all, rider, dt);
    for (driving, mut transform) in &mut cars {
        let Some(shown) = driving.shown else {
            continue;
        };
        transform.translation = shown;
        let facing = Transform::default()
            .looking_to(driving.forward, Vec3::Y)
            .rotation;
        transform.rotation = transform.rotation.slerp(facing, 1.0 - (-3.5 * dt).exp());
    }
}

pub struct TrafficPlugin;

impl Plugin for TrafficPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Ride), enter.after(crate::route::enter))
            .add_systems(OnExit(Screen::Ride), leave)
            .add_systems(Update, drive.after(crate::ride::advance));
    }
}
