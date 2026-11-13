//! A rider: a low-poly bike and cyclist. Wheels and cranks turn, legs
//! follow the pedals. There can be several; each has its own colours and
//! its own meshes, and moves from its own [`Rig`].
//!
//! Local frame of the bike: forward is -Z, up is +Y, right is +X; the
//! origin is on the ground between the wheels.
//!
//! Here are its shapes and how its parts move; what draws the game places
//! the parts (`rustine-client`'s `rider.rs`, Godot's rider).

use glam::{Quat, Vec3};
use rustine_net::appearance::Appearance;

use crate::geometry::{FlatMesh, rgb};

pub const WHEEL_RADIUS: f32 = 0.34;
pub const WHEELBASE_HALF: f32 = 0.5;
pub const BOTTOM_BRACKET: Vec3 = Vec3::new(0.0, 0.29, 0.02);
pub const CRANK: f32 = 0.17;
pub const PEDAL_SIDE: f32 = 0.11;
pub const HIP: Vec3 = Vec3::new(0.0, 0.95, 0.2);
pub const HIP_SIDE: f32 = 0.1;
pub const THIGH: f32 = 0.46;
pub const SHIN: f32 = 0.47;
/// Slower than this, a rider has a foot on the ground, m/s.
pub const STANDS_BELOW_MPS: f32 = 0.5;
/// How much a bike held by a foot on the ground leans towards it.
pub const STAND_LEAN: f32 = 8.0 * std::f32::consts::PI / 180.0;
/// Where that foot stands, the right one, beside a bike standing upright.
pub const STAND_FOOT: Vec3 = Vec3::new(0.34, 0.04, 0.05);
/// How fast a foot goes down or back on its pedal, 1/s.
pub const STAND_RATE: f32 = 3.5;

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

/// Carries `stand` towards a foot on the ground when `stopped`, back on
/// its pedal otherwise.
pub fn ease_stand(stand: f32, stopped: bool, dt: f32) -> f32 {
    let wanted = if stopped { 1.0 } else { 0.0 };
    let step = STAND_RATE * dt;
    (stand + (wanted - stand).clamp(-step, step)).clamp(0.0, 1.0)
}

pub fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// How a rider is turned, with the lean of a bike held by a foot on the
/// ground: `stand` as in [`Rig`]. The bike turns about the line its
/// wheels touch the ground on.
pub fn leaning(rotation: Quat, stand: f32) -> Quat {
    rotation * Quat::from_rotation_z(-STAND_LEAN * smooth(stand))
}

/// Where the right foot is: on its pedal, on the ground, or on its way.
pub fn right_foot(on_pedal: Vec3, stand: f32) -> Vec3 {
    let s = smooth(stand);
    // The ground, as a bike that leans sees it.
    let ground = Quat::from_rotation_z(STAND_LEAN * s) * STAND_FOOT;
    on_pedal.lerp(ground, s)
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

pub fn frame_mesh(c: &Colors) -> FlatMesh {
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

pub fn wheel_mesh(c: &Colors) -> FlatMesh {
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

pub fn crank_mesh(c: &Colors) -> FlatMesh {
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

pub fn body_mesh(c: &Colors) -> FlatMesh {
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

pub fn thigh_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.beam(Vec3::ZERO, Vec3::Y, 1.0, c.shorts);
    m
}

pub fn shin_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.beam(Vec3::ZERO, Vec3::Y, 1.0, c.skin);
    m
}

/// A unit beam (0..1 along Y) placed between two points: where it starts,
/// how it is turned, how it is stretched.
pub fn segment(from: Vec3, to: Vec3, thickness: f32) -> (Vec3, Quat, Vec3) {
    let axis = to - from;
    (
        from,
        Quat::from_rotation_arc(Vec3::Y, axis.normalize_or(Vec3::Y)),
        Vec3::new(thickness, axis.length(), thickness),
    )
}

/// Where a leg's thigh (`upper`) or shin is, for the crank at `crank_angle`
/// and a rider `stand`ing so much (`ease_stand`): its segment.
pub fn leg(side: f32, upper: bool, crank_angle: f32, stand: f32) -> (Vec3, Quat, Vec3) {
    let hip = HIP + Vec3::X * side * HIP_SIDE;
    let on_pedal = pedal(crank_angle, side) + Vec3::new(side * 0.02, 0.03, 0.0);
    let foot = if side > 0.0 {
        right_foot(on_pedal, stand)
    } else {
        on_pedal
    };
    let knee = knee(hip, foot, Vec3::new(0.0, 0.35, -1.0));
    if upper {
        segment(hip, knee, 0.13)
    } else {
        segment(knee, foot, 0.1)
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
    fn a_stopped_rider_has_a_foot_on_the_ground() {
        let hip = HIP + Vec3::X * HIP_SIDE;
        for crank in [0.0, 1.0, 2.5, 4.0] {
            let on_pedal = pedal(crank, 1.0);
            // Riding, the foot is on its pedal.
            assert_eq!(right_foot(on_pedal, 0.0), on_pedal);
            // Stopped, the leg reaches the ground beside the bike, which
            // leans towards it.
            let foot = right_foot(on_pedal, 1.0);
            assert!(hip.distance(foot) < THIGH + SHIN, "{}", hip.distance(foot));
            let standing = leaning(Quat::IDENTITY, 1.0) * foot;
            assert!(standing.distance(STAND_FOOT) < 1e-5, "{standing}");
        }
        let top = leaning(Quat::IDENTITY, 1.0) * Vec3::Y;
        assert!(top.x > 0.1 && top.y > 0.98, "{top}");
        assert_eq!(leaning(Quat::IDENTITY, 0.0) * Vec3::Y, Vec3::Y);
    }

    #[test]
    fn a_foot_goes_down_and_up_in_a_moment() {
        let mut stand = 0.0;
        for _ in 0..30 {
            stand = ease_stand(stand, true, 1.0 / 60.0);
        }
        assert_eq!(stand, 1.0);
        stand = ease_stand(stand, false, 0.1);
        assert!((stand - 0.65).abs() < 1e-5, "{stand}");
        for _ in 0..30 {
            stand = ease_stand(stand, false, 1.0 / 60.0);
        }
        assert_eq!(stand, 0.0);
    }

    #[test]
    fn pedals_are_opposite() {
        let (l, r) = (pedal(0.3, -1.0), pedal(0.3, 1.0));
        let mid = (l + r) / 2.0;
        assert!((mid.y - BOTTOM_BRACKET.y).abs() < 1e-5 && (mid.z - BOTTOM_BRACKET.z).abs() < 1e-5);
    }
}
