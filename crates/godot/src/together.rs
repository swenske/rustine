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
    Change, HEAD_M, NAME_ABOVE_M, Placed, Presence, country_of, name_look, short,
};
use rustine_game::ride::RideSession;
use rustine_game::rider::{Colors, STANDS_BELOW_MPS, WHEEL_RADIUS, ease_stand, leaning};
use rustine_world::Route;

use crate::convert::vector;
use crate::flags;
use crate::rider::{Body, Rig};

/// The names' letters: how large, and how large a pixel of them is, as
/// an angle seen from the camera, close by (`name_look`: smaller further).
const NAME_SIZE: i32 = 28;
/// A sign over a name, larger.
const SIGN_SIZE: i32 = 56;
const NAME_PIXEL: f32 = 0.00085;
/// The names' outline, a dark ink.
const INK: (u8, u8, u8, f32) = (0x2b, 0x2d, 0x42, 190.0);
/// A flag's height in the name's pixels, and how far it keeps from it.
const FLAG_HIGH: f32 = 22.0;
const FLAG_GAP: f32 = 9.0;

/// Another rider: its body, how it moves, its name and its flag, and what
/// they say (its name, its country).
pub(crate) struct Other {
    pub(crate) body: Body,
    rig: Rig,
    name: Gd<Label3D>,
    flag: Gd<Sprite3D>,
    /// The sign they sent, over their name while it shows.
    sign: Gd<Label3D>,
    said: Option<(String, Option<String>)>,
    /// Across the name and the flag, in their own pixels, and how many
    /// rows of names up they are (`together`'s riders bunched).
    across: (f32, f32),
    rows: u32,
    /// How large its name is now, a share of its size close by, and how
    /// much of it shows (`name_look`).
    look: (f32, f32),
}

/// A row of names, in the names' pixels, and as an angle seen from the
/// camera (the names keep their size on the screen).
const NAME_ROW: f32 = 36.0;
pub(crate) const ROW_RADIANS: f32 = NAME_ROW * NAME_PIXEL;

impl Other {
    /// A rider in these colours under `root`, out of sight until placed.
    pub(crate) fn new(
        root: &mut Gd<Node3D>,
        colors: &Colors,
        material: &Gd<StandardMaterial3D>,
        font: Option<&Gd<Font>>,
    ) -> Self {
        let mut body = Body::new(colors, material);
        // Out of sight until it says where it is.
        body.root.set_visible(false);
        root.add_child(&body.root);
        let mut name = Label3D::new_alloc();
        name.set_billboard_mode(BillboardMode::ENABLED);
        name.set_draw_flag(godot::classes::label_3d::DrawFlags::FIXED_SIZE, true);
        name.set_pixel_size(NAME_PIXEL);
        if let Some(font) = font {
            name.set_font(font);
        }
        name.set_font_size(NAME_SIZE);
        name.set_outline_size(10);
        name.set_modulate(Color::WHITE);
        name.set_outline_modulate(ink(1.0));
        name.set_visible(false);
        root.add_child(&name);
        // The flag beside it, as large as its letters.
        let mut flag = Sprite3D::new_alloc();
        flag.set_billboard_mode(BillboardMode::ENABLED);
        flag.set_draw_flag(godot::classes::sprite_base_3d::DrawFlags::FIXED_SIZE, true);
        flag.set_pixel_size(NAME_PIXEL * FLAG_HIGH / flags::HEIGHT);
        flag.set_texture_filter(TextureFilter::LINEAR);
        flag.set_visible(false);
        root.add_child(&flag);
        let mut sign = Label3D::new_alloc();
        sign.set_billboard_mode(BillboardMode::ENABLED);
        sign.set_draw_flag(godot::classes::label_3d::DrawFlags::FIXED_SIZE, true);
        sign.set_pixel_size(NAME_PIXEL);
        if let Some(font) = font {
            sign.set_font(font);
        }
        sign.set_font_size(SIGN_SIZE);
        sign.set_outline_size(8);
        sign.set_outline_modulate(ink(1.0));
        sign.set_visible(false);
        root.add_child(&sign);
        Self {
            body,
            rig: Rig::default(),
            name,
            flag,
            sign,
            said: None,
            across: (0.0, 0.0),
            rows: 0,
            look: (1.0, 1.0),
        }
    }

