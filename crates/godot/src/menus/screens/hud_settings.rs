//! The settings' HUD page (`rustine_game::menus::settings`, `Tab::Hud`):
//! the elements, each shown or not and chosen to be changed; a picture of
//! the screen, in the window's shape, with the HUD on it as a ride made up
//! shows it there (`hud_sample`, `Layout::laid_on`), where an element is dragged with the mouse and sticks
//! to the edges, the middle and the others (orange lines), or pushed by
//! the Ride's pad from one to the next; the layouts ready made; and what
//! the element chosen shows and how.

use std::cell::RefCell;
use std::rc::Rc;

use godot::builtin::{Color, Side, Vector2};
use godot::classes::control::{MouseFilter, SizeFlags};
use godot::classes::{
    ColorRect, Control, InputEvent, InputEventMouseButton, InputEventMouseMotion, Panel,
    StyleBoxFlat, VBoxContainer,
};
use godot::global::MouseButton;
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::hud_layout::{Element, Figure, HEIGHT, Layout, Look, Preset, Size, WIDTH, Width};
use rustine_game::i18n::t;
use rustine_game::icon_menu::IconMenu;
use rustine_game::menus::settings::{Change, HudChange};
use rustine_game::tr;

use super::super::Action;
use super::super::ui::{
    ACCENT, Actions, ERROR, SOFT, TEXT, button, check, chip, rgb, rgba, row, strong, text,
};
use super::{Context, heading, muted};
use crate::hud::Elements;

/// How large the picture of the screen is drawn: a screen of 16:9 this
/// much of the HUD's; one of another shape within the same width and
/// height.
const PREVIEW: f32 = 0.44;

/// An element's name.
pub fn element_name(element: Element) -> &'static str {
    match element {
        Element::Figures => t("hud_settings.figures"),
        Element::Zones => t("hud_settings.zones"),
        Element::Riders => t("hud_settings.riders"),
        Element::Map => t("hud_settings.map"),
        Element::Profile => t("hud_settings.profile"),
        Element::Histogram => t("hud_settings.histogram"),
        Element::Menu => t("hud_settings.menu"),
        Element::Devices => t("hud_settings.devices"),
    }
}

/// A look's name for an element.
fn look_name(element: Element, look: Look) -> &'static str {
    match (element, look) {
        (Element::Figures, Look::A) => t("hud_settings.figures_a"),
        (Element::Figures, Look::B) => t("hud_settings.figures_b"),
        (Element::Figures, Look::C) => t("hud_settings.figures_c"),
        (Element::Zones, Look::B) => t("hud_settings.zones_b"),
        (Element::Zones, _) => t("hud_settings.zones_a"),
        (Element::Riders, Look::A) => t("hud_settings.riders_a"),
        (Element::Riders, Look::B) => t("hud_settings.riders_b"),
        (Element::Riders, Look::C) => t("hud_settings.riders_c"),
        (Element::Map, Look::C) => t("hud_settings.map_c"),
        (Element::Map, _) => t("hud_settings.map_a"),
        (Element::Profile, Look::A) => t("hud_settings.profile_a"),
        (Element::Profile, Look::B) => t("hud_settings.profile_b"),
        (Element::Profile, Look::C) => t("hud_settings.profile_c"),
        (Element::Histogram, Look::C) => t("hud_settings.histogram_c"),
        (Element::Histogram, _) => t("hud_settings.histogram_a"),
        (Element::Menu, Look::A) => t("hud_settings.menu_a"),
        (Element::Menu, Look::B) => t("hud_settings.menu_b"),
        (Element::Menu, Look::C) => t("hud_settings.menu_c"),
        (Element::Devices, _) => t("hud_settings.devices_a"),
    }
}

fn figure_name(figure: Figure) -> &'static str {
    match figure {
        Figure::Cadence => t("hud_settings.fig_cadence"),
        Figure::Heart => t("hud_settings.fig_heart"),
        Figure::Speed => t("hud_settings.fig_speed"),
        Figure::Grade => t("hud_settings.fig_grade"),
        Figure::Distance => t("hud_settings.fig_distance"),
        Figure::Time => t("hud_settings.fig_time"),
        Figure::Climbed => t("hud_settings.fig_climbed"),
        Figure::Altitude => t("hud_settings.fig_altitude"),
        Figure::Temperature => t("hud_settings.fig_temperature"),
        Figure::Gear => t("hud_settings.fig_gear"),
        Figure::Other => "",
    }
}

