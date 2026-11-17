//! The board that says the lap (`rustine_game::lap_board`): its frame, and
//! the lap written on its face, changed only when the lap does.

use godot::builtin::{Color, Vector3};
use godot::classes::label_3d::DrawFlags;
use godot::classes::{Label3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::lap_board::{Kind, LapBoard, words};

use crate::convert::vector;
use crate::mesh::instance;

/// How many pixels high a letter is drawn, before it is sized in metres.
const FONT_PX: i32 = 64;

pub struct BoardView {
    pub root: Gd<Node3D>,
    label: Gd<Label3D>,
    lap: u32,
}

impl BoardView {
    pub fn new(board: &LapBoard, material: &Gd<StandardMaterial3D>) -> Self {
        let mut root = Node3D::new_alloc();
        root.set_position(vector(board.foot));
        root.set_rotation(Vector3::new(0.0, board.turn, 0.0));
        root.add_child(&instance(&board.mesh(), material));
        let (face, letter_m) = board.face();
        let mut label = Label3D::new_alloc();
        label.set_position(vector(face));
        label.set_font_size(FONT_PX);
        label.set_pixel_size(letter_m / FONT_PX as f32);
        label.set_draw_flag(DrawFlags::DOUBLE_SIDED, false);
        let (ink, outline) = match board.kind {
            Kind::Town | Kind::Hanging { .. } => (Color::from_rgba8(0x2b, 0x2d, 0x42, 255), 0),
            Kind::Country => (Color::from_rgba8(0x3b, 0x26, 0x18, 255), 0),
            // Lit figures, as a scoreboard's.
            Kind::Scoreboard => (Color::from_rgba8(0xff, 0xb3, 0x2e, 255), 6),
        };
        label.set_modulate(ink);
        label.set_outline_size(outline);
        label.set_outline_modulate(Color::from_rgba8(0x60, 0x30, 0x00, 160));
        root.add_child(&label);
        Self {
            root,
            label,
            lap: 0,
        }
    }

    /// The lap the rider is on.
    pub fn show(&mut self, lap: u32) {
        if lap != self.lap {
            self.lap = lap;
            self.label.set_text(&words(lap));
        }
    }
}
