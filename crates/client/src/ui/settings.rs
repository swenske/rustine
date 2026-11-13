//! Paramètres, in three pages. "Sorties": where the player's rides go on
//! to (Strava, when the server has an application there), and whether
//! what goes says where the ride went; it takes an account. "Vidéo": the
//! window and what the picture is made with (`config::Video`), kept on
//! this computer and followed at once. "Home-trainer": whether its
//! resistance follows the road, how much of the grade it makes felt, and
//! how the trainer is driven (`config::Trainer`, `trainer.rs`). The last
//! two are reached from the foot of every menu, account or not.
//!
//! Linking an account happens in the browser: this screen asks the
//! server for the way to Strava, opens it, and waits for the link to
//! show. Nothing of Strava's ever comes to the game: no password, no
//! token.

use bevy::prelude::NextState;
use bevy_egui::egui::{self, Color32, RichText};
use rustine_net::connections::{ConnectionSettings, Connections};

use super::theme::{Footer, FooterAction, MUTED, card, show_error};
use super::{Reply, Ui};
use crate::Screen;
use crate::api::Client;
use crate::config::{AntiAliasing, Config, DlssMode, WeatherChoice};
use crate::devices::Devices;
use crate::i18n::{t, tr};
use crate::raytracing::RayTracing;
use crate::trainer::Gear;
use crate::video::Display;
use rustine_hub::control::Protocol;

/// Strava's own orange, for what leads there.
pub const STRAVA: Color32 = Color32::from_rgb(0xfc, 0x52, 0x00);

/// Seconds between two looks at the server while a linking goes on in
/// the browser.
const LOOK_EVERY_S: f64 = 3.0;

/// The pages of this screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    /// Where rides go on to.
    #[default]
    Rides,
    /// The window and the picture.
    Video,
    /// The trainer's resistance.
    Trainer,
}

/// What this screen knows.
#[derive(Default)]
pub struct Settings {
    pub tab: Tab,
    /// The screen this one was opened from, to go back to; the menu when
    /// none is said.
    pub back: Option<Screen>,
    /// What the server said of the account; none until it did.
    pub connections: Option<Connections>,
    /// The server could not say.
    pub failed: bool,
    /// The way to Strava the server gave: to be opened, once.
    pub open: Option<String>,
    /// The browser is at Strava: the server is asked now and then
    /// whether the link is made.
    pub linking: bool,
    next_look: f64,
}

impl Settings {
    /// Whether the account's rides can be sent to Strava.
    pub fn linked(&self) -> bool {
        self.connections
            .as_ref()
            .and_then(|connections| connections.strava.as_ref())
            .is_some_and(|link| !link.broken)
    }

    /// Whether what leaves says where the ride went: yes, until the
    /// player said otherwise.
    pub fn with_position(&self) -> bool {
        self.connections
            .as_ref()
            .is_none_or(|connections| connections.export_position)
    }
}

/// Whether an address is one of Strava's own: the only kind the game
/// opens when a server says "this is the way to Strava".
pub fn strava_page(url: &str) -> bool {
    url.starts_with("https://www.strava.com/")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked {
    Nothing,
    Show(Tab),
    Connect,
    StopWaiting,
    Unlink,
    Auto(bool),
    Position(bool),
    Back,
}

/// What a weather is called.
fn weather_name(choice: WeatherChoice) -> &'static str {
    match choice {
        WeatherChoice::Changing => t("video.weather_changing"),
        WeatherChoice::Fine => t("video.weather_fine"),
        WeatherChoice::Hazy => t("video.weather_hazy"),
        WeatherChoice::Overcast => t("video.weather_overcast"),
        WeatherChoice::Fog => t("video.weather_fog"),
        WeatherChoice::Rain => t("video.weather_rain"),
    }
}

/// The hours a ride can start at.
const START_HOURS: [f32; 6] = [7.0, 12.0, 15.0, 17.0, 20.5, 23.0];

