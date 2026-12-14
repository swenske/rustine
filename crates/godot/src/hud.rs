//! What the rider sees while riding (`rustine_game::hud::Hud`, and what
//! the layout asks besides, `More`): the elements the player chose, each
//! where they put it and in its look (`rustine_game::hud_layout`: the
//! power and the figures, the time in each zone, who rides here, the map,
//! the profile, the last minutes' power and heart, the reminder of the
//! icons' menu, the sign of the devices), drawn at their own size and
//! scaled with the window; the
//! menu itself when open, the camera taken and the sign sent; and in the
//! middle, under what stands at the top, the brakes, a warm-up's laps,
//! the place just entered (a road
//! sign), and over what stands at the bottom, a session's strip (its
//! count of the last seconds large in the middle) and where the power
//! comes from without a trainer. Looking a route over, its bar
//! (`hud_inspect.rs`), the map, the profile and the icons' menu only. While the mouse's
//! pointer shows, "Terminer" in a free corner (`hud_end.rs`). The picture goes
//! dark at the end of a road. Read from three metres away, on a bike. In
//! the menus' look (`menus::ui`).

use godot::builtin::{Color, Rect2, Side, Vector2};
use godot::classes::control::LayoutPreset;
use godot::classes::text_server::AutowrapMode;
use godot::classes::{CanvasLayer, ColorRect, Control, Label, PanelContainer, StyleBoxFlat};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::camera::View;
use rustine_game::hud::{Hud, More};
use rustine_game::hud_layout::{Element, Frame, HEIGHT, Layout, Look, WIDTH, screen_of};
use rustine_game::icon_menu::Emote;
use rustine_game::icon_menu::IconMenu;

use crate::hud_devices::DevicesSign;
use crate::hud_end::EndView;
use crate::hud_figures::{FiguresView, ZonesView};
use crate::hud_histogram::HistogramView;
use crate::hud_inspect::InspectView;
use crate::hud_kit::{label, panel, quiet};
use crate::hud_map::{MapView, ProfileView};
use crate::hud_menu::{MenuView, RING_CENTRE};
use crate::hud_power::PowerView;
use crate::hud_riders::RidersView;
use crate::hud_session::SessionView;
pub use crate::hud_session::blocks_drawn;
use crate::menus::ui::{ACCENT, INK, TEXT, rgb, seen, theme};

/// How far from what stands at the top or the bottom the words in the
/// middle keep, in the HUD's units.
const CLEAR: f32 = 12.0;
/// About how high a session's strip is, in the HUD's units: what stands
/// beside it narrows it.
const SESSION_H: f32 = 120.0;

/// The HUD's elements, wherever they are drawn: over a ride, or on the
/// settings' picture of the screen.
pub struct Elements {
    pub figures: FiguresView,
    pub zones: ZonesView,
    pub riders: RidersView,
    pub map: MapView,
    pub profile: ProfileView,
    pub histogram: HistogramView,
    pub menu: MenuView,
    pub devices: DevicesSign,
}

impl Elements {
    /// The elements, under `root`.
    pub fn new(root: &mut Gd<Control>) -> Self {
        let elements = Self {
            figures: FiguresView::new(),
            zones: ZonesView::new(),
            riders: RidersView::new(),
            map: MapView::new(),
            profile: ProfileView::new(),
            histogram: HistogramView::new(),
            menu: MenuView::new(),
            devices: DevicesSign::new(),
        };
        for element in Element::ALL {
            root.add_child(&elements.root(element));
        }
        root.add_child(&elements.menu.menu);
        root.add_child(&elements.menu.toast);
        root.add_child(&elements.menu.flying);
        elements
    }

    /// The control an element is drawn in.
    pub fn root(&self, element: Element) -> Gd<Control> {
        match element {
            Element::Figures => self.figures.root.clone(),
            Element::Zones => self.zones.root.clone(),
            Element::Riders => self.riders.root.clone(),
            Element::Map => self.map.root.clone(),
            Element::Profile => self.profile.root.clone(),
            Element::Histogram => self.histogram.root.clone(),
            Element::Menu => self.menu.hint.clone(),
            Element::Devices => self.devices.root.clone(),
        }
    }

