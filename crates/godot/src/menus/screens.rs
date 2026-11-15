//! Each screen's card, as the Bevy game's menus drew it.

use godot::builtin::Vector2;
use godot::classes::control::{MouseFilter, SizeFlags};
use godot::classes::{
    Button, CheckBox, GridContainer, HBoxContainer, HFlowContainer, HSlider, LineEdit,
    OptionButton, PanelContainer, ProgressBar, SpinBox, VBoxContainer,
};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::api::is_unencrypted;
use rustine_game::config::{
    AntiAliasing, Config, DEFAULT_WEIGHT_KG, SeasonChoice, SortBy, WeatherChoice,
};
use rustine_game::devices::Devices;
use rustine_game::i18n::{self, Lang, number, t};
use rustine_game::menus::locker::{Part, WEIGHT_KG};
use rustine_game::menus::rides::{
    Chart, GARMIN_IMPORT, Latest, STRAVA_IMPORT, StravaLine, brief, figures, headline, waiting,
};
use rustine_game::menus::routes::{HOME, groups};
use rustine_game::menus::settings::{
    Change, START_HOURS, Tab, anti_aliasing_name, hour_name, season_name, trainer_state,
    weather_name,
};
use rustine_game::menus::update::{megabytes, share};
use rustine_game::menus::{EXAMPLE_SERVER, Menus, Screen};
use rustine_game::route::Found;
use rustine_game::update::{Offer, Stage, Updater};
use rustine_game::velodrome::LAP_M;
use rustine_game::{tr, trn};
use rustine_net::api::AccountState;

use super::ui::{
    ACCENT, Actions, Card, ERROR, FOUND, INK, MUTED, button, check, link, primary, rgb, row, text,
    word,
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
    /// The previous run ended in a panic.
    pub crashed: bool,
    /// Rides this computer still holds for the server.
    pub waiting: usize,
    /// The screen's size, for the window sizes it has room for.
    pub screen: Option<(u32, u32)>,
    /// The graphics card, as its driver names it.
    pub gpu: String,
    /// `--low`: the light mode, whatever the settings say.
    pub low_forced: bool,
    pub updater: &'a Updater,
}

