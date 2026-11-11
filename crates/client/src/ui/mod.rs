//! Menus and the ride display, drawn with egui over the 3D scene.
//!
//! Server calls run on a background thread; the screen shows a spinner
//! and keeps drawing while they run.

mod account;
mod hud;
mod locker;
mod theme;
mod update;

use std::sync::Mutex;
use std::sync::mpsc;

use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use rustine_net::api::{
    AccountState, AccountStatus, LoginRequest, Registration, ServerInfo, Session, SetupRequest,
    UserInfo,
};
use rustine_net::directory::{Instance, validate_url};
use rustine_net::rules::{self, PasswordError, UsernameError};
use rustine_net::version::Version;

use std::path::PathBuf;

use self::hud::hud;
use self::theme::{Footer, FooterAction, MUTED, card, field, primary, show_error, style};
use crate::api::{ApiError, Client, is_unencrypted, normalize_server};
use crate::config::Config;
use crate::devices::Devices;
use crate::i18n::{self, number, t, tr, trn};
use crate::logfile::{self, LastRunCrashed};
use crate::presence::Presence;
use crate::ride::{RideOrigin, RideSession};
use crate::route::Course;
use crate::update::{Stage, Updater};
use crate::{Args, Screen};

/// Shown as an example in the server field.
const EXAMPLE_SERVER: &str = "rustine.example.org";

/// The server a build proposes until the player chooses one: set when the
/// game is built for the players of an instance, absent otherwise.
const DEFAULT_SERVER: Option<&str> = option_env!("RUSTINE_DEFAULT_SERVER");

/// The server whose directory of instances the game offers to choose from,
/// e.g. `https://rustine.example.org`: set when the game is built, absent
/// otherwise (the address is then typed).
const DIRECTORY: Option<&str> = option_env!("RUSTINE_DIRECTORY_URL");

/// Answers from background calls.
enum Reply {
    Server(String, Result<ServerInfo, ApiError>),
    Session(Result<Session, ApiError>),
    Me(Result<UserInfo, ApiError>),
    LoggedOut,
    /// An account was asked for.
    Registered(Result<AccountStatus, ApiError>),
    /// The verification mail was asked for again.
    Resent(Result<(), ApiError>),
    /// How many accounts wait for this administrator.
    Requests(Result<usize, ApiError>),
    /// The instances the directory lists.
    Directory(Result<Vec<Instance>, ApiError>),
    /// The rider's colours were saved with the account.
    Profile(Result<UserInfo, ApiError>),
}

/// What the menus remember while the player types.
#[derive(Resource, Default)]
pub struct Ui {
    server: String,
    server_info: Option<ServerInfo>,
    code: String,
    username: String,
    display_name: String,
    password: String,
    password_again: String,
    email: String,
    /// A word for the administrator, when asking for an account.
    message: String,
    error: Option<String>,
    /// Good news to show, such as a mail sent again.
    notice: Option<String>,
    user: Option<UserInfo>,
    /// Where the account stands, when it cannot log in yet.
    account_state: Option<AccountState>,
    /// Accounts waiting for this administrator.
    requests: usize,
    /// The instances to choose from, once the directory answered.
    directory: Vec<Instance>,
    directory_asked: bool,
    /// The player would rather type an address than choose from the list.
    other_server: bool,
    /// The handle of the instance picked in the list, until it answers.
    picked: Option<String>,
    /// The screen "try without an account" was asked on, to go back to
    /// from the choice of a road; none in demo mode.
    tried_from: Option<Screen>,
    pending: Option<Mutex<mpsc::Receiver<Reply>>>,
    styled: bool,
}

impl Ui {
    fn busy(&self) -> bool {
        self.pending.is_some()
    }

    fn run(&mut self, job: impl FnOnce() -> Reply + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
        self.pending = Some(Mutex::new(rx));
        self.error = None;
        self.notice = None;
    }

    /// Logs in with what was typed.
    fn login(&mut self) {
        let server = self.server.clone();
        let req = LoginRequest {
            username: self.username.trim().to_lowercase(),
            password: self.password.clone(),
        };
        self.run(move || Reply::Session(Client::new(&server).login(&req)));
    }

    /// Asks how many accounts wait for approval, for an administrator.
    fn count_requests(&mut self, token: String) {
        let server = self.server.clone();
        self.run(move || {
            Reply::Requests(
                Client::new(&server)
                    .requests(&token)
                    .map(|requests| requests.len()),
            )
        });
    }

