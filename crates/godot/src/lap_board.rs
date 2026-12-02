//! What says the laps done (`rustine_game::lap_board`): a loop's gantry or
//! the velodrome's scoreboard, its frame, its banner and the panel's
//! lights, lit again only when the count changes and glowing by night as
//! by day; on the scoreboard, a second panel under it, the lap going on
//! timed (`big_screen::chrono_text`). Its banner, as the big screens',
//! is a sign lit from inside once it is dark ([`Lightbox`]).

use glam::Vec3;
use godot::builtin::{Color, Vector3};
use godot::classes::base_material_3d::Feature;
use godot::classes::{MeshInstance3D, Node3D, StandardMaterial3D, TextMesh};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::geometry::FlatMesh;
use rustine_game::lap_board::{BANNER, BANNER_ORANGE, LapBoard, words};

use crate::convert::{srgb, vector};
use crate::mesh::{array_mesh, glow_at, glowing, instance, material};

/// How many pixels high a letter is drawn, before it is sized in metres.
const FONT_PX: i32 = 64;
/// How strongly a banner's box glows in the dark, before the painted
/// colours' dimming: lit from behind its orange.
const BANNER_GLOW: f32 = 1.2;
/// And its name, brighter than the box: the neon itself.
const WORDS_GLOW: f32 = 4.0;
/// The name's warm white (`#fffbf4`), by day as by night.
const WORDS_WHITE: [u8; 3] = [0xff, 0xfb, 0xf4];

/// A banner in Rustine's colours, its box and its name: in the light of
/// the world by day, lit from inside as the night comes, as a sign with
/// neon in it (the owner's wish of 2026-12-02).
pub struct Lightbox {
    material: Gd<StandardMaterial3D>,
    /// The name's: shaded by day as the box, glowing by night. Real
    /// letters (a `TextMesh`), as a label's colour stops at white and its
    /// outline greys them.
    words: Gd<StandardMaterial3D>,
    /// How dark it was and the dimming, last: changed only when they do.
    was: Option<(f32, f32)>,
}

impl Lightbox {
    /// The box `mesh` under `parent`, its name written at `at`, `letter_m`
    /// high.
    pub fn new(parent: &mut Gd<Node3D>, mesh: &FlatMesh, at: Vec3, letter_m: f32) -> Self {
        let mut lit = material();
        lit.set_feature(Feature::EMISSION, true);
        let orange = rustine_game::geometry::rgb(BANNER_ORANGE);
        lit.set_emission(srgb(orange));
        lit.set_emission_energy_multiplier(0.0);
        parent.add_child(&instance(mesh, &lit));
        let [r, g, b] = WORDS_WHITE;
        let white = Color::from_rgba8(r, g, b, 255);
        let mut words = StandardMaterial3D::new_gd();
        words.set_albedo(white);
        words.set_roughness(0.92);
        words.set_specular(0.08);
        words.set_feature(Feature::EMISSION, true);
        words.set_emission(white);
        words.set_emission_energy_multiplier(0.0);
        let mut text = TextMesh::new_gd();
        text.set_text(BANNER);
        text.set_font_size(FONT_PX);
        text.set_pixel_size(letter_m / FONT_PX as f32);
        // Flat, its face only.
        text.set_depth(0.0);
        let mut name = MeshInstance3D::new_alloc();
        name.set_mesh(&text);
        name.set_material_override(&words);
        name.set_position(vector(at));
        parent.add_child(&name);
        Self {
            material: lit,
            words,
            was: None,
        }
    }

    /// As dark as `night` (0 by day, 1 at night), the painted colours'
    /// dimming `dim`.
    pub fn show(&mut self, night: f32, dim: f32) {
        let now = ((night * 50.0).round() / 50.0, (dim * 100.0).round() / 100.0);
        if self.was == Some(now) {
            return;
        }
        self.was = Some(now);
        let (night, dim) = (now.0.clamp(0.0, 1.0), now.1);
        self.material
            .set_emission_energy_multiplier(BANNER_GLOW * night * dim);
        self.words
            .set_emission_energy_multiplier(WORDS_GLOW * night * dim);
    }
}

pub struct BoardView {
    pub root: Gd<Node3D>,
    board: LapBoard,
    /// The panel's lights, and how they glow; the scoreboard's lap going
    /// on, on the panel under it.
    lights: Gd<MeshInstance3D>,
    chrono: Gd<MeshInstance3D>,
    glow: (Gd<StandardMaterial3D>, f32),
    banner: Lightbox,
    laps: Option<u32>,
    timed: Option<String>,
}

impl BoardView {
    pub fn new(board: &LapBoard, material: &Gd<StandardMaterial3D>) -> Self {
        let mut root = Node3D::new_alloc();
        root.set_position(vector(board.foot));
        root.set_rotation(Vector3::new(0.0, board.turn, 0.0));
        root.add_child(&instance(&board.mesh(), material));
        // The banner, lit from inside once it is dark.
        let (at, letter_m) = board.banner();
        let banner = Lightbox::new(&mut root, &board.banner_box(), at, letter_m);
        // The lights: Rustine's orange, glowing.
        let glow = glowing([0.91, 0.44, 0.32, 1.0], [9.0, 1.9, 0.9]);
        let mut lights = MeshInstance3D::new_alloc();
        lights.set_material_override(&glow.0);
        root.add_child(&lights);
        let mut chrono = MeshInstance3D::new_alloc();
        chrono.set_material_override(&glow.0);
        root.add_child(&chrono);
        Self {
            root,
            board: *board,
            lights,
            chrono,
            glow,
            banner,
            laps: None,
            timed: None,
        }
    }

    /// The laps the rider has done, on the scoreboard the lap going on
    /// (`timed`; none, its panel dark), how dark it is (0 by day, 1 at
    /// night) and how bright what glows is (what painted colours are
    /// brought down by, `light::painted_dim`).
    pub fn show(&mut self, laps: u32, timed: Option<&str>, night: f32, dim: f32) {
        glow_at(&mut self.glow.0, self.glow.1, dim);
        self.banner.show(night, dim);
        if self.timed.as_deref() != timed {
            self.timed = timed.map(str::to_string);
            self.chrono
                .set_mesh(&array_mesh(&self.board.chrono_dots(timed.unwrap_or(""))));
        }
        if self.laps == Some(laps) {
            return;
        }
        self.laps = Some(laps);
        self.lights
            .set_mesh(&array_mesh(&self.board.dots(&words(laps))));
    }
}