impl Context<'_> {
    /// What the card shows, in a word: the card is built again when it
    /// changes. What is typed is not in it: the fields show it already.
    pub fn signature(&self) -> String {
        let m = self.menus;
        let u = self.updater;
        let stage = match &u.stage {
            Stage::Idle => "idle".to_string(),
            Stage::Available(offer) => format!("available {}", offer.version),
            Stage::Offered(offer) => format!("offered {}", offer.version),
            Stage::Downloading { received, .. } => format!("downloading {}", received / 524_288),
            Stage::Installing { percent, .. } => format!("installing {percent}"),
            Stage::Ready(_) => "ready".to_string(),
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
            self.fetching,
            self.found.len(),
            self.waiting,
            self.config.routes_sort,
            i18n::language().code(),
        );
        if m.screen == Screen::Loading {
            let l = &m.loading;
            // Every two hundredths: no more cards than the bar shows.
            s += &format!("|{:?}|{:?}|{}", l.route, l.step, (l.share * 50.0).round());
        }
        if m.screen == Screen::Settings {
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
            s += &format!("|{:?}|{:?}", self.config.appearance, self.config.weight_kg);
        }
        if matches!(m.screen, Screen::Menu | Screen::Routes) {
            let d = self.devices;
            s += &format!(
                "|{}|{:?}|{:?}|{:?}|{}",
                d.status, d.trainer, d.controllers, d.heart_strap, m.requests
            );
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
}

/// A field to type in, which takes the focus back when the card is built
/// again.
#[allow(clippy::too_many_arguments)]
fn input(
    body: &mut Gd<VBoxContainer>,
    fields: &mut Vec<(Field, Gd<LineEdit>)>,
    actions: &Actions,
    field: Field,
    label: &str,
    value: &str,
    secret: bool,
    hint: &str,
    submit: Option<Action>,
) {
    let mut edit = super::ui::field(
        body,
        label,
        value,
        secret,
        hint,
        actions,
        move |text| Action::Typed(field, text),
        submit,
    );
    let focus = actions.clone();
    edit.signals()
        .focus_entered()
        .connect(move || focus.borrow_mut().push(Action::Focused(field)));
    fields.push((field, edit.clone()));
    let _ = &mut edit;
}

/// A button on two lines: a name, and under it, smaller, what there is to
/// know about it.
fn line(name: &str, detail: &str, actions: &Actions, action: Action) -> Gd<Button> {
    let mut b = button("", true, actions, action);
    let mut column = VBoxContainer::new_alloc();
    column.add_theme_constant_override("separation", 0);
    column.set_mouse_filter(MouseFilter::IGNORE);
    let mut first = word(name, 18, INK);
    first.set_mouse_filter(MouseFilter::IGNORE);
    first.set_clip_text(true);
    let mut second = word(detail, 14, MUTED);
    second.set_mouse_filter(MouseFilter::IGNORE);
    second.set_clip_text(true);
    column.add_child(&first);
    column.add_child(&second);
    let wanted = column.get_combined_minimum_size();
    b.add_child(&column);
    // The whole button, but for its margins.
    column.set_anchors_preset(godot::classes::control::LayoutPreset::FULL_RECT);
    column.set_offset(godot::builtin::Side::LEFT, 16.0);
    column.set_offset(godot::builtin::Side::TOP, 8.0);
    column.set_offset(godot::builtin::Side::RIGHT, -16.0);
    column.set_offset(godot::builtin::Side::BOTTOM, -8.0);
    b.set_custom_minimum_size(Vector2::new(0.0, wanted.y + 16.0));
    b.set_h_size_flags(SizeFlags::EXPAND_FILL);
    b
}

fn error(body: &mut Gd<VBoxContainer>, error: &Option<String>) {
    if let Some(e) = error {
        body.add_child(&text(e, 18, ERROR));
    }
}

fn muted(body: &mut Gd<VBoxContainer>, words: &str) {
    body.add_child(&text(words, 14, MUTED));
}

/// The server is waited for.
fn spinner(body: &mut Gd<VBoxContainer>, words: &str) {
    body.add_child(&text(&format!("…  {words}"), 16, MUTED));
}

/// Says so when the password is about to travel in clear.
fn unencrypted(body: &mut Gd<VBoxContainer>, server: &str) {
    if is_unencrypted(server) {
        muted(body, t("connect.unencrypted"));
    }
}

/// What the game finds on the bike.
fn devices_panel(body: &mut Gd<VBoxContainer>, devices: &Devices) {
    let mut style = godot::classes::StyleBoxFlat::new_gd();
    style.set_bg_color(rgb(0xf3ead9));
    style.set_corner_radius_all(10);
    style.set_content_margin_all(12.0);
    let mut frame = PanelContainer::new_alloc();
    frame.add_theme_stylebox_override("panel", &style);
    let mut column = VBoxContainer::new_alloc();
    let mut line = |what: &str, value: Option<String>| {
        let mut r = row();
        r.add_child(&word(what, 18, MUTED));
        match value {
            Some(v) => r.add_child(&word(&format!("● {v}"), 18, FOUND)),
            None => r.add_child(&word(t("devices.not_found"), 18, MUTED)),
        }
        column.add_child(&r);
    };
    line(t("devices.trainer"), devices.trainer.clone());
    line(
        t("devices.controllers"),
        (!devices.controllers.is_empty()).then(|| devices.controllers.join(", ")),
    );
    line(t("devices.heart"), devices.heart_strap.clone());
    column.add_child(&text(&devices.status, 14, MUTED));
    frame.add_child(&column);
    body.add_child(&frame);
}

/// The last line of every card: the version, the logs, the video and
/// trainer settings (not where one already is), and the languages.
fn footer(card: &mut Card, context: &Context, actions: &Actions) {
    let small = 12;
    let f = &mut card.footer;
    f.add_child(&word(
        &tr!("footer.version", version = env!("CARGO_PKG_VERSION")),
        small,
        MUTED,
    ));
    f.add_child(&link(t("footer.logs"), small, actions, Action::Logs));
    let on = |tab| context.menus.screen == Screen::Settings && context.menus.settings_tab() == tab;
    if !on(Tab::Video) {
        let mut l = link(
            t("footer.video"),
            small,
            actions,
            Action::Settings(Tab::Video),
        );
        l.set_tooltip_text(t("footer.video_hint"));
        f.add_child(&l);
    }
    if !on(Tab::Trainer) {
        let mut l = link(
            t("footer.trainer"),
            small,
            actions,
            Action::Settings(Tab::Trainer),
        );
        l.set_tooltip_text(t("footer.trainer_hint"));
        f.add_child(&l);
    }
    // The languages, each under its own name.
    for lang in Lang::ALL {
        let code = lang.code().to_uppercase();
        if lang == i18n::language() {
            f.add_child(&word(&code, small, INK));
        } else {
            let mut l = link(&code, small, actions, Action::Language(lang));
            l.set_tooltip_text(lang.name());
            f.add_child(&l);
        }
    }
}

/// The card of the screen that is up.
pub fn card(context: &Context, actions: &Actions, fields: &mut Vec<(Field, Gd<LineEdit>)>) -> Card {
    let m = context.menus;
    let busy = m.busy();
    // An update has the screen until it is done or declined, but never
    // during a ride.
    if let Some(mut card) = update(context, actions) {
        footer(&mut card, context, actions);
        return card;
    }
    let mut card = match m.screen {
        Screen::Connect => connect(context, actions, fields),
        Screen::Setup => {
            let mut card = Card::new(
                t("setup.title"),
                &tr!("setup.subtitle", name = m.server_name()),
            );
            let b = &mut card.body;
            input(
                b,
                fields,
                actions,
                Field::Code,
                t("setup.code"),
                &m.code,
                false,
                "XXXX-XXXX-XXXX",
                None,
            );
            input(
                b,
                fields,
                actions,
                Field::Username,
                t("common.username"),
                &m.username,
                false,
                t("setup.username_hint"),
                None,
            );
            input(
                b,
                fields,
                actions,
                Field::DisplayName,
                t("common.display_name_optional"),
                &m.display_name,
                false,
                t("setup.display_name_hint"),
                None,
            );
            input(
                b,
                fields,
                actions,
                Field::Email,
                t("setup.email_optional"),
                &m.email,
                false,
                t("setup.email_hint"),
                None,
            );
            input(
                b,
                fields,
                actions,
                Field::Password,
                t("common.password"),
                &m.password,
                true,
                t("common.password_hint"),
                None,
            );
            input(
                b,
                fields,
                actions,
                Field::PasswordAgain,
                t("common.password_confirm"),
                &m.password_again,
                true,
                "",
                None,
            );
            let (ready, problem) = m.setup_form();
            if let Some(p) = &problem {
                muted(b, p);
            }
            unencrypted(b, &m.server);
            error(b, &m.error);
            b.add_child(&primary(
                t("setup.title"),
                ready && !busy,
                actions,
                Action::Setup,
            ));
            if busy {
                spinner(b, "");
            }
            b.add_child(&link(
                t("common.change_server"),
                18,
                actions,
                Action::Show(Screen::Connect),
            ));
            card
        }
        Screen::Login => {
            let mut card = Card::new(
                t("login.title"),
                &tr!("login.subtitle", name = m.server_name()),
            );
            let b = &mut card.body;
            notice(b, context, actions);
            input(
                b,
                fields,
                actions,
                Field::Username,
                t("common.username"),
                &m.username,
                false,
                "",
                None,
            );
            input(
                b,
                fields,
                actions,
                Field::Password,
                t("common.password"),
                &m.password,
                true,
                "",
                Some(Action::Login),
            );
            unencrypted(b, &m.server);
            error(b, &m.error);
            let ready = !m.username.trim().is_empty() && !m.password.is_empty();
            b.add_child(&primary(
                t("common.log_in"),
                ready && !busy,
                actions,
                Action::Login,
            ));
            if busy {
                spinner(b, "");
            }
            let mut r = row();
            if m.takes_accounts() {
                r.add_child(&link(
                    t("login.create_account"),
                    18,
                    actions,
                    Action::Show(Screen::Register),
                ));
            }
            r.add_child(&link(t("login.forgot"), 18, actions, Action::Forgot));
            b.add_child(&r);
            let mut r = row();
            r.add_child(&button(
                t("connect.try_without_account"),
                true,
                actions,
                Action::TryWithoutAccount,
            ));
            r.add_child(&link(
                t("common.change_server"),
                18,
                actions,
                Action::Show(Screen::Connect),
            ));
            b.add_child(&r);
            card
        }
        Screen::Register => {
            let mut card = Card::new(
                t("register.title"),
                &tr!("register.subtitle", name = m.server_name()),
            );
            let b = &mut card.body;
            input(
                b,
                fields,
                actions,
                Field::Username,
                t("common.username"),
                &m.username,
                false,
                t("register.username_hint"),
                None,
            );
            input(
                b,
                fields,
                actions,
                Field::DisplayName,
                t("common.display_name_optional"),
                &m.display_name,
                false,
                t("register.display_name_hint"),
                None,
            );
            input(
                b,
                fields,
                actions,
                Field::Email,
                t("register.email"),
                &m.email,
                false,
                t("register.email_hint"),
                None,
            );
            input(
                b,
                fields,
                actions,
                Field::Password,
                t("common.password"),
                &m.password,
                true,
                t("common.password_hint"),
                None,
            );
            input(
                b,
                fields,
                actions,
                Field::PasswordAgain,
                t("common.password_confirm"),
                &m.password_again,
                true,
                "",
                None,
            );
            input(
                b,
                fields,
                actions,
                Field::Message,
                t("register.message"),
                &m.message,
                false,
                t("register.message_hint"),
                None,
            );
            if let Some(problem) = m.register_problem() {
                muted(b, &problem);
            }
            unencrypted(b, &m.server);
            error(b, &m.error);
            b.add_child(&primary(
                t("register.ask"),
                m.register_ready() && !busy,
                actions,
                Action::Register,
            ));
            if busy {
                spinner(b, "");
            }
            b.add_child(&link(
                t("register.have_account"),
                18,
                actions,
                Action::Show(Screen::Login),
            ));
            card
        }
        Screen::Account => account(context, actions, fields),
        Screen::Locker => locker(context, actions),
        Screen::Settings => settings(context, actions),
        Screen::Activity => activity(context, actions),
        Screen::Menu => menu(context, actions),
        Screen::Routes => routes(context, actions),
        Screen::Loading => loading(context, actions),
        // The other screens come with the next pieces of the menus.
        Screen::Ride => {
            let mut card = Card::new(t("menu.ride"), "");
            card.body.add_child(&button(
                t("common.back"),
                true,
                actions,
                Action::Show(Screen::Menu),
            ));
            card
        }
    };
    footer(&mut card, context, actions);
    card
}

fn connect(context: &Context, actions: &Actions, fields: &mut Vec<(Field, Gd<LineEdit>)>) -> Card {
    let m = context.menus;
    let busy = m.busy();
    let listed = !m.directory.is_empty() && !m.other_server;
    let subtitle = if listed {
        t("connect.subtitle_listed")
    } else {
        t("connect.subtitle_address")
    };
    let mut card = Card::new(t("connect.title"), subtitle);
    let b = &mut card.body;
    notice(b, context, actions);
    if context.crashed {
        b.add_child(&text(t("connect.crashed"), 18, MUTED));
    }
    if listed {
        for (k, instance) in m.directory.iter().enumerate() {
            let mut choice = button(
                &format!("@{}  ·  {}", instance.handle, instance.name),
                !busy,
                actions,
                Action::Pick(k),
            );
            choice.set_h_size_flags(SizeFlags::EXPAND_FILL);
            choice.set_custom_minimum_size(Vector2::new(0.0, 40.0));
            b.add_child(&choice);
            if !instance.description.is_empty() {
                muted(b, &instance.description);
            }
        }
        error(b, &m.error);
    } else {
        input(
            b,
            fields,
            actions,
            Field::Server,
            t("connect.server"),
            &m.server,
            false,
            EXAMPLE_SERVER,
            Some(Action::CheckServer),
        );
        error(b, &m.error);
        b.add_child(&primary(
            t("common.log_in"),
            !busy && !m.server.trim().is_empty(),
            actions,
            Action::CheckServer,
        ));
    }
    if busy {
        spinner(b, t("connect.connecting"));
    }
    let mut r = row();
    r.add_child(&button(
        t("connect.try_without_account"),
        true,
        actions,
        Action::TryWithoutAccount,
    ));
    if listed {
        r.add_child(&link(
            t("connect.other_server"),
            18,
            actions,
            Action::OtherServer(true),
        ));
    } else if !m.directory.is_empty() {
        r.add_child(&link(
            t("connect.back_to_list"),
            18,
            actions,
            Action::OtherServer(false),
        ));
    }
    b.add_child(&r);
    card
}

fn account(context: &Context, actions: &Actions, fields: &mut Vec<(Field, Gd<LineEdit>)>) -> Card {
    let m = context.menus;
    let busy = m.busy();
    let back = |b: &mut Gd<VBoxContainer>| {
        b.add_child(&link(
            t("register.back_to_login"),
            18,
            actions,
            Action::Show(Screen::Login),
        ));
    };
    match m.account_state {
        Some(AccountState::Unverified) => {
            let mut card = Card::new(
                t("account.unverified_title"),
                t("account.unverified_subtitle"),
            );
            let b = &mut card.body;
            b.add_child(&text(t("account.unverified_text"), 18, INK));
            if let Some(notice) = &m.notice {
                b.add_child(&text(notice, 18, INK));
            }
            error(b, &m.error);
            b.add_child(&primary(
                t("account.done_log_in"),
                !busy,
                actions,
                Action::Login,
            ));
            input(
                b,
                fields,
                actions,
                Field::Email,
                t("account.nothing_received"),
                &m.email,
                false,
                t("account.address_hint"),
                None,
            );
            let mut r = row();
            r.add_child(&button(
                t("account.send_again"),
                m.resendable() && !busy,
                actions,
                Action::Resend,
            ));
            b.add_child(&r);
            if busy {
                spinner(b, "");
            }
            back(b);
            card
        }
        Some(AccountState::Pending) => {
            let mut card = Card::new(t("account.pending_title"), t("account.pending_subtitle"));
            let b = &mut card.body;
            b.add_child(&text(t("account.pending_text"), 18, INK));
            error(b, &m.error);
            b.add_child(&primary(
                t("account.try_again"),
                !busy,
                actions,
                Action::Login,
            ));
            if busy {
                spinner(b, "");
            }
            back(b);
            card
        }
        Some(AccountState::Rejected) => {
            let mut card = Card::new(t("account.rejected_title"), "");
            muted(&mut card.body, t("account.rejected_text"));
            back(&mut card.body);
            card
        }
        _ => {
            let mut card = Card::new(t("account.disabled_title"), "");
            muted(&mut card.body, t("account.disabled_text"));
            back(&mut card.body);
            card
        }
    }
}

/// A row of colours to pick one from: each a round swatch, the one worn
/// ringed.
fn swatches(part: Part, current: u32, actions: &Actions) -> Gd<HFlowContainer> {
    let mut flow = HFlowContainer::new_alloc();
    flow.add_theme_constant_override("h_separation", 5);
    flow.add_theme_constant_override("v_separation", 5);
    for &hex in part.palette() {
        let mut swatch = button("", true, actions, Action::Colour(part, hex));
        let chosen = current == hex;
        for name in ["normal", "hover", "pressed"] {
            let mut style = godot::classes::StyleBoxFlat::new_gd();
            style.set_bg_color(rgb(hex));
            style.set_corner_radius_all(12);
            style.set_border_width_all(if chosen { 3 } else { 1 });
            style.set_border_color(rgb(if chosen { INK } else { MUTED }));
            swatch.add_theme_stylebox_override(name, &style);
        }
        swatch.set_custom_minimum_size(Vector2::new(24.0, 24.0));
        flow.add_child(&swatch);
    }
    flow
}

/// The Vestiaire: the colours of the rider, tried on at once, and the
/// cyclist's weight.
fn locker(context: &Context, actions: &Actions) -> Card {
    let m = context.menus;
    let busy = m.busy();
    let mut look = context.config.appearance.unwrap_or_default();
    let weight = context.config.weight_kg.unwrap_or(DEFAULT_WEIGHT_KG);
    let mut card = Card::new(t("locker.title"), t("locker.subtitle"));
    let b = &mut card.body;
    // Seven rows of colours: closer together than a form's fields.
    b.add_theme_constant_override("separation", 6);
    for part in Part::ALL {
        muted(b, part.label());
        b.add_child(&swatches(part, part.of(&mut look).0, actions));
    }
    let mut r = row();
    r.add_child(&word(t("locker.weight"), 14, MUTED));
    let mut kg = SpinBox::new_alloc();
    kg.set_min(f64::from(WEIGHT_KG.0));
    kg.set_max(f64::from(WEIGHT_KG.1));
    kg.set_step(1.0);
    kg.set_value_no_signal(f64::from(weight.round()));
    kg.set_suffix("kg");
    let typed = actions.clone();
    kg.signals()
        .value_changed()
        .connect(move |value: f64| typed.borrow_mut().push(Action::Weight(value as f32)));
    r.add_child(&kg);
    b.add_child(&r);
    muted(b, t("locker.weight_note"));
    if let Some(notice) = &m.notice {
        b.add_child(&text(notice, 18, INK));
    }
    error(b, &m.error);
    b.add_child(&primary(
        t("locker.save"),
        !busy,
        actions,
        Action::SaveLocker,
    ));
    let mut r = row();
    r.add_child(&link(t("common.back"), 18, actions, Action::BackToMenu));
    b.add_child(&r);
    if busy {
        spinner(b, "");
    }
    card
}

fn menu(context: &Context, actions: &Actions) -> Card {
    let m = context.menus;
    let busy = m.busy();
    let (title, role) = m.greeting(context.config);
    let mut card = Card::new(&title, &role);
    let b = &mut card.body;
    notice(b, context, actions);
    b.add_child(&primary(
        t("menu.ride"),
        true,
        actions,
        Action::Show(Screen::Routes),
    ));
    let is_admin = m.user.as_ref().is_some_and(|u| u.is_admin);
    let mut r = row();
    r.add_child(&button(
        t("menu.locker"),
        true,
        actions,
        Action::Show(Screen::Locker),
    ));
    if m.keeps_rides() {
        r.add_child(&button(
            t("menu.settings"),
            true,
            actions,
            Action::Settings(Tab::Rides),
        ));
    }
    if is_admin {
        r.add_child(&button(
            t("menu.administration"),
            true,
            actions,
            Action::Administration,
        ));
    }
    if is_admin && m.requests > 0 {
        r.add_child(&word(&trn!("menu.requests", m.requests), 18, INK));
    }
    b.add_child(&r);
    devices_panel(b, context.devices);
    // The way out before the rides: on a small screen the end of their
    // list is below what shows.
    let mut r = row();
    r.add_child(&button(t("menu.log_out"), !busy, actions, Action::LogOut));
    r.add_child(&button(t("menu.quit"), true, actions, Action::Quit));
    b.add_child(&r);
    if m.keeps_rides() {
        b.add_child(&text(t("menu.rides"), 18, MUTED));
        if let Some(words) = waiting(context.waiting) {
            muted(b, &words);
        }
        match m.rides.latest() {
            Latest::None => muted(b, t("menu.rides_none")),
            Latest::Failed => muted(b, t("menu.rides_failed")),
            Latest::Waiting => spinner(b, ""),
            Latest::Rides(list) => {
                for ride in list {
                    b.add_child(&line(
                        &ride.title,
                        &brief(ride),
                        actions,
                        Action::OpenRide(ride.id),
                    ));
                }
            }
        }
    }
    card
}

fn routes(context: &Context, actions: &Actions) -> Card {
    let m = context.menus;
    let page = m.routes_page(context.demo);
    let mut card = Card::new(t("routes.title"), page.subtitle);
    let b = &mut card.body;
    let sort = context.config.routes_sort.unwrap_or_default();
    let mut r = row();
    r.add_child(&word(t("routes.sort"), 14, MUTED));
    for (by, label) in [
        (SortBy::Name, t("routes.sort_name")),
        (SortBy::Distance, t("routes.sort_distance")),
        (SortBy::Climb, t("routes.sort_climb")),
    ] {
        // The order in use says which way it goes; a click on it turns
        // it round.
        let active = sort.by == by;
        let caption = match (active, sort.descending) {
            (false, _) => label.to_string(),
            (true, false) => format!("{label} ⬆"),
            (true, true) => format!("{label} ⬇"),
        };
        let mut choice = button(&caption, true, actions, Action::Sort(by));
        if active {
            choice.add_theme_color_override("font_color", rgb(ACCENT));
        }
        r.add_child(&choice);
    }
    b.add_child(&r);
    if let Some((done, total)) = context.fetching {
        muted(b, &tr!("routes.fetching", done = done, total = total));
    }
    for group in groups(context.found, sort, |key| t(key).to_string()) {
        b.add_child(&text(t(group.key), 18, MUTED));
        if group.key == HOME {
            let detail = tr!("routes.velodrome_detail", lap = format!("{LAP_M:.0}"));
            b.add_child(&line(
                t("routes.velodrome"),
                &detail,
                actions,
                Action::Ride(None),
            ));
        }
        for found in group.routes {
            let detail = tr!(
                "routes.detail",
                km = number(f64::from(found.length_m) / 1000.0, 1),
                climb = format!("{:.0}", found.climb_m)
            );
            b.add_child(&line(
                &found.name,
                &detail,
                actions,
                Action::Ride(Some(found.path.clone())),
            ));
        }
    }
    if context.found.is_empty() {
        muted(b, t("routes.none"));
    }
    // The way out before the devices: on a small screen they are below
    // what shows.
    let mut r = row();
    match page.back {
        Some(_) => r.add_child(&button(
            t("common.back"),
            true,
            actions,
            Action::BackFromRoutes,
        )),
        None => r.add_child(&button(t("menu.quit"), true, actions, Action::Quit)),
    }
    r.add_child(&link(
        t("routes.open_folder"),
        14,
        actions,
        Action::OpenRoutesFolder,
    ));
    b.add_child(&r);
    if !page.with_account {
        devices_panel(b, context.devices);
    }
    card
}

/// A choice among a few, queuing the action of the one picked.
fn choice<T: Copy + PartialEq + 'static>(
    options: &[(T, String)],
    current: T,
    enabled: bool,
    actions: &Actions,
    action: impl Fn(T) -> Action + 'static,
) -> Gd<OptionButton> {
    let mut picker = OptionButton::new_alloc();
    for (k, (value, name)) in options.iter().enumerate() {
        picker.add_item(name);
        if *value == current {
            picker.select(k as i32);
        }
    }
    picker.set_disabled(!enabled);
    let values: Vec<T> = options.iter().map(|(value, _)| *value).collect();
    let actions = actions.clone();
    picker.signals().item_selected().connect(move |k: i64| {
        if let Some(value) = values.get(k as usize) {
            actions.borrow_mut().push(action(*value));
        }
    });
    picker
}

