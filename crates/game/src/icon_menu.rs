//! The icons' menu of a ride: ▲ on the Ride's pad (Tab on the keyboard)
//! opens it, the cameras first then the signs to send (`camera::View`,
//! `rustine_net::ride::Emote`); the pad goes from one to the next as the
//! menu is drawn (a bar and a ring along, two rows also up and down), A
//! takes the one chosen, B or ▼ closes it, and it closes by itself when
//! nothing is pressed for a while. A camera taken leaves it open, to try
//! another; a sign sent closes it. Closed, it takes only ▲: the rest of
//! the pad is the ride's (B, which asks whether the ride is to end). The
//! mouse works it too: a click on its reminder opens it, a click on an
//! item takes it.

pub use rustine_net::ride::Emote;

use crate::camera::View;
use crate::hud_layout::Look;
use crate::nav::Move;

/// Seconds without a press before the menu closes by itself.
pub const CLOSES_AFTER_S: f32 = 8.0;

/// What the menu holds, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    View(View),
    Emote(Emote),
}

/// The items: the cameras, then the signs.
pub fn items() -> Vec<Item> {
    View::ALL
        .into_iter()
        .map(Item::View)
        .chain(Emote::ALL.into_iter().map(Item::Emote))
        .collect()
}

/// How many cameras the two rows' look has over its signs.
const CAMERAS: usize = View::ALL.len();

/// What a press did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressed {
    /// Not the menu's: the ride's to take.
    Ride,
    /// The menu opened, moved or closed.
    Menu,
    /// The menu took an item.
    Took(Item),
}

/// The menu, open or not, and which item is chosen.
#[derive(Debug, Clone, Default)]
pub struct IconMenu {
    open: bool,
    at: usize,
    idle_s: f32,
}

impl IconMenu {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The item chosen.
    pub fn chosen(&self) -> usize {
        self.at
    }

