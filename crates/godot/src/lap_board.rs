//! What says the laps done (`rustine_game::lap_board`): a loop's gantry,
//! its frame, its banner and the panel's lights, lit again only when the
//! count changes and glowing by night as by day; the velodrome's
//! scoreboard, its lit figures.

use godot::builtin::{Color, Vector3};
use godot::classes::label_3d::DrawFlags;
use godot::classes::{Label3D, MeshInstance3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::lap_board::{BANNER, Kind, LapBoard, words};

use crate::convert::vector;
use crate::mesh::{array_mesh, glow_at, glowing, instance};

/// How many pixels high a letter is drawn, before it is sized in metres.
const FONT_PX: i32 = 64;

/// What writes the laps.
enum Writing {
    /// The scoreboard's figures.
    Figures(Gd<Label3D>),
    /// The panel's lights, and how they glow.
    Lights {
        board: LapBoard,
        node: Gd<MeshInstance3D>,
        glow: (Gd<StandardMaterial3D>, f32),
    },
}

pub struct BoardView {
    pub root: Gd<Node3D>,
    writing: Writing,
    laps: Option<u32>,
}

/// A label of `letter_m` high letters at `at`, in `ink`.
fn label(at: glam::Vec3, letter_m: f32, ink: Color) -> Gd<Label3D> {
    let mut label = Label3D::new_alloc();
    label.set_position(vector(at));
    label.set_font_size(FONT_PX);
    label.set_pixel_size(letter_m / FONT_PX as f32);
    label.set_draw_flag(DrawFlags::DOUBLE_SIDED, false);
    label.set_modulate(ink);
    label
}

impl BoardView {
    pub fn new(board: &LapBoard, material: &Gd<StandardMaterial3D>) -> Self {
        let mut root = Node3D::new_alloc();
        root.set_position(vector(board.foot));
        root.set_rotation(Vector3::new(0.0, board.turn, 0.0));
        root.add_child(&instance(&board.mesh(), material));
        let writing = match board.kind {
            Kind::Gantry { .. } => {
                // The banner, in the light of the world as the rest.
                if let Some((at, letter_m)) = board.banner() {
                    let mut banner = label(at, letter_m, Color::from_rgba8(0xff, 0xfb, 0xf4, 255));
                    banner.set_draw_flag(DrawFlags::SHADED, true);
                    banner.set_text(BANNER);
                    root.add_child(&banner);
                }
                // The lights: Rustine's orange, glowing.
                let glow = glowing([0.91, 0.44, 0.32, 1.0], [9.0, 1.9, 0.9]);
                let mut node = MeshInstance3D::new_alloc();
                node.set_material_override(&glow.0);
                root.add_child(&node);
                Writing::Lights {
                    board: *board,
                    node,
                    glow,
                }
            }
            Kind::Scoreboard => {
                let (face, letter_m) = board.face();
                // Lit figures, as a scoreboard's.
                let mut figures = label(face, letter_m, Color::from_rgba8(0xff, 0xb3, 0x2e, 255));
                figures.set_outline_size(6);
                figures.set_outline_modulate(Color::from_rgba8(0x60, 0x30, 0x00, 160));
                root.add_child(&figures);
                Writing::Figures(figures)
            }
        };
        Self {
            root,
            writing,
            laps: None,
        }
    }

    /// The laps the rider has done, and how bright what glows is (what
    /// painted colours are brought down by, `light::painted_dim`).
    pub fn show(&mut self, laps: u32, dim: f32) {
        if let Writing::Lights { glow, .. } = &mut self.writing {
            glow_at(&mut glow.0, glow.1, dim);
        }
        if self.laps == Some(laps) {
            return;
        }
        self.laps = Some(laps);
        match &mut self.writing {
            Writing::Figures(figures) => figures.set_text(&words(laps)),
            Writing::Lights { board, node, .. } => {
                node.set_mesh(&array_mesh(&board.dots(&words(laps))));
            }
        }
    }
}