/// A box to tick for a setting.
fn tick(
    caption: &str,
    on: bool,
    enabled: bool,
    actions: &Actions,
    change: fn(bool) -> Change,
) -> Gd<CheckBox> {
    let mut box_ = check(caption, on, actions, move |on| Action::Change(change(on)));
    box_.set_disabled(!enabled);
    box_
}

/// The settings, in three pages: where rides go on to (with an account
/// on a server that keeps them), the video, the trainer.
fn settings(context: &Context, actions: &Actions) -> Card {
    let m = context.menus;
    let config = context.config;
    let tab = m.settings_tab();
    let rides = m.user.is_some() && m.keeps_rides();
    let subtitle = match tab {
        Tab::Rides => t("settings.subtitle"),
        Tab::Video => t("video.subtitle"),
        Tab::Trainer => t("trainer.subtitle"),
    };
    let mut card = Card::new(t("settings.title"), subtitle);
    let b = &mut card.body;
    let mut tabs = row();
    for (page, name) in [
        (Tab::Rides, t("settings.tab_rides")),
        (Tab::Video, t("settings.tab_video")),
        (Tab::Trainer, t("settings.tab_trainer")),
    ] {
        if page == Tab::Rides && !rides {
            continue;
        }
        let mut b = button(name, page != tab, actions, Action::Tab(page));
        if page == tab {
            let mut on = godot::classes::StyleBoxFlat::new_gd();
            on.set_bg_color(rgb(ACCENT));
            on.set_corner_radius_all(10);
            on.set_content_margin_all(9.0);
            on.set_content_margin(godot::builtin::Side::LEFT, 16.0);
            on.set_content_margin(godot::builtin::Side::RIGHT, 16.0);
            b.add_theme_stylebox_override("disabled", &on);
            b.add_theme_color_override("font_disabled_color", godot::builtin::Color::WHITE);
        }
        tabs.add_child(&b);
    }
    b.add_child(&tabs);
    let title = |b: &mut Gd<VBoxContainer>, words: &str| b.add_child(&text(words, 18, MUTED));
    match tab {
        Tab::Video => {
            b.add_theme_constant_override("separation", 5);
            let video = &config.video;
            title(b, t("video.display"));
            b.add_child(&tick(
                t("video.fullscreen"),
                video.fullscreen,
                true,
                actions,
                Change::Fullscreen,
            ));
            let mut r = row();
            r.add_child(&word(t("video.size"), 18, INK));
            let name = |size: Option<(u32, u32)>| match size {
                Some((width, height)) => tr!("video.size_value", width = width, height = height),
                None => t("video.size_auto").to_string(),
            };
            let mut sizes = vec![(None, name(None))];
            sizes.extend(
                rustine_game::window::sizes_for(context.screen)
                    .into_iter()
                    .map(|size| (Some(size), name(Some(size)))),
            );
            r.add_child(&choice(
                &sizes,
                video.size,
                !video.fullscreen,
                actions,
                |size| Action::Change(Change::Size(size)),
            ));
            b.add_child(&r);
            let mut vsync = tick(t("video.vsync"), video.vsync, true, actions, Change::Vsync);
            vsync.set_tooltip_text(t("video.vsync_hint"));
            b.add_child(&vsync);
            title(b, t("video.picture"));
            let low = config.low_graphics || context.low_forced;
            b.add_child(&tick(
                t("video.low"),
                low,
                !context.low_forced,
                actions,
                Change::Low,
            ));
            muted(b, t("video.low_hint"));
            let mut r = row();
            r.add_child(&word(t("video.anti_aliasing"), 18, INK));
            let ways: Vec<_> = AntiAliasing::ALL
                .into_iter()
                .map(|way| (way, anti_aliasing_name(way).to_string()))
                .collect();
            r.add_child(&choice(&ways, video.anti_aliasing, !low, actions, |way| {
                Action::Change(Change::AntiAliasing(way))
            }));
            b.add_child(&r);
            b.add_child(&tick(
                t("video.bokeh"),
                video.bokeh,
                !low,
                actions,
                Change::Bokeh,
            ));
            let multisample = video.anti_aliasing == AntiAliasing::Multisample;
            let mut occlusion = tick(
                t("video.ambient_occlusion"),
                video.ambient_occlusion,
                !low && !multisample,
                actions,
                Change::Occlusion,
            );
            if multisample {
                occlusion.set_tooltip_text(t("video.ambient_occlusion_not"));
            }
            b.add_child(&occlusion);
            b.add_child(&tick(
                t("video.light_shafts"),
                video.light_shafts,
                !low,
                actions,
                Change::Shafts,
            ));
            b.add_child(&tick(
                t("video.fine_shadows"),
                video.fine_shadows,
                !low,
                actions,
                Change::FineShadows,
            ));
            b.add_child(&tick(
                t("video.sharpening"),
                video.sharpening,
                !low,
                actions,
                Change::Sharpening,
            ));
            b.add_child(&tick(
                t("video.bloom"),
                video.bloom,
                true,
                actions,
                Change::Bloom,
            ));
            // The hour of the world, and whether it goes by.
            title(b, t("video.ambiance"));
            let ambiance = &config.ambiance;
            let mut r = row();
            r.add_child(&word(t("video.start_hour"), 18, INK));
            let mut hours: Vec<_> = START_HOURS.iter().map(|h| (*h, hour_name(*h))).collect();
            if !START_HOURS
                .iter()
                .any(|h| (h - ambiance.start_hour).abs() < 0.01)
            {
                hours.push((ambiance.start_hour, hour_name(ambiance.start_hour)));
            }
            r.add_child(&choice(
                &hours,
                ambiance.start_hour,
                true,
                actions,
                |hour| Action::Change(Change::StartHour(hour)),
            ));
            b.add_child(&r);
            b.add_child(&tick(
                t("video.time_passes"),
                ambiance.time_passes,
                true,
                actions,
                Change::TimePasses,
            ));
            muted(b, t("video.time_passes_hint"));
            let mut r = row();
            r.add_child(&word(t("video.weather"), 18, INK));
            let weathers: Vec<_> = WeatherChoice::ALL
                .into_iter()
                .map(|choice| (choice, weather_name(choice).to_string()))
                .collect();
            r.add_child(&choice(
                &weathers,
                ambiance.weather,
                true,
                actions,
                |choice| Action::Change(Change::Weather(choice)),
            ));
            b.add_child(&r);
            let mut r = row();
            r.add_child(&word(t("video.season"), 18, INK));
            let seasons: Vec<_> = SeasonChoice::ALL
                .into_iter()
                .map(|choice| (choice, season_name(choice).to_string()))
                .collect();
            r.add_child(&choice(
                &seasons,
                ambiance.season,
                true,
                actions,
                |choice| Action::Change(Change::Season(choice)),
            ));
            b.add_child(&r);
            if !context.gpu.is_empty() {
                muted(b, &tr!("video.gpu", gpu = context.gpu));
            }
        }
        Tab::Trainer => {
            let trainer = &config.trainer;
            title(b, t("trainer.resistance_title"));
            b.add_child(&tick(
                t("trainer.resistance"),
                trainer.resistance,
                true,
                actions,
                Change::Resistance,
            ));
            muted(b, t("trainer.resistance_hint"));
            let mut r = row();
            r.add_child(&word(t("trainer.difficulty"), 18, INK));
            let mut slider = HSlider::new_alloc();
            slider.set_min(0.0);
            slider.set_max(100.0);
            slider.set_step(1.0);
            slider.set_value_no_signal(f64::from(trainer.difficulty_pct));
            slider.set_editable(trainer.resistance);
            slider.set_h_size_flags(SizeFlags::EXPAND_FILL);
            let moved = actions.clone();
            slider.signals().value_changed().connect(move |value: f64| {
                moved
                    .borrow_mut()
                    .push(Action::Change(Change::Difficulty(value.round() as u8)));
            });
            r.add_child(&slider);
            r.add_child(&word(&format!("{} %", trainer.difficulty_pct), 18, INK));
            b.add_child(&r);
            muted(b, t("trainer.difficulty_hint"));
            title(b, t("trainer.state"));
            b.add_child(&text(
                &trainer_state(context.devices, trainer.resistance, context.demo),
                18,
                INK,
            ));
            if context.devices.gears() {
                muted(b, t("trainer.gears_hint"));
            }
        }
        Tab::Rides => {
            let offered = m.server_info.as_ref().is_some_and(|info| info.strava);
            let known = m.settings.connections.as_ref();
            title(b, "Strava");
            match known {
                _ if !offered => muted(b, t("settings.strava_none")),
                None if m.settings.failed => muted(b, t("settings.failed")),
                None => spinner(b, ""),
                Some(connections) => {
                    let link_ = connections.strava.as_ref();
                    match link_ {
                        Some(link_) if !link_.broken => {
                            b.add_child(&text(
                                &tr!("settings.strava_linked", athlete = link_.athlete),
                                18,
                                INK,
                            ));
                            b.add_child(&check(
                                t("settings.strava_auto"),
                                link_.auto,
                                actions,
                                Action::StravaAuto,
                            ));
                        }
                        _ if m.settings.linking => {
                            spinner(b, t("settings.strava_waiting"));
                            b.add_child(&link(
                                t("common.cancel"),
                                18,
                                actions,
                                Action::StopWaiting,
                            ));
                        }
                        _ => {
                            if link_.is_some() {
                                b.add_child(&text(t("settings.strava_broken"), 18, INK));
                            }
                            let mut connect = primary(
                                t("settings.strava_connect"),
                                !m.busy(),
                                actions,
                                Action::LinkStrava,
                            );
                            let mut orange = godot::classes::StyleBoxFlat::new_gd();
                            orange.set_bg_color(rgb(0xfc5200));
                            orange.set_corner_radius_all(10);
                            orange.set_content_margin_all(11.0);
                            connect.add_theme_stylebox_override("normal", &orange);
                            b.add_child(&connect);
                            muted(b, t("settings.strava_how"));
                        }
                    }
                    if link_.is_some() {
                        b.add_child(&button(
                            t("settings.strava_unlink"),
                            !m.busy(),
                            actions,
                            Action::Unlink,
                        ));
                    }
                }
            }
            title(b, t("settings.position"));
            match known {
                Some(connections) => {
                    b.add_child(&check(
                        t("settings.position_on"),
                        connections.export_position,
                        actions,
                        Action::Position,
                    ));
                    muted(b, t("settings.position_hint"));
                }
                None if m.settings.failed => muted(b, t("settings.failed")),
                None => spinner(b, ""),
            }
            error(b, &m.error);
        }
    }
    let mut r = row();
    r.add_child(&button(
        t("common.back"),
        true,
        actions,
        Action::LeaveSettings,
    ));
    b.add_child(&r);
    card
}

