//! A rider: a low-poly bike and cyclist. Wheels and cranks turn, legs
//! follow the pedals. There can be several; each has its own colours and
//! its own meshes, and moves from its own [`Rig`].
//!
//! Local frame of the bike: forward is -Z, up is +Y, right is +X; the
//! origin is on the ground between the wheels.

use bevy::prelude::*;

pub use rustine_game::rider::*;

use crate::geometry::BevyMesh;

#[derive(Component)]
pub struct RiderRoot;

/// What moves a rider's wheels, cranks and legs; on its root.
#[derive(Component, Default, Clone, Copy)]
pub struct Rig {
    pub crank_angle: f32,
    pub wheel_angle: f32,
    /// From 0, riding, to 1, stopped with the right foot on the ground.
    pub stand: f32,
    /// The brakes are on: the brake lamp shows (`night.rs`).
    pub braking: bool,
}

/// A rider's own meshes, on its root: recolouring rebuilds them in place.
#[derive(Component)]
pub struct RiderMeshes {
    frame: Handle<Mesh>,
    body: Handle<Mesh>,
    wheel: Handle<Mesh>,
    crank: Handle<Mesh>,
    thigh: Handle<Mesh>,
    shin: Handle<Mesh>,
}

#[derive(Component)]
pub struct Wheel;

#[derive(Component)]
pub struct Crank;

/// One segment of a leg; `side` is -1 (left) or 1 (right).
#[derive(Component)]
pub struct Leg {
    pub side: f32,
    pub upper: bool,
}

/// Spawns a rider in these colours and returns its root entity.
pub fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &Handle<StandardMaterial>,
    c: &Colors,
) -> Entity {
    let own = RiderMeshes {
        frame: meshes.add(frame_mesh(c).build()),
        body: meshes.add(body_mesh(c).build()),
        wheel: meshes.add(wheel_mesh(c).build()),
        crank: meshes.add(crank_mesh(c).build()),
        thigh: meshes.add(thigh_mesh(c).build()),
        shin: meshes.add(shin_mesh(c).build()),
    };
    let mat = MeshMaterial3d(material.clone());
    let (frame, body, wheel) = (own.frame.clone(), own.body.clone(), own.wheel.clone());
    let (crank, thigh, shin) = (own.crank.clone(), own.thigh.clone(), own.shin.clone());

    commands
        .spawn((
            RiderRoot,
            Rig::default(),
            own,
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|p| {
            p.spawn((Mesh3d(frame), mat.clone()));
            p.spawn((Mesh3d(body), mat.clone()));
            for z in [WHEELBASE_HALF, -WHEELBASE_HALF] {
                p.spawn((
                    Wheel,
                    Mesh3d(wheel.clone()),
                    mat.clone(),
                    Transform::from_xyz(0.0, WHEEL_RADIUS, z),
                ));
            }
            p.spawn((
                Crank,
                Mesh3d(crank),
                mat.clone(),
                Transform::from_translation(BOTTOM_BRACKET),
            ));
            for side in [-1.0, 1.0] {
                p.spawn((
                    Leg { side, upper: true },
                    Mesh3d(thigh.clone()),
                    mat.clone(),
                    Transform::default(),
                ));
                p.spawn((
                    Leg { side, upper: false },
                    Mesh3d(shin.clone()),
                    mat.clone(),
                    Transform::default(),
                ));
            }
        })
        .id()
}

/// Gives a rider other colours: its meshes are rebuilt where they are.
pub fn recolor(meshes: &mut Assets<Mesh>, own: &RiderMeshes, c: &Colors) {
    let parts = [
        (&own.frame, frame_mesh(c)),
        (&own.body, body_mesh(c)),
        (&own.wheel, wheel_mesh(c)),
        (&own.crank, crank_mesh(c)),
        (&own.thigh, thigh_mesh(c)),
        (&own.shin, shin_mesh(c)),
    ];
    for (handle, mesh) in parts {
        if let Some(mut target) = meshes.get_mut(handle) {
            *target = mesh.build();
        }
    }
}

/// Places a unit beam (0..1 along Y) between two points.
fn segment_transform((translation, rotation, scale): (Vec3, Quat, Vec3)) -> Transform {
    Transform {
        translation,
        rotation,
        scale,
    }
}

/// Turns the wheels and cranks and bends the legs of every rider, each
/// from its own rig.
pub fn animate(
    rigs: Query<&Rig>,
    mut parts: Query<(
        &ChildOf,
        &mut Transform,
        Option<&Wheel>,
        Option<&Crank>,
        Option<&Leg>,
    )>,
) {
    for (child_of, mut t, wheel, crank, leg) in &mut parts {
        let Ok(rig) = rigs.get(child_of.parent()) else {
            continue;
        };
        if wheel.is_some() {
            t.rotation = Quat::from_rotation_x(rig.wheel_angle);
        } else if crank.is_some() {
            // The crank mesh is built at angle 0; turning it about +X by a
            // negative angle brings the forward pedal down, like `pedal`.
            t.rotation = Quat::from_rotation_x(-rig.crank_angle);
        } else if let Some(leg) = leg {
            *t = segment_transform(rustine_game::rider::leg(
                leg.side,
                leg.upper,
                rig.crank_angle,
                rig.stand,
            ));
        }
    }
}
