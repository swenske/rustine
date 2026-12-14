//! Looking a route over: the bar that stands for the ride's figures
//! (`rustine_game::hud::InspectBar`): play or pause and the paces, 1× to
//! 5×, each a click away, then the road's slope (on the track, the laps),
//! the distance in metres and the height; paused on a road somewhere on
//! Earth, under it, where the rider is (its latitude and longitude, a
//! click copies them) and maps of the world to open there
//! (OpenStreetMap, Google Maps, Street View, and in France and Spain the
//! IGN's). At the top in the middle, or at the bottom where the map or
//! the profile stands there.

use std::cell::Cell;
use std::rc::Rc;

use godot::builtin::{Side, Vector2};
use godot::classes::control::{CursorShape, MouseFilter};
use godot::classes::{
    Control, HBoxContainer, InputEvent, InputEventMouseButton, Label, PanelContainer, StyleBoxFlat,
};
use godot::global::MouseButton;
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::hud::InspectBar;
use rustine_game::hud_layout::{Frame, MARGIN_Y};
use rustine_game::i18n::t;
use rustine_game::inspect::{Ask, Map};

use crate::hud_kit::{
    ON_COLOUR, PANEL_ALPHA, Slot, caption, centred, column, label, panel, row, rule, tint,
};
use crate::menus::ui::{ACCENT, QUIET, TEXT, rgb};

/// A button of the bar: words on a round patch, lit while it plays or
/// for the pace taken.
struct Button {
    root: Gd<PanelContainer>,
    look: Gd<StyleBoxFlat>,
    words: Gd<Label>,
    lit: Option<bool>,
}

impl Button {
    /// A button that asks `ask` when clicked.
    fn new(size: i32, clicked: &Rc<Cell<Option<Ask>>>, ask: Ask) -> Self {
        let mut look = StyleBoxFlat::new_gd();
        look.set_corner_radius_all(999);
        look.set_content_margin(Side::LEFT, 14.0);
        look.set_content_margin(Side::RIGHT, 14.0);
        look.set_content_margin(Side::TOP, 4.0);
        look.set_content_margin(Side::BOTTOM, 4.0);
        let mut root = PanelContainer::new_alloc();
        root.add_theme_stylebox_override("panel", &look);
        root.set_mouse_filter(MouseFilter::STOP);
        root.set_default_cursor_shape(CursorShape::POINTING_HAND);
        let words = label(size, TEXT, true);
        root.add_child(&words);
        let clicked = clicked.clone();
        root.signals()
            .gui_input()
            .connect(move |event: Gd<InputEvent>| {
                if let Ok(click) = event.try_cast::<InputEventMouseButton>()
                    && click.get_button_index() == MouseButton::LEFT
                    && click.is_pressed()
                {
                    clicked.set(Some(ask));
                }
            });
        Self {
            root,
            look,
            words,
            lit: None,
        }
    }

    /// Shows `words`, lit or not: Godot told only what has changed.
    fn show(&mut self, words: &str, lit: bool) {
        self.words.set_text(words);
        if self.lit != Some(lit) {
            self.look
                .set_bg_color(rgb(if lit { ACCENT } else { QUIET }));
            tint(&mut self.words, rgb(if lit { ON_COLOUR } else { TEXT }));
            self.lit = Some(lit);
        }
    }
}

pub struct InspectView {
    root: Gd<PanelContainer>,
    play: Button,
    paces: Vec<Button>,
    figures: Gd<HBoxContainer>,
    slots: Vec<Slot>,
    /// Paused somewhere on Earth: where, and the maps of the world.
    maps: Gd<HBoxContainer>,
    coordinates: Gd<Label>,
    copy: Button,
    /// The coordinates copied last: the button says so while they are
    /// those shown.
    copied: Option<String>,
    /// A button a map, shown where the place has it.
    map_buttons: Vec<(Map, Button)>,
    clicked: Rc<Cell<Option<Ask>>>,
    /// The widest it has been since shown: figures whose digits change
    /// do not move it.
    widest: f32,
}