/// One ride: what it adds up to, how it went, and what to do with it.
fn activity(context: &Context, actions: &Actions) -> Card {
    let m = context.menus;
    let busy = m.busy();
    let Some(shown) = &m.rides.shown else {
        return Card::new(t("menu.rides"), "");
    };
    let ride = &shown.summary;
    let mut card = Card::new(&ride.title, &headline(ride));
    let b = &mut card.body;
    // What it adds up to, three by three.
    let mut grid = GridContainer::new_alloc();
    grid.set_columns(3);
    grid.add_theme_constant_override("h_separation", 18);
    for (name, value, unit) in figures(ride) {
        let mut cell = VBoxContainer::new_alloc();
        cell.add_theme_constant_override("separation", 0);
        cell.add_child(&word(name, 11, MUTED));
        let mut r = HBoxContainer::new_alloc();
        r.add_theme_constant_override("separation", 4);
        r.add_child(&word(&value, 22, INK));
        r.add_child(&word(unit, 14, MUTED));
        cell.add_child(&r);
        cell.set_h_size_flags(SizeFlags::EXPAND_FILL);
        grid.add_child(&cell);
    }
    b.add_child(&grid);
    match &shown.detail {
        Some(detail) => chart(b, &detail.samples),
        None if shown.failed.is_some() => error(b, &shown.failed),
        None => spinner(b, t("activity.loading")),
    }
    error(b, &m.error);
    if shown.confirm {
        b.add_child(&text(t("activity.delete_confirm"), 18, INK));
        let mut r = row();
        r.add_child(&button(
            t("activity.delete_yes"),
            !busy,
            actions,
            Action::DeleteRide,
        ));
        r.add_child(&button(
            t("common.cancel"),
            true,
            actions,
            Action::ConfirmDelete(false),
        ));
        b.add_child(&r);
        if busy {
            spinner(b, "");
        }
        return card;
    }
    match m.strava_line() {
        StravaLine::Nothing => {}
        StravaLine::Queued => spinner(b, t("activity.strava_queued")),
        StravaLine::Sent => {
            let mut r = row();
            r.add_child(&word(t("activity.strava_sent"), 18, INK));
            let mut view = link(t("activity.strava_view"), 18, actions, Action::ViewStrava);
            view.add_theme_color_override("font_color", rgb(0xfc5200));
            r.add_child(&view);
            b.add_child(&r);
        }
        StravaLine::Failed(why) => {
            muted(b, &why);
            b.add_child(&button(
                t("activity.strava_again"),
                m.settings.linked() && !busy,
                actions,
                Action::SendStrava,
            ));
        }
        StravaLine::Send => {
            b.add_child(&button(
                t("activity.strava_send"),
                !busy,
                actions,
                Action::SendStrava,
            ));
        }
        StravaLine::Hint => muted(b, t("activity.strava_hint")),
    }
    b.add_child(&primary(
        t("activity.save"),
        shown.detail.is_some(),
        actions,
        Action::SaveRide,
    ));
    // Where the file went, once it has; until then, what it is for.
    muted(
        b,
        shown.notice.as_deref().unwrap_or(t("activity.save_hint")),
    );
    if shown.notice.is_some() {
        let mut r = row();
        r.add_child(&link(
            t("activity.import_garmin"),
            14,
            actions,
            Action::Open(GARMIN_IMPORT),
        ));
        r.add_child(&link(
            t("activity.import_strava"),
            14,
            actions,
            Action::Open(STRAVA_IMPORT),
        ));
        b.add_child(&r);
    }
    let mut r = row();
    r.add_child(&button(t("common.back"), true, actions, Action::CloseRide));
    r.add_child(&button(
        t("activity.delete"),
        true,
        actions,
        Action::ConfirmDelete(true),
    ));
    b.add_child(&r);
    card
}

