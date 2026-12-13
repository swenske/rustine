//! A rider: a low-poly bike and cyclist. Wheels and cranks turn, legs
//! follow the pedals. There can be several; each has its own colours and
//! its own meshes, and moves from its own rig (`crates/godot`'s `Rig`).
//!
//! Local frame of the bike: forward is -Z, up is +Y, right is +X; the
//! origin is on the ground between the wheels.
//!
//! Here are its shapes and how its parts move, in each [`Stance`] (a ride
//! has the rider on the saddle; the photo mode chooses): [`posed`] says
//! where every part goes, and what draws the game places them.

use glam::{Mat3, Quat, Vec2, Vec3};
use rustine_net::appearance::{Appearance, Brakes, Pattern};

use crate::geometry::{FlatMesh, rgb};

pub const WHEEL_RADIUS: f32 = 0.34;
pub const WHEELBASE_HALF: f32 = 0.5;
pub const BOTTOM_BRACKET: Vec3 = Vec3::new(0.0, 0.29, 0.02);
pub const CRANK: f32 = 0.17;
pub const PEDAL_SIDE: f32 = 0.11;
/// How far right of the frame the drive goes: chainring, chain and cog.
const DRIVE_X: f32 = 0.065;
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
/// On the saddle: the middle of the hips (the shorts) and of the
/// shoulders, the hands on the hoods (the right one; the left mirrors it),
/// and how far each shoulder is from the middle.
const PELVIS: Vec3 = Vec3::new(0.0, 1.0, 0.2);
const SHOULDERS: Vec3 = Vec3::new(0.0, 1.32, -0.28);
const HOOD: Vec3 = Vec3::new(0.2, 0.93, -0.58);
const SHOULDER_SIDE: f32 = 0.17;
/// Where the head is from the shoulders, on the saddle.
const NECK: Vec3 = Vec3::new(0.0, 0.14, -0.13);
/// The arms, off the bike: upper arm and forearm. (On the saddle, they are
/// as long as from the shoulders to the hoods, bent as they always were.)
const UPPER_ARM: f32 = 0.29;
const FOREARM: f32 = 0.31;
/// How high an ankle is over the ground a foot stands on, and the middle
/// of the hips of a rider standing there, the knees a little bent.
const ANKLE_UP: f32 = 0.07;
const STANDING_PELVIS: f32 = 1.03;
/// How far the bike rocks under a rider out of the saddle, either way;
/// how far the hips go over the leg that pushes, and how much they sink
/// as a pedal goes down, metres.
const DANCE_LEAN: f32 = 7.0 * std::f32::consts::PI / 180.0;
const DANCE_OVER: f32 = 0.025;
const DANCE_SINK: f32 = 0.04;
/// How far a rider standing beside the bike leans over it.
const BESIDE_LEAN: f32 = 26.0 * std::f32::consts::PI / 180.0;

/// How a rider holds itself, and its bike. A ride has it on the saddle
/// (with a foot on the ground when stopped, `ease_stand`); the photo mode
/// chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stance {
    /// On the saddle.
    #[default]
    Seated,
    /// Out of the saddle, the bike rocking under them with the pedals.
    Dancing,
    /// Standing beside the bike, on its left, facing it: a hand on the
    /// bars, the other on the saddle.
    Beside,
    /// Standing, the bike held up over their head, across them.
    Overhead,
}

/// A unit piece's place: where it starts (a limb's, which goes 0..1 up
/// its Y) or its middle (the torso's cube), how it is turned, how it is
/// stretched.
pub type Placed = (Vec3, Quat, Vec3);

/// Where everything of a rider goes, in the frame of its body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Posed {
    /// The bike (its frame, wheels, crank and lamps): moved and turned so.
    pub bike: (Vec3, Quat),
    /// The crank's angle the bike has.
    pub crank_angle: f32,
    /// The torso, a unit cube from the hips to the shoulders.
    pub torso: Placed,
    /// The hips and the head: where, and turned so.
    pub hips: (Vec3, Quat),
    pub head: (Vec3, Quat),
    /// The left thigh, the left shin, the right thigh, the right shin.
    pub legs: [Placed; 4],
    /// The left upper arm, forearm, the right upper arm, forearm.
    pub arms: [Placed; 4],
    /// The bottle: its middle, turned so (its cap up its +Y); in its
    /// cage on the down tube, or in the hand while the rider drinks.
    pub bottle: (Vec3, Quat),
    /// The left hand and the right, at the end of their forearms, turned
    /// as they are (their +Y on along the forearm).
    pub hands: [(Vec3, Quat); 2],
    /// The left foot and the right, on their pedals or on the ground,
    /// pointing where the rider faces (-Z).
    pub feet: [(Vec3, Quat); 2],
}

/// The joints of a stance, in the frame of the body.
struct Joints {
    /// The bike's place and its crank.
    bike: (Vec3, Quat),
    crank_angle: f32,
    /// The middle of the hips and of the shoulders, and where the rider
    /// faces: the turn that takes -Z there.
    pelvis: Vec3,
    shoulders: Vec3,
    turn: Quat,
    head: (Vec3, Quat),
    /// Left, then right.
    feet: [Vec3; 2],
    hands: [Vec3; 2],
    /// The elbows: where they are, or which way the right one bends in
    /// the rider's own frame (the left mirrors it), arms of `UPPER_ARM`
    /// and `FOREARM`.
    elbows: Elbows,
}

enum Elbows {
    At([Vec3; 2]),
    Bend(Vec3),
}

