//! Asking for an account, and waiting for it: the screens between "I have
//! no account" and the menu.

use bevy::prelude::NextState;
use bevy_egui::egui::{self, RichText};
use rustine_net::api::{AccountState, RegisterRequest, ResendRequest};
use rustine_net::rules;

use super::theme::{Footer, FooterAction, MUTED, card, field, primary, show_error};
use super::{Reply, Ui, password_problem, unencrypted_notice, username_problem};
use crate::Screen;
use crate::api::Client;
use crate::i18n::{t, tr};

fn email_problem(email: &str) -> Option<&'static str> {
    rules::validate_email(email).err().map(|_| t("error.email"))
}

/// What is wrong with the form, for the first field that is filled in and
/// not right: an empty form has nothing to be told.
fn form_problem(state: &Ui) -> Option<String> {
    let filled = |text: &str| !text.trim().is_empty();
    if filled(&state.username) {
        if let Some(problem) = username_problem(state.username.trim()) {
            return Some(problem.to_string());
        }
    }
    if filled(&state.email) {
        if let Some(problem) = email_problem(state.email.trim()) {
            return Some(problem.to_string());
        }
    }
    if !state.password.is_empty() {
        if let Some(problem) = password_problem(&state.password) {
            return Some(problem);
        }
    }
    if !state.password_again.is_empty() && state.password != state.password_again {
        return Some(t("error.passwords_differ").to_string());
    }
    None
}

fn form_ready(state: &Ui) -> bool {
    username_problem(state.username.trim()).is_none()
        && email_problem(state.email.trim()).is_none()
        && password_problem(&state.password).is_none()
        && state.password == state.password_again
}

fn server_name(state: &Ui) -> String {
    state
        .server_info
        .as_ref()
        .map(|info| info.name.clone())
        .unwrap_or_else(|| state.server.clone())
}

/// The form to ask for an account.
pub fn register(
    ctx: &egui::Context,
    state: &mut Ui,
    footer: &Footer,
    next: &mut NextState<Screen>,
) -> Option<FooterAction> {
    let busy = state.busy();
    let subtitle = tr!("register.subtitle", name = server_name(state));
    card(ctx, t("register.title"), &subtitle, footer, |ui| {
        field(
            ui,
            t("common.username"),
            &mut state.username,
            false,
            t("register.username_hint"),
        );
        field(
            ui,
            t("common.display_name_optional"),
            &mut state.display_name,
            false,
            t("register.display_name_hint"),
        );
        field(
            ui,
            t("register.email"),
            &mut state.email,
            false,
            t("register.email_hint"),
        );
        field(
            ui,
            t("common.password"),
            &mut state.password,
            true,
            t("common.password_hint"),
        );
        field(
            ui,
            t("common.password_confirm"),
            &mut state.password_again,
            true,
            "",
        );
        field(
            ui,
            t("register.message"),
            &mut state.message,
            false,
            t("register.message_hint"),
        );
        if let Some(problem) = form_problem(state) {
            ui.label(RichText::new(problem).color(MUTED));
        }
        unencrypted_notice(ui, &state.server);
        show_error(ui, &state.error);
        if primary(ui, t("register.ask"), form_ready(state) && !busy) {
            let server = state.server.clone();
            let optional = |text: &str| Some(text.trim().to_string()).filter(|t| !t.is_empty());
            let req = RegisterRequest {
                username: state.username.trim().to_string(),
                password: state.password.clone(),
                email: state.email.trim().to_string(),
                display_name: optional(&state.display_name),
                message: optional(&state.message),
            };
            state.run(move || Reply::Registered(Client::new(&server).register(&req)));
        }
        if busy {
            ui.spinner();
        }
        if ui.link(t("register.have_account")).clicked() {
            next.set(Screen::Login);
        }
    })
}

/// Where an account that cannot log in yet stands, and what to do about
/// it.
pub fn status(
    ctx: &egui::Context,
    state: &mut Ui,
    footer: &Footer,
    next: &mut NextState<Screen>,
) -> Option<FooterAction> {
    let busy = state.busy();
    let muted = |ui: &mut egui::Ui, text: &str| {
        ui.label(RichText::new(text).color(MUTED));
    };
    let back = |ui: &mut egui::Ui, next: &mut NextState<Screen>| {
        if ui.link(t("register.back_to_login")).clicked() {
            next.set(Screen::Login);
        }
    };
    match state.account_state {
        Some(AccountState::Unverified) => card(
            ctx,
            t("account.unverified_title"),
            t("account.unverified_subtitle"),
            footer,
            |ui| {
                ui.label(t("account.unverified_text"));
                if let Some(notice) = &state.notice {
                    ui.label(RichText::new(notice).strong());
                }
                show_error(ui, &state.error);
                if primary(ui, t("account.done_log_in"), !busy) {
                    state.login();
                }
                ui.add_space(4.0);
                field(
                    ui,
                    t("account.nothing_received"),
                    &mut state.email,
                    false,
                    t("account.address_hint"),
                );
                let address = state.email.trim().to_string();
                let sendable = address.is_empty() || email_problem(&address).is_none();
                ui.horizontal(|ui| {
                    let again = egui::Button::new(t("account.send_again"));
                    if ui.add_enabled(sendable && !busy, again).clicked() {
                        let server = state.server.clone();
                        let req = ResendRequest {
                            username: state.username.trim().to_lowercase(),
                            password: state.password.clone(),
                            email: Some(address.clone()).filter(|a| !a.is_empty()),
                        };
                        state.run(move || Reply::Resent(Client::new(&server).resend(&req)));
                    }
                    if busy {
                        ui.spinner();
                    }
                });
                back(ui, next);
            },
        ),
        Some(AccountState::Pending) => card(
            ctx,
            t("account.pending_title"),
            t("account.pending_subtitle"),
            footer,
            |ui| {
                ui.label(t("account.pending_text"));
                show_error(ui, &state.error);
                if primary(ui, t("account.try_again"), !busy) {
                    state.login();
                }
                if busy {
                    ui.spinner();
                }
                back(ui, next);
            },
        ),
        Some(AccountState::Rejected) => card(ctx, t("account.rejected_title"), "", footer, |ui| {
            muted(ui, t("account.rejected_text"));
            back(ui, next);
        }),
        _ => card(ctx, t("account.disabled_title"), "", footer, |ui| {
            muted(ui, t("account.disabled_text"));
            back(ui, next);
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_form_speaks_only_of_what_was_typed() {
        let mut state = Ui::default();
        assert_eq!(form_problem(&state), None);
        assert!(!form_ready(&state));
        state.username = "Léa".into();
        assert!(form_problem(&state).unwrap().contains("minuscules"));
        state.username = "lea".into();
        state.email = "lea@example".into();
        assert!(form_problem(&state).unwrap().contains("adresse e-mail"));
        state.email = "lea@example.org".into();
        state.password = "court".into();
        assert!(form_problem(&state).unwrap().contains("10"));
        state.password = "un long mot de passe".into();
        state.password_again = "un long mot de pass".into();
        assert!(form_problem(&state).unwrap().contains("diffèrent"));
        assert!(!form_ready(&state));
        state.password_again = "un long mot de passe".into();
        assert_eq!(form_problem(&state), None);
        assert!(form_ready(&state));
    }
}