fn preset_name(preset: Preset) -> &'static str {
    match preset {
        Preset::A => t("hud_settings.preset_a"),
        Preset::B => t("hud_settings.preset_b"),
        Preset::C => t("hud_settings.preset_c"),
        Preset::Clear => t("hud_settings.preset_clear"),
    }
}

fn hud(change: HudChange) -> Action {
    Action::Change(Change::Hud(change))
}

/// What a drag on the picture holds.
struct Drag {
    layout: Layout,
    /// How large the picture is drawn.
    scale: f32,
    magnets: bool,
    /// Each element's drawing and the control that takes the mouse over
    /// it.
    parts: Vec<(Element, Gd<Control>, Gd<Control>)>,
    /// The lines it sticks to: upright, level.
    guides: [Gd<ColorRect>; 2],
    /// The element held: where the mouse took it, where it was.
    held: Option<(Element, Vector2, (f32, f32))>,
    /// Where it is now, once moved.
    moved: Option<(f32, f32)>,
}

impl Drag {
    fn part(&mut self, element: Element) -> Option<&mut (Element, Gd<Control>, Gd<Control>)> {
        self.parts.iter_mut().find(|(e, ..)| *e == element)
    }
}

/// The HUD's page, in `b`.
pub fn fill(b: &mut Gd<VBoxContainer>, context: &Context, actions: &Actions) {
    // As a ride shows it on this screen, and as it is changed here.
    let (w, h) = context.hud_screen;
    let layout = &context.config.hud.laid_on(w, h);
    let page = context.menus.settings.hud;
    let mut columns = row();
    columns.add_theme_constant_override("separation", 22);
    // Left: the elements.
    let mut left = super::super::ui::column(6);
    left.set_custom_minimum_size(Vector2::new(250.0, 0.0));
    heading(&mut left, t("hud_settings.elements"));
    for element in Element::ALL {
        let place = layout.place(element);
        let mut line = row();
        let mut name = chip(
            element_name(element),
            element == page.element,
            actions,
            Action::HudSelect(element),
        );
        name.set_h_size_flags(SizeFlags::EXPAND_FILL);
        name.set_text_alignment(godot::global::HorizontalAlignment::LEFT);
        line.add_child(&name);
        line.add_child(&super::super::ui::keyed(
            check("", place.on, actions, move |on| {
                hud(HudChange::Show(element, on))
            }),
            &format!("show {}", element.key()),
        ));
        left.add_child(&line);
        left.add_child(&text(
            if place.on {
                look_name(element, layout.look(element))
            } else {
                t("hud_settings.hidden")
            },
            13,
            SOFT,
        ));
    }
    columns.add_child(&left);
    // The middle: the screen, the layouts ready made, how to place.
    let mut middle = super::super::ui::column(10);
    middle.add_child(&preview(layout, page, context.menus.me(), actions));
    let mut presets = row();
    presets.add_child(&strong(&t("hud_settings.presets").to_uppercase(), 13, SOFT));
    for preset in Preset::ALL {
        presets.add_child(&chip(
            preset_name(preset),
            layout.is(preset),
            actions,
            hud(HudChange::Preset(preset)),
        ));
    }
    middle.add_child(&presets);
    let overlaps = layout.overlaps();
    match overlaps.first() {
        // What was asked last had no room: nothing changed.
        _ if page.no_room => middle.add_child(&text(t("hud_settings.no_room"), 15, ERROR)),
        Some((a, b)) => middle.add_child(&text(
            &tr!(
                "hud_settings.covers",
                a = element_name(*a),
                b = element_name(*b)
            ),
            15,
            ERROR,
        )),
        None if !Preset::ALL.iter().any(|p| layout.is(*p)) => {
            middle.add_child(&text(t("hud_settings.custom"), 15, SOFT))
        }
        None => {}
    }
    let mut placing = row();
    placing.add_child(&check(
        t("hud_settings.magnets"),
        page.magnets,
        actions,
        Action::HudMagnets,
    ));
    placing.add_child(&button(
        if page.placing {
            t("hud_settings.place_done")
        } else {
            t("hud_settings.place_pad")
        },
        layout.place(page.element).on,
        actions,
        Action::HudPlacing(!page.placing),
    ));
    middle.add_child(&placing);
    let mut hint = text(
        if page.placing {
            t("hud_settings.placing")
        } else {
            t("hud_settings.drag_hint")
        },
        14,
        if page.placing { TEXT } else { SOFT },
    );
    hint.set_autowrap_mode(godot::classes::text_server::AutowrapMode::WORD_SMART);
    hint.set_custom_minimum_size(Vector2::new(WIDTH * PREVIEW, 0.0));
    middle.add_child(&hint);
    columns.add_child(&middle);
    // Right: the element chosen.
    let mut right = super::super::ui::column(8);
    right.set_custom_minimum_size(Vector2::new(300.0, 0.0));
    options(&mut right, layout, page.element, actions);
    columns.add_child(&right);
    b.add_child(&columns);
}