    /// Shows `hud` and `more` as `layout` says, on a screen `units` big in
    /// the HUD's units, each unit `scale` pixels; the menu as `menu` has
    /// it, `dt` seconds later; `inspecting`, the whole route's profile.
    /// The frames of the elements shown.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        hud: &Hud,
        more: &More,
        layout: &Layout,
        menu: &IconMenu,
        units: Vector2,
        scale: f32,
        dt: f32,
    ) -> Vec<Frame> {
        let mut shown = Vec::new();
        let inspecting = hud.inspect.is_some();
        let laid = layout.laid_on(units.x, units.y);
        for element in Element::ALL {
            let place = layout.place(element);
            let mut look = layout.look(element);
            let mut on = place.on;
            if inspecting {
                // Looking a route over: its bar for the ride's figures
                // (`InspectView`), the map, the whole route's profile to
                // click along, and the icons' menu's reminder (the
                // cameras); nothing else, so as to see the route.
                match element {
                    Element::Profile => {
                        look = Look::A;
                        on = true;
                    }
                    Element::Map => on = true,
                    // Its reminder: the cameras, as in a ride.
                    Element::Menu => {}
                    _ => on = false,
                }
            }
            let frame = if look == layout.look(element) {
                laid.frame(element)
            } else {
                let mut layout_now = layout.clone();
                layout_now.place_mut(element).look = look;
                layout_now.frame_on(element, units.x, units.y)
            };
            let size = Vector2::new(frame.inner.0, frame.inner.1);
            let drawn = on
                && match element {
                    Element::Figures => {
                        self.figures.show(hud, more, look, size);
                        true
                    }
                    Element::Zones => {
                        self.zones.show(more, look, size);
                        true
                    }
                    Element::Riders => {
                        self.riders
                            .show(hud, more, look, (layout.ahead(), layout.behind()), size)
                    }
                    Element::Map => match &hud.map {
                        Some(map) if more.road.is_some() => {
                            self.map.show(map, more, look, size);
                            true
                        }
                        _ => false,
                    },
                    Element::Profile => {
                        if more.road.is_some() {
                            self.profile.show(hud, more, look, size, inspecting);
                            true
                        } else {
                            false
                        }
                    }
                    Element::Histogram => {
                        self.histogram.show(hud, more, look, layout.minutes, size);
                        true
                    }
                    Element::Menu => !menu.is_open(),
                    Element::Devices => self.devices.show(hud.devices.as_ref()),
                };
            let mut root = self.root(element);
            root.set_visible(drawn);
            if drawn {
                root.set_position(Vector2::new(frame.x, frame.y) * scale);
                root.set_scale(Vector2::splat(frame.scale * scale));
                root.set_size(size);
                shown.push(frame);
            }
        }
        // The menu, open: over its reminder (under it if that stands
        // high), or round the rider.
        let look = layout.look(Element::Menu);
        self.menu.show(menu, look, layout.camera, dt);
        if menu.is_open() {
            let m = self.menu.size();
            let at = if look == Look::C {
                Vector2::new(
                    RING_CENTRE.x + (units.x - WIDTH) / 2.0 - m.x / 2.0,
                    RING_CENTRE.y + (units.y - HEIGHT) / 2.0 - m.y / 2.0,
                )
            } else {
                let hint = laid.frame(Element::Menu);
                let x = hint.x + hint.w / 2.0 - m.x / 2.0;
                let y = if hint.y + hint.h / 2.0 > units.y / 2.0 {
                    hint.y + hint.h - m.y
                } else {
                    hint.y
                };
                Vector2::new(
                    x.clamp(0.0, (units.x - m.x).max(0.0)),
                    y.clamp(0.0, (units.y - m.y).max(0.0)),
                )
            };
            self.menu.menu.set_position(at * scale);
            self.menu.menu.set_scale(Vector2::splat(scale));
            // The words in the middle keep off a bar or rows of icons.
            if look != Look::C {
                shown.push(Frame {
                    x: at.x,
                    y: at.y,
                    w: m.x,
                    h: m.y,
                    scale: 1.0,
                    inner: (m.x, m.y),
                });
            }
        }
        let toast = self.menu.toast.get_combined_minimum_size();
        self.menu.toast.set_position(Vector2::new(
            units.x / 2.0 * scale - toast.x / 2.0,
            330.0 * scale,
        ));
        self.menu.toast.set_size(toast);
        // The sign rises from where the rider is, in the middle.
        let rise = self.menu.rise;
        let flying = &mut self.menu.flying;
        flying.set_scale(Vector2::splat(scale));
        flying.set_position(Vector2::new(units.x / 2.0 - 38.0, 600.0 - rise) * scale);
        shown
    }

    /// Where a click on the profile asked to go, since the last time.
    pub fn take_seek(&mut self) -> Option<f32> {
        self.profile.take_seek()
    }
}

/// A word in a panel, in the middle of the screen.
struct Words {
    panel: Gd<PanelContainer>,
    text: Gd<Label>,
}

impl Words {
    fn new(root: &mut Gd<Control>, size: i32, color: u32) -> Self {
        let mut panel = panel(215, (20.0, 8.0));
        let text = label(size, color, true);
        panel.add_child(&text);
        panel.set_visible(false);
        root.add_child(&panel);
        Self { panel, text }
    }

