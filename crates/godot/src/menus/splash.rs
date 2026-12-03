//! The Accueil: what comes before an account (the choice of a server,
//! signing in, making an account, what a server asks then), drawn as the
//! posters' banner is: a column of cream with the logo, the game's line
//! and the form, hills at its foot, and three bands cut aslant where
//! pictures run past like a film, the middle one the other way (the
//! owner's choice of 2026-12-03, proposal B). The pictures are the home
//! page's of the server the game goes to (`rustine_game::home_shots`),
//! and the game's own while it has fewer than six of them
//! (`assets/splash/`, made by `scripts/make-splash.sh`). The form is the
//! screen's panel as it is, its colours laid on paper (`ui::OnPaper`).
//! The edges of its shapes are smoothed by the window's multisampling in
//! 2D, which the game has on the Accueil only (`game.rs`'
//! `smooth_accueil`): Godot 4 smooths no polygon's edge by itself.
//!
//! What is decoded is kept here, a texture a picture, and let go with
//! the world ([`forget`]): the bytes stay, and are decoded again when
//! the Accueil comes back.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

use godot::builtin::{PackedByteArray, PackedVector2Array, Vector2};
use godot::classes::canvas_item::{ClipChildrenMode, TextureFilter};
use godot::classes::control::{LayoutPreset, MouseFilter};
use godot::classes::texture_rect::{ExpandMode, StretchMode};
use godot::classes::{
    ColorRect, Control, HBoxContainer, Image, ImageTexture, Node2D, Polygon2D, Texture2D,
    TextureRect, Theme, Time, VBoxContainer,
};
use godot::obj::{Gd, NewAlloc, NewGd, Singleton};
use rustine_game::home_shots::Picture;
use rustine_game::i18n::t;
use rustine_game::tr;

use super::screens::Context;
use super::ui::{self, ACCENT, INK, Panel, rgb, strong, text};

/// The cream of the column and behind the bands.
const CREAM: u32 = 0xf2dcb3;
const SUN: u32 = 0xfaeed6;
/// The hills, from the farthest; the line of the road at their foot.
const HILLS: [u32; 3] = [0xc9cfa4, 0x93b48b, 0x2a9d8f];
const ROAD: u32 = 0x264653;

/// The design the Accueil was drawn at, which it is laid out from.
const DESIGN: Vector2 = Vector2::new(1600.0, 900.0);
/// The column's margins, left and top, and the gap before the form.
const LEFT: f32 = 72.0;
const TOP: f32 = 56.0;
/// The height of the column's head: the logo and the name, the game's
/// line, the gap before the form.
const HEAD: f32 = 160.0;
/// Where the bands start, at the top, in the design; how far their edges
/// lean over its height; the gap between them.
const BANDS_FROM: f32 = 700.0;
const LEAN: f32 = 70.0;
const GAP: f32 = 10.0;
/// A picture's height in a band, in the design, and its shape.
const TILE: f32 = 300.0;
const SHAPE: f32 = 698.0 / 1240.0;
/// How fast each band runs, in the design's pixels a second: the middle
/// one down.
const SPEEDS: [f32; 3] = [44.0, -40.0, 43.0];
/// From how many pictures of a server the game's own are left out.
const ENOUGH: usize = 6;

/// The game's own pictures: its places, and the velodrome.
const OWN: [&[u8]; 6] = [
    include_bytes!("../../assets/splash/lurenberg.webp"),
    include_bytes!("../../assets/splash/firn.webp"),
    include_bytes!("../../assets/splash/erg.webp"),
    include_bytes!("../../assets/splash/velodrome.webp"),
    include_bytes!("../../assets/splash/glutberg.webp"),
    include_bytes!("../../assets/splash/lumen.webp"),
];

/// The pictures: the server's, as they came, and what is decoded of them
/// and of the game's own.
#[derive(Default)]
struct Store {
    server: Vec<Picture>,
    /// Arrived, to be decoded a few a frame.
    queue: VecDeque<Picture>,
    textures: HashMap<String, Gd<Texture2D>>,
    own: Vec<Gd<Texture2D>>,
    /// The theme of a page laid on paper, made for the window's way of
    /// mixing colours (`ui::is_light`).
    theme: Option<(bool, Gd<Theme>)>,
    /// Changes when the pictures shown change.
    generation: u64,
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::new(Store::default());
}

/// Lets go of what is decoded, while Godot is still there to take it
/// back; the bytes stay.
pub fn forget() {
    STORE.with_borrow_mut(|store| {
        store.textures.clear();
        store.own.clear();
        store.theme = None;
        store.generation += 1;
    });
}

/// The pictures kept for the server the game goes to: they are shown
/// from now on, in place of those of another.
pub fn kept(pictures: Vec<Picture>) {
    STORE.with_borrow_mut(|store| {
        store.server = pictures;
        store.queue.clear();
        store.textures.clear();
        store.generation += 1;
    });
}

