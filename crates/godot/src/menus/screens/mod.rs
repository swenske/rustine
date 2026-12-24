//! Each screen's page: an account's in the frame of the bar
//! ([`ui::Shell`], `bar.rs`), the rest in a panel in the middle
//! ([`ui::Panel`]). This module chooses the frame and holds what the pages
//! share.

mod account;
pub mod achievements;
pub mod avatar;
mod bar;
mod feedback;
mod fitness;
mod ground;
mod home;
mod hud_settings;
pub mod loading;
mod locker;
pub mod map;
mod people;
mod profile;
mod recap;
mod rider_profile;
mod rides;
mod routes;
mod settings;
mod training;
mod update;
mod welcome;

use godot::builtin::Vector2;
use godot::classes::control::{MouseFilter, SizeFlags};
use godot::classes::{Button, ColorRect, HBoxContainer, ProgressBar, VBoxContainer};
use godot::meta::ToGodot;
use godot::obj::{Gd, NewAlloc};
use rustine_game::api::is_unencrypted;
use rustine_game::config::Config;
use rustine_game::devices::Devices;
use rustine_game::gpu::{Cards, Driver};
use rustine_game::i18n::{self, Lang, t};
use rustine_game::menus::settings::Tab;
use rustine_game::menus::{Menus, Screen};
use rustine_game::overview::Overviews;
use rustine_game::route::Found;
use rustine_game::tr;
use rustine_game::update::{Stage, Updater};
use rustine_game::window::Display;

use super::ui::{
    Actions, ERROR, Frame, LINE, Panel, SOFT, TEXT, button, link, pin_badge, rgb, row, strong,
    style, text, word,
};
use super::{Action, Field};

/// What a screen is drawn from.
pub struct Context<'a> {
    pub menus: &'a Menus,
    pub config: &'a Config,
    pub devices: &'a Devices,
    pub found: &'a [Found],
    /// The server's routes being fetched: how many are done, of how many.
    pub fetching: Option<(usize, usize)>,
    pub demo: bool,
    /// A session may be ridden in ERG (`trainer::erg_offered`).
    pub erg_offered: bool,
    /// The previous run ended in a panic.
    pub crashed: bool,
    /// Rides this computer still holds for the server.
    pub waiting: usize,
    /// The size of the screen the window is on, for the window sizes it
    /// has room for; and the computer's screens, to choose the one the
    /// game opens on.
    pub screen: Option<(u32, u32)>,
    pub display: &'a Display,
    /// The screen the HUD is shown on, in its units
    /// (`hud_layout::screen_of` the window): the HUD's page shows it
    /// in its shape.
    pub hud_screen: (f32, f32),
    /// The graphics card, as its driver names it.
    pub gpu: String,
    /// The computer's cards, to choose the one to draw with.
    pub cards: &'a Cards,
    /// The card the settings named, which could not draw: let go.
    pub gpu_undone: Option<&'a str>,
    /// What Godot draws with, where it is one a game may choose; what
    /// the game draws with by itself on this system; and whether
    /// Direct3D 12, which the settings asked for, could not draw: let go.
    pub driver: Option<Driver>,
    pub by_itself: Driver,
    pub driver_undone: bool,
    /// `--low`: the light mode, whatever the settings say.
    pub low_forced: bool,
    pub updater: &'a Updater,
    /// Seconds since 1970, for the rides of the week.
    pub now: i64,
    /// What is read of the routes: their profiles.
    pub overviews: &'a Overviews,
    /// The Accueil says hello while the world is made, once a player is
    /// in (`game.rs`' `arrive`).
    pub hello: bool,
    /// The world is made: the game has the screen (`game.rs`'
    /// `window_follows_world`).
    pub world: bool,
}

/// The meta of what changes on a page as it goes, without the page being
/// built again (a bar, the words beside it): its key ([`Live`]).
pub const LIVE: &str = "rustine_live";

/// What changes as it goes: how far an update's download and installation
/// are, a route getting ready, the server's routes on their way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Live {
    Download,
    DownloadWords,
    Installation,
    Loading,
    LoadingWords,
    Fetching,
}

impl Live {
    const ALL: [Live; 6] = [
        Live::Download,
        Live::DownloadWords,
        Live::Installation,
        Live::Loading,
        Live::LoadingWords,
        Live::Fetching,
    ];

    pub fn key(self) -> String {
        format!("{self:?}")
    }

    pub fn of_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|live| live.key() == key)
    }
}