/// Where a rider's parts go in `stance`, the crank at `crank_angle` and,
/// on the saddle, a foot `stand`ing so much on the ground (`ease_stand`;
/// the lean that goes with it is the body's, `leaning`), and `drink` of
/// the way through a drink from the bottle (0 none; on the saddle only).
pub fn posed(stance: Stance, crank_angle: f32, stand: f32, drink: f32) -> Posed {
    let mut j = joints(stance, crank_angle, stand);
    let right = j.turn * Vec3::X;
    let knee_toward = j.turn * Vec3::new(0.0, 0.35, -1.0);
    // The bottle in its cage on the down tube, as the bike stands.
    let (cage, cage_axis) = cage();
    let caged = (
        j.bike.0 + j.bike.1 * cage,
        j.bike.1 * Quat::from_rotation_arc(Vec3::Y, cage_axis),
    );
    let mut bottle = caged;
    // Drinking: the rider bends down to the bottle, the right hand takes
    // it and brings it up to the mouth, the head tipped up.
    let sip = (stance == Stance::Seated && drink > 0.0 && drink < 1.0).then(|| sip(drink));
    if let Some(sip) = &sip {
        let shoulders = j.pelvis
            + Quat::from_rotation_x(-BEND * sip.bend) * (j.shoulders - j.pelvis)
            + right * 0.03 * sip.bend;
        j.head.0 += shoulders - j.shoulders;
        j.head.1 *= Quat::from_rotation_y(-sip.head_turn)
            * Quat::from_rotation_x(sip.head_up - 0.25 * sip.bend);
        j.shoulders = shoulders;
        if let Some(axis) = sip.bottle {
            bottle = (
                sip.hand - Vec3::X * IN_HAND - axis * HELD,
                Quat::from_rotation_arc(Vec3::Y, axis),
            );
        }
    }
    let mut legs = [(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE); 4];
    let mut arms = legs;
    let mut hands = [(Vec3::ZERO, Quat::IDENTITY); 2];
    let mut feet = hands;
    for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let hip = j.pelvis + j.turn * Vec3::new(side * HIP_SIDE, -0.05, 0.0);
        let knee = knee(hip, j.feet[k], knee_toward);
        legs[2 * k] = segment(hip, knee, 0.13);
        legs[2 * k + 1] = segment(knee, j.feet[k], 0.1);
        feet[k] = (j.feet[k], j.turn);
        let shoulder = j.shoulders + right * side * SHOULDER_SIDE;
        let mut hand = j.hands[k];
        let elbow = match &j.elbows {
            Elbows::At(at) => match &sip {
                // The right arm reaches, longer as it leaves the hood; the
                // left one bends as the rider bends, its hand on the hood.
                // Each bends the way it did on the hoods at first.
                Some(sip) => {
                    let was = at[k] - (j.hands[k] + SHOULDERS + right * side * SHOULDER_SIDE) / 2.0;
                    let (toward, parts) = if k == 1 {
                        hand = sip.hand;
                        let parts = SEATED_ARM + (Vec2::from(REACH) - SEATED_ARM) * sip.away;
                        (was.lerp(sip.elbow, sip.away), parts)
                    } else {
                        (was.lerp(Vec3::new(-1.0, 0.2, 0.4), sip.bend), SEATED_ARM)
                    };
                    joint(shoulder, hand, toward, parts.x, parts.y)
                }
                None => at[k],
            },
            Elbows::Bend(right_one) => {
                let toward = j.turn * (*right_one * Vec3::new(side, 1.0, 1.0));
                joint(shoulder, hand, toward, UPPER_ARM, FOREARM)
            }
        };
        arms[2 * k] = segment(shoulder, elbow, 0.08);
        arms[2 * k + 1] = segment(elbow, hand, 0.065);
        hands[k] = (hand, arms[2 * k + 1].1);
    }
    // The torso turned up its length, its width across the rider.
    let axis = j.shoulders - j.pelvis;
    let up = axis.normalize_or(Vec3::Y);
    let across = (right - up * right.dot(up)).normalize_or(Vec3::X);
    let torso = (
        (j.pelvis + j.shoulders) / 2.0,
        Quat::from_mat3(&Mat3::from_cols(across, up, across.cross(up))),
        Vec3::new(0.3, axis.length() + 0.06, 0.18),
    );
    Posed {
        bike: j.bike,
        crank_angle: j.crank_angle,
        torso,
        hips: (j.pelvis, j.turn),
        head: j.head,
        legs,
        arms,
        bottle,
        hands,
        feet,
    }
}

/// A rider on the saddle, or `dance` of the way out of it (0 seated, 1
/// standing on the pedals, `Stance::Dancing`), as `posed` has each: in
/// between, every part on its way from one to the other.
pub fn posed_riding(crank_angle: f32, stand: f32, drink: f32, dance: f32) -> Posed {
    let seated = posed(Stance::Seated, crank_angle, stand, drink);
    if dance <= 0.0 {
        return seated;
    }
    let dancing = posed(Stance::Dancing, crank_angle, stand, 0.0);
    if dance >= 1.0 {
        return dancing;
    }
    let t = smooth(dance);
    let at = |a: (Vec3, Quat), b: (Vec3, Quat)| (a.0.lerp(b.0, t), a.1.slerp(b.1, t));
    let placed = |a: Placed, b: Placed| (a.0.lerp(b.0, t), a.1.slerp(b.1, t), a.2.lerp(b.2, t));
    Posed {
        bike: at(seated.bike, dancing.bike),
        crank_angle: seated.crank_angle,
        torso: placed(seated.torso, dancing.torso),
        hips: at(seated.hips, dancing.hips),
        head: at(seated.head, dancing.head),
        legs: std::array::from_fn(|k| placed(seated.legs[k], dancing.legs[k])),
        arms: std::array::from_fn(|k| placed(seated.arms[k], dancing.arms[k])),
        bottle: at(seated.bottle, dancing.bottle),
        hands: std::array::from_fn(|k| at(seated.hands[k], dancing.hands[k])),
        feet: std::array::from_fn(|k| at(seated.feet[k], dancing.feet[k])),
    }
}

/// The bottle's cage on the down tube, in the frame of the bike: the
/// middle of the bottle in it, and its axis (to its cap), up the tube.
pub fn cage() -> (Vec3, Vec3) {
    let along = (DOWN_TUBE_TOP - BOTTOM_BRACKET).normalize();
    // On the tube's upper side, towards the saddle.
    let above = Vec3::X.cross(along);
    (
        BOTTOM_BRACKET + (DOWN_TUBE_TOP - BOTTOM_BRACKET) * 0.4 + above * 0.065,
        along,
    )
}

/// Where the down tube meets the head tube.
const DOWN_TUBE_TOP: Vec3 = Vec3::new(0.0, 0.68, -0.44);

/// How long a drink from the bottle takes, seconds.
pub const DRINK_S: f32 = 7.0;
/// How far the rider bends down to reach the bottle, radians; the right
/// arm's two parts as it reaches (stretched down to the cage, bent up to
/// the mouth); how far the bottle is to the left of the hand that holds
/// it, and how far below it along its axis.
const BEND: f32 = 0.45;
const REACH: (f32, f32) = (0.3, 0.32);
/// An arm's two parts on the hoods (as long as from the shoulders to the
/// hoods, bent as they always were).
const SEATED_ARM: Vec2 = Vec2::new(0.26, 0.26);
const IN_HAND: f32 = 0.035;
const HELD: f32 = 0.04;
/// How far the head turns to the right as the rider drinks, radians: the
/// bottle and the arm raised are seen from behind.
const HEAD_TURN: f32 = 0.5;