/// What the element chosen shows and how.
fn options(b: &mut Gd<VBoxContainer>, layout: &Layout, element: Element, actions: &Actions) {
    let place = layout.place(element);
    b.add_child(&strong(element_name(element), 22, TEXT));
    b.add_child(&check(
        t("hud_settings.show"),
        place.on,
        actions,
        move |on| hud(HudChange::Show(element, on)),
    ));
    heading(b, t("hud_settings.style"));
    for look in element.looks() {
        let mut pick = chip(
            look_name(element, *look),
            layout.look(element) == *look,
            actions,
            hud(HudChange::Look(element, *look)),
        );
        pick.set_text_alignment(godot::global::HorizontalAlignment::LEFT);
        b.add_child(&pick);
    }
    heading(b, t("hud_settings.size"));
    let mut sizes = row();
    for (size, name) in [
        (Size::Small, t("hud_settings.small")),
        (Size::Medium, t("hud_settings.medium")),
        (Size::Large, t("hud_settings.large")),
    ] {
        sizes.add_child(&chip(
            name,
            place.size == size,
            actions,
            hud(HudChange::Size(element, size)),
        ));
    }
    b.add_child(&sizes);
    match element {
        Element::Figures => {
            heading(b, t("hud_settings.shown_figures"));
            let mut grid = godot::classes::GridContainer::new_alloc();
            grid.set_columns(2);
            for figure in Figure::ALL {
                grid.add_child(&check(
                    figure_name(figure),
                    layout.shows(figure),
                    actions,
                    move |on| hud(HudChange::Figure(figure, on)),
                ));
            }
            b.add_child(&grid);
        }
        Element::Zones if layout.look(element) == Look::A => {
            heading(b, t("hud_settings.width"));
            let mut widths = row();
            for (width, name) in [
                (Width::Narrow, t("hud_settings.narrow")),
                (Width::Medium, t("hud_settings.medium_width")),
                (Width::Wide, t("hud_settings.wide")),
            ] {
                widths.add_child(&chip(
                    name,
                    layout.zones_width == width,
                    actions,
                    hud(HudChange::ZonesWidth(width)),
                ));
            }
            b.add_child(&widths);
        }
        Element::Riders if layout.look(element) == Look::B => {
            muted(b, t("hud_settings.ruler_hint"));
        }
        Element::Riders => {
            heading(b, t("hud_settings.how_many"));
            for (words, n, change) in [
                (
                    t("hud_settings.ahead"),
                    layout.ahead,
                    HudChange::Ahead as fn(u8) -> HudChange,
                ),
                (t("hud_settings.behind"), layout.behind, HudChange::Behind),
            ] {
                let mut line = row();
                let mut name = text(words, 16, TEXT);
                name.set_h_size_flags(SizeFlags::EXPAND_FILL);
                line.add_child(&name);
                let mut fewer = button("−", n > 1, actions, hud(change(n.saturating_sub(1))));
                fewer.set_accessibility_name(&tr!("a11y.fewer", what = words));
                line.add_child(&fewer);
                line.add_child(&strong(&n.to_string(), 20, TEXT));
                let mut more = button("+", n < 5, actions, hud(change(n + 1)));
                more.set_accessibility_name(&tr!("a11y.more", what = words));
                line.add_child(&more);
                b.add_child(&line);
            }
            muted(b, t("hud_settings.you_middle"));
        }
        Element::Map => {
            b.add_child(&check(
                t("hud_settings.stops"),
                layout.stops,
                actions,
                |on| hud(HudChange::Stops(on)),
            ));
        }
        Element::Histogram => {
            heading(b, t("hud_settings.minutes"));
            let mut minutes = row();
            for n in [1u8, 3, 5] {
                minutes.add_child(&chip(
                    &tr!("hud_settings.minutes_n", n = n),
                    layout.minutes == n,
                    actions,
                    hud(HudChange::Minutes(n)),
                ));
            }
            b.add_child(&minutes);
            heading(b, t("hud_settings.width"));
            let mut wide = row();
            wide.add_child(&chip(
                t("hud_settings.whole_width"),
                layout.histogram_wide,
                actions,
                hud(HudChange::Wide(true)),
            ));
            wide.add_child(&chip(
                t("hud_settings.middle_width"),
                !layout.histogram_wide,
                actions,
                hud(HudChange::Wide(false)),
            ));
            b.add_child(&wide);
        }
        Element::Menu => muted(
            b,
            t(if rustine_game::TOUCH {
                "hud_settings.menu_words_touch"
            } else {
                "hud_settings.menu_words"
            }),
        ),
        Element::Devices => muted(b, t("hud_settings.devices_words")),
        _ => {}
    }
}