/// What a [`Live`] thing shows now.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    /// A bar's share, from 0 to 1.
    Share(f64),
    Words(String),
}

impl Context<'_> {
    /// What a thing that changes as it goes shows now.
    pub fn live(&self, live: Live) -> Shown {
        use rustine_game::menus::update::{megabytes, share};
        let stage = &self.updater.stage;
        let total = |offer: &rustine_game::update::Offer| {
            offer.asset.as_ref().map_or(0, |asset| asset.size)
        };
        let received = match stage {
            Stage::Downloading { offer, received } => Some((*received, total(offer))),
            Stage::Installing { offer, .. } | Stage::Ready(offer) => {
                Some((total(offer), total(offer)))
            }
            _ => None,
        };
        match live {
            Live::Download => {
                Shown::Share(received.map_or(0.0, |(got, of)| f64::from(share(got, of))))
            }
            Live::DownloadWords => Shown::Words(received.map_or(String::new(), |(got, of)| {
                tr!(
                    "update.download_progress",
                    received = megabytes(got),
                    total = megabytes(of)
                )
            })),
            Live::Installation => Shown::Share(match stage {
                Stage::Installing { percent, .. } => f64::from((*percent).min(100)) / 100.0,
                Stage::Ready(_) => 1.0,
                _ => 0.0,
            }),
            Live::Loading => Shown::Share(f64::from(self.menus.loading.share)),
            Live::LoadingWords => Shown::Words(
                self.menus
                    .loading
                    .step
                    .unwrap_or(rustine_game::prepare::Step::Reading)
                    .words()
                    .to_string(),
            ),
            Live::Fetching => Shown::Words(match self.fetching {
                Some((done, total)) => tr!("routes.fetching", done = done, total = total),
                None => String::new(),
            }),
        }
    }

    /// What the page shows, in a word: the page is built again when it
    /// changes. What is typed is not in it: the fields show it already;
    /// but what the forms make of it is (`Menus::forms_say`: a button
    /// that can be pressed, a problem said); nor the devices, which show
    /// in a corner of their own; nor what changes as it goes ([`Live`]),
    /// which changes in place.
    pub fn signature(&self) -> String {
        let m = self.menus;
        let u = self.updater;
        let stage = match &u.stage {
            Stage::Idle => "idle".to_string(),
            Stage::Available(offer) => format!("available {}", offer.version),
            Stage::Offered(offer) => format!("offered {}", offer.version),
            Stage::Downloading { .. } => "downloading".to_string(),
            Stage::Installing { .. } => "installing".to_string(),
            Stage::Ready(_) => format!("ready {}", u.asks_sources()),
            Stage::Failed { reason, .. } => format!("failed {reason}"),
        };
        let mut s = stage + "|";
        s += &format!(
            "{:?}|{}|{:?}|{:?}|{:?}|{}|{:?}|{}|{}|{:?}|{}|{}|{:?}|{}",
            m.screen,
            m.busy(),
            m.error,
            m.notice,
            m.user
                .as_ref()
                .map(|u| (&u.username, &u.display_name, u.is_admin)),
            m.server_info.as_ref().map_or("", |i| i.name.as_str()),
            m.account_state,
            m.directory.len(),
            m.other_server,
            self.fetching.is_some(),
            self.found.len(),
            self.waiting,
            self.config.routes_sort,
            i18n::language().code(),
        );
        // Whether a form's button can be pressed, and the problem it says.
        s += &format!("|{}", m.forms_say());
        // Who this computer remembers, and whose forgetting is asked.
        s += &format!("|{}", m.riders_say());
        s += &format!(
            "|{}|{}|{}|{:?}|{}|{:?}|{}|{}",
            m.ending,
            self.devices.controllers.is_empty(),
            self.config.seen_news.len(),
            self.config.here,
            // The colours are made for how the window mixes them.
            super::ui::is_light(),
            m.feedback.form.as_ref().map(|form| form.key()),
            m.feedback.details,
            m.feedback.with_log,
        );
        if m.screen == Screen::Loading {
            let l = &m.loading;
            s += &format!(
                "|{:?}|{:?}|{}|{:?}",
                l.route,
                l.poster,
                l.overview.is_some(),
                l.facts
            );
        }
        if m.screen == Screen::Settings {
            s += &format!("|{:?}|{}", m.privacy.consent, self.devices.seen.len());
            let s2 = &m.settings;
            s += &format!(
                "|{:?}|{:?}|{:?}|{:?}|{:?}|{}|{}|{:?}|{:?}|{:?}",
                s2.tab,
                s2.connections,
                s2.failed,
                s2.linking,
                self.config.video,
                self.config.low_graphics,
                self.config.trainer.resistance,
                self.config.ambiance,
                self.devices.trainer,
                self.devices.control,
            );
            s += &format!("|{:?}|{:?}", self.config.hud, s2.hud);
            // The brakes, greyed without the virtual gears.
            s += &format!("|{}", self.config.trainer.virtual_gears());
            // The trainer's delay measured: what the page shows of it,
            // the same while the grade comes as before it.
            s += &format!("|{:?}", s2.latency.as_ref().map(|m| m.shown()));
            // The screens, which come and go, and the one the window is
            // on: the sizes it may have and the screens to choose from.
            s += &format!("|{:?}", self.display);
        }
        if m.screen == Screen::Welcome {
            // A first start's way round: its step, and what its ticks
            // change of what it shows (the rider's figures as the account
            // says them, once it does).
            let s2 = &m.settings;
            s += &format!(
                "|{:?}|{:?}|{:?}|{:?}|{:?}|{}",
                m.fitness.got.is_some(),
                (m.fitness.ftp, m.fitness.birth_year, &m.fitness.sex),
                m.fitness.max_heart,
                self.config.weight_kg,
                m.server_info.as_ref().map(|i| i.fitness),
                self.config.trainer.heart,
            );
            s += &format!(
                "|{:?}|{:?}|{:?}|{:?}|{}|{}|{}",
                m.welcome.step,
                s2.connections,
                s2.failed,
                s2.linking,
                self.config.trainer.resistance,
                self.config.trainer.controllers,
                self.config.trainer.virtual_gears(),
            );
        }
        if m.screen == Screen::Activity
            && let Some(shown) = &m.rides.shown
        {
            s += &format!(
                "|{}|{}|{:?}|{}|{:?}|{:?}",
                shown.summary.id,
                shown.detail.is_some(),
                shown.failed,
                shown.confirm,
                shown.notice,
                shown.summary.strava,
            );
        }
        if m.screen == Screen::Locker {
            s += &format!(
                "|{:?}|{:?}|{:?}",
                self.config.appearance, self.config.weight_kg, m.country
            );
        }
        if m.screen == Screen::People {
            let p = &m.people;
            s += &format!(
                "|{:?}|{}|{:?}|{}|{:?}|{:?}|{:?}|{}",
                p.circle,
                p.circle_failed,
                p.feed,
                p.feed_failed,
                p.found,
                p.notices,
                p.mails,
                p.follow_back_unticked
            );
        }
        // The bar says who waits for the player's word.
        s += &format!("|{}", m.people.badge());
        // The server the game starts with, or the choice of one.
        s += &format!("|{}", m.starting);
        if m.screen == Screen::Activity
            && let Some(shown) = &m.rides.shown
        {
            s += &format!("|{:?}", shown.bravos);
        }
        if m.screen == Screen::Menu {
            // Who rides now, as the home page lists them.
            s += &format!("|{:?}", m.people.riding);
            // The rides with friends to come, and what each offers now:
            // the way there shows as its hour comes.
            for meetup in rustine_game::meetup::listed(&m.people.meetups) {
                s += &format!("|{meetup:?}{}", meetup.open(rustine_game::clock::now()));
            }
        }
        if matches!(m.screen, Screen::Menu | Screen::Routes) {
            s += &format!(
                "|{:?}|{}|{:?}|{:?}",
                m.choice,
                self.overviews.read(),
                self.config.weight_kg,
                self.config.warm_up
            );
        }
        // The best times of the route whose details show.
        if m.screen == Screen::Routes {
            let sort = self.config.routes_sort.unwrap_or_default();
            let picked = m.picked(self.found, sort, |key| t(key).to_string());
            let board = match &picked {
                rustine_game::menus::routes::Pick::Route(path) => self
                    .found
                    .iter()
                    .find(|f| &f.path == path)
                    .and_then(|route| m.boards.of(route)),
                rustine_game::menus::routes::Pick::Velodrome => m.track_known(),
            };
            s += &format!(
                "|{}|{board:?}|{}|{:?}",
                m.boards.ever,
                m.takes_proposals(),
                m.proposals.mine
            );
            // Who rides each road now, and whether the virtual riders do.
            s += &format!(
                "|{:?}|{}",
                m.rooms.counts, self.config.company.no_virtual_riders
            );
        }
        if m.screen == Screen::Menu {
            s += &format!("|{:?}", m.stats);
        }
        // What a ride over achieved, once the server says.
        if matches!(m.screen, Screen::RideDone | Screen::SessionDone) {
            s += &format!(
                "|{:?}|{:?}",
                m.recap.as_ref().map(|r| (r.started_at, r.heard)),
                m.achievements.mine.as_ref().map(|mine| mine.got.len()),
            );
        }
        if matches!(m.screen, Screen::Training | Screen::SessionDone) {
            let p = &m.training;
            s += &format!("|{}|{}", self.erg_offered, p.erg(self.erg_offered));
            s += &format!(
                "|{:?}|{:?}",
                p.own.iter().map(|own| &own.path).collect::<Vec<_>>(),
                p.own_picked
            );
            s += &format!(
                "|{:?}|{}|{}|{}|{:?}",
                p.plan,
                p.days,
                p.reminder_hour.is_some(),
                m.takes_training(),
                self.config.training
            );
            s += &format!(
                "|{}|{}|{:?}|{}|{}|{:?}",
                p.picked,
                p.ftp_w.is_none(),
                p.road,
                p.done.is_some(),
                p.kept,
                self.config.zones
            );
        }
        if m.screen == Screen::Achievements {
            let a = &m.achievements;
            s += &format!("|{:?}|{}|{:?}", a.mine, a.failed, a.new_ones());
        }
        if m.card.is_some() {
            s += &format!("|{:?}", m.achievements.of);
        }
        if m.screen == Screen::Profile {
            s += &format!("|{}", m.new_achievements(self.config));
        }
        // The profile, the pictures come, a card.
        s += &format!(
            "|{:?}|{}|{:?}",
            m.user.as_ref().map(|u| (
                &u.first_name,
                &u.region,
                &u.strava_url,
                u.avatar,
                u.rename_from
            )),
            m.avatars.came,
            m.card,
        );
        if m.screen == Screen::Profile {
            s += &format!("|{:?}|{:?}", m.country, self.config.weight_kg);
        }
        if m.screen == Screen::Fitness {
            let f = &m.fitness;
            s += &format!(
                "|{:?}|{}|{:?}|{:?}|{:?}|{:?}|{:?}|{}",
                f.got,
                f.failed,
                f.ftp,
                f.max_heart,
                f.birth_year,
                f.sex,
                self.config.weight_kg,
                self.now / 86_400,
            );
        }
        // What the rides offer, or a test said, over the page.
        s += &format!("|{:?}|{:?}", m.fitness.offered, m.fitness.tested);
        if matches!(m.screen, Screen::Menu | Screen::Rides) {
            match &m.rides.latest {
                Some(list) => {
                    for ride in list {
                        s += &format!("|{}:{}", ride.id, ride.title);
                    }
                }
                None => s += &format!("|{}", m.rides.failed),
            }
        }
        s
    }

    /// Whether the page comes before an account, on the Accueil. Once
    /// the world is made, the pages of someone in that the Accueil has
    /// (their vault, a second factor) are the game's, over it, as the
    /// window is; without anyone in, the world goes as they come.
    pub fn on_splash(&self) -> bool {
        on_splash(self.menus, self.demo) && !self.world
    }

    /// Whether the page is an account's, in the frame of the bar: the
    /// routes are in it without an account too, with a bar of their own.
    fn in_shell(&self) -> bool {
        let m = self.menus;
        match m.screen {
            Screen::Routes | Screen::Training | Screen::SessionDone | Screen::RideDone => true,
            Screen::Menu
            | Screen::Rides
            | Screen::People
            | Screen::Locker
            | Screen::Profile
            | Screen::Fitness
            | Screen::Achievements
            | Screen::Activity
            | Screen::Settings => m.with_account(self.demo),
            _ => false,
        }
    }
}

