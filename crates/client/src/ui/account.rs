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

fn email_problem(email: &str) -> Option<&'static str> {
    rules::validate_email(email)
        .err()
        .map(|_| "Cette adresse e-mail n'a pas l'air valable.")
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
        return Some("Les deux mots de passe diffèrent.".to_string());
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
    let subtitle = format!(
        "Sur « {} ». Un administrateur validera ta demande.",
        server_name(state)
    );
    card(ctx, "Créer un compte", &subtitle, footer, |ui| {
        field(
            ui,
            "Nom d'utilisateur",
            &mut state.username,
            false,
            "ex. lea",
        );
        field(
            ui,
            "Nom affiché (facultatif)",
            &mut state.display_name,
            false,
            "ex. Léa",
        );
        field(
            ui,
            "Adresse e-mail",
            &mut state.email,
            false,
            "un lien y sera envoyé",
        );
        field(
            ui,
            "Mot de passe",
            &mut state.password,
            true,
            "10 caractères au moins",
        );
        field(
            ui,
            "Confirmer le mot de passe",
            &mut state.password_again,
            true,
            "",
        );
        field(
            ui,
            "Un mot pour l'administrateur (facultatif)",
            &mut state.message,
            false,
            "ex. je roule avec Seb",
        );
        if let Some(problem) = form_problem(state) {
            ui.label(RichText::new(problem).color(MUTED));
        }
        unencrypted_notice(ui, &state.server);
        show_error(ui, &state.error);
        if primary(ui, "Demander mon compte", form_ready(state) && !busy) {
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
        if ui.link("J'ai déjà un compte").clicked() {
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
        if ui.link("Retour à la connexion").clicked() {
            next.set(Screen::Login);
        }
    };
    match state.account_state {
        Some(AccountState::Unverified) => card(
            ctx,
            "Regarde ta boîte mail",
            "Il reste à confirmer ton adresse e-mail.",
            footer,
            |ui| {
                ui.label(
                    "Un message t'a été envoyé : ouvre le lien qu'il contient, puis reviens ici. \
                     Il est valable 48 heures ; pense à regarder dans les indésirables.",
                );
                if let Some(notice) = &state.notice {
                    ui.label(RichText::new(notice).strong());
                }
                show_error(ui, &state.error);
                if primary(ui, "C'est fait : me connecter", !busy) {
                    state.login();
                }
                ui.add_space(4.0);
                field(
                    ui,
                    "Rien reçu ? Vérifie l'adresse, ou corrige-la",
                    &mut state.email,
                    false,
                    "l'adresse donnée à l'inscription",
                );
                let address = state.email.trim().to_string();
                let sendable = address.is_empty() || email_problem(&address).is_none();
                ui.horizontal(|ui| {
                    let again = egui::Button::new("Renvoyer le message");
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
            "Demande en attente",
            "Ton adresse e-mail est confirmée.",
            footer,
            |ui| {
                ui.label(
                    "Un administrateur doit maintenant valider ton compte. \
                     Tu recevras un e-mail dès que c'est fait.",
                );
                show_error(ui, &state.error);
                if primary(ui, "Réessayer de me connecter", !busy) {
                    state.login();
                }
                if busy {
                    ui.spinner();
                }
                back(ui, next);
            },
        ),
        Some(AccountState::Rejected) => card(ctx, "Demande refusée", "", footer, |ui| {
            muted(
                ui,
                "Les administrateurs de ce serveur n'ont pas retenu ta demande de compte.",
            );
            back(ui, next);
        }),
        _ => card(ctx, "Compte désactivé", "", footer, |ui| {
            muted(
                ui,
                "Ce compte a été désactivé par un administrateur du serveur.",
            );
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
