//! A rider: a low-poly bike and cyclist. Wheels and cranks turn, legs
//! follow the pedals. There can be several; each has its own colours and
//! its own meshes, and moves from its own [`Rig`].
//!
//! Local frame of the bike: forward is -Z, up is +Y, right is +X; the
//! origin is on the ground between the wheels.

use bevy::prelude::*;
use rustine_net::appearance::Appearance;

use crate::geometry::{FlatMesh, rgb};

pub const WHEEL_RADIUS: f32 = 0.34;
const WHEELBASE_HALF: f32 = 0.5;
const BOTTOM_BRACKET: Vec3 = Vec3::new(0.0, 0.29, 0.02);
const CRANK: f32 = 0.17;
const PEDAL_SIDE: f32 = 0.11;
const HIP: Vec3 = Vec3::new(0.0, 0.95, 0.2);
const HIP_SIDE: f32 = 0.1;
const THIGH: f32 = 0.46;
const SHIN: f32 = 0.47;

/// A rider's colours, as the meshes take them.
pub struct Colors {
    pub frame: [f32; 4],
    pub wheel: [f32; 4],
    pub jersey: [f32; 4],
    pub sleeves: [f32; 4],
    pub shorts: [f32; 4],
    pub skin: [f32; 4],
    pub helmet: [f32; 4],
}

impl From<&Appearance> for Colors {
    fn from(look: &Appearance) -> Self {
        Self {
            frame: rgb(look.frame.0),
            wheel: rgb(look.wheels.0),
            jersey: rgb(look.jersey.0),
            sleeves: rgb(look.sleeves.0),
            shorts: rgb(look.shorts.0),
            skin: rgb(look.skin.0),
            helmet: rgb(look.helmet.0),
        }
    }
}

#[derive(Component)]
pub struct RiderRoot;

/// What moves a rider's wheels, cranks and legs; on its root.
#[derive(Component, Default, Clone, Copy)]
pub struct Rig {
    pub crank_angle: f32,
    pub wheel_angle: f32,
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

/// Where the knee goes for a hip, a foot and the direction the knee
/// points to (two-bone inverse kinematics in the plane they define).
pub fn knee(hip: Vec3, foot: Vec3, toward: Vec3) -> Vec3 {
    let to_foot = foot - hip;
    let d = to_foot.length().clamp(0.05, THIGH + SHIN - 1e-3);
    let dir = to_foot.normalize_or(Vec3::NEG_Y);
    let along = (THIGH * THIGH - SHIN * SHIN + d * d) / (2.0 * d);
    let up = (THIGH * THIGH - along * along).max(0.0).sqrt();
    let side = (toward - dir * toward.dot(dir)).normalize_or(Vec3::NEG_Z);
    hip + dir * along + side * up
}

/// Pedal position for a crank angle (0 = right crank pointing forward,
/// increasing as the rider pedals: forward, down, back, up).
pub fn pedal(angle: f32, side: f32) -> Vec3 {
    let a = angle
        + if side > 0.0 {
            0.0
        } else {
            std::f32::consts::PI
        };
    BOTTOM_BRACKET + Vec3::new(side * PEDAL_SIDE, -a.sin() * CRANK, -a.cos() * CRANK)
}

fn frame_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    let rear = Vec3::new(0.0, WHEEL_RADIUS, WHEELBASE_HALF);
    let front = Vec3::new(0.0, WHEEL_RADIUS, -WHEELBASE_HALF);
    let seat_top = Vec3::new(0.0, 0.82, 0.12);
    let head_top = Vec3::new(0.0, 0.84, -0.4);
    let head_bottom = Vec3::new(0.0, 0.68, -0.44);
    let t = 0.045;
    m.beam(BOTTOM_BRACKET, seat_top, t, c.frame);
    m.beam(seat_top, head_top, t, c.frame);
    m.beam(BOTTOM_BRACKET, head_bottom, t * 1.2, c.frame);
    m.beam(head_bottom, head_top, t, c.frame);
    for side in [-0.05, 0.05] {
        let o = Vec3::X * side;
        m.beam(BOTTOM_BRACKET + o, rear + o, t * 0.7, c.frame);
        m.beam(seat_top + o * 0.5, rear + o, t * 0.7, c.frame);
        m.beam(head_bottom + o, front + o, t * 0.7, c.frame);
    }
    // Seat post, saddle, stem and drop bars.
    let saddle = Vec3::new(0.0, 0.96, 0.17);
    m.beam(seat_top, saddle, t * 0.8, rgb(0x6c757d));
    m.cuboid(
        saddle + Vec3::Y * 0.02,
        Vec3::new(0.07, 0.025, 0.13),
        Quat::IDENTITY,
        c.wheel,
    );
    let bars = Vec3::new(0.0, 0.92, -0.5);
    m.beam(head_top, bars, t * 0.8, rgb(0x6c757d));
    m.beam(
        bars + Vec3::X * -0.21,
        bars + Vec3::X * 0.21,
        0.035,
        c.wheel,
    );
    for side in [-0.21, 0.21] {
        let o = Vec3::X * side;
        m.beam(
            bars + o,
            bars + o + Vec3::new(0.0, -0.06, -0.1),
            0.035,
            c.wheel,
        );
        m.beam(
            bars + o + Vec3::new(0.0, -0.06, -0.1),
            bars + o + Vec3::new(0.0, -0.16, 0.02),
            0.035,
            c.wheel,
        );
    }
    m
}