/// A moment of a drink: where the right hand is, which way its elbow
/// bends and how far it has left the hood (0 on it, 1 away), how far the
/// rider bends down, the bottle's axis (to its cap) when it is in the
/// hand, how far the head is tipped up and turned to the right.
struct Sip {
    hand: Vec3,
    elbow: Vec3,
    away: f32,
    bend: f32,
    bottle: Option<Vec3>,
    head_up: f32,
    head_turn: f32,
}

/// `t` of the way through a drink (0 to 1), the bottle in its cage at
/// first: the rider bends down, the right hand takes it, brings it up to
/// the mouth as the rider sits up, the head turned to the right, tips it
/// up high, the elbow raised out to the side, puts it back and comes back
/// to the hood.
fn sip(t: f32) -> Sip {
    let (cage, cage_axis) = cage();
    let grip = cage + Vec3::X * IN_HAND + cage_axis * HELD;
    // Coming down in front of the knee, not through it.
    let before_knee = Vec3::new(0.1, 0.72, -0.45);
    // The mouth, at the front of the head; the bottle before the chin,
    // then, the head turned, tipped up high to the mouth.
    let head = SHOULDERS + NECK;
    let mouth = head + Vec3::new(0.0, -0.06, -0.11);
    let turned = Quat::from_rotation_y(-HEAD_TURN);
    let turned_mouth = head + turned * Vec3::new(0.0, -0.06, -0.11);
    let upright = Vec3::new(0.0, 1.0, 0.3).normalize();
    // Its bottom high, over the helmet on its right: seen from behind.
    let centre = turned_mouth + turned * Vec3::new(0.03, 0.12, -0.05);
    let tipped = (turned_mouth - centre).normalize();
    let chin = mouth + Vec3::new(0.02, -0.07, -0.12) + Vec3::X * IN_HAND + upright * HELD;
    let lips = centre + Vec3::X * IN_HAND + tipped * HELD;
    let out = Vec3::new(1.0, 0.25, 0.35);
    let down = Vec3::new(1.0, 0.3, 0.6);
    let up = Vec3::new(0.6, -1.0, 0.0);
    // The elbow raised out to the side as the bottle is tipped up.
    let raised = Vec3::new(1.0, 0.45, 0.2);
    let h = HEAD_TURN;
    // (when, the hand, its elbow, the bottle's axis, bent down, the head
    // tipped up, the head turned)
    let keys = [
        (0.0, HOOD, out, cage_axis, 0.0, 0.0, 0.0),
        (0.07, before_knee, down, cage_axis, 0.6, 0.0, 0.0),
        (0.13, grip, down, cage_axis, 1.0, 0.0, 0.0),
        (0.19, grip, down, cage_axis, 1.0, 0.0, 0.0),
        (0.33, chin, up, upright, 0.0, 0.0, 0.4 * h),
        (0.41, lips, raised, tipped, 0.0, 0.45, h),
        (0.65, lips, raised, tipped, 0.0, 0.45, h),
        (0.73, chin, up, upright, 0.0, 0.0, 0.4 * h),
        (0.85, grip, down, cage_axis, 1.0, 0.0, 0.0),
        (0.9, grip, down, cage_axis, 1.0, 0.0, 0.0),
        (0.95, before_knee, down, cage_axis, 0.6, 0.0, 0.0),
        (1.0, HOOD, out, cage_axis, 0.0, 0.0, 0.0),
    ];
    let k = keys
        .iter()
        .rposition(|key| key.0 <= t)
        .unwrap_or(0)
        .min(keys.len() - 2);
    let (a, b) = (keys[k], keys[k + 1]);
    let f = smooth((t - a.0) / (b.0 - a.0));
    Sip {
        hand: a.1.lerp(b.1, f),
        elbow: a.2.lerp(b.2, f),
        away: smooth((t.min(1.0 - t) / 0.05).min(1.0)),
        bend: a.4 + (b.4 - a.4) * f,
        bottle: (0.16..0.875)
            .contains(&t)
            .then(|| a.3.lerp(b.3, f).normalize_or(Vec3::Y)),
        head_up: a.5 + (b.5 - a.5) * f,
        head_turn: a.6 + (b.6 - a.6) * f,
    }
}

/// A foot on its pedal, the crank at `crank_angle`: `side` -1 left, 1
/// right.
fn on_pedal(crank_angle: f32, side: f32) -> Vec3 {
    pedal(crank_angle, side) + Vec3::new(side * 0.02, 0.03, 0.0)
}