/// The ride from its first second to its last: the ground it went over,
/// and over it the power and the heart, each to its own scale.
fn chart(body: &mut Gd<VBoxContainer>, samples: &rustine_net::activity::Samples) {
    const SIZE: Vector2 = Vector2::new(440.0, 130.0);
    const INNER: f32 = 10.0;
    let (ground_colour, power_colour) = (0xe3d5bd, 0x264653);
    let mut frame = PanelContainer::new_alloc();
    let mut style = godot::classes::StyleBoxFlat::new_gd();
    style.set_bg_color(rgb(0xf3ead9));
    style.set_corner_radius_all(10);
    frame.add_theme_stylebox_override("panel", &style);
    let mut area = godot::classes::Control::new_alloc();
    area.set_custom_minimum_size(SIZE);
    let (width, height) = (SIZE.x - 2.0 * INNER, SIZE.y - 2.0 * INNER);
    // A point every two pixels: finer than that shows nothing more.
    let points = (width / 2.0).max(1.0) as usize;
    let chart = Chart::of(samples, points);
    if !chart.ground.is_empty() {
        let bar = width / chart.ground.len() as f32;
        for (k, top) in chart.ground.iter().enumerate() {
            let mut rect = godot::classes::ColorRect::new_alloc();
            rect.set_color(rgb(ground_colour));
            let y = INNER + height * (1.0 - top);
            rect.set_position(Vector2::new(INNER + bar * k as f32, y));
            rect.set_size(Vector2::new(bar + 0.5, INNER + height - y));
            area.add_child(&rect);
        }
    }
    let mut curve = |values: &[f32], colour: u32| {
        let step = width / values.len().max(1) as f32;
        let mut line = godot::classes::Line2D::new_alloc();
        line.set_width(1.5);
        line.set_default_color(rgb(colour));
        let mut drawn = godot::builtin::PackedVector2Array::new();
        for (k, value) in values.iter().enumerate() {
            drawn.push(Vector2::new(
                INNER + step * (k as f32 + 0.5),
                INNER + height * (1.0 - value),
            ));
        }
        line.set_points(&drawn);
        area.add_child(&line);
    };
    if let Some(heart) = &chart.heart {
        curve(heart, ACCENT);
    }
    curve(&chart.power, power_colour);
    frame.add_child(&area);
    body.add_child(&frame);
    let mut keys = row();
    let mut key = |colour: u32, name: &str| {
        keys.add_child(&word("●", 14, colour));
        keys.add_child(&word(name, 14, MUTED));
    };
    key(power_colour, t("activity.legend_power"));
    if chart.heart.is_some() {
        key(ACCENT, t("activity.legend_heart"));
    }
    if !samples.altitude_dm.is_empty() {
        key(ground_colour, t("activity.legend_altitude"));
    }
    body.add_child(&keys);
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
            MUTED,
        ));
        return;
    }
    let mut r = row();
    r.add_child(&word(
        &tr!("update.offered", version = offer.version),
        18,
        MUTED,
    ));
    r.add_child(&link(t("update.install"), 18, actions, Action::UpdateAgain));
    body.add_child(&r);
}