/// The picture of the screen: the HUD as a ride made up shows it, each
/// element to drag.
fn preview(
    layout: &Layout,
    page: rustine_game::menus::settings::HudPage,
    me: Option<rustine_game::hud::Me>,
    actions: &Actions,
) -> Gd<Control> {
    let (w, h) = layout.screen;
    let k = (WIDTH * PREVIEW / w).min(HEIGHT * PREVIEW / h);
    let size = Vector2::new(w * k, h * k);
    let mut frame = Control::new_alloc();
    frame.set_custom_minimum_size(size);
    frame.set_clip_contents(true);
    let mut ground = Panel::new_alloc();
    let mut look = StyleBoxFlat::new_gd();
    look.set_bg_color(rgba(0x1d1f30, 120));
    look.set_border_width_all(2);
    look.set_border_color(rgba(0x4a4d66, 255));
    look.set_corner_radius_all(10);
    ground.add_theme_stylebox_override("panel", &look);
    ground.set_size(size);
    ground.set_mouse_filter(MouseFilter::IGNORE);
    frame.add_child(&ground);
    let mut stage = Control::new_alloc();
    stage.set_size(Vector2::new(w, h));
    stage.set_scale(Vector2::splat(k));
    stage.set_mouse_filter(MouseFilter::IGNORE);
    stage.set_theme(&super::super::ui::theme());
    frame.add_child(&stage);
    let (hud, mut more) = rustine_game::hud_sample::sample(layout);
    // The player's own row as a ride will show it.
    more.me = me;
    let mut elements = Elements::new(&mut stage);
    let shown = elements.show(
        &hud,
        &more,
        layout,
        &IconMenu::default(),
        Vector2::new(w, h),
        1.0,
        0.0,
    );
    let _ = shown;
    let overlaps = layout.overlaps();
    let guide = |w: f32, h: f32| {
        let mut line = ColorRect::new_alloc();
        line.set_color(rgb(ACCENT));
        line.set_size(Vector2::new(w, h));
        line.set_mouse_filter(MouseFilter::IGNORE);
        line.set_visible(false);
        line
    };
    let guides = [guide(5.0, h), guide(w, 5.0)];
    for g in &guides {
        stage.add_child(g);
    }
    let drag = Rc::new(RefCell::new(Drag {
        layout: layout.clone(),
        scale: k,
        magnets: page.magnets,
        parts: Vec::new(),
        guides,
        held: None,
        moved: None,
    }));
    for element in Element::ALL {
        let drawn = elements.root(element);
        if !drawn.is_visible() {
            continue;
        }
        let f = layout.frame(element);
        // Over the element: what takes the mouse, and its rim when chosen
        // or covering another.
        let mut grab = Panel::new_alloc();
        let mut rim = StyleBoxFlat::new_gd();
        rim.set_bg_color(Color::from_rgba(0.0, 0.0, 0.0, 0.0));
        let covering = overlaps.iter().any(|(a, b)| *a == element || *b == element);
        let chosen = element == page.element;
        if covering || chosen {
            rim.set_border_width_all(6);
            rim.set_border_color(rgb(if covering { ERROR } else { ACCENT }));
            rim.set_corner_radius_all(20);
            rim.set_expand_margin(Side::LEFT, 6.0);
            rim.set_expand_margin(Side::RIGHT, 6.0);
            rim.set_expand_margin(Side::TOP, 6.0);
            rim.set_expand_margin(Side::BOTTOM, 6.0);
        }
        grab.add_theme_stylebox_override("panel", &rim);
        grab.set_position(Vector2::new(f.x, f.y));
        grab.set_size(Vector2::new(f.w, f.h));
        grab.set_mouse_filter(MouseFilter::STOP);
        grab.set_default_cursor_shape(godot::classes::control::CursorShape::DRAG);
        grab.set_tooltip_text(element_name(element));
        stage.add_child(&grab);
        let grab: Gd<Control> = grab.upcast();
        drag.borrow_mut().parts.push((element, drawn, grab.clone()));
        let (drag, actions) = (drag.clone(), actions.clone());
        let grab_signals = grab.clone();
        grab_signals
            .signals()
            .gui_input()
            .connect(move |event: Gd<InputEvent>| {
                pointer(&drag, &actions, element, event);
            });
    }
    frame
}