impl InspectView {
    /// The bar, under `parent`, hidden until a route is looked over.
    pub fn new(parent: &mut Gd<Control>) -> Self {
        let clicked: Rc<Cell<Option<Ask>>> = Rc::default();
        let mut root = panel(PANEL_ALPHA, (24.0, 12.0));
        let mut line = centred(row(16));
        let mut title = caption(t("hud.inspect_title"), 15);
        title.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        line.add_child(&title);
        let play = Button::new(24, &clicked, Ask::Toggle);
        line.add_child(&play.root);
        let mut paces_row = row(6);
        let paces: Vec<Button> = (0..rustine_game::inspect::PACES.len())
            .map(|k| {
                let button = Button::new(22, &clicked, Ask::Pace(k));
                paces_row.add_child(&button.root);
                button
            })
            .collect();
        line.add_child(&paces_row);
        line.add_child(&rule(true));
        let figures = row(28);
        line.add_child(&figures);
        let mut both = column(10);
        both.add_child(&line);
        let mut maps = centred(row(10));
        let mut see = caption(t("hud.inspect_maps"), 13);
        see.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        maps.add_child(&see);
        let mut coordinates = label(13, TEXT, false);
        coordinates.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        maps.add_child(&coordinates);
        let mut copy = Button::new(16, &clicked, Ask::Copy);
        copy.show(t("hud.inspect_copy"), false);
        maps.add_child(&copy.root);
        maps.add_child(&rule(true));
        let mut map_buttons = Vec::new();
        for (map, words) in [
            (Map::OpenStreetMap, t("hud.inspect_osm")),
            (Map::GoogleMaps, t("hud.inspect_google_maps")),
            (Map::StreetView, t("hud.inspect_street_view")),
            (Map::Agency, t("hud.inspect_agency")),
        ] {
            let mut button = Button::new(16, &clicked, Ask::Map(map));
            button.show(words, false);
            maps.add_child(&button.root);
            map_buttons.push((map, button));
        }
        maps.set_visible(false);
        both.add_child(&maps);
        root.add_child(&both);
        root.set_visible(false);
        parent.add_child(&root);
        Self {
            root,
            play,
            paces,
            figures,
            slots: Vec::new(),
            maps,
            coordinates,
            copy,
            copied: None,
            map_buttons,
            clicked,
            widest: 0.0,
        }
    }

    /// Shows `bar` on a screen `units` big in the HUD's units, each unit
    /// `scale` pixels, clear of the elements' `frames` where it can: its
    /// frame, when shown.
    pub fn show(
        &mut self,
        bar: Option<&InspectBar>,
        units: Vector2,
        scale: f32,
        frames: &[Frame],
    ) -> Option<Frame> {
        self.root.set_visible(bar.is_some());
        let Some(bar) = bar else {
            self.widest = 0.0;
            return None;
        };
        self.play
            .show(if bar.playing { "⏸" } else { "▶" }, bar.playing);
        for (k, (button, words)) in self.paces.iter_mut().zip(&bar.paces).enumerate() {
            button.show(words, k == bar.pace);
        }
        while self.slots.len() < bar.figures.len() {
            let slot = Slot::new(30, 13, false);
            self.figures.add_child(&slot.root);
            self.slots.push(slot);
        }
        for (k, slot) in self.slots.iter_mut().enumerate() {
            let figure = bar.figures.get(k);
            slot.root.set_visible(figure.is_some());
            if let Some(figure) = figure {
                slot.show(figure);
            }
        }
        let somewhere = bar.coordinates.is_some();
        if self.maps.is_visible() != somewhere {
            self.maps.set_visible(somewhere);
        }
        if let Some(coordinates) = &bar.coordinates {
            if self.coordinates.get_text().to_string() != *coordinates {
                self.coordinates.set_text(coordinates);
            }
            let copied = self.copied.as_ref() == Some(coordinates);
            self.copy.show(
                t(if copied {
                    "hud.inspect_copied"
                } else {
                    "hud.inspect_copy"
                }),
                copied,
            );
        }
        for (map, button) in &mut self.map_buttons {
            let shown = bar.maps.contains(map);
            if button.root.is_visible() != shown {
                button.root.set_visible(shown);
            }
        }
        let mut wanted = self.root.get_combined_minimum_size();
        self.widest = self.widest.max(wanted.x);
        wanted.x = self.widest;
        self.root.set_size(wanted);
        let x = (units.x - wanted.x) / 2.0;
        let at = |y: f32| Frame {
            x,
            y,
            w: wanted.x,
            h: wanted.y,
            scale: 1.0,
            inner: (wanted.x, wanted.y),
        };
        let top = at(MARGIN_Y);
        let clear = |frame: &Frame| {
            !frames.iter().any(|f| {
                f.x < frame.x + frame.w
                    && frame.x < f.x + f.w
                    && f.y < frame.y + frame.h
                    && frame.y < f.y + f.h
            })
        };
        let frame = if clear(&top) {
            top
        } else {
            at(units.y - MARGIN_Y - wanted.y)
        };
        self.root
            .set_position(Vector2::new(frame.x, frame.y) * scale);
        self.root.set_scale(Vector2::splat(scale));
        Some(frame)
    }

    /// What a click on the bar asked, since the last time: the place
    /// copied, the button says so.
    pub fn take_click(&mut self) -> Option<Ask> {
        let ask = self.clicked.take();
        if ask == Some(Ask::Copy) {
            self.copied = Some(self.coordinates.get_text().to_string());
        }
        ask
    }
}
