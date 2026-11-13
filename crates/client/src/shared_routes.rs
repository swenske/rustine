//! The routes the server shares (`rustine_game::shared_routes`): fetched
//! when a session starts, listed with this computer's.

use bevy::prelude::*;

use crate::Screen;
use crate::config::Config;
use crate::route::{Course, find_routes};
use crate::ui::Ui;

pub struct SharedRoutesPlugin;

impl Plugin for SharedRoutesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shared>()
            .add_systems(Startup, list_kept.after(find_routes))
            .add_systems(OnEnter(Screen::Routes), try_again)
            .add_systems(Update, (start, follow).chain());
    }
}

/// The server's routes, as a resource.
#[derive(Resource, Default, Deref, DerefMut)]
pub struct Shared(rustine_game::shared_routes::Shared);

/// At start, what was fetched from the server last used: there is no need
/// to be online to ride it.
pub fn list_kept(config: Res<Config>, mut shared: ResMut<Shared>, mut course: ResMut<Course>) {
    shared.list_kept(config.server.as_deref(), &mut course.found);
}

/// Fetches the routes when a session starts on a server that shares some.
fn start(ui: Res<Ui>, config: Res<Config>, mut shared: ResMut<Shared>, mut course: ResMut<Course>) {
    shared.start(
        ui.shares_routes(),
        config.server.as_deref(),
        config.token.as_deref(),
        &mut course.found,
    );
}

/// Shows how far fetching went, and lists what arrived.
fn follow(mut shared: ResMut<Shared>, mut course: ResMut<Course>) {
    let course = &mut *course;
    shared.follow(&mut course.found, &mut course.fetching);
}

/// A fetching that went wrong is tried again when the routes are looked at.
fn try_again(mut shared: ResMut<Shared>) {
    shared.try_again();
}
