//! The icons' menu of a ride (`rustine_game::icon_menu`): its reminder
//! (▲ and what it opens), placed as the player put it; the menu, open, in
//! its look (A, a bar over the reminder; B, two rows, the cameras over
//! the signs; C, a ring round the rider); the camera taken, said for a
//! moment; a sign sent, rising from the rider and fading. The mouse works
//! it too: a click on the reminder opens the menu (or closes it), a click
//! on an item takes it.

use std::cell::Cell as Shared;
use std::rc::Rc;

use godot::builtin::{Color, Vector2};
use godot::classes::control::{CursorShape, MouseFilter};
use godot::classes::{
    Control, InputEvent, InputEventMouseButton, Label, PanelContainer, StyleBoxFlat,
};
use godot::global::MouseButton;
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::camera::View;
use rustine_game::hud_layout::Look;
use rustine_game::i18n::t;
use rustine_game::icon_menu::Emote;
use rustine_game::icon_menu::{IconMenu, Item, items};
use rustine_game::tr;

use crate::hud_kit::{area, caption, centred, column, empty, label, line, panel, quiet, row};
use crate::menus::ui::{ACCENT, INK, QUIET, SOFT, TEXT, rgb, rgba};

/// A cell of the bar and the rows, and of the ring.
const CELL: f32 = 84.0;
const RING_CELL: f32 = 80.0;
/// The ring: its middle (where the rider is, in the HUD's units) and
/// radius.
pub const RING_CENTRE: Vector2 = Vector2::new(960.0, 700.0);
const RING_RADIUS: f32 = 285.0;
/// How long the camera taken is said, and a sign rises, seconds.
const TOAST_S: f32 = 2.2;
const FLIGHT_S: f32 = 2.4;