    /// The address of a page of the server's website.
    fn page(&self, path: &str) -> String {
        format!(
            "{}{path}?lang={}",
            normalize_server(&self.server),
            i18n::language().code()
        )
    }

    fn check_server(&mut self) {
        let server = self.server.clone();
        self.run(move || {
            let info = Client::new(&server).server_info();
            Reply::Server(server, info)
        });
    }
}

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        let config = Config::load();
        i18n::start(config.language.as_deref());
        app.init_resource::<Ui>()
            .insert_resource(config)
            .add_systems(Startup, first_screen.after(crate::route::find_routes))
            .add_systems(Update, receive)
            .add_systems(EguiPrimaryContextPass, draw);
        #[cfg(debug_assertions)]
        app.add_systems(Update, preview_ride);
    }
}

/// `--preview ride`: from the menu straight to the track, to look at a
/// ride with an account without a hand on the mouse.
#[cfg(debug_assertions)]
fn preview_ride(
    args: Res<Args>,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
    mut done: Local<bool>,
) {
    if !*done && args.preview.as_deref() == Some("ride") && *screen.get() == Screen::Menu {
        *done = true;
        next.set(Screen::Ride);
    }
}

/// Where the game opens: straight into a ride in demo mode (after the
/// choice of a road, where there are routes and none was named),
/// otherwise on what the remembered server allows (see [`receive`]), or on
/// the choice of a server.
fn first_screen(
    args: Res<Args>,
    course: Res<Course>,
    mut config: ResMut<Config>,
    mut ui: ResMut<Ui>,
    mut next: ResMut<NextState<Screen>>,
) {
    if args.demo {
        next.set(if course.chosen.is_none() && !course.found.is_empty() {
            Screen::Choose
        } else {
            Screen::Ride
        });
        return;
    }
    #[cfg(debug_assertions)]
    if let Some(screen) = args.preview.as_deref().filter(|screen| *screen != "ride") {
        if screen == "locker" {
            next.set(Screen::Locker);
            return;
        }
        if screen == "directory" {
            let instance = |handle: &str, name: &str, description: &str| Instance {
                handle: handle.to_string(),
                name: name.to_string(),
                url: format!("https://{handle}.example.org"),
                description: description.to_string(),
            };
            ui.directory = vec![
                instance("rustine", "Rustine", "Le serveur du projet."),
                instance("copains", "Les Copains", "Un serveur entre amis, à Lyon."),
            ];
            ui.directory_asked = true;
            return;
        }
        let state = match screen {
            "register" => None,
            "unverified" => Some(AccountState::Unverified),
            "pending" => Some(AccountState::Pending),
            _ => return,
        };
        ui.server = "rustine.example.org".to_string();
        ui.account_state = state;
        next.set(if state.is_some() {
            Screen::Account
        } else {
            Screen::Register
        });
        return;
    }
    if let Some(server) = &args.server {
        if config.server.as_deref() != Some(server.as_str()) {
            config.server = Some(server.clone());
            config.token = None;
        }
    }
    ui.server = config
        .server
        .clone()
        .or_else(|| DEFAULT_SERVER.map(str::to_string))
        .unwrap_or_default();
    ui.username = config.username.clone().unwrap_or_default();
    if !ui.server.trim().is_empty() {
        ui.check_server();
    }
}

/// Dresses the rider as the account says, when it says: the server's
/// word is the one others see.
fn wear(config: &mut Config, user: &UserInfo) {
    if user.appearance.is_some() && config.appearance != user.appearance {
        config.appearance = user.appearance;
        let _ = config.save();
    }
}

/// The entries of a directory the game will offer: those with an address
/// it would connect to, each handle once.
fn usable(instances: Vec<Instance>) -> Vec<Instance> {
    let mut kept: Vec<Instance> = Vec::new();
    for instance in instances {
        let fine = validate_url(&instance.url).is_ok()
            && rules::validate_username(&instance.handle).is_ok()
            && !kept.iter().any(|k| k.handle == instance.handle);
        if fine {
            kept.push(instance);
        }
    }
    kept
}

/// The version a server asks for, when this build is older.
fn newer_game_needed(info: &ServerInfo, ours: &str) -> Option<Version> {
    let needed = Version::parse(info.min_client.as_deref()?)?;
    (Version::parse(ours)? < needed).then_some(needed)
}

