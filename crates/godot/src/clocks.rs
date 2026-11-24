//! The hands of the steeples' clocks (`rustine_game::steeple`): one mesh
//! for all of a route's, made again every tenth of the world's minute.

use godot::classes::{MeshInstance3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::steeple::{Clock, clocks, hands, tick_of};
use rustine_world::Route;

use crate::mesh::array_mesh;

pub struct Clocks {
    pub node: Gd<MeshInstance3D>,
    clocks: Vec<Clock>,
    tick: Option<u32>,
}

impl Clocks {
    /// The clocks of `route`'s steeples, their hands drawn with
    /// `material`.
    pub fn of(route: &Route, material: &Gd<StandardMaterial3D>) -> Self {
        let mut node = MeshInstance3D::new_alloc();
        node.set_material_override(material);
        Self {
            node,
            clocks: clocks(route),
            tick: None,
        }
    }

    /// Their hands at `hour` of the world's day.
    pub fn show(&mut self, hour: f32) {
        let tick = tick_of(hour);
        if self.clocks.is_empty() || self.tick == Some(tick) {
            return;
        }
        self.tick = Some(tick);
        self.node.set_mesh(&array_mesh(&hands(&self.clocks, hour)));
    }
}