/// Pictures the server has that this computer had not: shown once all
/// that came are decoded.
pub fn arrived(pictures: Vec<Picture>) {
    STORE.with_borrow_mut(|store| store.queue.extend(pictures));
}

/// Decodes two of those that arrived, every frame; once none is left,
/// the films are made again with them.
pub fn step() {
    STORE.with_borrow_mut(|store| {
        if store.queue.is_empty() {
            return;
        }
        for _ in 0..2 {
            let Some(picture) = store.queue.pop_front() else {
                break;
            };
            if let Some(texture) = decode(&picture.bytes) {
                store.textures.insert(picture.src.clone(), texture);
            }
            store.server.retain(|kept| kept.src != picture.src);
            store.server.push(picture);
        }
        if store.queue.is_empty() {
            store.generation += 1;
        }
    });
}

/// A picture's texture, with its mipmaps (a band shows it smaller).
fn decode(bytes: &[u8]) -> Option<Gd<Texture2D>> {
    let mut image = Image::new_gd();
    let buffer = PackedByteArray::from(bytes);
    let read = if bytes.starts_with(&[0xff, 0xd8]) {
        image.load_jpg_from_buffer(&buffer)
    } else {
        image.load_webp_from_buffer(&buffer)
    };
    if read != godot::global::Error::OK {
        tracing::warn!("a picture of the Accueil that does not read");
        return None;
    }
    image.generate_mipmaps();
    ImageTexture::create_from_image(&image).map(|texture| texture.upcast())
}

/// What the bands show, and the generation it is of: the server's
/// pictures, with the game's own while it has fewer than [`ENOUGH`].
fn shown() -> (u64, Vec<Gd<Texture2D>>) {
    STORE.with_borrow_mut(|store| {
        let started = std::time::Instant::now();
        let Store {
            server,
            textures,
            own,
            ..
        } = store;
        let mut shown: Vec<Gd<Texture2D>> = server
            .iter()
            .filter_map(|picture| {
                if !textures.contains_key(&picture.src) {
                    let texture = decode(&picture.bytes)?;
                    textures.insert(picture.src.clone(), texture);
                }
                textures.get(&picture.src).cloned()
            })
            .collect();
        if shown.len() < ENOUGH {
            if own.is_empty() {
                *own = OWN.iter().filter_map(|bytes| decode(bytes)).collect();
            }
            shown.extend(own.iter().cloned());
        }
        let ms = started.elapsed().as_millis();
        if ms > 20 {
            tracing::debug!(ms, pictures = shown.len(), "the Accueil's pictures decoded");
        }
        (store.generation, shown)
    })
}

/// The theme of a page laid on paper.
fn paper_theme() -> Gd<Theme> {
    STORE.with_borrow_mut(|store| {
        let light = ui::is_light();
        if let Some((of, theme)) = &store.theme
            && *of == light
        {
            return theme.clone();
        }
        let theme = {
            let _paper = ui::OnPaper::begin();
            ui::theme()
        };
        store.theme = Some((light, theme.clone()));
        theme
    })
}

/// A band: the shape it is cut in, and the film that runs in it: a
/// node of 2D, which goes where it is told to the fraction of a pixel (a
/// `Control` goes to the nearest pixel, a film that crawls by steps).
struct Band {
    mask: Gd<Polygon2D>,
    film: Gd<Node2D>,
    /// The length of the film before it shows the same again, and how
    /// fast it runs, in the window's units.
    period: f32,
    speed: f32,
}

pub struct Splash {
    pub root: Gd<Control>,
    pub panel: Panel,
    column: Gd<VBoxContainer>,
    sun: Gd<Polygon2D>,
    hills: Vec<Gd<Polygon2D>>,
    bands: Vec<Band>,
    /// The size and the pictures the films were made for.
    made_for: Option<(Vector2, u64)>,
}