    /// Shows `words` with its top at `y`, in the middle of a screen `w`
    /// wide; how high it is.
    fn show(&mut self, words: Option<&str>, w: f32, y: f32) -> f32 {
        self.panel.set_visible(words.is_some());
        let Some(words) = words else {
            return 0.0;
        };
        self.text.set_text(words);
        let wanted = self.panel.get_combined_minimum_size();
        self.panel.set_size(wanted);
        self.panel
            .set_position(Vector2::new((w - wanted.x) / 2.0, y));
        wanted.y
    }
}

pub struct HudView {
    pub layer: Gd<CanvasLayer>,
    dark: Gd<ColorRect>,
    elements: Elements,
    brake: Words,
    line: Words,
    place: Words,
    bottom: Words,
    /// A session's strip, and its count.
    session: SessionView,
    /// Looking a route over, its bar.
    inspect: InspectView,
    /// "Terminer", while the mouse's pointer shows.
    end: EndView,
    /// "−" and "+", for the power by touch.
    power: PowerView,
    /// The mouse's pointer shows: the ride can be ended with it.
    pub pointer: bool,
    /// Where the words at the top start, and those at the bottom end, in
    /// pixels: what stands in the middle of the screen's top and bottom.
    pub middle: (f32, f32),
    /// Where the top left corner is free from, in pixels: under what the
    /// HUD has there.
    pub corner: f32,
}

impl HudView {
    pub fn new() -> Self {
        let mut layer = CanvasLayer::new_alloc();
        let mut root = quiet(Control::new_alloc());
        root.set_anchors_preset(LayoutPreset::FULL_RECT);
        root.set_theme(&theme());
        layer.add_child(&root);
        let mut dark = quiet(ColorRect::new_alloc());
        dark.set_anchors_preset(LayoutPreset::FULL_RECT);
        dark.set_color(Color::from_rgba(0.0, 0.0, 0.0, 0.0));
        root.add_child(&dark);
        let elements = Elements::new(&mut root);
        let brake = Words::new(&mut root, 22, ACCENT);
        let line = Words::new(&mut root, 18, TEXT);
        // The road sign: pale, a red border, rounded.
        let mut place = Words::new(&mut root, 28, INK);
        let mut sign = StyleBoxFlat::new_gd();
        sign.set_bg_color(rgb(0xf7f2e6));
        sign.set_border_width_all(3);
        sign.set_border_color(rgb(0xc0392b));
        sign.set_corner_radius_all(8);
        sign.set_content_margin(Side::LEFT, 26.0);
        sign.set_content_margin(Side::RIGHT, 26.0);
        sign.set_content_margin(Side::TOP, 8.0);
        sign.set_content_margin(Side::BOTTOM, 8.0);
        place.panel.add_theme_stylebox_override("panel", &sign);
        let mut bottom = Words::new(&mut root, 14, 0xe6dfd2);
        bottom.text.set_autowrap_mode(AutowrapMode::OFF);
        let session = SessionView::new(&mut root);
        let inspect = InspectView::new(&mut root);
        let end = EndView::new(&mut root);
        let power = PowerView::new(&mut root);
        Self {
            layer,
            dark,
            elements,
            brake,
            line,
            place,
            bottom,
            session,
            inspect,
            end,
            power,
            pointer: false,
            middle: (0.0, 0.0),
            corner: 0.0,
        }
    }

