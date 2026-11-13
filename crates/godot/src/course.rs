//! What a ride on a route brings, made when the ride starts and gone
//! when it ends: the route's world, what lives along it, its cars, and
//! the sky over it.

use std::path::Path;
use std::sync::Arc;

use godot::classes::{Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::route::{self as roads};
use rustine_world::Route;
use tracing::warn;

use crate::life::{Life, Models};
use crate::sky::Sky;
use crate::traffic::Traffic;
use crate::world::Drawn;

pub struct Course {
    pub route: Arc<Route>,
    pub root: Gd<Node3D>,
    pub drawn: Drawn,
    pub life: Life,
    pub traffic: Traffic,
    pub sky: Sky,
}

impl Course {
    pub fn new(route: Arc<Route>, material: &Gd<StandardMaterial3D>, models: &Models) -> Self {
        let mut root = Node3D::new_alloc();
        let drawn = Drawn::route(&route, material);
        let life = Life::route(&route, models);
        let traffic = Traffic::of(route.clone(), models);
        let sky = Sky::new();
        root.add_child(&drawn.root);
        root.add_child(&life.root);
        root.add_child(&traffic.root);
        root.add_child(&sky.root);
        Self {
            route,
            root,
            drawn,
            life,
            traffic,
            sky,
        }
    }

    /// The ride is over: all of it goes.
    pub fn free(self) {
        let mut root = self.root;
        root.queue_free();
    }
}

/// The route of a file (or of a name of the routes directory's); none,
/// with a word in the log, when it cannot be read: the velodrome is still
/// there to ride.
pub fn open(asked: &Path) -> Option<Arc<Route>> {
    let found = roads::routes_dir()
        .map(|dir| roads::find(&dir))
        .unwrap_or_default();
    let path = roads::named(asked, &found);
    match roads::read(&path) {
        Ok(route) => Some(Arc::new(route)),
        Err(e) => {
            warn!("route {}: {e}", path.display());
            None
        }
    }
}
