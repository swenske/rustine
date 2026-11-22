//! What says the laps done (`rustine_game::lap_board`): a loop's gantry or
//! the velodrome's scoreboard, its frame, its banner and the panel's
//! lights, lit again only when the count changes and glowing by night as
//! by day.

use godot::builtin::{Color, Vector3};
use godot::classes::label_3d::DrawFlags;
use godot::classes::{Label3D, MeshInstance3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::lap_board::{BANNER, LapBoard, words};

use crate::convert::vector;
use crate::mesh::{array_mesh, glow_at, glowing, instance};

/// How many pixels high a letter is drawn, before it is sized in metres.
const FONT_PX: i32 = 64;

pub struct BoardView {
    pub root: Gd<Node3D>,
    board: LapBoard,
    /// The panel's lights, and how they glow.
    lights: Gd<MeshInstance3D>,
    glow: (Gd<StandardMaterial3D>, f32),
    laps: Option<u32>,
}

impl BoardView {
    pub fn new(board: &LapBoard, material: &Gd<StandardMaterial3D>) -> Self {
        let mut root = Node3D::new_alloc();
        root.set_position(vector(board.foot));
        root.set_rotation(Vector3::new(0.0, board.turn, 0.0));
        root.add_child(&instance(&board.mesh(), material));
        // The banner, in the light of the world as the rest.
        let (at, letter_m) = board.banner();
        let mut banner = Label3D::new_alloc();
        banner.set_position(vector(at));
        banner.set_font_size(FONT_PX);
        banner.set_pixel_size(letter_m / FONT_PX as f32);
        banner.set_draw_flag(DrawFlags::DOUBLE_SIDED, false);
        banner.set_modulate(Color::from_rgba8(0xff, 0xfb, 0xf4, 255));
        banner.set_draw_flag(DrawFlags::SHADED, true);
        banner.set_text(BANNER);
        root.add_child(&banner);
        // The lights: Rustine's orange, glowing.
        let glow = glowing([0.91, 0.44, 0.32, 1.0], [9.0, 1.9, 0.9]);
        let mut lights = MeshInstance3D::new_alloc();
        lights.set_material_override(&glow.0);
        root.add_child(&lights);
        Self {
            root,
            board: *board,
            lights,
            glow,
            laps: None,
        }
    }

    /// The laps the rider has done, and how bright what glows is (what
    /// painted colours are brought down by, `light::painted_dim`).
    pub fn show(&mut self, laps: u32, dim: f32) {
        glow_at(&mut self.glow.0, self.glow.1, dim);
        if self.laps == Some(laps) {
            return;
        }
        self.laps = Some(laps);
        self.lights
            .set_mesh(&array_mesh(&self.board.dots(&words(laps))));
    }
}