/// The mouse on an element of the picture: taken, dragged where it sticks
/// to what is near, let go (moved there, and chosen).
fn pointer(drag: &Rc<RefCell<Drag>>, actions: &Actions, element: Element, event: Gd<InputEvent>) {
    let mut d = drag.borrow_mut();
    if let Ok(click) = event.clone().try_cast::<InputEventMouseButton>() {
        if click.get_button_index() != MouseButton::LEFT {
            return;
        }
        if click.is_pressed() {
            let place = d.layout.place(element);
            d.held = Some((element, click.get_global_position(), (place.x, place.y)));
            d.moved = None;
        } else if let Some((held, ..)) = d.held.take() {
            for g in &mut d.guides {
                g.set_visible(false);
            }
            let mut queue = actions.borrow_mut();
            if let Some((x, y)) = d.moved.take() {
                queue.push(hud(HudChange::Put(held, x, y)));
            }
            queue.push(Action::HudSelect(held));
        }
        return;
    }
    let Ok(motion) = event.try_cast::<InputEventMouseMotion>() else {
        return;
    };
    let Some((held, from, (x0, y0))) = d.held else {
        return;
    };
    let by = (motion.get_global_position() - from) / d.scale;
    if d.moved.is_none() && by.length() < 6.0 {
        return;
    }
    let snapped = d.layout.snap(held, x0 + by.x, y0 + by.y, d.magnets);
    d.moved = Some((snapped.x, snapped.y));
    d.layout.put(held, snapped.x, snapped.y);
    if let Some((_, drawn, grab)) = d.part(held) {
        drawn.set_position(Vector2::new(snapped.x, snapped.y));
        grab.set_position(Vector2::new(snapped.x, snapped.y));
    }
    let (mut upright, mut level) = (None, None);
    for guide in &snapped.guides {
        match guide {
            rustine_game::hud_layout::Guide::Upright(x) => upright = Some(*x),
            rustine_game::hud_layout::Guide::Level(y) => level = Some(*y),
        }
    }
    let [ref mut across, ref mut along] = d.guides;
    across.set_visible(upright.is_some());
    if let Some(x) = upright {
        across.set_position(Vector2::new(x - 2.5, 0.0));
    }
    along.set_visible(level.is_some());
    if let Some(y) = level {
        along.set_position(Vector2::new(0.0, y - 2.5));
    }
}