fn joints(stance: Stance, crank_angle: f32, stand: f32) -> Joints {
    let torso = (SHOULDERS - PELVIS).length();
    let mirrored = |p: Vec3| [p * Vec3::new(-1.0, 1.0, 1.0), p];
    match stance {
        Stance::Seated => {
            let hands = mirrored(HOOD);
            let elbows = [-1.0f32, 1.0].map(|side| {
                let shoulder = SHOULDERS + Vec3::X * side * SHOULDER_SIDE;
                let hand = HOOD * Vec3::new(side, 1.0, 1.0);
                (shoulder + hand) / 2.0 + Vec3::new(side * 0.04, 0.02, 0.06)
            });
            Joints {
                bike: (Vec3::ZERO, Quat::IDENTITY),
                crank_angle,
                pelvis: PELVIS,
                shoulders: SHOULDERS,
                turn: Quat::IDENTITY,
                head: (SHOULDERS + NECK, Quat::IDENTITY),
                feet: [
                    on_pedal(crank_angle, -1.0),
                    right_foot(on_pedal(crank_angle, 1.0), stand),
                ],
                hands,
                elbows: Elbows::At(elbows),
            }
        }
        Stance::Dancing => {
            // The bike rocks under the rider, away from the pedal pushed
            // down, so that the leg pushing it stands straight over it;
            // the rider does not rock with it. The hips stay over the
            // cranks, a little over the leg that pushes, and sink as each
            // pedal goes down (twice a turn); the shoulders stay over the
            // bars and sink half as much, the head with them, still: the
            // arms bend and stretch in turn as the bars go from side to
            // side, as a rider pulls on them.
            let push = crank_angle.cos();
            let lean = Quat::from_rotation_z(DANCE_LEAN * push);
            let sink = DANCE_SINK * crank_angle.sin().powi(2);
            let pelvis = Vec3::new(DANCE_OVER * push, 1.12 - sink, -0.02);
            let tilt = 56f32.to_radians();
            let shoulders = Vec3::new(
                DANCE_OVER * 0.5 * push,
                1.12 - 0.5 * sink + tilt.cos() * torso,
                -0.02 - tilt.sin() * torso,
            );
            Joints {
                bike: (Vec3::ZERO, lean),
                crank_angle,
                pelvis,
                shoulders,
                turn: Quat::IDENTITY,
                head: (shoulders + NECK, Quat::IDENTITY),
                feet: [-1.0, 1.0].map(|side| lean * on_pedal(crank_angle, side)),
                hands: mirrored(HOOD).map(|hand| lean * hand),
                // Back and a little out, as they pull on the bars.
                elbows: Elbows::Bend(Vec3::new(0.5, 0.0, 0.85)),
            }
        }
        Stance::Beside => {
            // On the bike's left, facing it: the right hand towards the
            // saddle, the left towards the bars.
            let turn = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
            let pelvis = Vec3::new(-0.38, STANDING_PELVIS, -0.2);
            let over = Vec3::new(BESIDE_LEAN.sin(), BESIDE_LEAN.cos(), 0.0);
            let shoulders = pelvis + over * torso;
            let head = shoulders + over * 0.17 + Vec3::X * 0.05;
            Joints {
                bike: (Vec3::ZERO, Quat::IDENTITY),
                crank_angle,
                pelvis,
                shoulders,
                turn,
                head: (head, turn * Quat::from_rotation_x(-0.2)),
                feet: [-1.0, 1.0]
                    .map(|side| Vec3::new(pelvis.x - 0.02, ANKLE_UP, pelvis.z + side * 0.14)),
                hands: [Vec3::new(-0.17, 0.95, -0.5), Vec3::new(-0.02, 1.02, 0.14)],
                elbows: Elbows::Bend(Vec3::new(0.7, 0.0, 0.7)),
            }
        }
        Stance::Overhead => {
            // Facing back, the bike across them, its front to their left
            // and its drive side to where they face; held by the top tube,
            // in front of their face, the cranks level and clear of it.
            let turn = Quat::from_rotation_y(std::f32::consts::PI);
            let across = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
            let lifted = Vec3::new(-0.12, 1.2, 0.38);
            let grips = [Vec3::new(0.0, 0.835, -0.3), Vec3::new(0.0, 0.822, 0.06)];
            let pelvis = Vec3::new(0.0, STANDING_PELVIS, 0.0);
            let shoulders = pelvis + Vec3::Y * torso;
            Joints {
                bike: (lifted, across),
                crank_angle: 0.0,
                pelvis,
                shoulders,
                turn,
                head: (
                    shoulders + Vec3::new(0.0, 0.19, 0.03),
                    turn * Quat::from_rotation_x(0.25),
                ),
                feet: [-1.0, 1.0].map(|side| Vec3::new(-side * 0.14, ANKLE_UP, 0.0)),
                hands: grips.map(|grip| lifted + across * grip),
                elbows: Elbows::Bend(Vec3::new(0.8, -0.4, 0.0)),
            }
        }
    }
}

/// A rider's colours, as the meshes take them.
#[derive(Debug, Clone, PartialEq)]
pub struct Colors {
    pub frame: [f32; 4],
    pub wheel: [f32; 4],
    pub jersey: [f32; 4],
    pub sleeves: [f32; 4],
    pub shorts: [f32; 4],
    pub skin: [f32; 4],
    pub helmet: [f32; 4],
    pub bottle: [f32; 4],
    pub gloves: [f32; 4],
    pub socks: [f32; 4],
    pub shoes: [f32; 4],
    pub jersey2: [f32; 4],
    pub pattern: Pattern,
    /// Discs at the hubs, else calipers on the rims.
    pub discs: bool,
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
            bottle: rgb(look.bottle.0),
            gloves: rgb(look.gloves.0),
            socks: rgb(look.socks.0),
            shoes: rgb(look.shoes.0),
            jersey2: rgb(look.jersey2.0),
            pattern: look.pattern,
            discs: look.brakes != Brakes::Rim,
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
/// points to.
pub fn knee(hip: Vec3, foot: Vec3, toward: Vec3) -> Vec3 {
    joint(hip, foot, toward, THIGH, SHIN)
}

/// Where the joint between two bones of `first` and `second` metres goes,
/// from `start` to `end`, bending `toward` (two-bone inverse kinematics
/// in the plane they define).
pub fn joint(start: Vec3, end: Vec3, toward: Vec3, first: f32, second: f32) -> Vec3 {
    let to_end = end - start;
    let d = to_end.length().clamp(0.05, first + second - 1e-3);
    let dir = to_end.normalize_or(Vec3::NEG_Y);
    let along = (first * first - second * second + d * d) / (2.0 * d);
    let up = (first * first - along * along).max(0.0).sqrt();
    let side = (toward - dir * toward.dot(dir)).normalize_or(Vec3::NEG_Z);
    start + dir * along + side * up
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
    let head_bottom = DOWN_TUBE_TOP;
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
    // The bottle's cage on the down tube: two thin rails along its sides.
    let (cage, along) = cage();
    for side in [-0.034f32, 0.034] {
        let o = Vec3::X * side;
        m.beam(
            cage + o - along * 0.075,
            cage + o + along * 0.06,
            0.008,
            rgb(0x2b2d42),
        );
    }
    // Seat post, and the saddle: wide behind, a narrow nose.
    let saddle = Vec3::new(0.0, 0.96, 0.17);
    m.beam(seat_top, saddle, t * 0.8, rgb(0x6c757d));
    m.cuboid(
        saddle + Vec3::new(0.0, 0.02, 0.05),
        Vec3::new(0.07, 0.025, 0.07),
        Quat::IDENTITY,
        c.wheel,
    );
    m.cuboid(
        saddle + Vec3::new(0.0, 0.018, -0.07),
        Vec3::new(0.028, 0.02, 0.07),
        Quat::IDENTITY,
        c.wheel,
    );
    // The chain, on the right, from the chainring to the cog of the rear
    // hub (a single one, as a trainer's Zwift Cog), above and below.
    let hub = Vec3::new(0.0, WHEEL_RADIUS, WHEELBASE_HALF);
    let chain = rgb(0x3d3f45);
    for (ring, cog) in [(0.1, 0.035), (-0.1, -0.035)] {
        m.beam(
            BOTTOM_BRACKET + Vec3::new(DRIVE_X, ring, 0.0),
            hub + Vec3::new(DRIVE_X, cog, 0.0),
            0.008,
            chain,
        );
    }
    m.ring_x(hub + Vec3::X * DRIVE_X, 0.035, 0.008, 12, 3, rgb(0xadb5bd));
    // The brakes: calipers on the fork and the stays where the discs
    // turn, else over the rims.
    let dark = rgb(0x2b2d42);
    if c.discs {
        for (at, half) in [
            (
                Vec3::new(-0.06, WHEEL_RADIUS + 0.06, -WHEELBASE_HALF + 0.05),
                Vec3::new(0.012, 0.03, 0.022),
            ),
            (
                Vec3::new(-0.06, WHEEL_RADIUS + 0.05, WHEELBASE_HALF - 0.06),
                Vec3::new(0.012, 0.022, 0.03),
            ),
        ] {
            m.cuboid(at, half, Quat::IDENTITY, dark);
        }
    } else {
        for z in [-WHEELBASE_HALF + 0.045, WHEELBASE_HALF - 0.055] {
            let top = Vec3::new(0.0, 2.0 * WHEEL_RADIUS + 0.02, z);
            m.cuboid(top, Vec3::new(0.04, 0.012, 0.015), Quat::IDENTITY, dark);
            for side in [-1.0f32, 1.0] {
                m.beam(
                    top + Vec3::new(side * 0.03, 0.0, 0.0),
                    top + Vec3::new(side * 0.022, -0.06, -0.01),
                    0.01,
                    rgb(0xadb5bd),
                );
            }
        }
    }
    // Stem and drop bars.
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
        // The hood the hand rests on, and its lever down the drop.
        m.cuboid(
            bars + o + Vec3::new(0.0, 0.0, -0.075),
            Vec3::new(0.018, 0.022, 0.035),
            Quat::IDENTITY,
            dark,
        );
        m.beam(
            bars + o + Vec3::new(0.0, -0.015, -0.105),
            bars + o + Vec3::new(0.0, -0.1, -0.095),
            0.012,
            rgb(0xadb5bd),
        );
    }
    m
}