/// A field to type in, which takes the focus back when the page is built
/// again.
#[allow(clippy::too_many_arguments)]
fn input(
    body: &mut Gd<VBoxContainer>,
    actions: &Actions,
    field: Field,
    label: &str,
    value: &str,
    secret: bool,
    hint: &str,
    submit: Option<Action>,
) {
    super::ui::field(
        body,
        label,
        value,
        secret,
        hint,
        &format!("{field:?}"),
        actions,
        move |text| Action::Typed(field, text),
        submit,
    );
}

/// A password's field, with the eye that shows what is typed (`shown`,
/// `Menus::password_shown`).
#[allow(clippy::too_many_arguments)]
fn password(
    body: &mut Gd<VBoxContainer>,
    actions: &Actions,
    field: Field,
    label: &str,
    value: &str,
    shown: bool,
    hint: &str,
    submit: Option<Action>,
) {
    super::ui::password_field(
        body,
        label,
        value,
        shown,
        hint,
        &format!("{field:?}"),
        actions,
        move |text| Action::Typed(field, text),
        submit,
        Action::RevealPassword,
    );
}

/// A button on two lines: a name, and under it, smaller, what there is to
/// know about it.
fn line(name: &str, detail: &str, actions: &Actions, action: Action) -> Gd<Button> {
    let mut b = button("", true, actions, action);
    b.set_accessibility_name(name);
    b.set_accessibility_description(detail);
    let mut column = VBoxContainer::new_alloc();
    column.add_theme_constant_override("separation", 2);
    column.set_mouse_filter(MouseFilter::IGNORE);
    let mut first = strong(name, 18, TEXT);
    first.set_clip_text(true);
    let mut second = word(detail, 14, SOFT);
    second.set_clip_text(true);
    column.add_child(&first);
    column.add_child(&second);
    let wanted = column.get_combined_minimum_size();
    b.add_child(&column);
    // The whole button, but for its margins.
    column.set_anchors_preset(godot::classes::control::LayoutPreset::FULL_RECT);
    column.set_offset(godot::builtin::Side::LEFT, 16.0);
    column.set_offset(godot::builtin::Side::TOP, 10.0);
    column.set_offset(godot::builtin::Side::RIGHT, -16.0);
    column.set_offset(godot::builtin::Side::BOTTOM, -10.0);
    b.set_custom_minimum_size(Vector2::new(0.0, wanted.y + 20.0));
    b.set_h_size_flags(SizeFlags::EXPAND_FILL);
    b
}

