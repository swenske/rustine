//! Riding together: the others on the track or on the route, as the
//! server relays them (`rustine_game::presence` holds the connection and
//! says where they are); here their bodies, and their names above them.

use std::collections::HashMap;
use std::f32::consts::TAU;

use glam::Vec3;
use godot::builtin::Color;
use godot::classes::base_material_3d::BillboardMode;
use godot::classes::{Label3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::presence::{Change, HEAD_M, NAME_ABOVE_M, NAMES_WITHIN_M, Presence, tag};
use rustine_game::ride::RideSession;
use rustine_game::rider::{Colors, STANDS_BELOW_MPS, WHEEL_RADIUS, ease_stand, leaning};
use rustine_world::Route;

use crate::convert::vector;
use crate::rider::{Body, Rig};

/// Another rider: its body, how it moves, and its name.
struct Other {
    body: Body,
    rig: Rig,
    name: Gd<Label3D>,
}

pub struct Together {
    pub root: Gd<Node3D>,
    material: Gd<StandardMaterial3D>,
    others: HashMap<u64, Other>,
}

impl Together {
    pub fn new(material: &Gd<StandardMaterial3D>) -> Self {
        Self {
            root: Node3D::new_alloc(),
            material: material.clone(),
            others: HashMap::new(),
        }
    }

    /// A frame later: what the server said taken in (`now`, the game's
    /// clock, seconds), this game's rider told, and the others moved and
    /// named, on `route` (none: the track), for a camera at `eye`.
    pub fn step(
        &mut self,
        presence: &mut Presence,
        session: &mut RideSession,
        route: Option<&Route>,
        now: f64,
        dt: f32,
        eye: Vec3,
    ) {
        for change in presence.hear(now, session, route) {
            match change {
                Change::Gone(id) => {
                    if let Some(mut other) = self.others.remove(&id) {
                        other.body.root.queue_free();
                        other.name.queue_free();
                    }
                }
                Change::Came(id, appearance) => {
                    let mut body = Body::new(&Colors::from(&appearance), &self.material);
                    // Out of sight until it says where it is.
                    body.root.set_visible(false);
                    self.root.add_child(&body.root);
                    let mut name = Label3D::new_alloc();
                    name.set_billboard_mode(BillboardMode::ENABLED);
                    name.set_draw_flag(godot::classes::label_3d::DrawFlags::FIXED_SIZE, true);
                    name.set_pixel_size(0.0011);
                    name.set_font_size(28);
                    name.set_outline_size(10);
                    name.set_modulate(Color::WHITE);
                    name.set_outline_modulate(Color::from_rgba8(0x2b, 0x2d, 0x42, 190));
                    name.set_visible(false);
                    self.root.add_child(&name);
                    let other = Other {
                        body,
                        rig: Rig::default(),
                        name,
                    };
                    if let Some(mut before) = self.others.insert(id, other) {
                        before.body.root.queue_free();
                        before.name.queue_free();
                    }
                }
            }
        }
        presence.tell(dt, session);
        let dt = dt.min(0.1);
        for placed in presence.place(now, dt, route) {
            let Some(other) = self.others.get_mut(&placed.id) else {
                continue;
            };
            let (speed, cadence) = (placed.speed_mps, placed.cadence_rpm);
            let rig = &mut other.rig;
            // Stopped, they too have a foot on the ground.
            rig.stand = ease_stand(rig.stand, speed < STANDS_BELOW_MPS, dt);
            rig.crank_angle = (rig.crank_angle + cadence / 60.0 * TAU * dt) % TAU;
            rig.wheel_angle = (rig.wheel_angle - speed / WHEEL_RADIUS * dt) % TAU;
            let rotation = leaning(placed.rotation, rig.stand);
            other.body.place(placed.position, rotation, *rig);
            other.body.root.set_visible(true);
            // Straight above the head, however the track leans the rider.
            let head =
                placed.position + rotation * Vec3::Y * HEAD_M.0 + rotation * Vec3::NEG_Z * HEAD_M.1;
            let above = head + Vec3::Y * NAME_ABOVE_M;
            other.name.set_position(vector(above));
            let near = eye.distance(above) <= NAMES_WITHIN_M;
            other.name.set_visible(near);
            if near && let Some(remote) = presence.riders().get(&placed.id) {
                other.name.set_text(&tag(&remote.who));
            }
        }
    }
}
