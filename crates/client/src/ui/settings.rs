//! Paramètres: where the player's rides go on to (Strava, when the
//! server has an application there), and whether what goes says where
//! the ride went.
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
use crate::config::Config;
use crate::i18n::{t, tr};

/// Strava's own orange, for what leads there.
pub const STRAVA: Color32 = Color32::from_rgb(0xfc, 0x52, 0x00);

/// Seconds between two looks at the server while a linking goes on in
/// the browser.
const LOOK_EVERY_S: f64 = 3.0;

/// What this screen knows.
#[derive(Default)]
pub struct Settings {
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
    Connect,
    StopWaiting,
    Unlink,
    Auto(bool),
    Position(bool),
    Back,
}

pub fn settings(
    ctx: &egui::Context,
    state: &mut Ui,
    config: &Config,
    footer: &Footer,
    next: &mut NextState<Screen>,
) -> Option<FooterAction> {
    let now = ctx.input(|input| input.time);
    let busy = state.busy();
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
    let action = card(
        ctx,
        t("settings.title"),
        t("settings.subtitle"),
        footer,
        |ui| {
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
                                let waiting =
                                    RichText::new(t("settings.strava_waiting")).color(MUTED);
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
        },
    );
    let session = config.server.clone().zip(config.token.clone());
    match asked {
        Asked::Nothing => {}
        Asked::Back => {
            state.settings.linking = false;
            state.error = None;
            next.set(Screen::Menu);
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