/// The menu's two groups: their names, where each starts among the
/// items, and how many it holds.
fn groups_of_items() -> [(&'static str, usize, usize); 2] {
    let cameras = View::ALL.len();
    [
        (t("hud.menu_cameras"), 0, cameras),
        (t("hud.menu_signs"), cameras, items().len() - cameras),
    ]
}

/// A camera's picture: the rider seen from above (a bike and a head), and
/// where the camera stands, its eye towards the rider. Drawn in a square
/// of 48, `side` big.
pub fn camera_icon(view: View, side: f32, colour: Color) -> Gd<Control> {
    let mut holder = area(side, side);
    let k = side / 48.0;
    let width = 2.4 * k;
    let at = |x: f32, y: f32| Vector2::new(x * k, y * k);
    let mut stroke = |points: &[Vector2]| {
        holder.add_child(&line(points, width, colour));
    };
    let rider = |dx: f32, dy: f32, s: f32| {
        let p = move |x: f32, y: f32| ((x - 24.0) * s + 24.0 + dx, (y - 24.0) * s + 24.0 + dy);
        let head: Vec<(f32, f32)> = (0..=16)
            .map(|i| {
                let a = i as f32 / 16.0 * std::f32::consts::TAU;
                p(24.0 + 3.2 * a.cos(), 23.0 + 3.2 * a.sin())
            })
            .collect();
        vec![
            vec![p(24.0, 15.0), p(24.0, 34.0)],
            vec![p(19.5, 17.0), p(28.5, 17.0)],
            head,
        ]
    };
    let rect = |x: f32, y: f32, w: f32, h: f32| {
        vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)]
    };
    let circle = |cx: f32, cy: f32, r: f32| -> Vec<(f32, f32)> {
        (0..=14)
            .map(|i| {
                let a = i as f32 / 14.0 * std::f32::consts::TAU;
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    };
    let mut shapes: Vec<Vec<(f32, f32)>> = Vec::new();
    match view {
        View::Behind => {
            shapes.extend(rider(0.0, -5.0, 1.0));
            shapes.push(rect(19.5, 38.0, 9.0, 6.5));
            shapes.push(vec![(21.0, 38.0), (17.0, 31.0)]);
            shapes.push(vec![(27.0, 38.0), (31.0, 31.0)]);
        }
        View::Close => {
            shapes.extend(rider(0.0, -5.0, 1.3));
            shapes.push(rect(19.5, 37.0, 9.0, 6.5));
            shapes.push(vec![(21.0, 37.0), (19.5, 34.5)]);
            shapes.push(vec![(27.0, 37.0), (28.5, 34.5)]);
        }
        View::Speed => {
            // Very close behind, and the world streaming past.
            shapes.extend(rider(0.0, -7.0, 1.4));
            shapes.push(rect(19.5, 38.5, 9.0, 6.0));
            shapes.push(vec![(21.0, 38.5), (20.0, 36.0)]);
            shapes.push(vec![(27.0, 38.5), (28.0, 36.0)]);
            for (x0, y0, x1, y1) in [
                (9.0, 6.0, 13.0, 16.0),
                (5.0, 16.0, 10.0, 27.0),
                (39.0, 6.0, 35.0, 16.0),
                (43.0, 16.0, 38.0, 27.0),
            ] {
                shapes.push(vec![(x0, y0), (x1, y1)]);
            }
        }
        View::Side => {
            shapes.extend(rider(7.0, 0.0, 1.0));
            shapes.push(rect(3.0, 19.5, 6.5, 9.0));
            shapes.push(vec![(9.5, 21.0), (17.5, 16.5)]);
            shapes.push(vec![(9.5, 27.0), (17.5, 31.5)]);
        }
        View::Front => {
            shapes.extend(rider(0.0, 7.0, 1.0));
            shapes.push(rect(19.5, 3.0, 9.0, 6.5));
            shapes.push(vec![(21.0, 9.5), (17.0, 16.5)]);
            shapes.push(vec![(27.0, 9.5), (31.0, 16.5)]);
        }
        View::Drone => {
            shapes.extend(rider(-5.0, 6.0, 1.0));
            shapes.push(vec![(31.0, 8.0), (39.0, 16.0)]);
            shapes.push(vec![(39.0, 8.0), (31.0, 16.0)]);
            for (cx, cy) in [(31.0, 8.0), (39.0, 8.0), (31.0, 16.0), (39.0, 16.0)] {
                shapes.push(circle(cx, cy, 2.6));
            }
            shapes.push(vec![(33.0, 19.0), (27.0, 25.0)]);
        }
        View::Orbit => {
            shapes.extend(rider(0.0, 0.0, 1.0));
            let ring: Vec<(f32, f32)> = (0..=40)
                .map(|i| {
                    let a = 0.45 + i as f32 / 40.0 * 5.2;
                    (24.0 + 16.0 * a.cos(), 24.0 + 16.0 * a.sin())
                })
                .collect();
            shapes.push(ring);
            shapes.push(vec![(38.5, 6.5), (37.0, 13.5), (30.5, 11.5)]);
        }
    }
    for shape in shapes {
        let points: Vec<Vector2> = shape.iter().map(|(x, y)| at(*x, *y)).collect();
        stroke(&points);
    }
    holder
}

/// What the mouse asked of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    /// Its reminder: open it, or close it.
    Hint,
    /// One of its items, by its place in `items()`: take it.
    Item(usize),
}

/// Makes `control` take a click of the left button as `click`, the
/// pointer a hand over it.
fn clickable(control: &mut Gd<PanelContainer>, clicked: &Rc<Shared<Option<Click>>>, click: Click) {
    control.set_mouse_filter(MouseFilter::STOP);
    control.set_default_cursor_shape(CursorShape::POINTING_HAND);
    let clicked = clicked.clone();
    control
        .signals()
        .gui_input()
        .connect(move |event: Gd<InputEvent>| {
            if let Ok(button) = event.try_cast::<InputEventMouseButton>()
                && button.get_button_index() == MouseButton::LEFT
                && button.is_pressed()
            {
                clicked.set(Some(click));
            }
        });
}

/// A cell of the menu: its panel, its look, the mark of the camera in use.
struct Cell {
    root: Gd<PanelContainer>,
    look: Gd<StyleBoxFlat>,
    in_use: Option<Gd<Label>>,
}

