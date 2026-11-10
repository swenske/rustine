//! Menus and the ride display, drawn with egui over the 3D scene.
//!
//! Server calls run on a background thread; the screen shows a spinner
//! and keeps drawing while they run.

mod hud;
mod theme;
mod update;

use std::sync::Mutex;
use std::sync::mpsc;

use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use rustine_net::api::{LoginRequest, ServerInfo, Session, SetupRequest, UserInfo};
use rustine_net::rules::{self, PasswordError, UsernameError};
use rustine_net::version::Version;

use self::hud::hud;
use self::theme::{Footer, FooterAction, MUTED, card, field, primary, show_error, style};
use crate::api::{ApiError, Client, is_unencrypted};
use crate::config::Config;
use crate::devices::Devices;
use crate::logfile::{self, LastRunCrashed};
use crate::ride::{RideOrigin, RideSession};
use crate::update::{Stage, Updater};
use crate::{Args, Screen};

/// Shown as an example in the server field.
const EXAMPLE_SERVER: &str = "rustine.example.org";

/// The server a build proposes until the player chooses one: set when the
/// game is built for the players of an instance, absent otherwise.
const DEFAULT_SERVER: Option<&str> = option_env!("RUSTINE_DEFAULT_SERVER");

/// Answers from background calls.
enum Reply {
    Server(String, Result<ServerInfo, ApiError>),
    Session(Result<Session, ApiError>),
    Me(Result<UserInfo, ApiError>),
    LoggedOut,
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
    error: Option<String>,
    user: Option<UserInfo>,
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
        app.init_resource::<Ui>()
            .insert_resource(Config::load())
            .add_systems(Startup, first_screen)
            .add_systems(Update, receive)
            .add_systems(EguiPrimaryContextPass, draw);
    }
}

/// Where the game opens: straight into the velodrome in demo mode,
/// otherwise on what the remembered server allows (see [`receive`]), or on
/// the choice of a server.
fn first_screen(
    args: Res<Args>,
    mut config: ResMut<Config>,
    mut ui: ResMut<Ui>,
    mut next: ResMut<NextState<Screen>>,
) {
    if args.demo {
        next.set(Screen::Ride);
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
            let _ = config.save();
            let ours = env!("CARGO_PKG_VERSION");
            let needed = newer_game_needed(&info, ours);
            let initialized = info.initialized;
            ui.server_info = Some(info);
            if let Some(needed) = needed {
                ui.error = Some(format!(
                    "Cette version de Rustine ({ours}) est trop ancienne pour ce serveur : il faut la {needed} au moins."
                ));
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
            ui.error = Some(e.message());
            next.set(Screen::Connect);
        }
        Reply::Session(Ok(session)) => {
            config.token = Some(session.token);
            config.username = Some(session.user.username.clone());
            let _ = config.save();
            ui.user = Some(session.user);
            ui.password.clear();
            ui.password_again.clear();
            ui.code.clear();
            next.set(Screen::Menu);
        }
        Reply::Session(Err(e)) => ui.error = Some(e.message()),
        Reply::Me(Ok(user)) => {
            ui.user = Some(user);
            next.set(Screen::Menu);
        }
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
        UsernameError::Length => "Le nom d'utilisateur doit faire de 3 à 32 caractères.",
        UsernameError::Characters => {
            "Nom d'utilisateur : minuscules, chiffres, « . », « _ » et « - » seulement."
        }
        UsernameError::Start => "Le nom d'utilisateur doit commencer par une lettre ou un chiffre.",
    })
}