/// What an hour a ride starts at is called.
fn hour_name(hour: f32) -> String {
    let named = [
        (7.0, "video.hour_morning"),
        (12.0, "video.hour_noon"),
        (15.0, "video.hour_afternoon"),
        (17.0, "video.hour_late"),
        (20.5, "video.hour_sunset"),
        (23.0, "video.hour_night"),
    ];
    match named.iter().find(|(h, _)| (*h - hour).abs() < 0.01) {
        Some((_, key)) => t(key).to_string(),
        None => tr!("video.hour_other", hour = format!("{hour:.1}")),
    }
}

/// The name of a way of smoothing edges.
fn anti_aliasing_name(way: AntiAliasing) -> &'static str {
    match way {
        AntiAliasing::Temporal => t("video.aa_temporal"),
        AntiAliasing::Fxaa => t("video.aa_fxaa"),
        AntiAliasing::Multisample => t("video.aa_multisample"),
        AntiAliasing::None => t("video.aa_none"),
    }
}

/// The name of a mode of DLSS Super Resolution.
fn dlss_name(mode: DlssMode) -> &'static str {
    match mode {
        DlssMode::Off => t("video.dlss_off"),
        DlssMode::Auto => t("video.dlss_auto"),
        DlssMode::Quality => t("video.dlss_quality"),
        DlssMode::Balanced => t("video.dlss_balanced"),
        DlssMode::Performance => t("video.dlss_performance"),
        DlssMode::UltraPerformance => t("video.dlss_ultra_performance"),
        DlssMode::Dlaa => t("video.dlss_dlaa"),
    }
}

/// The page of the window and the picture. What it changes goes into
/// `config`, which the caller saves.
/// The trainer's page: what the player wants of it, and what it is.
fn trainer_page(ui: &mut egui::Ui, config: &mut Config, devices: &Devices, demo: bool) {
    let quiet = |ui: &mut egui::Ui, text: &str| {
        ui.add(egui::Label::new(RichText::new(text).small().color(MUTED)).wrap());
    };
    let title = |ui: &mut egui::Ui, text: &str| {
        ui.label(RichText::new(text).strong().color(MUTED));
    };
    let trainer = &mut config.trainer;
    title(ui, t("trainer.resistance_title"));
    ui.checkbox(&mut trainer.resistance, t("trainer.resistance"));
    quiet(ui, t("trainer.resistance_hint"));
    ui.add_space(4.0);
    ui.add_enabled_ui(trainer.resistance, |ui| {
        ui.horizontal(|ui| {
            ui.label(t("trainer.difficulty"));
            ui.add(egui::Slider::new(&mut trainer.difficulty_pct, 0..=100).suffix(" %"));
        });
        quiet(ui, t("trainer.difficulty_hint"));
    });
    ui.add_space(8.0);
    title(ui, t("trainer.state"));
    let state = match (&devices.trainer, devices.control) {
        _ if !devices.bluetooth_on() => t("trainer.no_bluetooth").to_string(),
        (None, _) => t("trainer.none").to_string(),
        (Some(name), Some(Protocol::Zwift)) => {
            tr!("trainer.zwift", name = name, gears = Gear::COUNT)
        }
        (Some(name), Some(Protocol::Ftms)) => tr!("trainer.ftms", name = name),
        (Some(name), None) if demo => tr!("trainer.demo", name = name),
        (Some(name), None) if trainer.resistance => tr!("trainer.taking", name = name),
        (Some(name), None) => tr!("trainer.read", name = name),
    };
    ui.add(egui::Label::new(state).wrap());
    if devices.gears() {
        quiet(ui, t("trainer.gears_hint"));
    }
}