fn receive(mut ui: ResMut<Ui>, mut config: ResMut<Config>, mut next: ResMut<NextState<Screen>>) {
    let Some(reply) = ui
        .pending
        .as_ref()
        .and_then(|rx| rx.lock().ok().and_then(|rx| rx.try_recv().ok()))
    else {
        return;
    };
    ui.pending = None;
    match reply {
        Reply::Server(server, Ok(info)) => {
            // A session belongs to the server that gave it: never show its
            // token to another one.
            if config.server.as_deref() != Some(server.as_str()) {
                config.token = None;
            }
            config.server = Some(server.clone());
            // Its short name: the directory's word for it, else its own.
            config.handle = ui.picked.take().or_else(|| info.handle.clone());
            let _ = config.save();
            let ours = env!("CARGO_PKG_VERSION");
            let needed = newer_game_needed(&info, ours);
            let initialized = info.initialized;
            ui.server_info = Some(info);
            if let Some(needed) = needed {
                ui.error = Some(tr!("connect.too_old", ours = ours, needed = needed));
                next.set(Screen::Connect);
            } else if !initialized {
                next.set(Screen::Setup);
            } else if let Some(token) = config.token.clone() {
                ui.run(move || Reply::Me(Client::new(&server).me(&token)));
            } else {
                next.set(Screen::Login);
            }
        }
        Reply::Server(_, Err(e)) => {
            ui.picked = None;
            ui.error = Some(e.message());
            next.set(Screen::Connect);
        }
        Reply::Profile(Ok(user)) => {
            ui.user = Some(user);
            ui.notice = Some(t("locker.saved").to_string());
        }
        Reply::Profile(Err(e)) => ui.error = Some(e.message()),
        Reply::Directory(Ok(instances)) => {
            ui.directory = usable(instances);
        }
        Reply::Directory(Err(e)) => {
            // The address can still be typed.
            warn!("directory: {}", e.message());
        }
        Reply::Session(Ok(session)) => {
            config.token = Some(session.token.clone());
            config.username = Some(session.user.username.clone());
            let _ = config.save();
            let is_admin = session.user.is_admin;
            wear(&mut config, &session.user);
            ui.user = Some(session.user);
            ui.password.clear();
            ui.password_again.clear();
            ui.code.clear();
            ui.message.clear();
            ui.account_state = None;
            next.set(Screen::Menu);
            if is_admin {
                ui.count_requests(session.token);
            }
        }
        Reply::Session(Err(e)) => match e.account_state() {
            // The password is right: say where the account stands rather
            // than refuse.
            Some(state) => {
                ui.account_state = Some(state);
                next.set(Screen::Account);
            }
            None => ui.error = Some(e.message()),
        },
        Reply::Me(Ok(user)) => {
            let is_admin = user.is_admin;
            wear(&mut config, &user);
            ui.user = Some(user);
            next.set(Screen::Menu);
            if let Some(token) = config.token.clone().filter(|_| is_admin) {
                ui.count_requests(token);
            }
        }
        Reply::Registered(Ok(status)) => {
            ui.account_state = Some(status.state);
            next.set(Screen::Account);
        }
        Reply::Registered(Err(e)) | Reply::Resent(Err(e)) => ui.error = Some(e.message()),
        Reply::Resent(Ok(())) => {
            ui.notice = Some(t("account.sent_again").to_string());
        }
        Reply::Requests(Ok(waiting)) => ui.requests = waiting,
        // Not worth a word: the menu simply shows no count.
        Reply::Requests(Err(_)) => {}
        Reply::Me(Err(e)) => {
            if e.is_unauthorized() {
                config.token = None;
                let _ = config.save();
                next.set(Screen::Login);
            } else {
                ui.error = Some(e.message());
                next.set(Screen::Connect);
            }
        }
        Reply::LoggedOut => {
            config.token = None;
            let _ = config.save();
            ui.user = None;
            next.set(Screen::Login);
        }
    }
}

fn username_problem(name: &str) -> Option<&'static str> {
    rules::validate_username(name).err().map(|e| match e {
        UsernameError::Length => t("error.username_length"),
        UsernameError::Characters => t("error.username_characters"),
        UsernameError::Start => t("error.username_start"),
    })
}

fn password_problem(password: &str) -> Option<String> {
    rules::validate_password(password).err().map(|e| match e {
        PasswordError::TooShort => tr!("error.password_too_short", n = rules::PASSWORD_MIN_CHARS),
        PasswordError::TooLong => tr!("error.password_too_long", n = rules::PASSWORD_MAX_CHARS),
    })
}