fn wheel_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.ring_x(Vec3::ZERO, WHEEL_RADIUS - 0.02, 0.028, 16, 4, c.wheel);
    m.ring_x(Vec3::ZERO, WHEEL_RADIUS - 0.06, 0.012, 16, 3, rgb(0xadb5bd));
    // A few spokes, so the wheel visibly turns.
    for i in 0..6 {
        let a = i as f32 / 6.0 * std::f32::consts::TAU;
        let rim = Vec3::new(0.0, a.cos(), a.sin()) * (WHEEL_RADIUS - 0.06);
        m.beam(Vec3::ZERO, rim, 0.012, rgb(0xced4da));
    }
    m.cuboid(
        Vec3::ZERO,
        Vec3::new(0.05, 0.03, 0.03),
        Quat::IDENTITY,
        rgb(0x6c757d),
    );
    m
}

fn crank_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.ring_x(Vec3::ZERO, 0.1, 0.012, 12, 3, rgb(0xadb5bd));
    for side in [-1.0f32, 1.0] {
        let p = pedal(0.0, side) - BOTTOM_BRACKET;
        m.beam(Vec3::X * side * 0.06, p, 0.03, rgb(0x495057));
        m.cuboid(
            p + Vec3::X * side * 0.04,
            Vec3::new(0.05, 0.012, 0.04),
            Quat::IDENTITY,
            c.wheel,
        );
    }
    m
}

fn body_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    let shoulders = Vec3::new(0.0, 1.32, -0.28);
    let hip = HIP + Vec3::Y * 0.05;
    // Torso leaning over the bars.
    let axis = shoulders - hip;
    let rot = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
    m.cuboid(
        (hip + shoulders) / 2.0,
        Vec3::new(0.15, axis.length() / 2.0 + 0.03, 0.09),
        rot,
        c.jersey,
    );
    m.cuboid(hip, Vec3::new(0.16, 0.09, 0.12), Quat::IDENTITY, c.shorts);
    // Head and helmet.
    let head = shoulders + Vec3::new(0.0, 0.14, -0.13);
    m.icosahedron(head, Vec3::splat(0.12), c.skin, c.skin);
    m.icosahedron(
        head + Vec3::new(0.0, 0.05, 0.02),
        Vec3::new(0.135, 0.095, 0.16),
        c.helmet,
        c.helmet,
    );
    // Arms down to the hoods.
    let hands = Vec3::new(0.0, 0.93, -0.58);
    for side in [-1.0f32, 1.0] {
        let s = Vec3::new(side * 0.17, 0.0, 0.0);
        let h = Vec3::new(side * 0.2, 0.0, 0.0);
        let elbow = (shoulders + s + hands + h) / 2.0 + Vec3::new(side * 0.04, 0.02, 0.06);
        m.beam(shoulders + s, elbow, 0.08, c.sleeves);
        m.beam(elbow, hands + h, 0.065, c.skin);
    }
    m
}

fn thigh_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.beam(Vec3::ZERO, Vec3::Y, 1.0, c.shorts);
    m
}

fn shin_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.beam(Vec3::ZERO, Vec3::Y, 1.0, c.skin);
    m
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
fn segment(from: Vec3, to: Vec3, thickness: f32) -> Transform {
    let axis = to - from;
    Transform {
        translation: from,
        rotation: Quat::from_rotation_arc(Vec3::Y, axis.normalize_or(Vec3::Y)),
        scale: Vec3::new(thickness, axis.length(), thickness),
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
            let hip = HIP + Vec3::X * leg.side * HIP_SIDE;
            let foot = pedal(rig.crank_angle, leg.side) + Vec3::new(leg.side * 0.02, 0.03, 0.0);
            let knee = knee(hip, foot, Vec3::new(0.0, 0.35, -1.0));
            *t = if leg.upper {
                segment(hip, knee, 0.13)
            } else {
                segment(knee, foot, 0.1)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knee_keeps_leg_lengths_and_points_forward() {
        for i in 0..36 {
            let a = i as f32 / 36.0 * std::f32::consts::TAU;
            for side in [-1.0, 1.0] {
                let hip = HIP + Vec3::X * side * HIP_SIDE;
                let foot = pedal(a, side);
                let k = knee(hip, foot, Vec3::new(0.0, 0.35, -1.0));
                assert!((k.distance(hip) - THIGH).abs() < 1e-3, "thigh at {a}");
                assert!((k.distance(foot) - SHIN).abs() < 2e-3, "shin at {a}");
                assert!(k.z < hip.z, "knee behind the hip at {a}");
            }
        }
    }

    #[test]
    fn pedals_go_forward_then_down() {
        // Seen from the right, the right pedal goes from the front to the
        // bottom, then to the back: clockwise, the way a bike moves forward.
        let front = pedal(0.0, 1.0);
        let bottom = pedal(std::f32::consts::FRAC_PI_2, 1.0);
        let back = pedal(std::f32::consts::PI, 1.0);
        assert!(front.z < BOTTOM_BRACKET.z && (front.y - BOTTOM_BRACKET.y).abs() < 1e-5);
        assert!(bottom.y < BOTTOM_BRACKET.y - 0.1);
        assert!(back.z > BOTTOM_BRACKET.z);
        // The crank mesh, turned the same way, puts its pedal at the same spot.
        let mesh_pedal = Quat::from_rotation_x(-0.7) * (pedal(0.0, 1.0) - BOTTOM_BRACKET);
        assert!((BOTTOM_BRACKET + mesh_pedal).distance(pedal(0.7, 1.0)) < 1e-4);
    }

    #[test]
    fn pedals_are_opposite() {
        let (l, r) = (pedal(0.3, -1.0), pedal(0.3, 1.0));
        let mid = (l + r) / 2.0;
        assert!((mid.y - BOTTOM_BRACKET.y).abs() < 1e-5 && (mid.z - BOTTOM_BRACKET.z).abs() < 1e-5);
    }
}
