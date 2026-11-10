//! Menus and the ride display, drawn with egui over the 3D scene.
//!
//! Server calls run on a background thread; the screen shows a spinner
//! and keeps drawing while they run.

use std::sync::Mutex;
use std::sync::mpsc;

use bevy::prelude::*;
use bevy_egui::egui::{self, Align2, Color32, CornerRadius, FontId, RichText, TextStyle};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use rustine_net::api::{LoginRequest, ServerInfo, Session, SetupRequest, UserInfo};
use rustine_net::rules::{self, PasswordError, UsernameError};

use crate::api::{ApiError, Client};
use crate::config::Config;
use crate::devices::Devices;
use crate::ride::{PowerSource, RideSession};
use crate::{Args, Screen};

/// Shown as an example in the server field.
const EXAMPLE_SERVER: &str = "rustine.example.org";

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

/// Where the game opens: straight into the velodrome in demo mode, on the
/// menu with a remembered session, on login or setup otherwise.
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
    ui.server = config.server.clone().unwrap_or_default();
    ui.username = config.username.clone().unwrap_or_default();
    match (config.server.clone(), config.token.clone()) {
        (Some(server), Some(token)) => ui.run(move || Reply::Me(Client::new(&server).me(&token))),
        (Some(_), None) => ui.check_server(),
        _ => {}
    }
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
            config.server = Some(server);
            let _ = config.save();
            next.set(if info.initialized {
                Screen::Login
            } else {
                Screen::Setup
            });
            ui.server_info = Some(info);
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
                ui.check_server();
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

// Palette for the interface: warm paper, dark ink, a coral accent.
const PAPER: Color32 = Color32::from_rgb(0xfb, 0xf5, 0xea);
const INK: Color32 = Color32::from_rgb(0x2b, 0x2d, 0x42);
const ACCENT: Color32 = Color32::from_rgb(0xe7, 0x6f, 0x51);
const MUTED: Color32 = Color32::from_rgb(0x8d, 0x86, 0x7a);

fn style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::light();
    visuals.window_fill = PAPER;
    visuals.panel_fill = PAPER;
    visuals.override_text_color = Some(INK);
    visuals.window_corner_radius = CornerRadius::same(16);
    visuals.window_stroke = egui::Stroke::NONE;
    visuals.selection.bg_fill = ACCENT;
    visuals.hyperlink_color = ACCENT;
    for w in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.noninteractive,
    ] {
        w.corner_radius = CornerRadius::same(10);
    }
    visuals.extreme_bg_color = Color32::from_rgb(0xff, 0xfd, 0xf8);
    // Always the light, warm look, whatever the system theme.
    ctx.set_theme(egui::Theme::Light);
    ctx.set_visuals_of(egui::Theme::Light, visuals);
    ctx.style_mut_of(egui::Theme::Light, |style| {
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(30.0));
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(18.0));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(18.0));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(14.0));
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.button_padding = egui::vec2(16.0, 9.0);
        style.spacing.interact_size.y = 34.0;
    });
}

fn card(ctx: &egui::Context, title: &str, subtitle: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Area::new(egui::Id::new("card"))
        .anchor(Align2::LEFT_CENTER, [72.0, 0.0])
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(PAPER)
                .corner_radius(CornerRadius::same(18))
                .inner_margin(32)
                .shadow(egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 28,
                    spread: 0,
                    color: Color32::from_black_alpha(60),
                })
                .show(ui, |ui| {
                    ui.set_width(440.0);
                    ui.label(RichText::new("Rustine").size(16.0).color(ACCENT).strong());
                    ui.heading(title);
                    if !subtitle.is_empty() {
                        ui.label(RichText::new(subtitle).color(MUTED));
                    }
                    ui.add_space(8.0);
                    body(ui);
                });
        });
}

fn field(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    password: bool,
    hint: &str,
) -> egui::Response {
    ui.label(RichText::new(label).small().color(MUTED));
    ui.add(
        egui::TextEdit::singleline(value)
            .password(password)
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .margin(egui::vec2(10.0, 8.0)),
    )
}

fn primary(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    let button = egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
        .fill(ACCENT)
        .min_size(egui::vec2(ui.available_width(), 42.0));
    ui.add_enabled(enabled, button).clicked()
}