/// A cell of a table: its words, and its width (none: what is left).
pub struct Cell {
    pub words: String,
    pub width: Option<f32>,
    pub strong: bool,
    /// A picture before the words, of what a route is ridden on (the
    /// room for it, while that is not known).
    pub ground: Option<Option<rustine_game::overview::Ground>>,
}

pub fn cell(words: impl Into<String>, width: Option<f32>) -> Cell {
    Cell {
        words: words.into(),
        width,
        strong: false,
        ground: None,
    }
}

/// The first cell of a row, in bold.
pub fn name_cell(words: impl Into<String>) -> Cell {
    Cell {
        words: words.into(),
        width: None,
        strong: true,
        ground: None,
    }
}

/// The head of a table's columns.
fn table_head(cells: &[Cell]) -> Gd<HBoxContainer> {
    let mut head = row();
    head.add_theme_constant_override("separation", 12);
    let mut pad = godot::classes::Control::new_alloc();
    pad.set_custom_minimum_size(Vector2::new(4.0, 0.0));
    head.add_child(&pad);
    for c in cells {
        let mut label = strong(&c.words, 13, SOFT);
        match c.width {
            Some(width) => label.set_custom_minimum_size(Vector2::new(width, 0.0)),
            None => label.set_h_size_flags(SizeFlags::EXPAND_FILL),
        }
        head.add_child(&label);
    }
    // As far from the right as a row's cells are.
    let mut pad = godot::classes::Control::new_alloc();
    pad.set_custom_minimum_size(Vector2::new(4.0, 0.0));
    head.add_child(&pad);
    head
}