impl Splash {
    /// The Accueil around a screen's panel, built on paper.
    pub fn around(panel: Panel) -> Self {
        let mut root = Control::new_alloc();
        root.set_anchors_preset(LayoutPreset::FULL_RECT);
        root.set_mouse_filter(MouseFilter::IGNORE);
        let mut cream = ColorRect::new_alloc();
        cream.set_color(rgb(CREAM));
        cream.set_anchors_preset(LayoutPreset::FULL_RECT);
        cream.set_mouse_filter(MouseFilter::STOP);
        root.add_child(&cream);
        let mut sun = Polygon2D::new_alloc();
        sun.set_color(rgb(SUN));
        sun.set_polygon(&points(&[
            (673.0, 112.0),
            (644.0, 162.0),
            (586.0, 162.0),
            (557.0, 112.0),
            (586.0, 62.0),
            (644.0, 62.0),
        ]));
        root.add_child(&sun);
        let shapes: [&[(f32, f32)]; 4] = [
            &[
                (-40.0, 768.0),
                (187.0, 710.0),
                (375.0, 752.0),
                (537.0, 700.0),
                (720.0, 737.0),
                (720.0, 900.0),
                (-40.0, 900.0),
            ],
            &[
                (-40.0, 815.0),
                (237.0, 770.0),
                (450.0, 807.0),
                (720.0, 772.0),
                (720.0, 900.0),
                (-40.0, 900.0),
            ],
            &[
                (-40.0, 860.0),
                (325.0, 820.0),
                (587.0, 852.0),
                (720.0, 842.0),
                (720.0, 900.0),
                (-40.0, 900.0),
            ],
            &[
                (-40.0, 890.0),
                (720.0, 870.0),
                (720.0, 900.0),
                (-40.0, 900.0),
            ],
        ];
        let colours = [HILLS[0], HILLS[1], HILLS[2], ROAD];
        let hills = shapes
            .iter()
            .zip(colours)
            .map(|(shape, colour)| {
                let mut hill = Polygon2D::new_alloc();
                hill.set_color(rgb(colour));
                hill.set_polygon(&points(shape));
                root.add_child(&hill);
                hill
            })
            .collect();
        let bands = SPEEDS
            .iter()
            .map(|&speed| {
                let mut mask = Polygon2D::new_alloc();
                mask.set_color(rgb(CREAM));
                mask.set_clip_children_mode(ClipChildrenMode::ONLY);
                let film = Node2D::new_alloc();
                mask.add_child(&film);
                root.add_child(&mask);
                Band {
                    mask,
                    film,
                    period: 1.0,
                    speed,
                }
            })
            .collect();
        // The column: the logo and the name, the game's line, the form.
        let mut column = VBoxContainer::new_alloc();
        column.add_theme_constant_override("separation", 0);
        column.set_theme(&paper_theme());
        let mut head = HBoxContainer::new_alloc();
        head.add_theme_constant_override("separation", 18);
        head.add_child(&logo(68.0));
        let mut name = strong("RUSTINE", 78, INK);
        name.add_theme_constant_override("outline_size", 0);
        name.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
        head.add_child(&name);
        column.add_child(&head);
        let mut line = text(t("splash.tagline"), 28, INK);
        line.set_theme_type_variation(ui::STRONG);
        column.add_child(&gap(14.0));
        column.add_child(&line);
        column.add_child(&gap(40.0));
        let mut form = panel.root.clone();
        form.set_anchors_preset(LayoutPreset::TOP_LEFT);
        column.add_child(&form);
        root.add_child(&column);
        Self {
            root,
            panel,
            column,
            sun,
            hills,
            bands,
            made_for: None,
        }
    }