pub fn wheel_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    // A black tyre on a rim of the wheels' colour.
    m.ring_x(Vec3::ZERO, WHEEL_RADIUS - 0.015, 0.03, 20, 4, rgb(0x1f2024));
    m.ring_x(Vec3::ZERO, WHEEL_RADIUS - 0.045, 0.02, 20, 3, c.wheel);
    // Spokes, so the wheel visibly turns.
    for i in 0..12 {
        let a = i as f32 / 12.0 * std::f32::consts::TAU;
        let rim = Vec3::new(0.0, a.cos(), a.sin()) * (WHEEL_RADIUS - 0.055);
        m.beam(Vec3::ZERO, rim, 0.006, rgb(0xced4da));
    }
    // The brake's disc, on the left of the hub.
    if c.discs {
        m.ring_x(Vec3::X * -0.055, 0.07, 0.012, 16, 4, rgb(0xb8bec5));
        for i in 0..5 {
            let a = i as f32 / 5.0 * std::f32::consts::TAU;
            let arm = Vec3::new(-0.055, a.cos() * 0.065, a.sin() * 0.065);
            m.beam(Vec3::X * -0.055, arm, 0.01, rgb(0x6c757d));
        }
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
    // The chainring on the right, outside the frame, its teeth round it
    // and its spider to the axle.
    let ring = Vec3::X * DRIVE_X;
    m.ring_x(ring, 0.1, 0.012, 24, 3, rgb(0xadb5bd));
    for i in 0..36 {
        let a = i as f32 / 36.0 * std::f32::consts::TAU;
        m.cuboid(
            ring + Vec3::new(0.0, a.cos(), a.sin()) * 0.109,
            Vec3::new(0.004, 0.005, 0.005),
            Quat::from_rotation_x(a),
            rgb(0x6c757d),
        );
    }
    for i in 0..4 {
        let a = (i as f32 + 0.5) / 4.0 * std::f32::consts::TAU;
        m.beam(
            ring,
            ring + Vec3::new(0.0, a.cos(), a.sin()) * 0.092,
            0.014,
            rgb(0x495057),
        );
    }
    m.beam(Vec3::X * -0.06, Vec3::X * 0.08, 0.022, rgb(0x495057));
    for side in [-1.0f32, 1.0] {
        let p = pedal(0.0, side) - BOTTOM_BRACKET;
        let from = if side > 0.0 { 0.08 } else { 0.06 };
        m.beam(Vec3::X * side * from, p, 0.03, rgb(0x495057));
        m.cuboid(
            p + Vec3::X * side * 0.04,
            Vec3::new(0.05, 0.012, 0.04),
            Quat::IDENTITY,
            c.wheel,
        );
    }
    m
}