fn cell(item: Item, side: f32, round: bool, named: bool) -> Cell {
    let mut look = StyleBoxFlat::new_gd();
    look.set_bg_color(rgba(TEXT, 18));
    look.set_corner_radius_all(if round { (side / 2.0) as i32 } else { 14 });
    look.set_border_color(rgb(ACCENT));
    let mut root = PanelContainer::new_alloc();
    root.add_theme_stylebox_override("panel", &look);
    root.set_custom_minimum_size(Vector2::new(side, side));
    root.set_size(Vector2::new(side, side));
    root.set_pivot_offset(Vector2::new(side / 2.0, side / 2.0));
    let mut inside = centred(column(2));
    let mut in_use = None;
    match item {
        Item::View(view) => {
            let mut icon_row = centred(row(0));
            icon_row.add_child(&camera_icon(view, 42.0, rgb(TEXT)));
            inside.add_child(&icon_row);
            if named {
                let mut name = label(13, TEXT, false);
                name.set_text(t(view.name_key()));
                name.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
                inside.add_child(&name);
            }
            let mut mark = label(12, ACCENT, true);
            mark.set_text("●");
            mark.set_position(Vector2::new(side - 18.0, 2.0));
            root.add_child(&inside);
            root.add_child(&mark);
            in_use = Some(mark);
        }
        Item::Emote(emote) => {
            let mut glyph = label(42, TEXT, false);
            glyph.set_text(emote.glyph());
            glyph.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
            inside.add_child(&glyph);
            root.add_child(&inside);
        }
    }
    Cell {
        root: quiet(root),
        look,
        in_use,
    }
}

/// A key and what it does, at the menu's foot.
fn key(cap: &str, words: &str) -> Gd<godot::classes::HBoxContainer> {
    let mut pair = row(7);
    let mut capped = crate::hud_kit::patch(rgb(QUIET), 7, (7.0, 2.0));
    let mut letters = label(13, TEXT, true);
    letters.set_text(cap);
    capped.add_child(&letters);
    pair.add_child(&capped);
    let mut said = label(14, SOFT, false);
    said.set_text(words);
    pair.add_child(&said);
    pair
}

pub struct MenuView {
    /// The reminder, placed by the layout.
    pub hint: Gd<Control>,
    /// The menu, open, and its size in the HUD's units.
    pub menu: Gd<Control>,
    pub menu_size: Vector2,
    /// The panel of the bar and the rows, whose size is the menu's.
    shell: Option<Gd<PanelContainer>>,
    built: Option<Look>,
    cells: Vec<Cell>,
    /// The ring's words for the item chosen.
    chosen: Option<Gd<Label>>,
    /// The camera taken, said for a moment.
    pub toast: Gd<PanelContainer>,
    toast_words: Gd<Label>,
    toast_s: f32,
    /// A sign sent, rising.
    pub flying: Gd<Label>,
    flying_s: f32,
    /// How far it has risen, in the HUD's units.
    pub rise: f32,
    /// What the mouse clicked, until the game takes it.
    clicked: Rc<Shared<Option<Click>>>,
}

impl MenuView {
    pub fn new() -> Self {
        let clicked = Rc::new(Shared::new(None));
        let mut hint = panel(180, (8.0, 6.0));
        clickable(&mut hint, &clicked, Click::Hint);
        let mut pair = row(10);
        let mut capped = crate::hud_kit::patch(rgb(QUIET), 8, (8.0, 3.0));
        let mut up = label(14, TEXT, true);
        up.set_text("▲");
        capped.add_child(&up);
        pair.add_child(&capped);
        let mut words = label(16, TEXT, false);
        words.set_text(t("hud.menu_hint"));
        pair.add_child(&words);
        hint.add_child(&pair);
        let mut holder = quiet(Control::new_alloc());
        holder.add_child(&hint);
        let mut toast = crate::hud_kit::patch(rgba(INK, 230), 999, (24.0, 10.0));
        let toast_words = label(22, TEXT, false);
        toast.add_child(&toast_words);
        toast.set_visible(false);
        let mut flying = label(76, TEXT, false);
        flying.set_visible(false);
        Self {
            hint: holder,
            menu: quiet(Control::new_alloc()),
            menu_size: Vector2::ZERO,
            shell: None,
            built: None,
            cells: Vec::new(),
            chosen: None,
            toast,
            toast_words,
            toast_s: 0.0,
            flying,
            flying_s: 0.0,
            rise: 0.0,
            clicked,
        }
    }

