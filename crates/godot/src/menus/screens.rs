//! Each screen's card, as the Bevy game's menus drew it.

use godot::builtin::Vector2;
use godot::classes::control::{MouseFilter, SizeFlags};
use godot::classes::{Button, HFlowContainer, LineEdit, PanelContainer, SpinBox, VBoxContainer};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::api::is_unencrypted;
use rustine_game::config::{Config, DEFAULT_WEIGHT_KG, SortBy};
use rustine_game::devices::Devices;
use rustine_game::i18n::{self, Lang, number, t};
use rustine_game::menus::locker::{Part, WEIGHT_KG};
use rustine_game::menus::rides::{Latest, brief, waiting};
use rustine_game::menus::routes::{HOME, groups};
use rustine_game::menus::settings::Tab;
use rustine_game::menus::{EXAMPLE_SERVER, Menus, Screen};
use rustine_game::route::Found;
use rustine_game::velodrome::LAP_M;
use rustine_game::{tr, trn};
use rustine_net::api::AccountState;

use super::ui::{
    ACCENT, Actions, Card, ERROR, FOUND, INK, MUTED, button, link, primary, rgb, row, text, word,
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
}

impl Context<'_> {
    /// What the card shows, in a word: the card is built again when it
    /// changes. What is typed is not in it: the fields show it already.
    pub fn signature(&self) -> String {
        let m = self.menus;
        let mut s = format!(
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
        Screen::Menu => menu(context, actions),
        Screen::Routes => routes(context, actions),
        // The other screens come with the next pieces of the menus.
        Screen::Activity | Screen::Settings | Screen::Ride => {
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