fn video_page(ui: &mut egui::Ui, config: &mut Config, display: &Display, low_forced: bool) {
    // The settings themselves, whose fields are borrowed one by one.
    let config = &mut config.0;
    let quiet = |ui: &mut egui::Ui, text: &str| {
        ui.label(RichText::new(text).small().color(MUTED));
    };
    let title = |ui: &mut egui::Ui, text: &str| {
        ui.label(RichText::new(text).strong().color(MUTED));
    };
    // A long page: closer lines than a form's.
    ui.spacing_mut().item_spacing.y = 5.0;
    ui.spacing_mut().interact_size.y = 28.0;
    let video = &mut config.video;
    title(ui, t("video.display"));
    ui.checkbox(&mut video.fullscreen, t("video.fullscreen"));
    ui.add_enabled_ui(!video.fullscreen, |ui| {
        ui.horizontal(|ui| {
            ui.label(t("video.size"));
            let name = |size: Option<(u32, u32)>| match size {
                Some((width, height)) => tr!("video.size_value", width = width, height = height),
                None => t("video.size_auto").to_string(),
            };
            egui::ComboBox::from_id_salt("window-size")
                .selected_text(name(video.size))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut video.size, None, name(None));
                    for size in display.sizes() {
                        ui.selectable_value(&mut video.size, Some(size), name(Some(size)));
                    }
                });
        });
    });
    ui.checkbox(&mut video.vsync, t("video.vsync"))
        .on_hover_text(t("video.vsync_hint"));
    ui.add_space(8.0);
    title(ui, t("video.picture"));
    // In a game that traces rays, they take the place of some of this,
    // and the renderer they need leaves out the light mode and MSAA.
    let traced = display.ray_tracing.on();
    let mut low = (config.low_graphics || low_forced) && !traced;
    ui.add_enabled(
        !low_forced && !traced,
        egui::Checkbox::new(&mut low, t("video.low")),
    )
    .on_disabled_hover_text(if traced {
        t("video.ray_tracing_not")
    } else {
        t("video.low_hint")
    });
    if !low_forced && !traced {
        config.low_graphics = low;
    }
    quiet(ui, t("video.low_hint"));
    // What the lighter mode does without.
    ui.add_enabled_ui(!low, |ui| {
        // While DLSS makes the picture, it is what smooths its edges.
        let by_dlss = display.dlss.upscaling && video.dlss != DlssMode::Off;
        ui.add_enabled_ui(!by_dlss, |ui| {
            ui.horizontal(|ui| {
                ui.label(t("video.anti_aliasing"));
                egui::ComboBox::from_id_salt("anti-aliasing")
                    .selected_text(anti_aliasing_name(video.anti_aliasing))
                    .show_ui(ui, |ui| {
                        for way in AntiAliasing::ALL {
                            let offered = !(traced && way == AntiAliasing::Multisample);
                            ui.add_enabled_ui(offered, |ui| {
                                ui.selectable_value(
                                    &mut video.anti_aliasing,
                                    way,
                                    anti_aliasing_name(way),
                                );
                            });
                        }
                    });
            });
        })
        .response
        .on_disabled_hover_text(t("video.dlss_instead"));
        ui.checkbox(&mut video.bokeh, t("video.bokeh"));
        let multisample = video.anti_aliasing == AntiAliasing::Multisample && !by_dlss;
        ui.add_enabled(
            !multisample && !traced,
            egui::Checkbox::new(&mut video.ambient_occlusion, t("video.ambient_occlusion")),
        )
        .on_disabled_hover_text(if traced {
            t("video.ray_tracing_instead")
        } else {
            t("video.ambient_occlusion_not")
        });
        // The shafts are drawn in the haze whatever lights the rest.
        ui.checkbox(&mut video.light_shafts, t("video.light_shafts"));
        ui.add_enabled(
            !traced,
            egui::Checkbox::new(&mut video.fine_shadows, t("video.fine_shadows")),
        )
        .on_disabled_hover_text(t("video.ray_tracing_instead"));
        ui.checkbox(&mut video.sharpening, t("video.sharpening"));
    });
    ui.checkbox(&mut video.bloom, t("video.bloom"));
    ui.add_space(8.0);
    // The hour of the world, and whether it goes by.
    title(ui, t("video.ambiance"));
    let ambiance = &mut config.ambiance;
    ui.horizontal(|ui| {
        ui.label(t("video.start_hour"));
        egui::ComboBox::from_id_salt("start-hour")
            .selected_text(hour_name(ambiance.start_hour))
            .show_ui(ui, |ui| {
                for hour in START_HOURS {
                    ui.selectable_value(&mut ambiance.start_hour, hour, hour_name(hour));
                }
            });
    });
    ui.checkbox(&mut ambiance.time_passes, t("video.time_passes"));
    quiet(ui, t("video.time_passes_hint"));
    ui.horizontal(|ui| {
        ui.label(t("video.weather"));
        egui::ComboBox::from_id_salt("weather")
            .selected_text(weather_name(ambiance.weather))
            .show_ui(ui, |ui| {
                for choice in WeatherChoice::ALL {
                    ui.selectable_value(&mut ambiance.weather, choice, weather_name(choice));
                }
            });
    });
    ui.add_space(8.0);
    title(ui, t("video.ray_tracing"));
    if display.ray_tracing == RayTracing::Unsupported {
        quiet(ui, t("video.ray_tracing_unsupported"));
    } else {
        // The light mode is everything rays are not, and it wins.
        ui.add_enabled(
            !low,
            egui::Checkbox::new(&mut video.ray_tracing, t("video.ray_tracing_on")),
        )
        .on_disabled_hover_text(t("video.ray_tracing_low"));
        ui.add(
            egui::Label::new(
                RichText::new(t("video.ray_tracing_hint"))
                    .small()
                    .color(MUTED),
            )
            .wrap(),
        );
        if display.ray_tracing_gave_up && !video.ray_tracing {
            ui.add(
                egui::Label::new(
                    RichText::new(t("video.ray_tracing_gave_up"))
                        .small()
                        .strong(),
                )
                .wrap(),
            );
        }
        // Decided when the game starts.
        if video.ray_tracing != traced && !low {
            ui.label(
                RichText::new(t("video.ray_tracing_restart"))
                    .small()
                    .strong(),
            );
        }
    }
    // In a build that has it: named and laid out as NVIDIA asks.
    if display.dlss.built_in {
        ui.add_space(8.0);
        title(ui, t("video.dlss"));
        // A game started with it knows what the card can do.
        let known = display.dlss.started;
        if known && !display.dlss.upscaling {
            quiet(ui, t("video.dlss_unsupported"));
        }
        ui.add_enabled_ui(!low, |ui| {
            ui.horizontal(|ui| {
                ui.label(t("video.dlss_super_resolution"));
                egui::ComboBox::from_id_salt("dlss")
                    .selected_text(dlss_name(video.dlss))
                    .show_ui(ui, |ui| {
                        for mode in DlssMode::ALL {
                            ui.selectable_value(&mut video.dlss, mode, dlss_name(mode));
                        }
                    });
            });
            // It takes Super Resolution, and rays to clean; on a card
            // known not to do it, it is not offered.
            let on = video.dlss != DlssMode::Off;
            let possible = on && video.ray_tracing && (!known || display.dlss.rays);
            let mut cleaning = video.dlss_ray_reconstruction && possible;
            if ui
                .add_enabled(
                    possible,
                    egui::Checkbox::new(&mut cleaning, t("video.dlss_ray_reconstruction")),
                )
                .on_disabled_hover_text(t("video.dlss_ray_reconstruction_needs"))
                .changed()
            {
                video.dlss_ray_reconstruction = cleaning;
            }
            // NVIDIA's part is started with the game, or not at all.
            if on != known {
                ui.label(
                    RichText::new(t("video.ray_tracing_restart"))
                        .small()
                        .strong(),
                );
            }
        });
        quiet(ui, t("video.dlss_marks"));
    }
    if !display.gpu.is_empty() {
        quiet(ui, &tr!("video.gpu", gpu = display.gpu));
    }
    ui.add_space(8.0);
}

