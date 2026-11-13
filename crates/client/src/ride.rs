//! The ride (`rustine_game::ride`): the session, stepped every frame from
//! the keys and the devices, and the rider put where it says.

use bevy::prelude::*;

#[cfg(test)]
use rustine_game::ride::looking_to;
pub use rustine_game::ride::{Input, PowerSource, on_track, start_line};

use crate::config::Config;
use crate::devices::Devices;
use crate::rider::Rig;
use crate::route::Course;
use crate::{Args, Screen};

/// The ride, as a resource.
#[derive(Resource, Default, Deref, DerefMut)]
pub struct RideSession(pub rustine_game::ride::RideSession);

/// Where the rider is, for the camera, as a resource.
#[derive(Resource, Default, Clone, Copy, Deref, DerefMut)]
pub struct RiderPose(pub rustine_game::ride::RiderPose);

/// The screen a ride was started from, and goes back to.
#[derive(Resource, Clone, Copy)]
pub struct RideOrigin(pub Screen);

impl Default for RideOrigin {
    fn default() -> Self {
        Self(Screen::Menu)
    }
}

/// The player's own rider, among those on the track.
#[derive(Component)]
pub struct LocalRider;

pub struct RidePlugin;

impl Plugin for RidePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RideSession>()
            .init_resource::<RiderPose>()
            .init_resource::<RideOrigin>()
            .add_systems(OnEnter(Screen::Ride), start_ride.after(crate::route::enter))
            .add_systems(
                Update,
                (advance, place_rider, crate::rider::animate).chain(),
            )
            .add_systems(Update, leave_ride.run_if(in_state(Screen::Ride)));
    }
}

pub fn start_ride(
    mut session: ResMut<RideSession>,
    config: Res<Config>,
    course: Res<Course>,
    args: Res<Args>,
) {
    session.0 = rustine_game::ride::RideSession::start(
        session.rider,
        config.weight_kg,
        course.route.as_deref(),
        args.at,
    );
}

pub fn advance(
    time: Res<Time>,
    real: Res<Time<Real>>,
    screen: Res<State<Screen>>,
    args: Res<Args>,
    devices: Res<Devices>,
    keys: Res<ButtonInput<KeyCode>>,
    course: Res<Course>,
    mut session: ResMut<RideSession>,
) {
    let dt = time.delta_secs().min(0.1);
    let now = real.elapsed_secs_f64();
    // Paddles: pushed in, they brake (so does Space); pulled out, they
    // move the rider's line: left paddle (or the Left key) down towards
    // the inside, right paddle (or Right) up the banking, faster the
    // further they are pulled.
    let paddles = devices.paddles();
    let mut brake = paddles.push;
    if keys.pressed(KeyCode::Space) {
        brake = 1.0;
    }
    let mut steer = paddles.right_pull - paddles.left_pull;
    if keys.pressed(KeyCode::ArrowRight) {
        steer += 1.0;
    }
    if keys.pressed(KeyCode::ArrowLeft) {
        steer -= 1.0;
    }
    let trainer = devices
        .power_w(now)
        .filter(|_| !args.simulate_power)
        .map(|p| (p, devices.cadence_rpm(now).unwrap_or(0.0)));
    let input = Input {
        trainer,
        heart_rate: devices.heart_rate(now),
        simulate: args.demo || args.simulate_power,
        demo_power: args.demo_power,
        // Up and Down set the power: the keyboard's, or the simulated one's.
        up_down: 10.0
            * (f32::from(u8::from(keys.just_pressed(KeyCode::ArrowUp)))
                - f32::from(u8::from(keys.just_pressed(KeyCode::ArrowDown)))),
        brake,
        steer,
    };
    let riding = *screen.get() == Screen::Ride;
    session.step(&input, course.route.as_deref(), riding, dt);
}

pub(crate) fn place_rider(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    session: Res<RideSession>,
    course: Res<Course>,
    mut pose: ResMut<RiderPose>,
    mut rider: Query<(&mut Transform, &mut Rig), With<LocalRider>>,
) {
    let riding = *screen.get() == Screen::Ride;
    let (position, rotation, placed) =
        session.pose(course.route.as_deref(), riding, time.elapsed_secs());
    if let Ok((mut t, mut rig)) = rider.single_mut() {
        t.translation = position;
        t.rotation = rotation;
        rig.crank_angle = session.crank_angle;
        rig.wheel_angle = session.wheel_angle;
        rig.stand = session.stand;
        rig.braking = session.brake > 0.05;
    }
    pose.0 = placed;
}

fn leave_ride(
    keys: Res<ButtonInput<KeyCode>>,
    args: Res<Args>,
    origin: Res<RideOrigin>,
    mut next: ResMut<NextState<Screen>>,
    mut exit: MessageWriter<AppExit>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        // A demo that went straight to the ride has nowhere to go back to.
        if args.demo && origin.0 != Screen::Routes {
            exit.write(AppExit::Success);
        } else {
            next.set(origin.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looking_to_is_as_bevy_has_it() {
        for (direction, up) in [
            (Vec3::new(0.3, 0.1, -1.0), Vec3::Y),
            (Vec3::new(-1.0, 0.0, 0.2), Vec3::Y),
            (Vec3::new(0.0, 0.2, 1.0), Vec3::new(0.1, 1.0, 0.0)),
        ] {
            let ours = looking_to(direction, up);
            let bevy = Transform::IDENTITY.looking_to(direction, up).rotation;
            assert!(ours.abs_diff_eq(bevy, 1e-6), "{direction}: {ours} {bevy}");
        }
    }
}