/// A row of a table: a button as wide as the table, its cells in it; the
/// one `chosen` on paper.
fn table_row(cells: &[Cell], chosen: bool, actions: &Actions, action: Action) -> Gd<Button> {
    let mut b = button("", true, actions, action);
    let said: Vec<&str> = cells
        .iter()
        .map(|cell| cell.words.as_str())
        .filter(|words| !words.is_empty())
        .collect();
    b.set_accessibility_name(&said.join(", "));
    let words = if chosen {
        super::ui::paint(&mut b, super::ui::PAPER, 0xefe6d6, rgb(super::ui::INK));
        super::ui::INK
    } else {
        for name in ["normal", "disabled"] {
            b.add_theme_stylebox_override(
                name,
                &style(
                    godot::builtin::Color::from_rgba(0.0, 0.0, 0.0, 0.0),
                    10,
                    9.0,
                ),
            );
        }
        TEXT
    };
    let mut cells_row = HBoxContainer::new_alloc();
    cells_row.add_theme_constant_override("separation", 12);
    cells_row.set_mouse_filter(MouseFilter::IGNORE);
    for c in cells {
        if let Some(ground) = c.ground {
            cells_row.add_child(&ground::picto(ground));
        }
        let mut label = if c.strong {
            strong(&c.words, 18, words)
        } else {
            word(&c.words, 17, words)
        };
        label.set_clip_text(true);
        label
            .set_text_overrun_behavior(godot::classes::text_server::OverrunBehavior::TRIM_ELLIPSIS);
        match c.width {
            Some(width) => label.set_custom_minimum_size(Vector2::new(width, 0.0)),
            None => label.set_h_size_flags(SizeFlags::EXPAND_FILL),
        }
        cells_row.add_child(&label);
    }
    let wanted = cells_row.get_combined_minimum_size();
    b.add_child(&cells_row);
    cells_row.set_anchors_preset(godot::classes::control::LayoutPreset::FULL_RECT);
    cells_row.set_offset(godot::builtin::Side::LEFT, 16.0);
    cells_row.set_offset(godot::builtin::Side::RIGHT, -16.0);
    b.set_custom_minimum_size(Vector2::new(wanted.x + 32.0, 50.0));
    b.set_h_size_flags(SizeFlags::EXPAND_FILL);
    b
}