/// The torso: a unit cube about its middle (`Posed::torso` stretches it;
/// its +Y up the spine, +X across, +Z its back), in the jersey's pattern;
/// three pockets on the back.
pub fn torso_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    let (one, two) = (c.jersey, c.jersey2);
    let alternate = |k: usize| if k.is_multiple_of(2) { one } else { two };
    // Bands up it, from its hips (-0.5) to its shoulders (0.5); or stripes
    // across it.
    let bands: Vec<(f32, f32, [f32; 4])> = match c.pattern {
        Pattern::Band => vec![(-0.5, 0.05, one), (0.05, 0.27, two), (0.27, 0.5, one)],
        Pattern::Hoops => (0..6)
            .map(|k| {
                (
                    -0.5 + k as f32 / 6.0,
                    -0.5 + (k + 1) as f32 / 6.0,
                    alternate(k),
                )
            })
            .collect(),
        Pattern::TwoTone => vec![(-0.5, 0.12, one), (0.12, 0.5, two)],
        _ => vec![(-0.5, 0.5, one)],
    };
    if c.pattern == Pattern::PolkaDots {
        // Round-ish dots some five centimetres across, on its front, its
        // back and its sides, rows offset; the cube is stretched to the
        // torso (0.3 across, its spine long, 0.18 deep), so they are too.
        let (across, up, deep) = (0.085, 0.045, 0.14);
        for row in 0..5 {
            let y = -0.4 + row as f32 * 0.2;
            let odd = row % 2 == 1;
            let fronts: &[f32] = if odd {
                &[-0.25, 0.0, 0.25]
            } else {
                &[-0.375, -0.125, 0.125, 0.375]
            };
            for &u in fronts {
                for z in [0.5, -0.5] {
                    m.cuboid(
                        Vec3::new(u, y, z),
                        Vec3::new(across, up, 0.02),
                        Quat::IDENTITY,
                        two,
                    );
                }
            }
            let sides: &[f32] = if odd { &[-0.26, 0.26] } else { &[0.0] };
            for &u in sides {
                for x in [0.5, -0.5] {
                    m.cuboid(
                        Vec3::new(x, y, u),
                        Vec3::new(0.02, up, deep),
                        Quat::IDENTITY,
                        two,
                    );
                }
            }
        }
    }
    if c.pattern == Pattern::Stripes {
        for k in 0..5 {
            let (x0, x1) = (-0.5 + k as f32 / 5.0, -0.5 + (k + 1) as f32 / 5.0);
            m.cuboid(
                Vec3::new((x0 + x1) / 2.0, 0.0, 0.0),
                Vec3::new((x1 - x0) / 2.0, 0.5, 0.5),
                Quat::IDENTITY,
                alternate(k),
            );
        }
    } else {
        for (y0, y1, color) in bands {
            m.cuboid(
                Vec3::new(0.0, (y0 + y1) / 2.0, 0.0),
                Vec3::new(0.5, (y1 - y0) / 2.0, 0.5),
                Quat::IDENTITY,
                color,
            );
        }
    }
    let pocket = [one[0] * 0.8, one[1] * 0.8, one[2] * 0.8, one[3]];
    for x in [-0.3, 0.0, 0.3] {
        m.cuboid(
            Vec3::new(x, -0.33, 0.52),
            Vec3::new(0.13, 0.1, 0.03),
            Quat::IDENTITY,
            pocket,
        );
    }
    m
}

/// The hips, about their middle.
pub fn hips_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.cuboid(
        Vec3::ZERO,
        Vec3::new(0.16, 0.09, 0.12),
        Quat::IDENTITY,
        c.shorts,
    );
    m
}

/// The head and its helmet, about the head's middle, facing -Z: the
/// helmet's vents, its straps down to the chin, and glasses.
pub fn head_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.icosahedron(Vec3::ZERO, Vec3::splat(0.12), c.skin, c.skin);
    m.icosahedron(
        Vec3::new(0.0, 0.05, 0.02),
        Vec3::new(0.135, 0.095, 0.16),
        c.helmet,
        c.helmet,
    );
    let dark = rgb(0x2b2d42);
    for x in [-0.05f32, 0.0, 0.05] {
        m.cuboid(
            Vec3::new(x, 0.138, 0.02),
            Vec3::new(0.011, 0.012, 0.075),
            Quat::IDENTITY,
            dark,
        );
    }
    for side in [-1.0f32, 1.0] {
        m.beam(
            Vec3::new(side * 0.112, 0.0, 0.01),
            Vec3::new(side * 0.03, -0.112, -0.05),
            0.008,
            dark,
        );
    }
    m.cuboid(
        Vec3::new(0.0, 0.025, -0.108),
        Vec3::new(0.075, 0.017, 0.012),
        Quat::IDENTITY,
        rgb(0x1d1f24),
    );
    m
}

/// A hand in its glove, about the wrist, its +Y on along the forearm:
/// the glove's palm, the fingers bare beyond it (mitts).
pub fn hand_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.cuboid(
        Vec3::new(0.0, 0.035, 0.0),
        Vec3::new(0.034, 0.04, 0.022),
        Quat::IDENTITY,
        c.gloves,
    );
    m.cuboid(
        Vec3::new(0.0, 0.09, 0.004),
        Vec3::new(0.03, 0.018, 0.018),
        Quat::IDENTITY,
        c.skin,
    );
    m
}

/// A shoe about the ankle, pointing -Z: its upper, its sole, its dial.
pub fn shoe_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.cuboid(
        Vec3::new(0.0, 0.004, -0.03),
        Vec3::new(0.04, 0.032, 0.12),
        Quat::IDENTITY,
        c.shoes,
    );
    m.cuboid(
        Vec3::new(0.0, -0.03, -0.03),
        Vec3::new(0.042, 0.007, 0.122),
        Quat::IDENTITY,
        rgb(0x1d1f24),
    );
    m.cuboid(
        Vec3::new(0.0, 0.038, -0.01),
        Vec3::new(0.012, 0.006, 0.012),
        Quat::IDENTITY,
        rgb(0x2b2d42),
    );
    m
}

/// The bottle, about its middle, its cap up +Y: eight sides, a light cap.
pub fn bottle_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    for turn in [0.0, std::f32::consts::FRAC_PI_4] {
        m.cuboid(
            Vec3::ZERO,
            Vec3::new(0.032, 0.085, 0.032),
            Quat::from_rotation_y(turn),
            c.bottle,
        );
    }
    m.cuboid(
        Vec3::new(0.0, 0.1, 0.0),
        Vec3::new(0.016, 0.018, 0.016),
        Quat::IDENTITY,
        rgb(0xf4f1de),
    );
    m
}

pub fn upper_arm_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.beam(Vec3::ZERO, Vec3::Y, 1.0, c.sleeves);
    m
}

pub fn forearm_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.beam(Vec3::ZERO, Vec3::Y, 1.0, c.skin);
    m
}

pub fn thigh_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.beam(Vec3::ZERO, Vec3::Y, 1.0, c.shorts);
    m
}