    /// What the mouse clicked of the reminder or the menu, since the
    /// last time.
    pub fn take_click(&mut self) -> Option<Click> {
        self.clicked.take()
    }

    fn build(&mut self, look: Look) {
        empty(&mut self.menu);
        self.cells.clear();
        self.chosen = None;
        self.shell = None;
        let all = items();
        match look {
            Look::C => {
                // A ring round the rider: the cameras from low left up, the
                // signs from the top down to the right.
                let size = Vector2::new(
                    2.0 * RING_RADIUS + 2.0 * RING_CELL,
                    2.0 * RING_RADIUS + 2.0 * RING_CELL,
                );
                let centre = size / 2.0;
                let band = line(
                    &crate::hud_kit::arc(
                        centre,
                        RING_RADIUS,
                        (142.0f32).to_radians(),
                        (398.0f32).to_radians(),
                    ),
                    104.0,
                    rgba(INK, 200),
                );
                self.menu.add_child(&band);
                let gaps = (all.len() - 1) as f32;
                for (k, item) in all.iter().enumerate() {
                    let a = (152.0 + k as f32 * 236.0 / gaps).to_radians();
                    let at = centre + Vector2::new(a.cos(), a.sin()) * RING_RADIUS;
                    let mut c = cell(*item, RING_CELL, true, false);
                    clickable(&mut c.root, &self.clicked, Click::Item(k));
                    c.root
                        .set_position(at - Vector2::new(RING_CELL, RING_CELL) / 2.0);
                    self.menu.add_child(&c.root);
                    self.cells.push(c);
                }
                for (words, a) in [
                    (t("hud.menu_cameras"), 215.0f32),
                    (t("hud.menu_signs"), 325.0),
                ] {
                    let mut name = caption(words, 14);
                    name.add_theme_color_override("font_color", rgb(TEXT));
                    let at =
                        centre + Vector2::new(a.to_radians().cos(), a.to_radians().sin()) * 190.0;
                    name.set_position(at - Vector2::new(40.0, 10.0));
                    self.menu.add_child(&name);
                }
                let mut chosen = crate::hud_kit::patch(rgba(INK, 230), 999, (16.0, 6.0));
                let words = label(19, TEXT, true);
                chosen.add_child(&words);
                chosen.set_position(centre + Vector2::new(-90.0, -RING_RADIUS + 110.0));
                self.menu.add_child(&chosen);
                let mut foot = row(18);
                foot.add_child(&key("◀ ▶", t("hud.key_turn")));
                foot.add_child(&key("A", t("hud.key_take")));
                foot.add_child(&key("B", t("hud.key_close")));
                foot.set_position(centre + Vector2::new(-170.0, 165.0));
                self.menu.add_child(&foot);
                self.chosen = Some(words);
                self.menu_size = size;
            }
            Look::B => {
                let mut shell = panel(235, (20.0, 16.0));
                let mut inside = column(12);
                for (group, from, count) in groups_of_items() {
                    let mut line_of = row(12);
                    let mut name = caption(group, 13);
                    name.set_custom_minimum_size(Vector2::new(96.0, 0.0));
                    line_of.add_child(&name);
                    for (k, item) in all.iter().enumerate().skip(from).take(count) {
                        let mut c = cell(*item, CELL + 4.0, false, true);
                        clickable(&mut c.root, &self.clicked, Click::Item(k));
                        line_of.add_child(&c.root);
                        self.cells.push(c);
                    }
                    inside.add_child(&line_of);
                }
                let mut foot = centred(row(22));
                foot.add_child(&key("◀ ▶", t("hud.key_choose")));
                foot.add_child(&key("▼", t("hud.key_down")));
                foot.add_child(&key("A", t("hud.key_take")));
                foot.add_child(&key("B", t("hud.key_close")));
                inside.add_child(&foot);
                shell.add_child(&inside);
                self.menu.add_child(&shell);
                self.shell = Some(shell);
            }
            Look::A => {
                let mut shell = panel(235, (20.0, 14.0));
                let mut inside = column(12);
                let mut groups = row(20);
                for (k, (group, from, count)) in groups_of_items().into_iter().enumerate() {
                    if k == 1 {
                        groups.add_child(&crate::hud_kit::rule(true));
                    }
                    let mut stack = column(8);
                    stack.add_child(&caption(group, 13));
                    let mut cells = row(10);
                    for (k, item) in all.iter().enumerate().skip(from).take(count) {
                        let mut c = cell(*item, CELL, false, true);
                        clickable(&mut c.root, &self.clicked, Click::Item(k));
                        cells.add_child(&c.root);
                        self.cells.push(c);
                    }
                    stack.add_child(&cells);
                    groups.add_child(&stack);
                }
                inside.add_child(&groups);
                let mut foot = centred(row(22));
                foot.add_child(&key("◀ ▶", t("hud.key_choose")));
                foot.add_child(&key("A", t("hud.key_take")));
                foot.add_child(&key("B", t("hud.key_close")));
                inside.add_child(&foot);
                shell.add_child(&inside);
                self.menu.add_child(&shell);
                self.shell = Some(shell);
            }
        }
    }

