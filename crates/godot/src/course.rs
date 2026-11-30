//! What a ride on a route brings, made when the ride starts and gone
//! when it ends: the route's world, what lives along it, its cars, and
//! the sky over it. It comes ready from `rustine_game::prepare` and goes
//! into Godot a piece at a time ([`Placing`]).

use std::sync::Arc;
use std::time::Instant;

use godot::classes::Node3D;
use godot::obj::{Gd, NewAlloc};
use rustine_game::lap_board::LapBoard;
use rustine_game::life::Mover;
use rustine_game::prepare::Ready;
use rustine_game::solids::Solids;
use rustine_game::traffic::{Car, Network};
use rustine_world::Route;
use tracing::info;

use crate::clocks::Clocks;
use crate::lap_board::BoardView;
use crate::life::{Life, Models};
use crate::mesh::Materials;
use crate::rotors::Rotors;
use crate::sky::Sky;
use crate::smoke::Smoke;
use crate::traffic::Traffic;
use crate::world::{Building, Drawn};

pub struct Course {
    pub route: Arc<Route>,
    pub root: Gd<Node3D>,
    pub drawn: Drawn,
    pub life: Life,
    pub traffic: Traffic,
    pub sky: Sky,
    /// The smoke from its chimneys.
    pub smoke: Smoke,
    /// The board that says the lap, on a loop.
    pub board: Option<BoardView>,
    /// The rotors of its wind turbines.
    pub rotors: Rotors,
    /// The hands of its steeples' clocks.
    pub clocks: Clocks,
    /// What the camera keeps out of near the road.
    pub solids: Solids,
}

impl Course {
    /// The ride is over: all of it goes.
    pub fn free(self) {
        let mut root = self.root;
        root.queue_free();
    }
}

/// A route ready, on its way into Godot: its world first, a square of
/// ground at a time, then the rest at once.
pub struct Placing {
    route: Arc<Route>,
    building: Building,
    solids: Solids,
    movers: Vec<Mover>,
    network: Network,
    cars: Vec<Car>,
}

impl Placing {
    pub fn new(ready: Ready) -> Self {
        let Ready {
            route,
            mut world,
            movers,
            network,
            cars,
        } = ready;
        let solids = std::mem::take(&mut world.solids);
        Self {
            route,
            building: Building::new(world),
            solids,
            movers,
            network,
            cars,
        }
    }

    /// Puts more of it in, until `until`; true once the world is all in.
    pub fn step(&mut self, materials: &Materials, until: Instant) -> bool {
        self.building.step(materials, until)
    }

    /// How much of it is in, 0 to 1.
    pub fn share(&self) -> f32 {
        self.building.share()
    }

    /// Lets it go, unfinished: the ride was not wanted after all.
    pub fn free(self) {
        self.building.free();
    }

    /// The course, whole.
    pub fn finish(self, materials: &Materials, models: &Models) -> Course {
        let drawn = self.building.finish(&self.route, materials);
        let material = &materials.lit;
        let life = Life::of(self.movers, self.route.line.len() as u32, models);
        let traffic = Traffic::of(self.network, self.cars, models);
        let sky = Sky::new();
        let smoke = Smoke::new(self.route.line.len() as u32);
        let mut root = Node3D::new_alloc();
        root.add_child(&drawn.root);
        root.add_child(&life.root);
        root.add_child(&traffic.root);
        root.add_child(&sky.root);
        root.add_child(&smoke.root);
        let board = LapBoard::of_route(&self.route).map(|board| {
            info!("a lap board: {:?}, at {:.0}", board.kind, board.foot);
            BoardView::new(&board, material)
        });
        if let Some(board) = &board {
            root.add_child(&board.root);
        }
        let rotors = Rotors::of(&self.route, material);
        root.add_child(&rotors.root);
        let clocks = Clocks::of(&self.route, material);
        root.add_child(&clocks.node);
        Course {
            route: self.route,
            root,
            drawn,
            life,
            traffic,
            sky,
            smoke,
            board,
            rotors,
            clocks,
            solids: self.solids,
        }
    }
}