    /// Shows what `hud` and `more` say as `layout` places it, the icons'
    /// menu as `menu` has it, in a picture `size` big, `dt` seconds after
    /// the last.
    pub fn show(
        &mut self,
        hud: &Hud,
        more: &More,
        layout: &Layout,
        menu: &IconMenu,
        size: Vector2,
        dt: f32,
    ) {
        self.dark
            .set_color(seen(Color::from_rgba(0.0, 0.0, 0.0, hud.dark)));
        // A window lower than the HUD's screen draws it smaller.
        let (w, h) = screen_of(size.x, size.y);
        let units = Vector2::new(w, h);
        let scale = size.y / h;
        let mut frames = self
            .elements
            .show(hud, more, layout, menu, units, scale, dt);
        if let Some(bar) = self
            .inspect
            .show(hud.inspect.as_ref(), units, scale, &frames)
        {
            frames.push(bar);
        }
        if let Some(end) = self.end.show(self.pointer, units, scale, &frames) {
            frames.push(end);
        }
        // The words in the middle: under what stands at the top there,
        // over what stands at the bottom.
        let (left, right) = (units.x / 2.0 - 200.0, units.x / 2.0 + 200.0);
        let across = |f: &&Frame| f.x < right && f.x + f.w > left;
        let top = frames
            .iter()
            .filter(across)
            .filter(|f| f.y + f.h / 2.0 < units.y / 2.0)
            .map(|f| f.y + f.h)
            .fold(0.0, f32::max);
        let bottom = frames
            .iter()
            .filter(across)
            .filter(|f| f.y + f.h / 2.0 >= units.y / 2.0)
            .map(|f| f.y)
            .fold(units.y, f32::min);
        let mut y = (top + CLEAR) * scale;
        let line = hud
            .warm_up
            .as_deref()
            .or(hud.join.as_deref())
            .or(hud.test.as_deref());
        let h = self.line.show(line, size.x, y);
        if h > 0.0 {
            y += h + 10.0;
        }
        let h = self.brake.show(hud.brake.as_deref(), size.x, y);
        if h > 0.0 {
            y += h + 10.0;
        }
        self.place.show(hud.place.as_deref(), size.x, y + 8.0);
        let mut floor = (bottom - CLEAR) * scale;
        // A session's strip over what stands at the bottom, as wide as
        // the room between what stands beside it; its count in the middle.
        self.session.panel.set_visible(hud.session.is_some());
        let count = hud.session.as_ref().and_then(|strip| strip.count);
        self.session.count.set_visible(count.is_some());
        if let Some(strip) = &hud.session {
            let band = (floor / scale - SESSION_H, floor / scale);
            let beside = |f: &&Frame| f.y < band.1 && f.y + f.h > band.0;
            let left = frames
                .iter()
                .filter(beside)
                .filter(|f| f.x + f.w / 2.0 < units.x / 2.0)
                .map(|f| f.x + f.w + CLEAR)
                .fold(24.0, f32::max);
            let right = frames
                .iter()
                .filter(beside)
                .filter(|f| f.x + f.w / 2.0 >= units.x / 2.0)
                .map(|f| f.x - CLEAR)
                .fold(units.x - 24.0, f32::min);
            let width = ((right - left) * scale).max(300.0);
            let wanted = self.session.show(strip, width);
            floor -= wanted.y;
            self.session
                .panel
                .set_position(Vector2::new(left * scale, floor));
            floor -= 10.0;
            if let Some(n) = count {
                self.session.count_text.set_text(&n.to_string());
                let wanted = self.session.count.get_combined_minimum_size();
                self.session.count.set_size(wanted);
                self.session.count.set_position(Vector2::new(
                    (size.x - wanted.x) / 2.0,
                    size.y * 0.36 - wanted.y / 2.0,
                ));
            }
        }
        if let Some(text) = &hud.bottom {
            self.bottom.panel.set_visible(true);
            self.bottom.text.set_text(text);
            let wanted = self.bottom.panel.get_combined_minimum_size();
            // Room for "−" and "+" either side, a finger's size.
            let least = 56.0 * scale.max(1.0);
            let high = if hud.by_hand {
                wanted.y.max(least)
            } else {
                wanted.y
            };
            floor -= high;
            let y = floor + (high - wanted.y) / 2.0;
            self.bottom.show(Some(text), size.x, y);
            let line = Rect2::new(Vector2::new((size.x - wanted.x) / 2.0, y), wanted);
            self.power.show(hud.by_hand, line, least);
            floor -= 10.0;
        } else {
            self.bottom.show(None, size.x, 0.0);
            self.power.show(false, Rect2::default(), 0.0);
        }
        self.middle = (y, floor);
        self.corner = frames
            .iter()
            .filter(|f| f.x < 300.0 && f.y < units.y / 2.0)
            .map(|f| (f.y + f.h + CLEAR) * scale)
            .fold(0.0, f32::max);
    }

    /// Where a click on the profile asked to go, since the last time.
    pub fn take_seek(&mut self) -> Option<f32> {
        self.elements.take_seek()
    }

    /// What a click on the bar of a route looked over asked, since the
    /// last time.
    pub fn take_inspect_click(&mut self) -> Option<rustine_game::inspect::Ask> {
        self.inspect.take_click()
    }

    /// The taps on "+" less those on "−", since the last time.
    pub fn take_power_taps(&mut self) -> i32 {
        self.power.take_taps()
    }

    /// Whether "Terminer" was clicked, since the last time.
    pub fn take_end_click(&mut self) -> bool {
        self.end.take_click()
    }

    /// What the mouse clicked of the icons' menu, since the last time.
    pub fn take_menu_click(&mut self) -> Option<crate::hud_menu::Click> {
        self.elements.menu.take_click()
    }

    /// The camera taken from the menu: said for a moment.
    pub fn took(&mut self, view: View) {
        self.elements.menu.took(view);
    }

    /// A sign sent: rising from the rider.
    pub fn sent(&mut self, emote: Emote) {
        self.elements.menu.sent(emote);
    }
}