    /// The menu as `menu` has it, in `look`, the camera in use `camera`;
    /// `dt` seconds later for what fades.
    pub fn show(&mut self, menu: &IconMenu, look: Look, camera: View, dt: f32) {
        if self.built != Some(look) {
            self.build(look);
            self.built = Some(look);
        }
        self.menu.set_visible(menu.is_open());
        let all = items();
        for (k, c) in self.cells.iter_mut().enumerate() {
            let lit = menu.is_open() && menu.chosen() == k;
            c.look.set_bg_color(if lit {
                rgba(ACCENT, 80)
            } else {
                rgba(TEXT, 18)
            });
            c.look.set_border_width_all(if lit { 3 } else { 0 });
            c.root.set_scale(if lit {
                Vector2::new(1.08, 1.08)
            } else {
                Vector2::ONE
            });
            if let Some(mark) = &mut c.in_use {
                mark.set_visible(all[k] == Item::View(camera));
            }
        }
        if let Some(words) = &mut self.chosen {
            words.set_text(&match all.get(menu.chosen()) {
                Some(Item::View(view)) => {
                    tr!("hud.camera_toast", name = t(view.name_key()))
                }
                Some(Item::Emote(emote)) => tr!("hud.send", sign = emote.glyph()),
                None => String::new(),
            });
        }
        if self.toast_s > 0.0 {
            self.toast_s -= dt;
            let fade = (self.toast_s / 0.4).clamp(0.0, 1.0);
            self.toast
                .set_modulate(Color::from_rgba(1.0, 1.0, 1.0, fade));
            self.toast.set_visible(self.toast_s > 0.0);
        }
        if self.flying_s > 0.0 {
            self.flying_s -= dt;
            let done = 1.0 - (self.flying_s / FLIGHT_S).clamp(0.0, 1.0);
            self.flying.set_modulate(Color::from_rgba(
                1.0,
                1.0,
                1.0,
                (1.0 - done).min(done * 8.0),
            ));
            self.rise = 300.0 * done;
            self.flying.set_visible(self.flying_s > 0.0);
        }
    }

    /// The camera taken: said for a moment.
    pub fn took(&mut self, view: View) {
        self.toast_words
            .set_text(&tr!("hud.camera_toast", name = t(view.name_key())));
        self.toast_s = TOAST_S;
        self.toast.set_visible(true);
    }

    /// A sign sent: rising from the rider.
    pub fn sent(&mut self, emote: Emote) {
        self.flying.set_text(emote.glyph());
        self.flying_s = FLIGHT_S;
        self.flying.set_visible(true);
    }

    /// The menu's size in the HUD's units, for placing it: its panel's,
    /// or the ring's.
    pub fn size(&self) -> Vector2 {
        match &self.shell {
            Some(shell) => shell.get_combined_minimum_size(),
            None => self.menu_size,
        }
    }
}