    /// Opens it on the camera in use.
    pub fn open(&mut self, camera: View) {
        self.open = true;
        self.idle_s = 0.0;
        self.at = View::ALL.iter().position(|v| *v == camera).unwrap_or(0);
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// The mouse on the item `at`, the menu open: chosen, as the pad
    /// would have gone to it.
    pub fn point(&mut self, at: usize) {
        if self.open && at < items().len() {
            self.at = at;
            self.idle_s = 0.0;
        }
    }

    /// A move of the pad (or the keys), the menu drawn in `look`, the
    /// camera in use `camera`.
    pub fn press(&mut self, step: Move, look: Look, camera: View) -> Pressed {
        if !self.open {
            if step == Move::Up {
                self.open(camera);
                return Pressed::Menu;
            }
            return Pressed::Ride;
        }
        self.idle_s = 0.0;
        let count = items().len();
        let last = count - 1;
        match (step, look) {
            (Move::Back, _) => self.open = false,
            (Move::Accept, _) => {
                let item = items()[self.at];
                if matches!(item, Item::Emote(_)) {
                    self.open = false;
                }
                return Pressed::Took(item);
            }
            (Move::Left, _) => self.at = self.at.saturating_sub(1),
            (Move::Right, _) => self.at = (self.at + 1).min(last),
            // Two rows: up and down between them, the same column (the
            // last sign under the cameras beyond the signs).
            (Move::Down, Look::B) if self.at < CAMERAS => {
                self.at = CAMERAS + self.at.min(Emote::ALL.len() - 1);
            }
            (Move::Up, Look::B) if self.at >= CAMERAS => self.at -= CAMERAS,
            (Move::Down, _) => self.open = false,
            (Move::Up, _) | (Move::PrevTab | Move::NextTab, _) => {}
        }
        Pressed::Menu
    }

    /// `dt` seconds later: closed when nothing was pressed for a while.
    pub fn step(&mut self, dt: f32) {
        if self.open {
            self.idle_s += dt;
            if self.idle_s >= CLOSES_AFTER_S {
                self.open = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mouse_takes_the_item_it_points_at() {
        let mut menu = IconMenu::default();
        // Closed, there is nothing to point at.
        menu.point(7);
        assert_eq!(menu.chosen(), 0);
        menu.open(View::Behind);
        menu.point(7);
        assert_eq!(
            menu.press(Move::Accept, Look::A, View::Behind),
            Pressed::Took(items()[7])
        );
        // Beyond the last item: let go.
        menu.open(View::Behind);
        menu.point(99);
        assert_eq!(menu.chosen(), 0);
    }

    #[test]
    fn up_opens_it_on_the_camera_in_use_and_the_rest_is_the_ride_s() {
        let mut menu = IconMenu::default();
        assert_eq!(menu.press(Move::Back, Look::A, View::Side), Pressed::Ride);
        assert_eq!(menu.press(Move::Right, Look::A, View::Side), Pressed::Ride);
        assert_eq!(menu.press(Move::Up, Look::A, View::Side), Pressed::Menu);
        assert!(menu.is_open());
        assert_eq!(items()[menu.chosen()], Item::View(View::Side));
        // B closes it, and is not the ride's then.
        assert_eq!(menu.press(Move::Back, Look::A, View::Side), Pressed::Menu);
        assert!(!menu.is_open());
    }

    #[test]
    fn a_camera_taken_leaves_it_open_a_sign_sent_closes_it() {
        let mut menu = IconMenu::default();
        menu.open(View::Behind);
        menu.press(Move::Right, Look::A, View::Behind);
        assert_eq!(
            menu.press(Move::Accept, Look::A, View::Behind),
            Pressed::Took(Item::View(View::Close))
        );
        assert!(menu.is_open());
        for _ in 0..View::ALL.len() {
            menu.press(Move::Right, Look::A, View::Close);
        }
        assert_eq!(
            menu.press(Move::Accept, Look::A, View::Close),
            Pressed::Took(Item::Emote(Emote::Wave))
        );
        assert!(!menu.is_open());
    }

    #[test]
    fn the_pad_goes_as_the_menu_is_drawn() {
        let mut menu = IconMenu::default();
        // Along a bar or a ring: never beyond its ends; down closes.
        menu.open(View::Behind);
        menu.press(Move::Left, Look::C, View::Behind);
        assert_eq!(menu.chosen(), 0);
        for _ in 0..20 {
            menu.press(Move::Right, Look::C, View::Behind);
        }
        assert_eq!(menu.chosen(), items().len() - 1);
        menu.press(Move::Down, Look::A, View::Behind);
        assert!(!menu.is_open());
        // Two rows: down to the sign under the camera, up again.
        menu.open(View::Front);
        menu.press(Move::Down, Look::B, View::Front);
        assert_eq!(items()[menu.chosen()], Item::Emote(Emote::Phew));
        menu.press(Move::Up, Look::B, View::Front);
        assert_eq!(items()[menu.chosen()], Item::View(View::Front));
        // The last camera has no sign under it: the last one.
        menu.open(View::Orbit);
        menu.press(Move::Down, Look::B, View::Orbit);
        assert_eq!(items()[menu.chosen()], Item::Emote(Emote::Cheers));
        menu.press(Move::Up, Look::B, View::Orbit);
        menu.open(View::Front);
        // Down from the second row closes it.
        menu.press(Move::Down, Look::B, View::Front);
        menu.press(Move::Down, Look::B, View::Front);
        assert!(!menu.is_open());
    }

    #[test]
    fn left_alone_it_closes() {
        let mut menu = IconMenu::default();
        menu.open(View::Behind);
        menu.step(CLOSES_AFTER_S - 1.0);
        menu.press(Move::Right, Look::A, View::Behind);
        menu.step(CLOSES_AFTER_S - 1.0);
        assert!(menu.is_open());
        menu.step(1.5);
        assert!(!menu.is_open());
    }
}