fn draw(
    mut contexts: EguiContexts,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
    mut ui_state: ResMut<Ui>,
    mut config: ResMut<Config>,
    devices: Res<Devices>,
    session: Res<RideSession>,
    presence: Res<Presence>,
    mut course: ResMut<Course>,
    args: Res<Args>,
    crashed: Res<LastRunCrashed>,
    mut origin: ResMut<RideOrigin>,
    mut updater: ResMut<Updater>,
    mut exit: MessageWriter<AppExit>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if !ui_state.styled {
        style(ctx);
        ui_state.styled = true;
    }
    let ui_state = &mut *ui_state;
    let busy = ui_state.busy();
    let footer = Footer {
        low_graphics: config.low_graphics,
        low_graphics_forced: args.low,
    };
    let here = *screen.get();
    // An update has the screen until it is done or declined, but never
    // during a ride.
    if updater.busy() && here != Screen::Ride {
        let (choice, action) = update::screen(ctx, &updater.stage, &footer);
        match choice {
            Some(update::Choice::Retry(offer)) => updater.install(offer, &mut config),
            Some(update::Choice::Continue) => updater.dismiss(),
            None => {}
        }
        apply_footer(action, &mut config);
        return Ok(());
    }
    let newer = match &updater.stage {
        Stage::Available(offer) => Some(offer.version),
        _ => None,
    };
    let action = match here {
        Screen::Connect => {
            if let Some(directory) = DIRECTORY.filter(|_| !ui_state.directory_asked && !busy) {
                ui_state.directory_asked = true;
                ui_state.run(move || Reply::Directory(Client::new(directory).directory()));
            }
            let listed = !ui_state.directory.is_empty() && !ui_state.other_server;
            let subtitle = if listed {
                t("connect.subtitle_listed")
            } else {
                t("connect.subtitle_address")
            };
            card(ctx, t("connect.title"), subtitle, &footer, |ui| {
                update::notice(ui, newer);
                if crashed.0 {
                    ui.label(RichText::new(t("connect.crashed")).color(MUTED));
                }
                if listed {
                    for instance in ui_state.directory.clone() {
                        let label = format!("@{}  ·  {}", instance.handle, instance.name);
                        let choice = egui::Button::new(RichText::new(label).strong())
                            .min_size(egui::vec2(ui.available_width(), 40.0));
                        if ui.add_enabled(!busy, choice).clicked() {
                            ui_state.server = instance.url.clone();
                            ui_state.picked = Some(instance.handle.clone());
                            ui_state.check_server();
                        }
                        if !instance.description.is_empty() {
                            ui.label(RichText::new(&instance.description).small().color(MUTED));
                        }
                    }
                    show_error(ui, &ui_state.error);
                } else {
                    let r = field(
                        ui,
                        t("connect.server"),
                        &mut ui_state.server,
                        false,
                        EXAMPLE_SERVER,
                    );
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    show_error(ui, &ui_state.error);
                    if (primary(
                        ui,
                        t("common.log_in"),
                        !busy && !ui_state.server.trim().is_empty(),
                    ) || enter)
                        && !busy
                    {
                        ui_state.picked = None;
                        ui_state.check_server();
                    }
                }
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(t("connect.connecting"));
                    });
                }
                ui.horizontal(|ui| {
                    if try_without_account(ui) {
                        ui_state.tried_from = Some(here);
                        *origin = RideOrigin(here);
                        next.set(without_account(&course));
                    }
                    if listed {
                        if ui.link(t("connect.other_server")).clicked() {
                            ui_state.other_server = true;
                            ui_state.error = None;
                        }
                    } else if !ui_state.directory.is_empty()
                        && ui.link(t("connect.back_to_list")).clicked()
                    {
                        ui_state.other_server = false;
                        ui_state.error = None;
                    }
                });
            })
        }
        Screen::Setup => {
            let name = ui_state
                .server_info
                .as_ref()
                .map(|i| i.name.clone())
                .unwrap_or_default();
            card(
                ctx,
                t("setup.title"),
                &tr!("setup.subtitle", name = name),
                &footer,
                |ui| {
                    field(
                        ui,
                        t("setup.code"),
                        &mut ui_state.code,
                        false,
                        "XXXX-XXXX-XXXX",
                    );
                    field(
                        ui,
                        t("common.username"),
                        &mut ui_state.username,
                        false,
                        t("setup.username_hint"),
                    );
                    field(
                        ui,
                        t("common.display_name_optional"),
                        &mut ui_state.display_name,
                        false,
                        t("setup.display_name_hint"),
                    );
                    field(
                        ui,
                        t("setup.email_optional"),
                        &mut ui_state.email,
                        false,
                        t("setup.email_hint"),
                    );
                    field(
                        ui,
                        t("common.password"),
                        &mut ui_state.password,
                        true,
                        t("common.password_hint"),
                    );
                    field(
                        ui,
                        t("common.password_confirm"),
                        &mut ui_state.password_again,
                        true,
                        "",
                    );
                    let problem = if ui_state.code.trim().is_empty() {
                        None
                    } else if let Some(p) = username_problem(ui_state.username.trim()) {
                        (!ui_state.username.is_empty()).then(|| p.to_string())
                    } else if let Some(p) = password_problem(&ui_state.password) {
                        (!ui_state.password.is_empty()).then_some(p)
                    } else if ui_state.password != ui_state.password_again {
                        (!ui_state.password_again.is_empty())
                            .then(|| t("error.passwords_differ").to_string())
                    } else {
                        None
                    };
                    if let Some(p) = &problem {
                        ui.label(RichText::new(p).color(MUTED));
                    }
                    unencrypted_notice(ui, &ui_state.server);
                    show_error(ui, &ui_state.error);
                    let address = ui_state.email.trim().to_string();
                    let address_ok = address.is_empty() || rules::validate_email(&address).is_ok();
                    let ready = !ui_state.code.trim().is_empty()
                        && username_problem(ui_state.username.trim()).is_none()
                        && password_problem(&ui_state.password).is_none()
                        && ui_state.password == ui_state.password_again
                        && address_ok;
                    if primary(ui, t("setup.title"), ready && !busy) {
                        let server = ui_state.server.clone();
                        let req = SetupRequest {
                            code: ui_state.code.trim().to_string(),
                            username: ui_state.username.trim().to_string(),
                            password: ui_state.password.clone(),
                            display_name: Some(ui_state.display_name.trim().to_string())
                                .filter(|d| !d.is_empty()),
                            email: Some(address).filter(|a| !a.is_empty()),
                        };
                        ui_state.run(move || Reply::Session(Client::new(&server).setup(&req)));
                    }
                    if busy {
                        ui.spinner();
                    }
                    if ui.link(t("common.change_server")).clicked() {
                        next.set(Screen::Connect);
                    }
                },
            )
        }
        Screen::Locker => locker::locker(ctx, ui_state, &mut config, &footer, &mut next),
        Screen::Register => account::register(ctx, ui_state, &footer, &mut next),
        Screen::Account => account::status(ctx, ui_state, &footer, &mut next),
        Screen::Login => {
            let name = ui_state
                .server_info
                .as_ref()
                .map(|i| i.name.clone())
                .unwrap_or_else(|| ui_state.server.clone());
            let takes_accounts = ui_state
                .server_info
                .as_ref()
                .is_some_and(|i| i.registration == Registration::Approval);
            card(
                ctx,
                t("login.title"),
                &tr!("login.subtitle", name = name),
                &footer,
                |ui| {
                    update::notice(ui, newer);
                    field(ui, t("common.username"), &mut ui_state.username, false, "");
                    let r = field(ui, t("common.password"), &mut ui_state.password, true, "");
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    unencrypted_notice(ui, &ui_state.server);
                    show_error(ui, &ui_state.error);
                    let ready =
                        !ui_state.username.trim().is_empty() && !ui_state.password.is_empty();
                    if (primary(ui, t("common.log_in"), ready && !busy) || (enter && ready))
                        && !busy
                    {
                        ui_state.login();
                    }
                    if busy {
                        ui.spinner();
                    }
                    ui.horizontal(|ui| {
                        if takes_accounts && ui.link(t("login.create_account")).clicked() {
                            ui_state.error = None;
                            next.set(Screen::Register);
                        }
                        if ui.link(t("login.forgot")).clicked() {
                            ui.ctx()
                                .open_url(egui::OpenUrl::new_tab(ui_state.page("/reset")));
                        }
                    });
                    ui.horizontal(|ui| {
                        if try_without_account(ui) {
                            ui_state.tried_from = Some(here);
                            *origin = RideOrigin(here);
                            next.set(without_account(&course));
                        } else if ui.link(t("common.change_server")).clicked() {
                            next.set(Screen::Connect);
                        }
                    });
                },
            )
        }
        Screen::Menu => {
            let user = ui_state.user.clone();
            let display = user
                .as_ref()
                .map(|u| u.display_name.clone())
                .unwrap_or_default();
            // Riders are name@instance: its handle when it has one.
            let home = config
                .handle
                .clone()
                .unwrap_or_else(|| host(&ui_state.server));
            let role = match &user {
                Some(u) if u.is_admin => {
                    tr!("menu.administrator", who = format!("{}@{home}", u.username))
                }
                Some(u) => format!("{}@{home}", u.username),
                None => String::new(),
            };
            let token = config.token.clone();
            card(
                ctx,
                &tr!("menu.hello", name = display),
                &role,
                &footer,
                |ui| {
                    if primary(ui, t("menu.ride"), true) {
                        *origin = RideOrigin(Screen::Menu);
                        next.set(Screen::Ride);
                    }
                    if let Some(chosen) = route_buttons(ui, &course) {
                        course.chosen = Some(chosen);
                        *origin = RideOrigin(Screen::Menu);
                        next.set(Screen::Ride);
                    }
                    if ui.button(t("menu.locker")).clicked() {
                        ui_state.notice = None;
                        next.set(Screen::Locker);
                    }
                    ui.add_space(4.0);
                    devices_panel(ui, &devices);
                    ui.add_space(4.0);
                    if user.as_ref().is_some_and(|u| u.is_admin) {
                        ui.horizontal(|ui| {
                            if ui.button(t("menu.administration")).clicked() {
                                ui.ctx()
                                    .open_url(egui::OpenUrl::new_tab(ui_state.page("/admin")));
                            }
                            let waiting = match ui_state.requests {
                                0 => String::new(),
                                n => trn!("menu.requests", n),
                            };
                            ui.label(RichText::new(waiting).strong());
                        });
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!busy, egui::Button::new(t("menu.log_out")))
                            .clicked()
                        {
                            let server = ui_state.server.clone();
                            if let Some(token) = token.clone() {
                                ui_state.run(move || {
                                    let _ = Client::new(&server).logout(&token);
                                    Reply::LoggedOut
                                });
                            }
                        }
                        if ui.button(t("menu.quit")).clicked() {
                            exit.write(AppExit::Success);
                        }
                    });
                },
            )
        }
        Screen::Choose => {
            let back = ui_state.tried_from;
            let subtitle = if back.is_some() {
                t("choose.subtitle")
            } else {
                t("choose.subtitle_demo")
            };
            card(ctx, t("choose.title"), subtitle, &footer, |ui| {
                let mut go = primary(ui, t("menu.ride"), true);
                if let Some(chosen) = route_buttons(ui, &course) {
                    course.chosen = Some(chosen);
                    go = true;
                }
                if go {
                    *origin = RideOrigin(Screen::Choose);
                    next.set(Screen::Ride);
                }
                ui.add_space(4.0);
                devices_panel(ui, &devices);
                ui.add_space(4.0);
                match back {
                    Some(screen) => {
                        if ui.button(t("common.back")).clicked() {
                            next.set(screen);
                        }
                    }
                    None => {
                        if ui.button(t("menu.quit")).clicked() {
                            exit.write(AppExit::Success);
                        }
                    }
                }
            })
        }
        Screen::Ride => {
            // Escape leaves the game when a demo went straight to the ride.
            let quits = args.demo && origin.0 != Screen::Choose;
            hud(ctx, &session, &devices, &presence, &course, quits);
            None
        }
    };
    apply_footer(action, &mut config);
    Ok(())
}