    /// Lays it out in a picture `size` big and runs its films: every frame.
    pub fn place(&mut self, size: Vector2) {
        let k = size.y / DESIGN.y;
        let width = self.panel.width();
        // The bands start where the form ends.
        let from = BANDS_FROM.max(LEFT + width + 128.0);
        self.column.set_position(Vector2::new(LEFT, TOP));
        self.column
            .set_size(Vector2::new(width, (size.y - TOP).max(0.0)));
        // Room for the form under the head: the rest scrolls.
        self.panel.fit((size.y - TOP - HEAD - 24.0).max(160.0));
        let clock = Time::singleton().get_ticks_msec() as f64 / 1000.0;
        // What sways comes back every 28, 22 or 18 s: all of it together
        // every 2772.
        let seconds = clock.rem_euclid(2772.0) as f32;
        let pi = std::f32::consts::PI;
        // The hills sway a little, the sun floats.
        let reach = from / BANDS_FROM;
        for (k_hill, hill) in self.hills.iter_mut().enumerate() {
            let (period, phase) = [(14.0, 0.0), (11.0, 3.0), (9.0, 5.0), (1.0, 0.0)][k_hill];
            let sway = if k_hill < 3 {
                -10.0 * (pi * (seconds + phase) / period).cos()
            } else {
                0.0
            };
            hill.set_scale(Vector2::new(reach, k));
            hill.set_position(Vector2::new(sway, 0.0));
        }
        let float = -1.0 + 7.0 * (pi * seconds / 9.0).cos();
        self.sun
            .set_position(Vector2::new(from - BANDS_FROM, float));
        // The bands, the films made again for a new size or new pictures.
        let lean = LEAN * k;
        let across = (size.x - from - 2.0 * GAP).max(0.0) / 3.0;
        let generation = STORE.with_borrow(|store| store.generation);
        let fresh = self.made_for != Some((size, generation));
        let shown = if fresh {
            let (generation, shown) = shown();
            self.made_for = Some((size, generation));
            shown
        } else {
            Vec::new()
        };
        let last = self.bands.len() - 1;
        for (b, band) in self.bands.iter_mut().enumerate() {
            let left = from + b as f32 * (across + GAP);
            let right = if b == last { size.x } else { left + across };
            let corners = if b == last {
                [
                    (left, 0.0),
                    (right, 0.0),
                    (right, size.y),
                    (left - lean, size.y),
                ]
            } else {
                [
                    (left, 0.0),
                    (right, 0.0),
                    (right - lean, size.y),
                    (left - lean, size.y),
                ]
            };
            let box_left = left - lean;
            let box_width = (right - box_left).max(1.0);
            let tile = (TILE * k).max(box_width * SHAPE);
            if fresh {
                band.mask.set_polygon(&points(&corners));
                // This band's pictures: one in three, from its own.
                let mine: Vec<&Gd<Texture2D>> = shown.iter().skip(b).step_by(3).collect();
                for mut child in band.film.get_children().iter_shared() {
                    child.queue_free();
                }
                band.period = (mine.len() as f32 * (tile + GAP)).max(1.0);
                if !mine.is_empty() {
                    let rounds = ((size.y + band.period) / band.period).ceil() as usize + 1;
                    for (i, texture) in mine.iter().cycle().take(mine.len() * rounds).enumerate() {
                        let mut rect = TextureRect::new_alloc();
                        rect.set_texture(*texture);
                        rect.set_expand_mode(ExpandMode::IGNORE_SIZE);
                        rect.set_stretch_mode(StretchMode::KEEP_ASPECT_COVERED);
                        rect.set_texture_filter(TextureFilter::LINEAR_WITH_MIPMAPS);
                        rect.set_mouse_filter(MouseFilter::IGNORE);
                        rect.set_position(Vector2::new(0.0, i as f32 * (tile + GAP)));
                        rect.set_size(Vector2::new(box_width, tile));
                        band.film.add_child(&rect);
                    }
                }
            }
            // In double precision: the clock runs for days.
            let run = (clock * f64::from(band.speed * k)).rem_euclid(f64::from(band.period));
            band.film.set_position(Vector2::new(box_left, -run as f32));
        }
    }
}

/// Room in a column.
fn gap(height: f32) -> Gd<Control> {
    let mut gap = Control::new_alloc();
    gap.set_custom_minimum_size(Vector2::new(0.0, height));
    gap.set_mouse_filter(MouseFilter::IGNORE);
    gap
}

/// The logo, `size` across: the game's icon.
fn logo(size: f32) -> Gd<TextureRect> {
    let mut rect = TextureRect::new_alloc();
    let mut image = Image::new_gd();
    let bytes = include_bytes!("../../../../godot/icon.png");
    if image.load_png_from_buffer(&PackedByteArray::from(bytes.as_slice()))
        == godot::global::Error::OK
    {
        image.generate_mipmaps();
        if let Some(texture) = ImageTexture::create_from_image(&image) {
            rect.set_texture(&texture);
        }
    }
    rect.set_expand_mode(ExpandMode::IGNORE_SIZE);
    rect.set_stretch_mode(StretchMode::KEEP_ASPECT_CENTERED);
    rect.set_texture_filter(TextureFilter::LINEAR_WITH_MIPMAPS);
    rect.set_custom_minimum_size(Vector2::new(size, size));
    rect.set_mouse_filter(MouseFilter::IGNORE);
    rect
}

fn points(corners: &[(f32, f32)]) -> PackedVector2Array {
    corners.iter().map(|&(x, y)| Vector2::new(x, y)).collect()
}

/// What the Accueil says while the world is made, once a player is in:
/// hello, and that the velodrome is getting ready, over a line of the
/// accent.
pub fn hello(context: &Context) -> Panel {
    let name = context
        .menus
        .user
        .as_ref()
        .map(|user| user.display_name.trim())
        .filter(|name| !name.is_empty());
    let words = match name {
        Some(name) => tr!("splash.hello", name = name),
        None => t("splash.hello_alone").to_string(),
    };
    let mut panel = Panel::new("", "");
    let mut big = strong(&words, 64, ui::TEXT);
    big.set_autowrap_mode(godot::classes::text_server::AutowrapMode::WORD_SMART);
    panel.body.add_child(&big);
    panel
        .body
        .add_child(&text(t("splash.preparing"), 19, ui::TEXT));
    let mut rule = ColorRect::new_alloc();
    rule.set_color(rgb(ACCENT));
    rule.set_custom_minimum_size(Vector2::new(0.0, 6.0));
    rule.set_mouse_filter(MouseFilter::IGNORE);
    panel.body.add_child(&rule);
    panel
}