fn show_error(ui: &mut egui::Ui, error: &Option<String>) {
    if let Some(e) = error {
        ui.label(RichText::new(e).color(Color32::from_rgb(0xc0, 0x39, 0x2b)));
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
    config: Res<Config>,
    devices: Res<Devices>,
    session: Res<RideSession>,
    args: Res<Args>,
    mut exit: MessageWriter<AppExit>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if !ui_state.styled {
        style(ctx);
        ui_state.styled = true;
    }
    let ui_state = &mut *ui_state;
    let busy = ui_state.busy();
    match screen.get() {
        Screen::Connect => card(
            ctx,
            "Choisir un serveur",
            "Adresse du serveur Rustine où ton compte vit.",
            |ui| {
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
            );
        }
        Screen::Login => {
            let name = ui_state
                .server_info
                .as_ref()
                .map(|i| i.name.clone())
                .unwrap_or_else(|| ui_state.server.clone());
            card(ctx, "Connexion", &format!("Sur « {name} »"), |ui| {
                field(ui, "Nom d'utilisateur", &mut ui_state.username, false, "");
                let r = field(ui, "Mot de passe", &mut ui_state.password, true, "");
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                show_error(ui, &ui_state.error);
                let ready = !ui_state.username.trim().is_empty() && !ui_state.password.is_empty();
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
                if ui.link("Changer de serveur").clicked() {
                    next.set(Screen::Connect);
                }
            });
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
            card(ctx, &format!("Salut {display} !"), &role, |ui| {
                if primary(ui, "Rouler au vélodrome", true) {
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
                        if let Some(token) = config.token.clone() {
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
            });
        }
        Screen::Ride => hud(ctx, &session, &devices, args.demo),
    }
    Ok(())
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

fn hud(ctx: &egui::Context, session: &RideSession, devices: &Devices, demo: bool) {
    let panel = |fill_alpha: u8| {
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(
                0x2b, 0x2d, 0x42, fill_alpha,
            ))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(egui::Margin::symmetric(18, 12))
    };
    let big = |v: String| RichText::new(v).size(40.0).strong().color(Color32::WHITE);
    let unit = |v: &str| {
        RichText::new(v)
            .size(16.0)
            .color(Color32::from_rgb(0xe6, 0xdf, 0xd2))
    };
    let label = |v: &str| {
        RichText::new(v)
            .size(13.0)
            .color(Color32::from_rgb(0xb8, 0xb2, 0xa6))
    };

    egui::Area::new(egui::Id::new("hud-left"))
        .anchor(Align2::LEFT_TOP, [24.0, 24.0])
        .show(ctx, |ui| {
            panel(200).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 26.0;
                    for (name, value, u) in [
                        ("PUISSANCE", format!("{:.0}", session.power_w), "W"),
                        ("CADENCE", format!("{:.0}", session.cadence_rpm), "tr/min"),
                        (
                            "VITESSE",
                            format!("{:.1}", session.motion.speed_kmh()),
                            "km/h",
                        ),
                    ] {
                        ui.vertical(|ui| {
                            ui.label(label(name));
                            ui.horizontal(|ui| {
                                ui.label(big(value));
                                ui.label(unit(u));
                            });
                        });
                    }
                    if let Some(hr) = session.heart_rate {
                        ui.vertical(|ui| {
                            ui.label(label("CARDIO"));
                            ui.horizontal(|ui| {
                                ui.label(big(hr.to_string()));
                                ui.label(unit("bpm"));
                            });
                        });
                    }
                    if session.brake > 0.05 {
                        ui.vertical(|ui| {
                            ui.label(label(""));
                            ui.label(RichText::new("FREIN").size(26.0).strong().color(ACCENT));
                        });
                    }
                });
            });
        });

    let elapsed = session.motion.elapsed_s as u64;
    egui::Area::new(egui::Id::new("hud-right"))
        .anchor(Align2::RIGHT_TOP, [-24.0, 24.0])
        .show(ctx, |ui| {
            panel(200).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 26.0;
                    for (name, value, u) in [
                        ("TOURS", session.laps().to_string(), ""),
                        (
                            "DISTANCE",
                            format!("{:.2}", session.motion.distance_m / 1000.0),
                            "km",
                        ),
                        (
                            "TEMPS",
                            format!(
                                "{}:{:02}:{:02}",
                                elapsed / 3600,
                                elapsed / 60 % 60,
                                elapsed % 60
                            ),
                            "",
                        ),
                    ] {
                        ui.vertical(|ui| {
                            ui.label(label(name));
                            ui.horizontal(|ui| {
                                ui.label(big(value));
                                if !u.is_empty() {
                                    ui.label(unit(u));
                                }
                            });
                        });
                    }
                });
            });
        });

    if devices.bluetooth_on() && devices.controllers.is_empty() {
        egui::Area::new(egui::Id::new("hud-controllers"))
            .anchor(Align2::CENTER_TOP, [0.0, 24.0])
            .show(ctx, |ui| {
                panel(200).show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Manettes non connectées : appuie sur un bouton de chaque manette pour les réveiller",
                            )
                            .size(15.0)
                            .color(Color32::from_rgb(0xf4, 0xa2, 0x61)),
                        )
                        .extend(),
                    );
                });
            });
    }
    let source = match session.source {
        PowerSource::Trainer => format!(
            "Home-trainer : {}",
            devices.trainer.clone().unwrap_or_default()
        ),
        PowerSource::Simulated => "Démo : puissance simulée".to_string(),
        PowerSource::Keyboard => {
            "Pas de home-trainer : touches haut / bas pour la puissance".to_string()
        }
    };
    let hint = if demo {
        "Tirer les palettes (ou gauche / droite) : changer de ligne   ·   Pousser (ou Espace) : freiner   ·   Échap : quitter"
    } else {
        "Tirer les palettes (ou gauche / droite) : changer de ligne   ·   Pousser (ou Espace) : freiner   ·   Échap : menu"
    };
    egui::Area::new(egui::Id::new("hud-bottom"))
        .anchor(Align2::CENTER_BOTTOM, [0.0, -20.0])
        .show(ctx, |ui| {
            panel(190).show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{source}   ·   {hint}"))
                            .size(15.0)
                            .color(Color32::from_rgb(0xf4, 0xef, 0xe6)),
                    )
                    .extend(),
                );
            });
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
    fn french_rule_messages() {
        assert!(username_problem("Seb").is_some());
        assert!(username_problem("seb").is_none());
        assert!(password_problem("court").unwrap().contains("10"));
    }
}
