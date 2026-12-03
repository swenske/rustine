//! What comes before an account's pages, in a panel in the middle: the
//! server, the first account of a new one, logging in, asking for an
//! account, and where an account that cannot log in yet stands.

use godot::builtin::{Side, Vector2};
use godot::classes::control::{LayoutPreset, MouseFilter, SizeFlags};
use godot::classes::{Button, HBoxContainer, VBoxContainer};
use godot::meta::ToGodot;
use godot::obj::{Gd, NewAlloc};
use rustine_game::api::normalize_server;
use rustine_game::i18n::t;
use rustine_game::menus::privacy::Kind;
use rustine_game::menus::{EXAMPLE_SERVER, Screen, mfa};
use rustine_game::riders::Rider;
use rustine_game::tr;
use rustine_net::api::AccountState;
use rustine_net::identity::Standing;

use super::super::ui::{
    ACCENT, AT_ONCE, Actions, FIRST, FOUND, Panel, SOFT, TEXT, button, check, link, primary, row,
    spring, strong, text, word,
};
use super::super::{Action, Field};
use super::{Context, error, heading, input, muted, notice, password, spinner, unencrypted};

pub fn connect(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    if m.starting {
        return starting(context, actions);
    }
    let busy = m.busy();
    let listed = !m.directory.is_empty() && !m.other_server;
    let subtitle = if listed {
        t("connect.subtitle_listed")
    } else {
        t("connect.subtitle_address")
    };
    let mut panel = Panel::new(t("connect.title"), subtitle);
    let b = &mut panel.body;
    notice(b, context, actions);
    if context.crashed {
        b.add_child(&text(t("connect.crashed"), 18, SOFT));
    }
    if listed {
        // The one chosen at first is the page's main button, and has the
        // first move's focus.
        let chosen = m.chosen_instance();
        for (k, instance) in m.directory.iter().enumerate() {
            let caption = format!("@{}  ·  {}", instance.handle, instance.name);
            let mut choice = if chosen == Some(k) {
                let mut main = primary(&caption, !busy, actions, Action::Pick(k));
                main.set_meta(FIRST, &true.to_variant());
                main
            } else {
                button(&caption, !busy, actions, Action::Pick(k))
            };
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
            !busy && m.server_ready(),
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
    quit(&mut r, actions);
    b.add_child(&r);
    panel
}

/// The server the game starts with, being reached, or which could not
/// be: tried again, unless the player asks for the choice of a server.
fn starting(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    let busy = m.busy();
    let mut panel = Panel::new(
        t("connect.starting_title"),
        &tr!("connect.starting", name = m.server_name()),
    );
    let b = &mut panel.body;
    notice(b, context, actions);
    if context.crashed {
        b.add_child(&text(t("connect.crashed"), 18, SOFT));
    }
    if busy {
        spinner(b, t("connect.connecting"));
    } else {
        error(b, &m.error);
        b.add_child(&primary(
            t("connect.retry"),
            true,
            actions,
            Action::CheckServer,
        ));
    }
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
        Action::ChooseServer,
    ));
    quit(&mut r, actions);
    b.add_child(&r);
    panel
}

/// The way out of the game, at the end of a panel's last row.
fn quit(r: &mut Gd<HBoxContainer>, actions: &Actions) {
    r.add_child(&spring());
    r.add_child(&button(t("menu.quit"), true, actions, Action::Quit));
}