/// A bar of how far something is.
fn bar(body: &mut Gd<VBoxContainer>, name: &str, done: f32, detail: &str) {
    muted(body, name);
    let mut progress = ProgressBar::new_alloc();
    progress.set_min(0.0);
    progress.set_max(1.0);
    progress.set_value(f64::from(done));
    progress.set_show_percentage(false);
    progress.set_custom_minimum_size(Vector2::new(0.0, 18.0));
    let mut back = godot::classes::StyleBoxFlat::new_gd();
    back.set_bg_color(rgb(0xf0e6d4));
    back.set_corner_radius_all(9);
    let mut fill = godot::classes::StyleBoxFlat::new_gd();
    fill.set_bg_color(rgb(ACCENT));
    fill.set_corner_radius_all(9);
    progress.add_theme_stylebox_override("background", &back);
    progress.add_theme_stylebox_override("fill", &fill);
    body.add_child(&progress);
    if !detail.is_empty() {
        muted(body, detail);
    }
}

/// The two things an update is made of, and how far each is: the
/// download, in bytes, then the installation, as the installer says.
fn progress(body: &mut Gd<VBoxContainer>, offer: &Offer, received: u64, installed: u8) {
    let total = offer.asset.as_ref().map_or(0, |asset| asset.size);
    let so_far = tr!(
        "update.download_progress",
        received = megabytes(received),
        total = megabytes(total)
    );
    bar(body, t("update.download"), share(received, total), &so_far);
    bar(
        body,
        t("update.installation"),
        f32::from(installed.min(100)) / 100.0,
        "",
    );
}