#[allow(clippy::too_many_arguments)]
pub fn settings(
    ctx: &egui::Context,
    state: &mut Ui,
    config: &mut Config,
    display: &Display,
    low_forced: bool,
    devices: &Devices,
    demo: bool,
    footer: &Footer,
    next: &mut NextState<Screen>,
) -> Option<FooterAction> {
    let now = ctx.input(|input| input.time);
    let busy = state.busy();
    // The page of the rides is an account's, on a server that keeps them.
    let rides = state.user.is_some() && state.keeps_rides();
    let tab = match state.settings.tab {
        Tab::Rides if !rides => Tab::Video,
        tab => tab,
    };
    let before = (
        config.video,
        config.low_graphics,
        config.trainer,
        config.ambiance,
    );
    if let Some(url) = state.settings.open.take() {
        // A local stand-in for Strava is fine where the game is built to
        // be tried; a player's game goes to Strava or nowhere.
        if strava_page(&url) || cfg!(debug_assertions) {
            ctx.open_url(egui::OpenUrl::new_tab(url));
            state.settings.linking = true;
            state.settings.next_look = now + LOOK_EVERY_S;
        } else {
            state.error = Some(t("settings.strava_odd").to_string());
        }
    }
    if state.settings.linking && now >= state.settings.next_look {
        state.settings.next_look = now + LOOK_EVERY_S;
        if let Some(token) = config.token.clone() {
            state.fetch_connections(token);
        }
    }
    let offered = state.server_info.as_ref().is_some_and(|info| info.strava);
    let linking = state.settings.linking;
    let mut asked = Asked::Nothing;
    let quiet = |ui: &mut egui::Ui, text: &str| {
        ui.label(RichText::new(text).small().color(MUTED));
    };
    let title = |ui: &mut egui::Ui, text: &str| {
        ui.label(RichText::new(text).strong().color(MUTED));
    };
    let subtitle = match tab {
        Tab::Rides => t("settings.subtitle"),
        Tab::Video => t("video.subtitle"),
        Tab::Trainer => t("trainer.subtitle"),
    };
    let action = card(ctx, t("settings.title"), subtitle, footer, |ui| {
        {
            ui.horizontal(|ui| {
                let pages = [
                    (Tab::Rides, t("settings.tab_rides")),
                    (Tab::Video, t("settings.tab_video")),
                    (Tab::Trainer, t("settings.tab_trainer")),
                ];
                for (page, name) in pages
                    .into_iter()
                    .filter(|(page, _)| rides || *page != Tab::Rides)
                {
                    let name = if page == tab {
                        RichText::new(name).strong().color(Color32::WHITE)
                    } else {
                        RichText::new(name)
                    };
                    if ui.selectable_label(page == tab, name).clicked() && page != tab {
                        asked = Asked::Show(page);
                    }
                }
            });
            ui.separator();
        }
        if tab == Tab::Video {
            video_page(ui, config, display, low_forced);
            if ui.button(t("common.back")).clicked() {
                asked = Asked::Back;
            }
            return;
        }
        if tab == Tab::Trainer {
            trainer_page(ui, config, devices, demo);
            if ui.button(t("common.back")).clicked() {
                asked = Asked::Back;
            }
            return;
        }
        let known = state.settings.connections.as_ref();
        title(ui, "Strava");
        match known {
            _ if !offered => quiet(ui, t("settings.strava_none")),
            None if state.settings.failed => quiet(ui, t("settings.failed")),
            None => {
                ui.spinner();
            }
            Some(connections) => {
                let link = connections.strava.as_ref();
                match link {
                    Some(link) if !link.broken => {
                        ui.label(tr!("settings.strava_linked", athlete = link.athlete));
                        let mut auto = link.auto;
                        if ui.checkbox(&mut auto, t("settings.strava_auto")).changed() {
                            asked = Asked::Auto(auto);
                        }
                    }
                    _ if linking => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            // Over two lines rather than wider than
                            // the card.
                            let waiting = RichText::new(t("settings.strava_waiting")).color(MUTED);
                            ui.add(egui::Label::new(waiting).wrap());
                        });
                        if ui.link(t("common.cancel")).clicked() {
                            asked = Asked::StopWaiting;
                        }
                    }
                    _ => {
                        if link.is_some() {
                            ui.label(t("settings.strava_broken"));
                        }
                        let label = RichText::new(t("settings.strava_connect"))
                            .color(Color32::WHITE)
                            .strong();
                        let connect = egui::Button::new(label)
                            .fill(STRAVA)
                            .min_size(egui::vec2(ui.available_width(), 42.0));
                        if ui.add_enabled(!busy, connect).clicked() {
                            asked = Asked::Connect;
                        }
                        quiet(ui, t("settings.strava_how"));
                    }
                }
                if link.is_some() {
                    let unlink = egui::Button::new(t("settings.strava_unlink"));
                    if ui.add_enabled(!busy, unlink).clicked() {
                        asked = Asked::Unlink;
                    }
                }
            }
        }
        ui.add_space(6.0);
        title(ui, t("settings.position"));
        match known {
            Some(connections) => {
                let mut position = connections.export_position;
                if ui
                    .checkbox(&mut position, t("settings.position_on"))
                    .changed()
                {
                    asked = Asked::Position(position);
                }
                quiet(ui, t("settings.position_hint"));
            }
            None if state.settings.failed => quiet(ui, t("settings.failed")),
            None => {
                ui.spinner();
            }
        }
        show_error(ui, &state.error);
        ui.horizontal(|ui| {
            if ui.button(t("common.back")).clicked() {
                asked = Asked::Back;
            }
            if busy {
                ui.spinner();
            }
        });
    });
    if before
        != (
            config.video,
            config.low_graphics,
            config.trainer,
            config.ambiance,
        )
    {
        let _ = config.save();
    }
    let session = config.server.clone().zip(config.token.clone());
    match asked {
        Asked::Nothing => {}
        Asked::Show(page) => {
            state.settings.tab = page;
            // Opened on the other page: the server was not asked yet.
            if page == Tab::Rides
                && state.settings.connections.is_none()
                && let Some((_, token)) = session
            {
                state.fetch_connections(token);
            }
        }
        Asked::Back => {
            state.settings.linking = false;
            state.error = None;
            next.set(state.settings.back.take().unwrap_or(Screen::Menu));
        }
        Asked::StopWaiting => state.settings.linking = false,
        Asked::Connect => {
            if let Some((server, token)) = session {
                state.run(move || Reply::LinkStarted(Client::new(&server).strava_link(&token)));
            }
        }
        Asked::Unlink => {
            if let Some((server, token)) = session {
                state.settings.linking = false;
                state.run(move || Reply::Unlinked(Client::new(&server).strava_unlink(&token)));
            }
        }
        Asked::Auto(auto) => {
            // Shown at once; the server's word follows.
            if let Some(link) = state
                .settings
                .connections
                .as_mut()
                .and_then(|connections| connections.strava.as_mut())
            {
                link.auto = auto;
            }
            let change = ConnectionSettings {
                strava_auto: Some(auto),
                ..ConnectionSettings::default()
            };
            if let Some((_, token)) = session {
                state.set_connections(token, change);
            }
        }
        Asked::Position(position) => {
            if let Some(connections) = &mut state.settings.connections {
                connections.export_position = position;
            }
            let change = ConnectionSettings {
                export_position: Some(position),
                ..ConnectionSettings::default()
            };
            if let Some((_, token)) = session {
                state.set_connections(token, change);
            }
        }
    }
    action
}