/// A thin line between two rows.
fn rule() -> Gd<ColorRect> {
    let mut rule = ColorRect::new_alloc();
    rule.set_color(rgb(LINE));
    rule.set_custom_minimum_size(Vector2::new(0.0, 1.0));
    rule.set_mouse_filter(MouseFilter::IGNORE);
    rule
}

fn error(body: &mut Gd<VBoxContainer>, error: &Option<String>) {
    if let Some(e) = error {
        body.add_child(&text(e, 18, ERROR));
    }
}

fn muted(body: &mut Gd<VBoxContainer>, words: &str) {
    body.add_child(&text(words, 14, SOFT));
}

/// The server is waited for.
fn spinner(body: &mut Gd<VBoxContainer>, words: &str) {
    body.add_child(&text(&format!("…  {words}"), 16, SOFT));
}

/// What heads a part of a page.
fn heading(body: &mut Gd<VBoxContainer>, words: &str) {
    body.add_child(&strong(&words.to_uppercase(), 15, SOFT));
}

/// Says so when the password is about to travel in clear.
fn unencrypted(body: &mut Gd<VBoxContainer>, server: &str) {
    if is_unencrypted(server) {
        muted(body, t("connect.unencrypted"));
    }
}

/// What the menus say of a newer version that is not on the screen: put
/// off (with the way to it), or to be fetched from the website by a build
/// that cannot install it.
fn notice(body: &mut Gd<VBoxContainer>, context: &Context, actions: &Actions) {
    let Stage::Available(offer) = &context.updater.stage else {
        return;
    };
    if !context.updater.installs(offer) {
        body.add_child(&text(
            &tr!("update.available", version = offer.version),
            18,
            SOFT,
        ));
        return;
    }
    let mut r = row();
    r.add_child(&word(
        &tr!("update.offered", version = offer.version),
        18,
        SOFT,
    ));
    r.add_child(&link(t("update.install"), 18, actions, Action::UpdateAgain));
    body.add_child(&r);
}

/// A bar of how far something is (`live`: what it shows, changed in place
/// as it goes), under its name, and words beside it (`words`, the same).
fn bar(
    body: &mut Gd<VBoxContainer>,
    name: (&str, Option<Live>),
    live: Live,
    words: Option<Live>,
    context: &Context,
) {
    let mut label = text(name.0, 14, SOFT);
    if let Some(changing) = name.1 {
        label.set_meta(LIVE, &changing.key().to_variant());
    }
    body.add_child(&label);
    let mut progress = ProgressBar::new_alloc();
    progress.set_min(0.0);
    progress.set_max(1.0);
    if let Shown::Share(done) = context.live(live) {
        progress.set_value(done);
    }
    progress.set_meta(LIVE, &live.key().to_variant());
    progress.set_show_percentage(false);
    progress.set_custom_minimum_size(Vector2::new(0.0, 18.0));
    progress.add_theme_stylebox_override("background", &style(rgb(super::ui::DEEP), 9, 0.0));
    progress.add_theme_stylebox_override("fill", &style(rgb(super::ui::ACCENT), 9, 0.0));
    body.add_child(&progress);
    if let Some(words) = words {
        let shown = match context.live(words) {
            Shown::Words(words) => words,
            Shown::Share(_) => String::new(),
        };
        let mut detail = text(&shown, 14, SOFT);
        detail.set_meta(LIVE, &words.key().to_variant());
        body.add_child(&detail);
    }
}