fn apply_footer(action: Option<FooterAction>, config: &mut Config) {
    match action {
        Some(FooterAction::OpenLogs) => logfile::open_dir(),
        Some(FooterAction::SetLowGraphics(low)) => {
            config.low_graphics = low;
            let _ = config.save();
        }
        Some(FooterAction::SetLanguage(lang)) => {
            i18n::set_language(lang);
            config.language = Some(lang.code().to_string());
            let _ = config.save();
        }
        None => {}
    }
}

/// The way into a ride without an account: the trainer if there is one,
/// the keyboard otherwise, and back to the same screen afterwards.
fn try_without_account(ui: &mut egui::Ui) -> bool {
    ui.button(t("connect.try_without_account")).clicked()
}

/// Where that way leads: straight to the velodrome, or to the choice of a
/// road on a computer that has routes.
fn without_account(course: &Course) -> Screen {
    if course.found.is_empty() {
        Screen::Ride
    } else {
        Screen::Choose
    }
}

/// The routes of this computer, each a road to ride: a button each, and
/// the file of the one just chosen.
fn route_buttons(ui: &mut egui::Ui, course: &Course) -> Option<PathBuf> {
    let mut chosen = None;
    for found in &course.found {
        let label = tr!(
            "menu.route",
            name = found.name,
            km = number(f64::from(found.length_m) / 1000.0, 1),
            climb = format!("{:.0}", found.climb_m)
        );
        if ui.button(label).clicked() {
            chosen = Some(found.path.clone());
        }
    }
    chosen
}