/// A shin, the knee at 0, the ankle at 1: its sock over the last of it.
pub fn shin_mesh(c: &Colors) -> FlatMesh {
    let mut m = FlatMesh::new();
    m.beam(Vec3::ZERO, Vec3::Y * 0.74, 1.0, c.skin);
    m.beam(Vec3::Y * 0.74, Vec3::Y, 1.06, c.socks);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drink_takes_the_bottle_from_its_cage_to_the_mouth_and_back() {
        let still = posed(Stance::Seated, 0.4, 0.0, 0.0);
        let head = still.head.0;
        // In its cage, on the down tube: between the wheels, under the
        // top tube, clear of the front wheel and of the pedals' path.
        let (cage, axis) = cage();
        assert_eq!(still.bottle.0, cage);
        let front = Vec3::new(0.0, WHEEL_RADIUS, -WHEELBASE_HALF);
        for end in [-0.085, 0.118] {
            let p = cage + axis * end;
            assert!(p.distance(front) > WHEEL_RADIUS + 0.02, "{p}");
            assert!(p.y < 0.66 && p.z > -0.3 && p.z < 0.0, "{p}");
        }
        let mut nearest: f32 = 1.0;
        let mut was = still.arms;
        for step in 0..=200 {
            let t = step as f32 / 200.0;
            let p = posed(Stance::Seated, 0.4, 0.0, t);
            // The legs never move for it, the left hand stays on the hood.
            assert_eq!(p.legs, still.legs);
            let tip = |a: Placed| a.0 + a.1 * Vec3::Y * a.2.y;
            assert!(tip(p.arms[1]).distance(tip(still.arms[1])) < 1e-4, "{t}");
            // The right hand moves on smoothly, its arm whole.
            let hand = tip(p.arms[3]);
            assert!(tip(p.arms[2]).distance(p.arms[3].0) < 1e-3, "{t}");
            assert!(hand.distance(tip(was[3])) < 0.12, "{t}");
            // Each part of an arm keeps about its length.
            for a in &p.arms {
                assert!(
                    a.2.y > 0.2 && a.2.y < 0.36,
                    "{t}: {:?}",
                    p.arms.map(|a| a.2.y)
                );
            }
            was = p.arms;
            // The bottle in the hand, or in its cage.
            let in_hand = p.bottle.0.distance(hand) < 0.08;
            assert!(in_hand || p.bottle.0.distance(cage) < 1e-4, "{t}");
            let cap = p.bottle.0 + p.bottle.1 * Vec3::Y * 0.11;
            nearest = nearest.min(cap.distance(head));
        }
        // Its cap comes to the mouth, at the front of the head.
        assert!(nearest < 0.2, "{nearest}");
        // Drinking, the head turns to the right, and the right elbow is
        // raised out to the side, higher than at the hood.
        let drinking = posed(Stance::Seated, 0.4, 0.0, 0.5);
        let ahead = |q: Quat| q * Vec3::NEG_Z;
        assert!(ahead(drinking.head.1).x > 0.3, "{}", ahead(drinking.head.1));
        assert!(ahead(still.head.1).x.abs() < 1e-3);
        let elbow = |p: &Posed| p.arms[2].0 + p.arms[2].1 * Vec3::Y * p.arms[2].2.y;
        assert!(
            elbow(&drinking).y > elbow(&still).y + 0.15,
            "{} {}",
            elbow(&drinking),
            elbow(&still)
        );
        assert!(
            elbow(&drinking).x > SHOULDER_SIDE + 0.1,
            "{}",
            elbow(&drinking)
        );
        // Done, all is as before.
        assert_eq!(posed(Stance::Seated, 0.4, 0.0, 1.0), still);
    }

    #[test]
    fn out_of_the_saddle_and_back_every_part_goes_its_way() {
        for crank in [0.0, 1.3, 3.5] {
            assert_eq!(
                posed_riding(crank, 0.0, 0.0, 0.0),
                posed(Stance::Seated, crank, 0.0, 0.0)
            );
            assert_eq!(
                posed_riding(crank, 0.0, 0.0, 1.0),
                posed(Stance::Dancing, crank, 0.0, 0.0)
            );
            // Halfway, the hips between the saddle and over the cranks.
            let (low, high) = (
                posed(Stance::Seated, crank, 0.0, 0.0).hips.0.y,
                posed(Stance::Dancing, crank, 0.0, 0.0).hips.0.y,
            );
            let half = posed_riding(crank, 0.0, 0.0, 0.5).hips.0.y;
            assert!(
                half > low.min(high) && half < low.max(high),
                "{low} {half} {high}"
            );
        }
    }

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

    /// Where a limb ends.
    fn end((at, turn, stretch): Placed) -> Vec3 {
        at + turn * Vec3::Y * stretch.y
    }

    const STANCES: [Stance; 4] = [
        Stance::Seated,
        Stance::Dancing,
        Stance::Beside,
        Stance::Overhead,
    ];

    #[test]
    fn on_the_saddle_a_rider_is_as_it_always_was() {
        for crank in [0.0, 1.3, 3.0, 5.2] {
            for stand in [0.0, 0.4, 1.0] {
                let p = posed(Stance::Seated, crank, stand, 0.0);
                assert_eq!(p.bike, (Vec3::ZERO, Quat::IDENTITY));
                assert_eq!(p.crank_angle, crank);
                assert_eq!(p.hips, (HIP + Vec3::Y * 0.05, Quat::IDENTITY));
                assert!(p.head.0.distance(Vec3::new(0.0, 1.46, -0.41)) < 1e-5);
                // The torso as the one mesh had it.
                let (middle, turn, stretch) = p.torso;
                let shoulders = Vec3::new(0.0, 1.32, -0.28);
                let axis = shoulders - (HIP + Vec3::Y * 0.05);
                assert!(middle.distance((HIP + Vec3::Y * 0.05 + shoulders) / 2.0) < 1e-5);
                let was = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
                assert!(turn.angle_between(was) < 1e-3, "{turn} {was}");
                assert!((stretch - Vec3::new(0.3, axis.length() + 0.06, 0.18)).length() < 1e-5);
                // The legs on the pedals, the right foot as far down as it
                // stands.
                for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                    let hip = HIP + Vec3::X * side * HIP_SIDE;
                    let on = pedal(crank, side) + Vec3::new(side * 0.02, 0.03, 0.0);
                    let foot = if side > 0.0 {
                        right_foot(on, stand)
                    } else {
                        on
                    };
                    let knee = knee(hip, foot, Vec3::new(0.0, 0.35, -1.0));
                    assert!(p.legs[2 * k].0.distance(hip) < 1e-5);
                    assert!(end(p.legs[2 * k]).distance(knee) < 1e-4);
                    assert!(end(p.legs[2 * k + 1]).distance(foot) < 1e-4);
                    // The arms to the hoods, the elbows a little out.
                    let shoulder = shoulders + Vec3::X * side * 0.17;
                    let hand = Vec3::new(side * 0.2, 0.93, -0.58);
                    let elbow = (shoulder + hand) / 2.0 + Vec3::new(side * 0.04, 0.02, 0.06);
                    assert!(p.arms[2 * k].0.distance(shoulder) < 1e-5);
                    assert!(end(p.arms[2 * k]).distance(elbow) < 1e-4);
                    assert!(end(p.arms[2 * k + 1]).distance(hand) < 1e-4);
                }
            }
        }
    }

    #[test]
    fn every_stance_holds_together() {
        for stance in STANCES {
            for crank in [0.0, 0.8, 1.6, 3.1, 4.7] {
                let p = posed(stance, crank, 0.0, 0.0);
                for limbs in [p.legs, p.arms] {
                    for k in [0, 2] {
                        let (upper, lower) = (limbs[k], limbs[k + 1]);
                        assert!(end(upper).distance(lower.0) < 1e-4, "{stance:?} {crank}");
                    }
                }
                // Every bone as long as it is: nothing out of reach.
                for k in [0, 2] {
                    let thigh = p.legs[k].2.y;
                    let shin = p.legs[k + 1].2.y;
                    assert!((thigh - THIGH).abs() < 1e-3, "{stance:?} {crank}: {thigh}");
                    assert!((shin - SHIN).abs() < 0.01, "{stance:?} {crank}: {shin}");
                    if stance != Stance::Seated {
                        let (upper, fore) = (p.arms[k].2.y, p.arms[k + 1].2.y);
                        assert!((upper - UPPER_ARM).abs() < 1e-3, "{stance:?}: {upper}");
                        assert!((fore - FOREARM).abs() < 0.02, "{stance:?}: {fore}");
                    }
                }
                let bike = |q: Vec3| p.bike.0 + p.bike.1 * q;
                let feet = [end(p.legs[1]), end(p.legs[3])];
                match stance {
                    // Off the bike: on the ground.
                    Stance::Beside | Stance::Overhead => {
                        for foot in feet {
                            assert!((foot.y - ANKLE_UP).abs() < 1e-4, "{stance:?}: {foot}");
                        }
                    }
                    // On the bike: on its pedals.
                    _ => {
                        for (foot, side) in feet.into_iter().zip([-1.0, 1.0]) {
                            let on = bike(on_pedal(p.crank_angle, side));
                            assert!(foot.distance(on) < 1e-4, "{stance:?}: {foot}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn out_of_the_saddle_the_bike_rocks_under_the_rider() {
        // The right pedal forward, pushed down: the bike leans to the
        // left, the rider stays upright and off the saddle.
        let p = posed(Stance::Dancing, 0.0, 0.0, 0.0);
        assert!((p.bike.1 * Vec3::Y).x < -0.1);
        assert!(
            (posed(Stance::Dancing, std::f32::consts::PI, 0.0, 0.0)
                .bike
                .1
                * Vec3::Y)
                .x
                > 0.1
        );
        assert!(p.hips.0.y - 0.09 > 1.0, "{}", p.hips.0);
        assert!(p.hips.0.y > posed(Stance::Seated, 0.0, 0.0, 0.0).hips.0.y + 0.1);
        // Over a turn, the bike rocks and the rider does not: the head and
        // the shoulders stay over it within a few centimetres (they swung
        // like a metronome, the owner's word of 2026-12-04); the hips sink
        // as each pedal goes down; the arms bend and stretch in turn,
        // never stretched to the end.
        let mut sideways = (0.0f32, 0.0f32);
        let mut heights = Vec::new();
        for k in 0..32 {
            let crank = k as f32 / 32.0 * std::f32::consts::TAU;
            let p = posed(Stance::Dancing, crank, 0.0, 0.0);
            sideways.0 = sideways.0.max(p.head.0.x.abs());
            sideways.1 = sideways.1.max((p.bike.1 * Vec3::Y).x.abs());
            heights.push(p.hips.0.y);
            for arm in [0, 2] {
                let (shoulder, upper) = (p.arms[arm].0, p.arms[arm].2.y);
                let hand = p.hands[arm / 2].0;
                assert!(
                    shoulder.distance(hand) < upper + p.arms[arm + 1].2.y - 0.02,
                    "{crank}"
                );
            }
        }
        assert!(sideways.0 < 0.03, "the head swings {}", sideways.0);
        assert!(sideways.1 > 0.1, "the bike rocks {}", sideways.1);
        let (low, high) = heights
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), y| (l.min(*y), h.max(*y)));
        assert!((0.03..0.06).contains(&(high - low)), "{low} {high}");
        // Lowest with a crank down, highest with the cranks level.
        assert!(heights[8] < heights[0] && heights[24] < heights[16]);
    }

    #[test]
    fn a_bike_held_overhead_keeps_clear_of_the_head() {
        let p = posed(Stance::Overhead, 2.0, 0.0, 0.0);
        let bike = |q: Vec3| p.bike.0 + p.bike.1 * q;
        let head = p.head.0;
        let points = [
            BOTTOM_BRACKET,
            pedal(p.crank_angle, 1.0),
            pedal(p.crank_angle, -1.0),
            Vec3::new(0.0, 0.68, -0.44),
            Vec3::new(0.0, 0.82, 0.12),
            Vec3::new(0.0, 0.96, 0.17),
        ];
        for q in points {
            let at = bike(q);
            assert!(at.distance(head) > 0.3, "{q} at {at}");
            // Nor in the chest: in front of it.
            assert!(at.z > 0.2, "{q} at {at}");
        }
        // The wheels, above the shoulders or beside them.
        for z in [WHEELBASE_HALF, -WHEELBASE_HALF] {
            let hub = bike(Vec3::new(0.0, WHEEL_RADIUS, z));
            assert!(hub.z > 0.3 && hub.y > 1.4, "{hub}");
        }
        // Over the head, the hands higher than it.
        assert!(end(p.arms[1]).y > head.y + 0.2 && end(p.arms[3]).y > head.y + 0.2);
    }

    #[test]
    fn beside_the_bike_the_hands_are_on_it_and_the_body_clear_of_it() {
        let p = posed(Stance::Beside, 1.0, 0.0, 0.0);
        assert_eq!(p.bike, (Vec3::ZERO, Quat::IDENTITY));
        // The left hand on the bars, the right on the saddle.
        assert!(end(p.arms[1]).distance(Vec3::new(-0.17, 0.95, -0.5)) < 1e-4);
        assert!(end(p.arms[3]).distance(Vec3::new(-0.02, 1.02, 0.14)) < 1e-4);
        // The legs on the left of the pedals.
        for leg in p.legs {
            assert!(leg.0.x < -0.25 && end(leg).x < -0.25, "{}", leg.0);
        }
    }

    #[test]
    fn pedals_are_opposite() {
        let (l, r) = (pedal(0.3, -1.0), pedal(0.3, 1.0));
        let mid = (l + r) / 2.0;
        assert!((mid.y - BOTTOM_BRACKET.y).abs() < 1e-5 && (mid.z - BOTTOM_BRACKET.z).abs() < 1e-5);
    }
}