fn password_problem(password: &str) -> Option<String> {
    rules::validate_password(password).err().map(|e| match e {
        PasswordError::TooShort => format!(
            "Le mot de passe doit faire au moins {} caractères.",
            rules::PASSWORD_MIN_CHARS
        ),
        PasswordError::TooLong => format!(
            "Le mot de passe doit faire au plus {} caractères.",
            rules::PASSWORD_MAX_CHARS
        ),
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
        Screen::Connect => card(
            ctx,
            "Choisir un serveur",
            "Adresse du serveur Rustine où ton compte vit.",
            &footer,
            |ui| {
                update::notice(ui, newer);
                if crashed.0 {
                    ui.label(
                        RichText::new(
                            "Le jeu s'est arrêté brutalement la dernière fois. Ce qui s'est passé est dans « Journaux », en bas.",
                        )
                        .color(MUTED),
                    );
                }
                let r = field(ui, "Serveur", &mut ui_state.server, false, EXAMPLE_SERVER);
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                show_error(ui, &ui_state.error);
                if (primary(
                    ui,
                    "Se connecter",
                    !busy && !ui_state.server.trim().is_empty(),
                ) || enter)
                    && !busy
                {
                    ui_state.check_server();
                }
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Connexion…");
                    });
                }
                if try_without_account(ui) {
                    *origin = RideOrigin(here);
                    next.set(Screen::Ride);
                }
            },
        ),
        Screen::Setup => {
            let name = ui_state
                .server_info
                .as_ref()
                .map(|i| i.name.clone())
                .unwrap_or_default();
            card(
                ctx,
                "Créer le compte administrateur",
                &format!(
                    "« {name} » n'a pas encore d'administrateur. Le code d'installation est affiché dans le journal du serveur."
                ),
                &footer,
                |ui| {
                    field(
                        ui,
                        "Code d'installation",
                        &mut ui_state.code,
                        false,
                        "XXXX-XXXX-XXXX",
                    );
                    field(
                        ui,
                        "Nom d'utilisateur",
                        &mut ui_state.username,
                        false,
                        "ex. seb",
                    );
                    field(
                        ui,
                        "Nom affiché (facultatif)",
                        &mut ui_state.display_name,
                        false,
                        "ex. Séb",
                    );
                    field(
                        ui,
                        "Mot de passe",
                        &mut ui_state.password,
                        true,
                        "10 caractères au moins",
                    );
                    field(
                        ui,
                        "Confirmer le mot de passe",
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
                            .then(|| "Les deux mots de passe diffèrent.".to_string())
                    } else {
                        None
                    };
                    if let Some(p) = &problem {
                        ui.label(RichText::new(p).color(MUTED));
                    }
                    unencrypted_notice(ui, &ui_state.server);
                    show_error(ui, &ui_state.error);
                    let ready = !ui_state.code.trim().is_empty()
                        && username_problem(ui_state.username.trim()).is_none()
                        && password_problem(&ui_state.password).is_none()
                        && ui_state.password == ui_state.password_again;
                    if primary(ui, "Créer le compte administrateur", ready && !busy) {
                        let server = ui_state.server.clone();
                        let req = SetupRequest {
                            code: ui_state.code.trim().to_string(),
                            username: ui_state.username.trim().to_string(),
                            password: ui_state.password.clone(),
                            display_name: Some(ui_state.display_name.trim().to_string())
                                .filter(|d| !d.is_empty()),
                        };
                        ui_state.run(move || Reply::Session(Client::new(&server).setup(&req)));
                    }
                    if busy {
                        ui.spinner();
                    }
                    if ui.link("Changer de serveur").clicked() {
                        next.set(Screen::Connect);
                    }
                },
            )
        }
        Screen::Login => {
            let name = ui_state
                .server_info
                .as_ref()
                .map(|i| i.name.clone())
                .unwrap_or_else(|| ui_state.server.clone());
            card(
                ctx,
                "Connexion",
                &format!("Sur « {name} »"),
                &footer,
                |ui| {
                    update::notice(ui, newer);
                    field(ui, "Nom d'utilisateur", &mut ui_state.username, false, "");
                    let r = field(ui, "Mot de passe", &mut ui_state.password, true, "");
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    unencrypted_notice(ui, &ui_state.server);
                    show_error(ui, &ui_state.error);
                    let ready =
                        !ui_state.username.trim().is_empty() && !ui_state.password.is_empty();
                    if (primary(ui, "Se connecter", ready && !busy) || (enter && ready)) && !busy {
                        let server = ui_state.server.clone();
                        let req = LoginRequest {
                            username: ui_state.username.trim().to_lowercase(),
                            password: ui_state.password.clone(),
                        };
                        ui_state.run(move || Reply::Session(Client::new(&server).login(&req)));
                    }
                    if busy {
                        ui.spinner();
                    }
                    ui.horizontal(|ui| {
                        if try_without_account(ui) {
                            *origin = RideOrigin(here);
                            next.set(Screen::Ride);
                        } else if ui.link("Changer de serveur").clicked() {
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
            let role = match &user {
                Some(u) if u.is_admin => {
                    format!("{}@{} · administrateur", u.username, host(&ui_state.server))
                }
                Some(u) => format!("{}@{}", u.username, host(&ui_state.server)),
                None => String::new(),
            };
            let token = config.token.clone();
            card(ctx, &format!("Salut {display} !"), &role, &footer, |ui| {
                if primary(ui, "Rouler au vélodrome", true) {
                    *origin = RideOrigin(Screen::Menu);
                    next.set(Screen::Ride);
                }
                ui.add_space(4.0);
                devices_panel(ui, &devices);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!busy, egui::Button::new("Se déconnecter"))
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
                    if ui.button("Quitter").clicked() {
                        exit.write(AppExit::Success);
                    }
                });
            })
        }
        Screen::Ride => {
            hud(ctx, &session, &devices, args.demo);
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
        None => {}
    }
}

/// The way into a ride without an account: the trainer if there is one,
/// the keyboard otherwise, and back to the same screen afterwards.
fn try_without_account(ui: &mut egui::Ui) -> bool {
    ui.button("Essayer sans compte").clicked()
}

/// Says so when the password is about to travel in clear.
fn unencrypted_notice(ui: &mut egui::Ui, server: &str) {
    if is_unencrypted(server) {
        ui.label(
            RichText::new("Connexion non chiffrée : à réserver au réseau local.")
                .small()
                .color(MUTED),
        );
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
                        None => ui.label(RichText::new("○ pas trouvé").color(MUTED)),
                    };
                });
            };
            line(ui, "Home-trainer", devices.trainer.clone());
            line(
                ui,
                "Manettes",
                (!devices.controllers.is_empty()).then(|| devices.controllers.join(", ")),
            );
            line(ui, "Cardio", devices.heart_strap.clone());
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
    fn servers_can_ask_for_a_newer_game() {
        let info = |min_client: Option<&str>| ServerInfo {
            name: "Test".into(),
            version: "0.3.0".into(),
            initialized: true,
            min_client: min_client.map(str::to_string),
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
