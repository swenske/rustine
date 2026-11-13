//! Riding together (`rustine_game::presence`): the others' bodies, drawn
//! where it puts them, and their names above them.

use std::collections::HashMap;
use std::f32::consts::TAU;

use bevy::prelude::*;
use bevy_egui::egui::{self, Align2, Color32, FontId};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use rustine_game::presence::{Change, HEAD_M, NAME_ABOVE_M, NAMES_WITHIN_M, short};

pub use rustine_game::presence::Link;

use crate::config::Config;
use crate::ride::{self, RideOrigin, RideSession};
use crate::rider::{self, Colors, Rig};
use crate::scene::{MainCamera, RiderMaterial};
use crate::{Args, Screen};

/// The others on the track, and their bodies.
#[derive(Resource, Default, Deref, DerefMut)]
pub struct Presence {
    #[deref]
    state: rustine_game::presence::Presence,
    bodies: HashMap<u64, Entity>,
}

/// The body of a rider that is someone else's.
#[derive(Component)]
struct RemoteRider;

pub struct PresencePlugin;

impl Plugin for PresencePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Presence>()
            .add_systems(OnEnter(Screen::Ride), join.after(crate::route::enter))
            .add_systems(OnExit(Screen::Ride), leave)
            .add_systems(
                Update,
                (hear, tell, place)
                    .chain()
                    .after(ride::advance)
                    .before(rider::animate),
            )
            .add_systems(EguiPrimaryContextPass, names);
    }
}

/// Together only from the menu of a logged-in player: a try without an
/// account and the demo ride alone.
fn join(
    args: Res<Args>,
    origin: Res<RideOrigin>,
    config: Res<Config>,
    course: Res<crate::route::Course>,
    mut presence: ResMut<Presence>,
) {
    // A route is ridden alone for now: the track the server knows is the
    // velodrome's.
    if args.demo || origin.0 != Screen::Menu || course.route.is_some() {
        return;
    }
    if let (Some(server), Some(token)) = (config.server.as_deref(), config.token.clone()) {
        presence.connect(server, token);
    }
}

fn leave(mut commands: Commands, mut presence: ResMut<Presence>) {
    presence.leave();
    for (_, body) in presence.bodies.drain() {
        commands.entity(body).despawn();
    }
}

/// Takes what the server said: who is there, who came, who left, where
/// they are.
fn hear(
    mut commands: Commands,
    real: Res<Time<Real>>,
    mut presence: ResMut<Presence>,
    mut session: ResMut<RideSession>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Res<RiderMaterial>,
) {
    let presence = &mut *presence;
    for change in presence.state.hear(real.elapsed_secs_f64(), &mut session.0) {
        match change {
            Change::Gone(id) => {
                if let Some(body) = presence.bodies.remove(&id) {
                    commands.entity(body).despawn();
                }
            }
            Change::Came(id, appearance) => {
                let colors = Colors::from(&appearance);
                let body = rider::spawn(&mut commands, &mut meshes, &material.0, &colors);
                // Out of sight until it says where it is.
                commands
                    .entity(body)
                    .insert((RemoteRider, Visibility::Hidden));
                if let Some(before) = presence.bodies.insert(id, body) {
                    commands.entity(before).despawn();
                }
            }
        }
    }
}

/// Tells the server where this game's rider is, a few times a second.
fn tell(time: Res<Time<Real>>, session: Res<RideSession>, mut presence: ResMut<Presence>) {
    presence.tell(time.delta_secs(), &session);
}

/// Moves the others: where they said they were, carried to now.
fn place(
    time: Res<Time>,
    real: Res<Time<Real>>,
    mut presence: ResMut<Presence>,
    mut bodies: Query<(&mut Transform, &mut Rig, &mut Visibility), With<RemoteRider>>,
) {
    if presence.riders().is_empty() {
        return;
    }
    let dt = time.delta_secs().min(0.1);
    let presence = &mut *presence;
    for placed in presence.state.place(real.elapsed_secs_f64(), dt) {
        let Some(body) = presence.bodies.get(&placed.id) else {
            continue;
        };
        let Ok((mut transform, mut rig, mut visibility)) = bodies.get_mut(*body) else {
            continue;
        };
        let (speed, cadence) = (placed.speed_mps, placed.cadence_rpm);
        // Stopped, they too have a foot on the ground.
        rig.stand = rider::ease_stand(rig.stand, speed < rider::STANDS_BELOW_MPS, dt);
        transform.translation = placed.position;
        transform.rotation = rider::leaning(placed.rotation, rig.stand);
        rig.crank_angle = (rig.crank_angle + cadence / 60.0 * TAU * dt) % TAU;
        rig.wheel_angle = (rig.wheel_angle - speed / rider::WHEEL_RADIUS * dt) % TAU;
        if *visibility == Visibility::Hidden {
            *visibility = Visibility::Inherited;
        }
    }
}

/// Each rider's name, above it.
fn names(
    mut contexts: EguiContexts,
    screen: Res<State<Screen>>,
    presence: Res<Presence>,
    camera: Query<(&Camera, &Transform), With<MainCamera>>,
    bodies: Query<&Transform, With<RemoteRider>>,
) -> Result {
    if *screen.get() != Screen::Ride || presence.riders().is_empty() {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    let Ok((camera, eye)) = camera.single() else {
        return Ok(());
    };
    let view = GlobalTransform::from(*eye);
    let painter = ctx.layer_painter(egui::LayerId::background());
    for (id, remote) in presence.riders() {
        if remote.said.is_none() {
            continue;
        }
        let Some(Ok(body)) = presence.bodies.get(id).map(|body| bodies.get(*body)) else {
            continue;
        };
        // Straight above the head, however the track leans the rider.
        let head = body.translation + body.up() * HEAD_M.0 + body.forward() * HEAD_M.1;
        let above = head + Vec3::Y * NAME_ABOVE_M;
        if eye.translation.distance(above) > NAMES_WITHIN_M {
            continue;
        }
        // Behind the camera: no name.
        let Ok(at) = camera.world_to_viewport(&view, above) else {
            continue;
        };
        let galley = painter.layout_no_wrap(
            short(&remote.who.display_name),
            FontId::proportional(14.0),
            Color32::WHITE,
        );
        let margin = egui::vec2(8.0, 3.0);
        let rect = Align2::CENTER_BOTTOM
            .anchor_size(egui::pos2(at.x, at.y), galley.size())
            .expand2(margin);
        painter.rect_filled(
            rect,
            9,
            Color32::from_rgba_unmultiplied(0x2b, 0x2d, 0x42, 190),
        );
        painter.galley(rect.min + margin, galley, Color32::WHITE);
    }
    Ok(())
}