    /// Where `placed` says, `dt` seconds later, its name over it (`rows`
    /// of names higher still, over others') for a camera at `eye` (what
    /// `said` gives: its name and country); its bike's lamps lit at night
    /// (`lit`: as strong as the painted colours' dimming says).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn place(
        &mut self,
        placed: &Placed,
        dt: f32,
        eye: Vec3,
        rows: u32,
        font: Option<&Gd<Font>>,
        lit: Option<f32>,
        said: impl FnOnce() -> Option<(String, Option<String>)>,
    ) {
        let (speed, cadence) = (placed.speed_mps, placed.cadence_rpm);
        let rig = &mut self.rig;
        // Stopped, they too have a foot on the ground.
        rig.stand = ease_stand(rig.stand, speed < STANDS_BELOW_MPS, dt);
        rig.crank_angle = (rig.crank_angle + cadence / 60.0 * TAU * dt) % TAU;
        rig.wheel_angle = (rig.wheel_angle - speed / WHEEL_RADIUS * dt) % TAU;
        let rotation = leaning(placed.rotation, rig.stand);
        self.body.place(placed.position, rotation, *rig);
        self.body.lamps(lit.is_some(), false, lit.unwrap_or(1.0));
        self.body.root.set_visible(true);
        // Straight above the head, however the track leans the rider.
        let head =
            placed.position + rotation * Vec3::Y * HEAD_M.0 + rotation * Vec3::NEG_Z * HEAD_M.1;
        let above = head + Vec3::Y * NAME_ABOVE_M;
        self.name.set_position(vector(above));
        self.flag.set_position(vector(above));
        self.sign.set_position(vector(above));
        self.sign.set_offset(Vector2::new(
            0.0,
            (self.rows as f32 + 1.0) * NAME_ROW + 10.0,
        ));
        match placed.emote {
            Some(emote) => {
                self.sign.set_text(emote.glyph());
                self.sign.set_visible(true);
            }
            None => self.sign.set_visible(false),
        }
        if rows != self.rows {
            self.rows = rows;
            self.offsets();
        }
        let look = name_look(eye.distance(above));
        if let Some(look) = look {
            self.looks(look);
        }
        let near = look.is_some();
        self.name.set_visible(near);
        if near
            && let Some(font) = font
            && let Some((name, country)) = said()
        {
            self.name(font, name, country);
        }
        let flagged = self.flag.get_texture().is_some();
        self.flag.set_visible(near && flagged);
    }

    /// Out of sight, its name too.
    pub(crate) fn hide(&mut self) {
        self.body.root.set_visible(false);
        self.name.set_visible(false);
        self.flag.set_visible(false);
        self.sign.set_visible(false);
    }

    pub(crate) fn free(&mut self) {
        self.body.root.queue_free();
        self.name.queue_free();
        self.flag.queue_free();
        self.sign.queue_free();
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
            self.across = (0.0, 0.0);
            self.offsets();
            self.flag
                .set_texture(None::<&Gd<godot::classes::Texture2D>>);
            self.said = Some((name, country));
            return;
        };
        let wide = font.get_string_size_ex(&name).font_size(NAME_SIZE).done().x;
        let flag_wide = FLAG_HIGH * flags::WIDTH / flags::HEIGHT;
        let all = flag_wide + FLAG_GAP + wide;
        self.across = (
            -all / 2.0 + flag_wide + FLAG_GAP + wide / 2.0,
            -all / 2.0 + flag_wide / 2.0,
        );
        self.offsets();
        self.flag.set_texture(&flag);
        self.said = Some((name, country));
    }

    /// The name, its flag and its sign as large as `size` of their size
    /// close by, the name and the flag `shown` (1 whole, 0 gone): their
    /// letters made again only when that changes.
    fn looks(&mut self, (size, shown): (f32, f32)) {
        let shown = (shown * 16.0).round() / 16.0;
        if size != self.look.0 {
            self.name.set_pixel_size(NAME_PIXEL * size);
            self.flag
                .set_pixel_size(NAME_PIXEL * size * FLAG_HIGH / flags::HEIGHT);
            self.sign.set_pixel_size(NAME_PIXEL * size);
        }
        if shown != self.look.1 {
            self.name
                .set_modulate(Color::from_rgba(1.0, 1.0, 1.0, shown));
            self.name.set_outline_modulate(ink(shown));
            self.flag
                .set_modulate(Color::from_rgba(1.0, 1.0, 1.0, shown));
        }
        self.look = (size, shown);
    }

    /// The name and the flag where they go across, and up.
    fn offsets(&mut self) {
        let up = self.rows as f32 * NAME_ROW;
        self.name.set_offset(Vector2::new(self.across.0, up));
        // In the flag's own pixels.
        let scale = flags::HEIGHT / FLAG_HIGH;
        self.flag
            .set_offset(Vector2::new(self.across.1 * scale, up * scale));
    }
}

/// The names' outline, `shown` of it.
fn ink(shown: f32) -> Color {
    let (r, g, b, a) = INK;
    Color::from_rgba8(r, g, b, (a * shown).round() as u8)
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
    /// named, on `route` (none: the track), for a camera at `eye`, their
    /// lamps `lit` at night.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        presence: &mut Presence,
        session: &mut RideSession,
        route: Option<&Route>,
        now: f64,
        dt: f32,
        eye: Vec3,
        lit: Option<f32>,
    ) {
        for change in presence.hear(now, session, route) {
            match change {
                Change::Gone(id) => {
                    if let Some(mut other) = self.others.remove(&id) {
                        other.free();
                    }
                }
                Change::Came(id, appearance) => {
                    let other = Other::new(
                        &mut self.root,
                        &Colors::from(&appearance),
                        &self.material,
                        self.font.as_ref(),
                    );
                    if let Some(mut before) = self.others.insert(id, other) {
                        before.free();
                    }
                }
            }
        }
        presence.tell(now, dt, session);
        let dt = dt.min(0.1);
        let mine = (
            presence.course().mine(session),
            session.motion.speed_mps,
            session.lateral_m,
        );
        for placed in presence.place(now, dt, route, Some(mine)) {
            let Some(other) = self.others.get_mut(&placed.id) else {
                continue;
            };
            other.place(&placed, dt, eye, 0, self.font.as_ref(), lit, || {
                let remote = presence.riders().get(&placed.id)?;
                Some((short(&remote.who.display_name), country_of(&remote.who)))
            });
        }
    }
}