/// The last line of every page: the version, the logs, the video and
/// trainer settings where `settings` asks for them (not where the bar
/// leads to them), but on the screens of the Accueil, where one connects
/// and chooses who rides, even over the world (the owner's wish of
/// 2026-12-14), and not where one already is, and the languages.
fn footer(frame: &mut Frame, context: &Context, actions: &Actions, settings: bool) {
    let settings = settings && !on_splash(context.menus, context.demo);
    let small = 13;
    let f = frame.footer();
    f.add_child(&word(
        &tr!("footer.version", version = env!("CARGO_PKG_VERSION")),
        small,
        SOFT,
    ));
    // The log's folder, which Android keeps for the game alone: a
    // report carries the log there.
    if !rustine_game::TOUCH {
        f.add_child(&link(t("footer.logs"), small, actions, Action::Logs));
    }
    let on = |tab| context.menus.screen == Screen::Settings && context.menus.settings_tab() == tab;
    if settings && !on(Tab::Video) {
        let mut l = link(
            t("footer.video"),
            small,
            actions,
            Action::Settings(Tab::Video),
        );
        l.set_tooltip_text(t("footer.video_hint"));
        if rustine_game::news::on_page(context.config, Tab::Video) {
            pin_badge(&mut l, None);
        }
        f.add_child(&l);
    }
    if settings && !on(Tab::Trainer) {
        let mut l = link(
            t("footer.trainer"),
            small,
            actions,
            Action::Settings(Tab::Trainer),
        );
        l.set_tooltip_text(t("footer.trainer_hint"));
        // Something new there, until it is seen.
        if rustine_game::news::on_page(context.config, Tab::Trainer) {
            pin_badge(&mut l, None);
        }
        f.add_child(&l);
    }
    // The languages, each under its own name.
    for lang in Lang::ALL {
        let code = lang.code().to_uppercase();
        if lang == i18n::language() {
            f.add_child(&word(&code, small, TEXT));
        } else {
            let mut l = link(&code, small, actions, Action::Language(lang));
            l.set_tooltip_text(lang.name());
            f.add_child(&l);
        }
    }
}

/// What the Ride's buttons do in the menus, where its controllers are
/// found.
fn controller_hints(frame: &mut Frame, context: &Context) {
    if context.devices.controllers.is_empty() {
        return;
    }
    let f = frame.footer();
    let mut gap = super::ui::spring();
    gap.set_mouse_filter(MouseFilter::IGNORE);
    f.add_child(&gap);
    f.add_child(&word(t("footer.controllers"), 13, SOFT));
}

/// Whether the screen up comes before an account, on the Accueil
/// (`splash.rs`): the choice of a server, signing in, making an account,
/// what a server asks then, and the settings without one. The game has
/// no world there (`game.rs`' `arrive`).
pub fn on_splash(m: &Menus, demo: bool) -> bool {
    match m.screen {
        Screen::Connect
        | Screen::Setup
        | Screen::Login
        | Screen::Identity
        | Screen::SecondFactor
        | Screen::Enrol
        | Screen::RecoveryKey
        | Screen::VaultLocked
        | Screen::Shield
        | Screen::Register
        | Screen::Riders
        | Screen::Account => true,
        Screen::Settings => !m.with_account(demo),
        _ => false,
    }
}

/// The page of the screen that is up.
pub fn page(context: &Context, actions: &Actions) -> Frame {
    // Before an account, the Accueil around the screen's panel, which is
    // made on paper.
    if context.on_splash() || context.hello {
        let frame = {
            let _paper = super::ui::OnPaper::begin();
            if context.hello {
                Frame::Panel(super::splash::hello(context))
            } else {
                built(context, actions)
            }
        };
        return match frame {
            Frame::Panel(panel) => Frame::Splash(Box::new(super::splash::Splash::around(panel))),
            other => other,
        };
    }
    built(context, actions)
}

