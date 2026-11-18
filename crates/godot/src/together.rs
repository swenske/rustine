//! Riding together: the others on the track or on the route, as the
//! server relays them (`rustine_game::presence` holds the connection and
//! says where they are); here their bodies, and their names above them,
//! their country's flag before it.

use std::collections::HashMap;
use std::f32::consts::TAU;

use glam::Vec3;
use godot::builtin::{Color, Vector2};
use godot::classes::base_material_3d::{BillboardMode, TextureFilter};
use godot::classes::{Font, Label3D, Node3D, Sprite3D, StandardMaterial3D, ThemeDb};
use godot::obj::{Gd, NewAlloc, Singleton};
use rustine_game::presence::{
    Change, HEAD_M, NAME_ABOVE_M, NAMES_WITHIN_M, Presence, country_of, short,
};
use rustine_game::ride::RideSession;
use rustine_game::rider::{Colors, STANDS_BELOW_MPS, WHEEL_RADIUS, ease_stand, leaning};
use rustine_world::Route;

use crate::convert::vector;
use crate::flags;
use crate::rider::{Body, Rig};

/// The names' letters: how large, and how large a pixel of them is.
const NAME_SIZE: i32 = 28;
const NAME_PIXEL: f32 = 0.0011;
/// A flag's height in the name's pixels, and how far it keeps from it.
const FLAG_HIGH: f32 = 22.0;
const FLAG_GAP: f32 = 9.0;

/// Another rider: its body, how it moves, its name and its flag, and what
/// they say (its name, its country).
struct Other {
    body: Body,
    rig: Rig,
    name: Gd<Label3D>,
    flag: Gd<Sprite3D>,
    said: Option<(String, Option<String>)>,
}

impl Other {
    fn free(&mut self) {
        self.body.root.queue_free();
        self.name.queue_free();
        self.flag.queue_free();
    }

    /// Writes `name`, `country`'s flag before it, the two in the middle.
    fn name(&mut self, font: &Gd<Font>, name: String, country: Option<String>) {
        if self
            .said
            .as_ref()
            .is_some_and(|said| said.0 == name && said.1 == country)
        {
            return;
        }
        self.name.set_text(&name);
        let flag = country.as_deref().and_then(flags::flag);
        let Some(flag) = flag else {
            self.name.set_offset(Vector2::ZERO);
            self.flag
                .set_texture(None::<&Gd<godot::classes::Texture2D>>);
            self.said = Some((name, country));
            return;
        };
        let wide = font.get_string_size_ex(&name).font_size(NAME_SIZE).done().x;
        let flag_wide = FLAG_HIGH * flags::WIDTH / flags::HEIGHT;
        let all = flag_wide + FLAG_GAP + wide;
        self.name.set_offset(Vector2::new(
            -all / 2.0 + flag_wide + FLAG_GAP + wide / 2.0,
            0.0,
        ));
        // In the flag's own pixels.
        let scale = flags::HEIGHT / FLAG_HIGH;
        self.flag
            .set_offset(Vector2::new((-all / 2.0 + flag_wide / 2.0) * scale, 0.0));
        self.flag.set_texture(&flag);
        self.said = Some((name, country));
    }
}

pub struct Together {
    pub root: Gd<Node3D>,
    material: Gd<StandardMaterial3D>,
    others: HashMap<u64, Other>,
    /// What the names are written in, to measure them.
    font: Option<Gd<Font>>,
}

impl Together {
    pub fn new(material: &Gd<StandardMaterial3D>) -> Self {
        Self {
            root: Node3D::new_alloc(),
            material: material.clone(),
            others: HashMap::new(),
            font: ThemeDb::singleton().get_fallback_font(),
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
                        other.free();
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
                    name.set_pixel_size(NAME_PIXEL);
                    if let Some(font) = &self.font {
                        name.set_font(font);
                    }
                    name.set_font_size(NAME_SIZE);
                    name.set_outline_size(10);
                    name.set_modulate(Color::WHITE);
                    name.set_outline_modulate(Color::from_rgba8(0x2b, 0x2d, 0x42, 190));
                    name.set_visible(false);
                    self.root.add_child(&name);
                    // The flag beside it, as large as its letters.
                    let mut flag = Sprite3D::new_alloc();
                    flag.set_billboard_mode(BillboardMode::ENABLED);
                    flag.set_draw_flag(godot::classes::sprite_base_3d::DrawFlags::FIXED_SIZE, true);
                    flag.set_pixel_size(NAME_PIXEL * FLAG_HIGH / flags::HEIGHT);
                    flag.set_texture_filter(TextureFilter::LINEAR);
                    flag.set_visible(false);
                    self.root.add_child(&flag);
                    let other = Other {
                        body,
                        rig: Rig::default(),
                        name,
                        flag,
                        said: None,
                    };
                    if let Some(mut before) = self.others.insert(id, other) {
                        before.free();
                    }
                }
            }
        }
        presence.tell(now, dt, session);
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
            other.flag.set_position(vector(above));
            let near = eye.distance(above) <= NAMES_WITHIN_M;
            other.name.set_visible(near);
            if near
                && let Some(remote) = presence.riders().get(&placed.id)
                && let Some(font) = &self.font
            {
                let (name, country) = (short(&remote.who.display_name), country_of(&remote.who));
                other.name(font, name, country);
            }
            let flagged = other.flag.get_texture().is_some();
            other.flag.set_visible(near && flagged);
        }
    }
}
