//! The menus, drawn: `rustine_game::menus::Menus` says which screen is up
//! and what it holds; here its card is built, again whenever what it
//! shows changes, and what the player does with it is queued as
//! [`Action`]s for the game to take in.

pub mod screens;
pub mod ui;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use godot::builtin::Vector2;
use godot::classes::{CanvasLayer, Control};
use godot::obj::{Gd, NewAlloc};
use rustine_game::config::SortBy;
use rustine_game::i18n::Lang;
use rustine_game::menus::Screen;
use rustine_game::menus::locker::Part;
use rustine_game::menus::settings::{Change, Tab};

use self::screens::Context;
use self::ui::{Actions, Card, full};

/// A field the player types in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Server,
    Code,
    Username,
    DisplayName,
    Email,
    Password,
    PasswordAgain,
    Message,
}

/// What the player did on a card.
#[derive(Debug, Clone)]
pub enum Action {
    Typed(Field, String),
    Focused(Field),
    /// Asks the server typed who it is.
    CheckServer,
    /// Picks the instance of the directory at this place.
    Pick(usize),
    /// Types an address rather than choose from the list, or back to it.
    OtherServer(bool),
    TryWithoutAccount,
    Show(Screen),
    Login,
    Setup,
    Register,
    Resend,
    /// The page of the server's website to set a new password.
    Forgot,
    /// The rides to ride: the velodrome (none), or a route's file.
    Ride(Option<PathBuf>),
    Sort(SortBy),
    /// Back from the choice of a road.
    BackFromRoutes,
    /// Not waiting for the route that loads.
    StopLoading,
    OpenRoutesFolder,
    Quit,
    LogOut,
    Administration,
    OpenRide(i64),
    Settings(Tab),
    Logs,
    Language(Lang),
    /// The locker: a part's colour, the weight, keep it, back.
    Colour(Part, u32),
    Weight(f32),
    SaveLocker,
    BackToMenu,
    /// The settings: a page, a change, Strava, back.
    Tab(Tab),
    Change(Change),
    LinkStrava,
    StopWaiting,
    Unlink,
    StravaAuto(bool),
    Position(bool),
    LeaveSettings,
    /// A ride looked at: back, delete (asked, then said), to Strava, its
    /// page there, its file, a site's page to hand the file to.
    CloseRide,
    ConfirmDelete(bool),
    DeleteRide,
    SendStrava,
    ViewStrava,
    SaveRide,
    Open(&'static str),
    /// The update: install it (again), later, start the new game, or
    /// offer again the one put off.
    Install,
    Later,
    Restart,
    UpdateAgain,
}

impl Action {
    /// Whether the card is to be built again after it: not for what is
    /// typed, which the field shows already.
    fn changes_the_card(&self) -> bool {
        !matches!(
            self,
            Action::Typed(..)
                | Action::Focused(_)
                | Action::Weight(_)
                | Action::Change(Change::Difficulty(_))
        )
    }
}

pub struct MenusView {
    pub layer: Gd<CanvasLayer>,
    root: Gd<Control>,
    card: Option<Card>,
    pub actions: Actions,
    /// What the card was built from: built again when it changes.
    built: Option<u64>,
    /// The field the player was typing in, to give it back its focus.
    focused: Option<Field>,
    fields: Vec<(Field, Gd<godot::classes::LineEdit>)>,
}

impl MenusView {
    pub fn new() -> Self {
        let mut layer = CanvasLayer::new_alloc();
        let mut root = full();
        root.set_theme(&ui::theme());
        layer.add_child(&root);
        Self {
            layer,
            root,
            card: None,
            actions: Actions::default(),
            built: None,
            focused: None,
            fields: Vec::new(),
        }
    }

    /// What the player did since the last frame.
    pub fn take(&mut self) -> Vec<Action> {
        let taken: Vec<Action> = std::mem::take(&mut *self.actions.borrow_mut());
        for action in &taken {
            if action.changes_the_card() {
                self.built = None;
            }
            if let Action::Focused(field) = action {
                self.focused = Some(*field);
            }
        }
        taken
    }

    /// Shows the card of the screen up, in a picture `size` big; nothing
    /// during a ride.
    pub fn show(&mut self, context: &Context, size: Vector2) {
        let riding = context.menus.screen == Screen::Ride;
        self.layer.set_visible(!riding);
        if riding {
            return;
        }
        let mut hasher = DefaultHasher::new();
        context.signature().hash(&mut hasher);
        (size.x as i32, size.y as i32).hash(&mut hasher);
        let signature = hasher.finish();
        if self.built != Some(signature) {
            if let Some(card) = self.card.take() {
                let mut old = card.root;
                old.queue_free();
            }
            self.fields.clear();
            let mut card = screens::card(context, &self.actions, &mut self.fields);
            self.root.add_child(&card.root);
            card.place(size);
            self.card = Some(card);
            self.built = Some(signature);
            // Back where the player was typing.
            if let Some((_, edit)) = self
                .fields
                .iter_mut()
                .find(|(field, _)| Some(*field) == self.focused)
            {
                edit.grab_focus();
                let end = edit.get_text().len() as i32;
                edit.set_caret_column(end);
            }
        } else if let Some(card) = &mut self.card {
            card.place(size);
        }
    }
}