/// The page of the screen up, in its frame.
fn built(context: &Context, actions: &Actions) -> Frame {
    // An update has the screen until it is done or declined, but never
    // during a ride.
    if let Some(panel) = update::update(context, actions) {
        let mut frame = Frame::Panel(panel);
        footer(&mut frame, context, actions, true);
        return frame;
    }
    // What the player tells the administrators, over any page but a
    // ride's.
    if let Some(panel) = feedback::feedback(context, actions) {
        let mut frame = Frame::Panel(panel);
        footer(&mut frame, context, actions, true);
        return frame;
    }
    // A rider's card, over any page but a ride's.
    if context.menus.screen != Screen::Ride
        && let Some(panel) = rider_profile::rider_card(context, actions)
    {
        let mut frame = Frame::Panel(panel);
        footer(&mut frame, context, actions, true);
        return frame;
    }
    // What the rides offer, once a ride ended, over any page but a
    // ride's.
    if context.menus.screen != Screen::Ride
        && let Some(panel) = fitness::offered(context, actions)
    {
        let mut frame = Frame::Panel(panel);
        footer(&mut frame, context, actions, true);
        return frame;
    }
    let m = context.menus;
    if context.in_shell() {
        let account = m.with_account(context.demo);
        let mut shell = match m.screen {
            Screen::Menu => home::home(context, actions),
            Screen::Routes => routes::routes(context, actions),
            Screen::Rides => rides::list(context, actions),
            Screen::People => people::people(context, actions),
            Screen::Activity => rides::activity(context, actions),
            Screen::Locker => locker::locker(context, actions),
            Screen::Profile => rider_profile::profile(context, actions),
            Screen::Fitness => fitness::fitness(context, actions),
            Screen::Achievements => achievements::achievements(context, actions),
            Screen::Training => training::training(context, actions),
            Screen::SessionDone => training::done(context, actions),
            Screen::RideDone => recap::page(context, actions),
            _ => settings::settings_shell(context, actions),
        };
        bar::fill(&mut shell, context, actions);
        let mut frame = Frame::Shell(shell);
        footer(&mut frame, context, actions, !account);
        controller_hints(&mut frame, context);
        return frame;
    }
    // A route on its way: its poster.
    if m.screen == Screen::Loading {
        let mut frame = Frame::Poster(Box::new(loading::Poster::new(context, actions)));
        footer(&mut frame, context, actions, true);
        controller_hints(&mut frame, context);
        return frame;
    }
    let panel = match m.screen {
        Screen::Connect => account::connect(context, actions),
        Screen::Setup => account::setup(context, actions),
        Screen::Login => account::login(context, actions),
        Screen::Riders => account::riders(context, actions),
        Screen::SecondFactor => account::second_factor(context, actions),
        Screen::Identity => account::identity(context, actions),
        Screen::Enrol => account::enrol(context, actions),
        Screen::RecoveryKey => account::recovery_key(context, actions),
        Screen::VaultLocked => account::vault_locked(context, actions),
        Screen::Shield => account::shield(context, actions),
        Screen::Register => account::register(context, actions),
        Screen::Account => account::account(context, actions),
        Screen::Settings => settings::settings_panel(context, actions),
        Screen::Welcome => welcome::welcome(context, actions),
        Screen::Ride => update::ending(context, actions),
        // The pages of an account, without one: back to where one starts.
        _ => {
            let mut panel = Panel::new(t("menu.ride"), "");
            panel.body.add_child(&button(
                t("common.back"),
                true,
                actions,
                Action::Show(Screen::Connect),
            ));
            panel
        }
    };
    let mut frame = Frame::Panel(panel);
    // The question in a ride is only that.
    if m.screen != Screen::Ride {
        footer(&mut frame, context, actions, true);
        controller_hints(&mut frame, context);
    }
    frame
}

/// A figure: its value large, its unit beside it, its name under it.
fn figure(grid: &mut Gd<godot::classes::GridContainer>, value: &str, unit: &str, name: &str) {
    let mut cell = VBoxContainer::new_alloc();
    cell.add_theme_constant_override("separation", 0);
    let mut r = HBoxContainer::new_alloc();
    r.add_theme_constant_override("separation", 6);
    r.add_child(&strong(value, 28, TEXT));
    if !unit.is_empty() {
        r.add_child(&word(unit, 16, SOFT));
    }
    cell.add_child(&r);
    cell.add_child(&word(name, 13, SOFT));
    cell.set_h_size_flags(SizeFlags::EXPAND_FILL);
    grid.add_child(&cell);
}

/// A box of a page: ink, a little see-through, around a column.
fn card(separation: i32) -> (Gd<godot::classes::PanelContainer>, Gd<VBoxContainer>) {
    let mut inside = super::ui::column(separation);
    inside.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let panel = super::ui::boxed(&inside, 215, 20.0);
    (panel, inside)
}