/// Says so when the password is about to travel in clear.
fn unencrypted_notice(ui: &mut egui::Ui, server: &str) {
    if is_unencrypted(server) {
        ui.label(RichText::new(t("connect.unencrypted")).small().color(MUTED));
    }
}

fn host(server: &str) -> String {
    let s = server.split("://").last().unwrap_or(server);
    s.split([':', '/']).next().unwrap_or(s).to_string()
}

fn devices_panel(ui: &mut egui::Ui, devices: &Devices) {
    egui::Frame::new()
        .fill(Color32::from_rgb(0xf3, 0xea, 0xd9))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let line = |ui: &mut egui::Ui, what: &str, value: Option<String>| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(what).color(MUTED));
                    match value {
                        Some(v) => ui.label(
                            RichText::new(format!("● {v}"))
                                .color(Color32::from_rgb(0x2a, 0x9d, 0x8f)),
                        ),
                        None => ui.label(RichText::new(t("devices.not_found")).color(MUTED)),
                    };
                });
            };
            line(ui, t("devices.trainer"), devices.trainer.clone());
            line(
                ui,
                t("devices.controllers"),
                (!devices.controllers.is_empty()).then(|| devices.controllers.join(", ")),
            );
            line(ui, t("devices.heart"), devices.heart_strap.clone());
            ui.label(RichText::new(&devices.status).small().color(MUTED));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert_eq!(host("rustine.example.org"), "rustine.example.org");
        assert_eq!(
            host("http://rustine.example.org:7425"),
            "rustine.example.org"
        );
        assert_eq!(host("https://rustine.example.org/"), "rustine.example.org");
    }

    #[test]
    fn only_usable_instances_are_offered() {
        let instance = |handle: &str, url: &str| Instance {
            handle: handle.to_string(),
            name: handle.to_uppercase(),
            url: url.to_string(),
            description: String::new(),
        };
        let offered = usable(vec![
            instance("rustine", "https://rustine.example.org"),
            instance("plain", "http://plain.example.org"),
            instance("Bad Handle", "https://bad.example.org"),
            instance("rustine", "https://impostor.example.net"),
            instance("copains", "https://velo.example.net:8443"),
        ]);
        let handles: Vec<&str> = offered.iter().map(|i| i.handle.as_str()).collect();
        assert_eq!(handles, ["rustine", "copains"]);
        assert_eq!(offered[0].url, "https://rustine.example.org");
    }

    #[test]
    fn servers_can_ask_for_a_newer_game() {
        let info = |min_client: Option<&str>| ServerInfo {
            name: "Test".into(),
            version: "0.3.0".into(),
            initialized: true,
            min_client: min_client.map(str::to_string),
            registration: Default::default(),
            handle: None,
            directory: false,
        };
        assert_eq!(newer_game_needed(&info(None), "0.1.0"), None);
        assert_eq!(
            newer_game_needed(&info(Some("0.3.0")), "0.2.9"),
            Some(Version::new(0, 3, 0))
        );
        assert_eq!(newer_game_needed(&info(Some("0.3.0")), "0.3.0"), None);
        assert_eq!(newer_game_needed(&info(Some("0.3.0")), "0.10.0"), None);
        // A limit this build cannot read is no limit.
        assert_eq!(newer_game_needed(&info(Some("soon")), "0.1.0"), None);
    }

    #[test]
    fn french_rule_messages() {
        assert!(username_problem("Seb").is_some());
        assert!(username_problem("seb").is_none());
        assert!(password_problem("court").unwrap().contains("10"));
    }
}