/// An account linked with Strava, to look at the screen.
#[cfg(debug_assertions)]
pub fn preview(linked: bool) -> Settings {
    use rustine_net::connections::StravaLink;
    Settings {
        connections: Some(Connections {
            strava: linked.then(|| StravaLink {
                athlete: "Léa Dupont".to_string(),
                linked_at: 1_794_332_520,
                auto: true,
                broken: false,
            }),
            export_position: true,
        }),
        ..Settings::default()
    }
}

#[cfg(test)]
mod tests {
    use rustine_net::connections::StravaLink;

    use super::*;

    #[test]
    fn only_stravas_own_pages_are_opened() {
        assert!(strava_page(
            "https://www.strava.com/oauth/authorize?client_id=1"
        ));
        for other in [
            "http://www.strava.com/oauth/authorize",
            "https://www.strava.com.example.org/oauth/authorize",
            "https://example.org/?https://www.strava.com/",
            "file:///etc/passwd",
            "",
        ] {
            assert!(!strava_page(other), "{other}");
        }
    }

    #[test]
    fn a_link_strava_took_back_sends_nothing() {
        let mut settings = Settings::default();
        // Before the server said anything: not linked, and rides say
        // where they went.
        assert!(!settings.linked() && settings.with_position());
        let link = |broken| StravaLink {
            athlete: "Léa".into(),
            linked_at: 0,
            auto: true,
            broken,
        };
        settings.connections = Some(Connections {
            strava: Some(link(false)),
            export_position: false,
        });
        assert!(settings.linked() && !settings.with_position());
        settings.connections = Some(Connections {
            strava: Some(link(true)),
            export_position: true,
        });
        assert!(!settings.linked());
    }
}
