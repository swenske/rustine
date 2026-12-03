//! What the game draws of its world, as one thing: the velodrome and who
//! lives around it, the light and the sky, the rain and the snow, the
//! rider, the others, the camera, the sound, the HUD. The game makes it
//! once a player is in (or at once for a demo, a capture, a look at a
//! screen), and lets all of it go to put itself away, to change riders,
//! or as it ends; its menus, its devices and what it asks the server go
//! on without it.
//!
//! All of it hangs from one node, which goes with everything under it.
//! What a ride adds (its route's world, its pacers, the names painted on
//! its road) is the ride's, and goes with it, before this.

use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{Camera3D, MeshInstance3D, Node3D, StandardMaterial3D};
use godot::prelude::*;
use rustine_game::lap_board::LapBoard;
use rustine_game::season::Look;

use crate::big_screen::ScreenView;
use crate::company::Companions;
use crate::falling::Falling;
use crate::hud::HudView;
use crate::lap_board::BoardView;
use crate::life::{Life, Models};
use crate::light::Light;
use crate::mesh::Materials;
use crate::night::NightLights;
use crate::rider::Body;
use crate::rush::RushView;
use crate::sound::Sound;
use crate::together::Together;
use crate::world::Drawn;

pub struct Scenery {
    /// What all of it hangs from, under the game's node.
    pub root: Gd<Node3D>,
    /// What the world is lit with.
    pub materials: Materials,
    pub models: Models,
    /// What the riders are drawn with, and whether they show through what
    /// hides them now.
    pub riders: (Gd<StandardMaterial3D>, bool),
    /// The velodrome, its land and who walks around it: there always,
    /// hidden during a ride on a route.
    pub velodrome: (Drawn, Life),
    /// The velodrome's scoreboard, which says the lap, and its big screen.
    pub scoreboard: BoardView,
    pub big_screen: ScreenView,
    /// The rain and, in winter, the snow.
    pub falling: Falling,
    /// The bolts of lightning, one of each shape, shown while one strikes.
    pub bolts: Vec<Gd<MeshInstance3D>>,
    pub body: Body,
    pub light: Light,
    pub night_lights: NightLights,
    pub camera: Gd<Camera3D>,
    pub together: Together,
    pub companions: Companions,
    pub sound: Sound,
    /// What the cars' lamps glow with.
    pub car_lamps: [(Gd<StandardMaterial3D>, f32); 2],
    pub hud: HudView,
    /// The speed camera's blur.
    pub rush: RushView,
}

impl Scenery {
    /// The velodrome, in a season, with its scoreboard and its big screen.
    pub fn velodrome(materials: &Materials, look: Look) -> (Drawn, BoardView, ScreenView) {
        let mut drawn = Drawn::velodrome(materials, look);
        let board = BoardView::new(&LapBoard::velodrome(), &materials.lit);
        drawn.root.add_child(&board.root);
        let screen = ScreenView::new(&materials.lit);
        drawn.root.add_child(&screen.root);
        (drawn, board, screen)
    }

    /// The velodrome made again in `look` (another season), shown or not
    /// as the one it replaces.
    pub fn velodrome_in(&mut self, look: Look) {
        let (mut drawn, board, screen) = Self::velodrome(&self.materials, look);
        let old = &mut self.velodrome.0;
        drawn.root.set_visible(old.root.is_visible());
        self.root.add_child(&drawn.root);
        let mut gone = std::mem::replace(old, drawn).root;
        gone.queue_free();
        self.scoreboard = board;
        self.big_screen = screen;
    }

    /// The bolts of lightning, one of each shape, glowing: seen through
    /// the rain's haze, hidden until one strikes.
    pub fn bolts(shapes: u32, mut add: impl FnMut(&Gd<MeshInstance3D>)) -> Vec<Gd<MeshInstance3D>> {
        let (mut glow, _) = crate::mesh::glowing([0.85, 0.9, 1.0, 1.0], [16.0, 17.0, 20.0]);
        glow.set_flag(godot::classes::base_material_3d::Flags::DISABLE_FOG, true);
        (0..shapes)
            .map(|shape| {
                let mut node = MeshInstance3D::new_alloc();
                node.set_mesh(&crate::mesh::array_mesh(&rustine_game::weather::bolt(
                    shape,
                )));
                node.set_material_override(&glow);
                node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
                node.set_visible(false);
                add(&node);
                node
            })
            .collect()
    }

    /// Lets all of it go: the nodes with the one they hang from, the rest
    /// as it is dropped. Each part is named, so that one added is thought
    /// of here: one that does not hang from the root would stay.
    pub fn free(self) {
        let Self {
            mut root,
            materials: _,
            models: _,
            riders: _,
            velodrome: _,
            scoreboard: _,
            big_screen: _,
            falling: _,
            bolts: _,
            body: _,
            light: _,
            night_lights: _,
            camera: _,
            together: _,
            companions: _,
            sound: _,
            car_lamps: _,
            hud: _,
            rush: _,
        } = self;
        root.queue_free();
    }
}

/// What the game holds, for the log: its nodes (those out of the tree
/// apart), its objects, and the video memory it uses (`--rebuild-world`).
#[cfg(debug_assertions)]
pub fn held() -> String {
    use godot::classes::Performance;
    use godot::classes::performance::Monitor;
    let p = Performance::singleton();
    format!(
        "{} nodes ({} out of the tree), {} objects, {} resources, video memory {:.0} MB",
        p.get_monitor(Monitor::OBJECT_NODE_COUNT),
        p.get_monitor(Monitor::OBJECT_ORPHAN_NODE_COUNT),
        p.get_monitor(Monitor::OBJECT_COUNT),
        p.get_monitor(Monitor::OBJECT_RESOURCE_COUNT),
        p.get_monitor(Monitor::RENDER_VIDEO_MEM_USED) / 1e6,
    )
}