pub fn setup(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    let busy = m.busy();
    let mut panel = Panel::new(
        t("setup.title"),
        &tr!("setup.subtitle", name = m.server_name()),
    );
    let b = &mut panel.body;
    input(
        b,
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
        actions,
        Field::Email,
        t("setup.email_optional"),
        &m.email,
        false,
        t("setup.email_hint"),
        None,
    );
    password(
        b,
        actions,
        Field::Password,
        t("common.password"),
        &m.password,
        m.password_shown(),
        t("common.password_hint"),
        None,
    );
    password(
        b,
        actions,
        Field::PasswordAgain,
        t("common.password_confirm"),
        &m.password_again,
        m.password_shown(),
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
    panel
}

pub fn login(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    let busy = m.busy();
    let mut panel = Panel::new(
        t("login.title"),
        &tr!("login.subtitle", name = m.server_name()),
    );
    let b = &mut panel.body;
    notice(b, context, actions);
    input(
        b,
        actions,
        Field::Username,
        t("common.username"),
        &m.username,
        false,
        "",
        None,
    );
    password(
        b,
        actions,
        Field::Password,
        t("common.password"),
        &m.password,
        m.password_shown(),
        "",
        Some(Action::Login),
    );
    unencrypted(b, &m.server);
    standing(b, context);
    error(b, &m.error);
    b.add_child(&primary(
        t("common.log_in"),
        m.login_ready() && !busy,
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
    // Someone else rides, after all: back to the riders remembered.
    if !m.riders.is_empty() {
        r.add_child(&link(
            t("riders.title"),
            18,
            actions,
            Action::Show(Screen::Riders),
        ));
    }
    quit(&mut r, actions);
    b.add_child(&r);
    panel
}

/// Who rides, at a start and at "Changer d'utilisateur": a card for each
/// rider this computer remembers, the one who rode last first (with the
/// first move's focus), each to forget once asked; then someone new, or
/// nobody's account.
pub fn riders(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    let busy = m.busy();
    let mut panel = Panel::new(t("riders.title"), t("riders.subtitle"));
    let b = &mut panel.body;
    notice(b, context, actions);
    let unlocking = m.unlocking.as_ref().map(|unlocking| unlocking.index);
    for (index, rider) in m.riders.riders.iter().enumerate() {
        if m.forgetting == Some(index) {
            forgetting(b, rider, actions);
            continue;
        }
        let mut r = row();
        let mut card = rider_card(rider, index, !busy, actions);
        if index == 0 && unlocking.is_none() {
            card.set_meta(FIRST, &true.to_variant());
        }
        r.add_child(&card);
        let mut forget = link(
            t("riders.forget"),
            16,
            actions,
            Action::AskForget(Some(index)),
        );
        forget.set_v_size_flags(SizeFlags::SHRINK_CENTER);
        r.add_child(&forget);
        b.add_child(&r);
        if unlocking == Some(index) {
            code_asked(b, context, rider, actions);
        }
    }
    if busy {
        spinner(b, t("connect.connecting"));
    }
    if unlocking.is_none() {
        error(b, &m.error);
    }
    let mut r = row();
    let mut add = button(t("riders.add"), !busy, actions, Action::AddRider);
    if m.riders.is_empty() {
        add.set_meta(FIRST, &true.to_variant());
    }
    r.add_child(&add);
    r.add_child(&button(
        t("connect.try_without_account"),
        !busy,
        actions,
        Action::TryWithoutAccount,
    ));
    quit(&mut r, actions);
    b.add_child(&r);
    panel
}

/// The code of the rider chosen, asked under their card: tried once it
/// has its four figures, or at Enter; their password instead if it is
/// forgotten.
fn code_asked(b: &mut Gd<VBoxContainer>, context: &Context, rider: &Rider, actions: &Actions) {
    let m = context.menus;
    let waits = m.pin_waits();
    let typed = m
        .unlocking
        .as_ref()
        .map_or("", |unlocking| &unlocking.typed);
    let mut edit = super::super::ui::field(
        b,
        &tr!("pin.ask", name = rider.name()),
        typed,
        true,
        "",
        &format!("{:?}", Field::Pin),
        actions,
        |text| Action::Typed(Field::Pin, text),
        Some(Action::Unlock),
    );
    edit.set_max_length(4);
    edit.set_editable(!waits);
    edit.set_virtual_keyboard_type(godot::classes::line_edit::VirtualKeyboardType::NUMBER);
    edit.set_meta(AT_ONCE, &true.to_variant());
    error(b, &m.error);
    let mut r = row();
    r.add_child(&primary(t("pin.enter"), !waits, actions, Action::Unlock));
    r.add_child(&button(
        t("common.cancel"),
        true,
        actions,
        Action::CancelPin,
    ));
    r.add_child(&link(t("pin.forgot"), 18, actions, Action::ForgotPin));
    b.add_child(&r);
}

/// A rider to ride as: their picture's circle, their name, where they
/// ride.
fn rider_card(rider: &Rider, index: usize, enabled: bool, actions: &Actions) -> Gd<Button> {
    let mut card = button("", enabled, actions, Action::ChooseRider(index));
    card.set_accessibility_name(&format!("{}, {}", rider.name(), rider.place()));
    card.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let mut inside = HBoxContainer::new_alloc();
    inside.add_theme_constant_override("separation", 12);
    inside.set_mouse_filter(MouseFilter::IGNORE);
    inside.add_child(&super::avatar::remembered(rider, 44.0));
    let mut words = VBoxContainer::new_alloc();
    words.add_theme_constant_override("separation", 0);
    words.set_mouse_filter(MouseFilter::IGNORE);
    words.set_v_size_flags(SizeFlags::SHRINK_CENTER);
    words.add_child(&strong(rider.name(), 20, TEXT));
    words.add_child(&word(&rider.place(), 15, SOFT));
    inside.add_child(&words);
    card.add_child(&inside);
    inside.set_anchors_preset(LayoutPreset::FULL_RECT);
    for (side, offset) in [
        (Side::LEFT, 12.0),
        (Side::TOP, 6.0),
        (Side::RIGHT, -12.0),
        (Side::BOTTOM, -6.0),
    ] {
        inside.set_offset(side, offset);
    }
    card.set_custom_minimum_size(Vector2::new(0.0, 60.0));
    card
}

/// A rider whose forgetting is asked: what it takes away, yes or no.
fn forgetting(b: &mut Gd<VBoxContainer>, rider: &Rider, actions: &Actions) {
    b.add_child(&text(
        &tr!("riders.forget_ask", name = rider.name()),
        17,
        TEXT,
    ));
    let mut r = row();
    r.add_child(&button(
        &tr!("riders.forget_yes", name = rider.name()),
        true,
        actions,
        Action::ForgetRider,
    ));
    let mut keep = button(t("common.cancel"), true, actions, Action::AskForget(None));
    keep.set_meta(FIRST, &true.to_variant());
    r.add_child(&keep);
    b.add_child(&r);
}

/// A server that did not prove who it should be: not the one the
/// directory lists at its address, or another key than the last time.
/// Nothing of the player's has gone to it; theirs to decide.
pub fn identity(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    let changed = m.standing == Some(Standing::KeyChanged);
    let (title, words, go_on) = if changed {
        (
            "identity.changed_title",
            "identity.changed_text",
            "identity.trust_new",
        )
    } else {
        (
            "identity.impostor_title",
            "identity.impostor_text",
            "identity.go_on",
        )
    };
    let mut panel = Panel::new(t(title), &normalize_server(&m.server));
    let b = &mut panel.body;
    b.add_child(&text(t(words), 18, TEXT));
    b.add_child(&primary(
        t("identity.leave"),
        true,
        actions,
        Action::Show(Screen::Connect),
    ));
    let mut r = row();
    r.add_child(&link(t(go_on), 18, actions, Action::TrustAnyway));
    b.add_child(&r);
    panel
}

/// Where the server stands, under what the screen asks: official, not in
/// the directory, an older one that proves nothing.
fn standing(b: &mut Gd<VBoxContainer>, context: &Context) {
    if let Some(line) = context.menus.standing_line() {
        let official = matches!(
            context.menus.standing,
            Some(Standing::Official { .. } | Standing::Listed { .. })
        );
        b.add_child(&text(&line, 16, if official { FOUND } else { ACCENT }));
    }
}

/// The second factor of a sign-in: a code of the account's app, or one of
/// its recovery codes; and whether to trust this computer from now on.
pub fn second_factor(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    let busy = m.busy();
    let mut panel = Panel::new(t("second.title"), t("second.subtitle"));
    let b = &mut panel.body;
    let (code, trust, ready) = m
        .second
        .as_ref()
        .map_or((String::new(), true, false), |step| {
            (step.code.clone(), step.trust, step.ready())
        });
    input(
        b,
        actions,
        Field::MfaCode,
        t("second.code"),
        &code,
        false,
        "123456",
        Some(Action::GiveCode),
    );
    b.add_child(&check(
        t("second.trust"),
        trust,
        actions,
        Action::TrustComputer,
    ));
    error(b, &m.error);
    b.add_child(&primary(
        t("common.log_in"),
        ready && !busy,
        actions,
        Action::GiveCode,
    ));
    if busy {
        spinner(b, "");
    }
    // A security key, in the browser the game opens.
    let step = m.second.as_ref();
    match step.and_then(|step| step.browser.as_ref()) {
        Some(browser) => {
            b.add_child(&text(
                &tr!("second.key_waiting", code = browser.code),
                20,
                TEXT,
            ));
            spinner(b, "");
            b.add_child(&link(t("common.cancel"), 18, actions, Action::StopKey));
        }
        None if step.is_some_and(|step| step.takes_keys()) => {
            b.add_child(&button(t("second.use_key"), !busy, actions, Action::UseKey));
        }
        None => {}
    }
    muted(b, t("second.lost"));
    let mut r = row();
    r.add_child(&link(
        t("common.back"),
        18,
        actions,
        Action::Show(Screen::Login),
    ));
    b.add_child(&r);
    panel
}

/// What the server asks of an account without a second factor: it is
/// added on the website's account page; later, unless the account may do
/// nothing else.
pub fn enrol(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    let busy = m.busy();
    let mut panel = Panel::new(t("enrol.title"), "");
    let b = &mut panel.body;
    let restricted = m.enrol.as_ref().is_some_and(|enrol| enrol.restricted);
    if let Some(enrol) = &m.enrol {
        b.add_child(&text(&mfa::asked(enrol), 20, TEXT));
    }
    muted(b, t("enrol.how"));
    error(b, &m.error);
    b.add_child(&primary(
        t("enrol.open"),
        true,
        actions,
        Action::OpenAccountPage,
    ));
    if busy {
        spinner(b, "");
    }
    let mut r = row();
    if restricted {
        r.add_child(&button(t("enrol.done"), !busy, actions, Action::EnrolCheck));
        r.add_child(&link(t("menu.log_out"), 18, actions, Action::LogOut));
    } else {
        r.add_child(&button(t("enrol.later"), true, actions, Action::EnrolLater));
    }
    b.add_child(&r);
    panel
}

pub fn register(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    let busy = m.busy();
    let mut panel = Panel::new(
        t("register.title"),
        &tr!("register.subtitle", name = m.server_name()),
    );
    let b = &mut panel.body;
    input(
        b,
        actions,
        Field::Username,
        t("common.username"),
        &m.username,
        false,
        t("register.username_hint"),
        None,
    );
    // The person's names, where the server keeps profiles: the name
    // others see is made of them unless one is given.
    if m.names_asked() {
        let mut names = super::super::ui::row();
        names.add_theme_constant_override("separation", 12);
        for (field, label, value) in [
            (
                Field::FirstName,
                t("profile.first_name"),
                &m.profile.first_name,
            ),
            (
                Field::LastName,
                t("profile.last_name"),
                &m.profile.last_name,
            ),
        ] {
            let mut half = super::super::ui::column(4);
            half.set_h_size_flags(godot::classes::control::SizeFlags::EXPAND_FILL);
            input(&mut half, actions, field, label, value, false, "", None);
            names.add_child(&half);
        }
        b.add_child(&names);
    }
    input(
        b,
        actions,
        Field::DisplayName,
        t("common.display_name_optional"),
        &m.display_name,
        false,
        if m.names_asked() {
            t("register.display_name_from_names")
        } else {
            t("register.display_name_hint")
        },
        None,
    );
    input(
        b,
        actions,
        Field::Email,
        t("register.email"),
        &m.email,
        false,
        t("register.email_hint"),
        None,
    );
    password(
        b,
        actions,
        Field::Password,
        t("common.password"),
        &m.password,
        m.password_shown(),
        t("common.password_hint"),
        None,
    );
    password(
        b,
        actions,
        Field::PasswordAgain,
        t("common.password_confirm"),
        &m.password_again,
        m.password_shown(),
        "",
        None,
    );
    input(
        b,
        actions,
        Field::Message,
        t("register.message"),
        &m.message,
        false,
        t("register.message_hint"),
        None,
    );
    // What the game may tell, where the server takes it: nothing ticked.
    if m.takes_telemetry() {
        heading(b, t("privacy.title"));
        muted(b, t("privacy.register_hint"));
        for kind in Kind::ALL {
            b.add_child(&check(
                super::settings::kind_name(kind),
                kind.of(m.privacy.asked),
                actions,
                move |on| Action::AskConsent(kind, on),
            ));
        }
    }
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
    panel
}

pub fn account(context: &Context, actions: &Actions) -> Panel {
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
            let mut panel = Panel::new(
                t("account.unverified_title"),
                t("account.unverified_subtitle"),
            );
            let b = &mut panel.body;
            b.add_child(&text(t("account.unverified_text"), 18, TEXT));
            if let Some(notice) = &m.notice {
                b.add_child(&text(notice, 18, TEXT));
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
            panel
        }
        Some(AccountState::Pending) => {
            let mut panel = Panel::new(t("account.pending_title"), t("account.pending_subtitle"));
            let b = &mut panel.body;
            b.add_child(&text(t("account.pending_text"), 18, TEXT));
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
            panel
        }
        Some(AccountState::Rejected) => {
            let mut panel = Panel::new(t("account.rejected_title"), "");
            muted(&mut panel.body, t("account.rejected_text"));
            back(&mut panel.body);
            panel
        }
        _ => {
            let mut panel = Panel::new(t("account.disabled_title"), "");
            muted(&mut panel.body, t("account.disabled_text"));
            back(&mut panel.body);
            panel
        }
    }
}

/// The vault's recovery key, shown once: noted, copied or saved, before
/// the menu.
pub fn recovery_key(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    let mut panel = Panel::new(t("vault.key_title"), "");
    let b = &mut panel.body;
    b.add_child(&text(t("vault.key_text"), 18, TEXT));
    if let Some(shown) = &m.sealed.recovery {
        b.add_child(&text(&shown.0, 24, ACCENT));
    }
    let mut r = row();
    r.add_child(&button(
        t("vault.key_copy"),
        true,
        actions,
        Action::CopyRecovery,
    ));
    r.add_child(&button(
        t("vault.key_save"),
        true,
        actions,
        Action::SaveRecoveryAsk,
    ));
    b.add_child(&r);
    if let Some(notice) = &m.notice {
        b.add_child(&text(notice, 16, FOUND));
    }
    error(b, &m.error);
    b.add_child(&primary(
        t("vault.key_noted"),
        true,
        actions,
        Action::RecoveryNoted,
    ));
    panel
}

/// A vault a reset locked: its recovery key opens it again; without it,
/// once warned, it starts again empty.
pub fn vault_locked(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    let busy = m.busy();
    let mut panel = Panel::new(t("vault.locked_title"), "");
    let b = &mut panel.body;
    b.add_child(&text(t("vault.locked_text"), 18, TEXT));
    input(
        b,
        actions,
        Field::RecoveryKey,
        t("vault.locked_key"),
        &m.sealed.typed,
        false,
        "XXXX-XXXX-XXXX-XXXX-XXXX-XXXX-XX",
        Some(Action::UnlockVault),
    );
    error(b, &m.error);
    b.add_child(&primary(
        t("vault.open"),
        !busy && m.unlock_ready(),
        actions,
        Action::UnlockVault,
    ));
    if busy {
        spinner(b, "");
    }
    if m.sealed.start_again_asked {
        b.add_child(&text(t("vault.start_again_warning"), 18, ACCENT));
        b.add_child(&button(
            t("vault.start_again"),
            !busy,
            actions,
            Action::StartVaultAgain,
        ));
    } else {
        b.add_child(&link(t("vault.lost"), 18, actions, Action::StartVaultAgain));
    }
    let mut r = row();
    r.add_child(&link(t("vault.later"), 18, actions, Action::VaultLater));
    b.add_child(&r);
    panel
}

/// The password asked for again, for the vault, where nothing on this
/// computer opens it.
pub fn shield(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    let busy = m.busy();
    let mut panel = Panel::new(t("vault.shield_title"), "");
    let b = &mut panel.body;
    b.add_child(&text(t("vault.shield_text"), 18, TEXT));
    password(
        b,
        actions,
        Field::Password,
        t("common.password"),
        &m.password,
        m.password_shown(),
        "",
        Some(Action::Shield),
    );
    error(b, &m.error);
    b.add_child(&primary(
        t("vault.shield_go"),
        !busy && m.shield_ready(),
        actions,
        Action::Shield,
    ));
    if busy {
        spinner(b, "");
    }
    let mut r = row();
    r.add_child(&link(t("vault.later"), 18, actions, Action::VaultLater));
    b.add_child(&r);
    panel
}