/// The screen an update takes from the moment it is offered to the moment
/// the new game is started, or the player puts it off.
fn update(context: &Context, actions: &Actions) -> Option<Card> {
    let updater = context.updater;
    if !updater.busy() || context.menus.screen == Screen::Ride {
        return None;
    }
    let notes = |b: &mut Gd<VBoxContainer>, offer: &Offer| {
        let notes = offer.notes_in(i18n::language().code());
        if !notes.is_empty() {
            b.add_child(&text(notes, 18, INK));
        }
    };
    // The way out of an update: later, or out of the game when this
    // version may not go on.
    let way_out = |b: &mut Gd<VBoxContainer>| {
        if updater.may_wait() {
            b.add_child(&button(t("update.later"), true, actions, Action::Later));
        } else {
            b.add_child(&button(t("menu.quit"), true, actions, Action::Quit));
        }
    };
    let whole = |offer: &Offer| offer.asset.as_ref().map_or(0, |asset| asset.size);
    let card = match &updater.stage {
        Stage::Offered(offer) => {
            let subtitle = match updater.needed_by_server() {
                _ if offer.required => tr!("update.required", version = offer.version),
                Some(needed) => tr!("update.needed_by_server", version = needed),
                None => tr!("update.offered", version = offer.version),
            };
            let mut card = Card::new(t("update.title"), &subtitle);
            notes(&mut card.body, offer);
            card.body.add_child(&primary(
                t("update.install"),
                true,
                actions,
                Action::Install,
            ));
            way_out(&mut card.body);
            card
        }
        Stage::Downloading { offer, received } => {
            let mut card = Card::new(
                t("update.title"),
                &tr!("update.arriving", version = offer.version),
            );
            notes(&mut card.body, offer);
            progress(&mut card.body, offer, *received, 0);
            card
        }
        Stage::Installing { offer, percent } => {
            let mut card = Card::new(
                t("update.title"),
                &tr!("update.arriving", version = offer.version),
            );
            notes(&mut card.body, offer);
            progress(&mut card.body, offer, whole(offer), *percent);
            muted(&mut card.body, t("update.stay"));
            card
        }
        Stage::Ready(offer) => {
            let mut card = Card::new(
                t("update.title"),
                &tr!("update.ready", version = offer.version),
            );
            progress(&mut card.body, offer, whole(offer), 100);
            card.body.add_child(&text(t("update.ready_hint"), 18, INK));
            card.body.add_child(&primary(
                t("update.restart"),
                true,
                actions,
                Action::Restart,
            ));
            card
        }
        Stage::Failed { offer, reason } => {
            let mut card = Card::new(
                t("update.title"),
                &tr!("update.failed", version = offer.version),
            );
            error(&mut card.body, &Some(reason.clone()));
            card.body
                .add_child(&primary(t("update.retry"), true, actions, Action::Install));
            way_out(&mut card.body);
            card
        }
        Stage::Idle | Stage::Available(_) => return None,
    };
    Some(card)
}

/// A route on its way to the screen: its name, how long and how hilly, and
/// how far it is; the way back, for who does not wait.
fn loading(context: &Context, actions: &Actions) -> Card {
    let l = &context.menus.loading;
    let mut card = match &l.route {
        Some((name, length_m, climb_m)) => Card::new(
            name,
            &tr!(
                "routes.detail",
                km = number(f64::from(*length_m) / 1000.0, 1),
                climb = format!("{climb_m:.0}")
            ),
        ),
        None => Card::new(t("loading.title"), ""),
    };
    let words = l
        .step
        .unwrap_or(rustine_game::prepare::Step::Reading)
        .words();
    bar(&mut card.body, words, l.share, "");
    let mut r = row();
    r.add_child(&button(
        t("common.back"),
        true,
        actions,
        Action::StopLoading,
    ));
    card.body.add_child(&r);
    card
}
