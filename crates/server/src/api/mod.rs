//! HTTP API handlers (see `rustine_net::api` for the contract), mounted
//! under `rustine_net::api::PREFIX`.

mod account;
mod achievements;
#[cfg(test)]
mod achievements_flows;
mod activities;
mod admin;
#[cfg(test)]
mod admin_mails_flows;
#[cfg(test)]
mod bans_flows;
#[cfg(test)]
mod boards_flows;
mod connections;
mod feedback;
#[cfg(test)]
mod feedback_flows;
mod fitness;
#[cfg(test)]
mod fitness_flows;
#[cfg(test)]
mod flows;
#[cfg(test)]
mod home_flows;
mod keys;
#[cfg(test)]
mod keys_flows;
mod meetups;
#[cfg(test)]
mod meetups_flows;
mod mfa;
#[cfg(test)]
mod mfa_flows;
mod passkeys;
#[cfg(test)]
mod profile_flows;
#[cfg(test)]
mod proof_flows;
mod proposals;
#[cfg(test)]
mod proposals_flows;
mod push;
#[cfg(test)]
mod push_flows;
mod register;
#[cfg(test)]
mod remote_flows;
mod routes;
#[cfg(test)]
mod routes_flows;
#[cfg(test)]
mod sealed_flows;
#[cfg(test)]
mod security_flows;
mod server;
mod session;
mod social;
#[cfg(test)]
mod social_flows;
#[cfg(test)]
mod strava_flows;
mod telemetry;
#[cfg(test)]
mod telemetry_flows;
mod training;
#[cfg(test)]
mod training_flows;
mod vault;
#[cfg(test)]
mod vault_flows;

pub(crate) use activities::read as read_activity;
pub(crate) use activities::{
    count_old_turns, measure_old_rides, peak_old_rides, place_old_rides, trace_old_laps,
};
pub(crate) use activities::{expand_samples, expand_trace};
pub use register::UNVERIFIED_SECONDS;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use rustine_net::api::ErrorCode;
use rustine_net::rules;

use crate::auth;
use crate::db::User;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/server", get(server::info))
        .route("/identity", get(server::identity))
        .route("/stats", get(server::stats))
        .route("/home/shots", get(crate::home::shown))
        .route("/setup", post(session::setup))
        .route("/login", post(session::login))
        .route("/logout", post(session::logout))
        .route("/sign-in", post(session::sign_in))
        .route("/sign-in/code", post(session::sign_in_code))
        .route("/sign-in/kdf", post(session::kdf))
        .route("/web/login", post(session::web_login))
        .route("/web/login/code", post(session::web_login_code))
        .route("/web/logout", post(session::web_logout))
        .route("/register", post(register::register))
        .route("/email/verify", post(register::verify))
        .route("/email/resend", post(register::resend))
        .route("/password/forgot", post(register::forgot))
        .route("/password/reset", post(register::reset))
        .route("/me", get(account::me))
        .route("/me/password", post(account::change_password))
        .route("/me/security", get(account::security_events))
        .route("/me/mfa", get(mfa::status))
        .route("/me/mfa/totp", post(mfa::start_totp))
        .route("/me/mfa/totp/qr.svg", get(mfa::totp_qr))
        .route("/me/mfa/totp/confirm", post(mfa::confirm_totp))
        .route("/me/mfa/totp/remove", post(mfa::remove_totp))
        .route("/me/mfa/off", post(mfa::off))
        .route("/me/mfa/passkeys/start", post(passkeys::start))
        .route("/me/mfa/passkeys/finish", post(passkeys::finish))
        .route("/me/mfa/passkeys/{id}/remove", post(passkeys::remove))
        .route("/web/login/passkey/start", post(passkeys::sign_in_start))
        .route("/web/login/passkey", post(passkeys::sign_in_finish))
        .route("/sign-in/browser", post(passkeys::to_browser))
        .route("/sign-in/wait", post(passkeys::wait))
        .route("/sign-in/approval", post(passkeys::approval_start))
        .route("/sign-in/approval/finish", post(passkeys::approval_finish))
        .route("/me/mfa/recovery", post(mfa::renew_recovery))
        .route("/me/mfa/later", post(mfa::later))
        .route("/me/mfa/reset/cancel", post(mfa::keep))
        .route("/mfa/reset/cancel", post(mfa::keep_by_mail))
        .route("/me/devices", get(mfa::devices))
        .route("/me/devices/{id}", delete(mfa::forget_device))
        .route("/me/email", post(account::change_email))
        .route("/me/delete", post(account::delete))
        .route("/me/profile", put(account::update_profile))
        .route(
            "/me/vault",
            get(vault::get).post(vault::create).delete(vault::delete),
        )
        .route("/me/vault/recover", post(vault::recover))
        .route("/me/vault/recovery", put(vault::renew_recovery))
        .route("/me/vault/items", get(vault::items))
        .route("/me/vault/items/{kind}", put(vault::put_item))
        .route("/me/fitness", get(fitness::get).put(fitness::set))
        .route("/me/training", get(training::get))
        .route(
            "/me/training/plan",
            put(training::enrol).delete(training::leave),
        )
        .route(
            "/me/achievements",
            get(achievements::mine).put(achievements::choose),
        )
        .route("/riders/{name}/achievements", get(achievements::rider))
        .route("/achievements", get(achievements::catalogue))
        .route("/me/fitness/decline", post(fitness::decline))
        .route(
            "/me/avatar",
            put(account::put_avatar)
                .layer(DefaultBodyLimit::max(
                    rustine_net::api::MAX_AVATAR_BYTES + 1024,
                ))
                .delete(account::delete_avatar),
        )
        .route("/riders/{username}", get(social::card))
        .route("/riders/{username}/avatar", get(social::avatar))
        .route(
            "/me/telemetry",
            get(telemetry::consent).put(telemetry::set_consent),
        )
        .route("/telemetry", post(telemetry::report))
        .route("/admin/telemetry", get(telemetry::list))
        .route(rustine_net::ride::PATH, get(crate::presence::connect))
        .route(rustine_net::ride::ROOMS_PATH, get(crate::presence::rooms))
        .route(rustine_net::remote::PATH, get(crate::remote::connect))
        .route("/meetups", get(meetups::list).post(meetups::create))
        .route("/meetups/roads", get(meetups::roads))
        .route("/meetups/{id}", delete(meetups::call_off))
        .route("/meetups/{id}/answer", put(meetups::answer))
        .route("/me/push", get(push::settings).put(push::set_settings))
        .route("/me/push/subscription", put(push::subscribe))
        .route("/me/push/unsubscribe", post(push::unsubscribe))
        // A ride is larger than anything else a game sends: this route
        // alone takes more than the server's small bodies.
        .route(
            "/activities",
            post(activities::create)
                .layer(DefaultBodyLimit::max(activities::MAX_BODY_BYTES))
                .get(activities::list),
        )
        .route(
            "/activities/{id}",
            get(activities::one).delete(activities::delete),
        )
        .route("/activities/{id}/fit", get(activities::file))
        .route(
            "/activities/{id}/sealed",
            put(activities::reseal).layer(DefaultBodyLimit::max(activities::MAX_BODY_BYTES)),
        )
        .route("/activities/untraced", get(activities::untraced))
        .route("/activities/unplaced", get(activities::unplaced))
        .route(
            "/activities/{id}/placed",
            put(activities::placed).layer(DefaultBodyLimit::max(activities::MAX_BODY_BYTES)),
        )
        .route(
            "/activities/{id}/lap",
            put(activities::put_lap).layer(DefaultBodyLimit::max(activities::MAX_BODY_BYTES)),
        )
        .route(
            "/activities/{id}/bravo",
            put(social::give_bravo).delete(social::take_bravo),
        )
        .route("/activities/{id}/bravos", get(social::bravos))
        .route("/social", get(social::circle))
        .route("/social/riders", get(social::search))
        .route("/social/feed", get(social::feed))
        .route("/social/riding", get(social::riding))
        .route("/social/notices", get(social::notices))
        .route("/social/notices/seen", post(social::notices_seen))
        .route("/me/mails", get(social::mails).put(social::set_mails))
        .route(
            "/social/following/{username}",
            put(social::follow).delete(social::unfollow),
        )
        .route(
            "/social/followers/{username}",
            put(social::accept).delete(social::refuse),
        )
        .route(
            "/activities/{id}/exports/strava",
            post(connections::export)
                .layer(DefaultBodyLimit::max(activities::MAX_BODY_BYTES))
                .get(connections::export_state),
        )
        .route("/connections", get(connections::get).put(connections::put))
        .route("/connections/strava", delete(connections::unlink))
        .route("/connections/strava/link", post(connections::link))
        .route("/connections/strava/pending", post(connections::pending))
        .route("/connections/strava/callback", post(connections::callback))
        // Routes are shared as files of several megabytes: only adding
        // one takes more than the server's small bodies.
        .route("/routes", get(routes::list))
        .route("/routes/board", get(routes::board))
        .route("/routes/ghost", get(routes::ghost))
        .route("/routes/rating", put(routes::rate))
        // A proposal is a GPX file, of a few megabytes.
        .route(
            "/routes/proposals",
            post(proposals::propose).layer(DefaultBodyLimit::max(proposals::MAX_BODY_BYTES)),
        )
        .route("/routes/proposals/mine", get(proposals::mine))
        .route("/admin/riding", get(social::riding_count))
        .route("/admin/proposals", get(proposals::list))
        .route("/admin/proposals/{id}/gpx", get(proposals::gpx))
        .route("/admin/proposals/{id}/decline", post(proposals::decline))
        .route("/routes/{id}", get(routes::file))
        .route(
            "/admin/routes",
            post(routes::add).layer(DefaultBodyLimit::max(routes::MAX_BODY_BYTES)),
        )
        .route("/admin/routes/{id}", delete(routes::remove))
        .route("/routes/{id}/poster", get(routes::poster))
        .route(
            "/admin/routes/{id}/poster",
            put(routes::put_poster)
                .delete(routes::remove_poster)
                .layer(DefaultBodyLimit::max(rustine_net::routes::MAX_POSTER_BYTES)),
        )
        // A report may come with the end of the game's log.
        .route(
            "/feedback",
            post(feedback::send).layer(DefaultBodyLimit::max(feedback::MAX_BODY_BYTES)),
        )
        // A report of a route sends its picture apart.
        .route(
            "/feedback/{id}/picture",
            put(feedback::put_picture)
                .layer(DefaultBodyLimit::max(feedback::MAX_PICTURE_BODY_BYTES)),
        )
        .route("/me/feedback", get(feedback::mine))
        .route("/me/feedback/{id}/picture", get(feedback::my_picture))
        .route("/admin/feedback", get(feedback::list))
        .route(
            "/admin/feedback/{id}",
            get(feedback::one).delete(feedback::remove),
        )
        .route("/admin/feedback/{id}/picture", get(feedback::picture))
        .route("/admin/feedback/{id}/answer", post(feedback::answer))
        .route("/admin/feedback/{id}/done", post(feedback::done))
        // The home page's pictures: one is larger than the server's small
        // bodies, the same twice as large more so.
        .route(
            "/admin/home/shots",
            get(crate::home::list)
                .post(crate::home::add)
                .layer(DefaultBodyLimit::max(
                    rustine_net::home::MAX_SHOT_BYTES + 1024,
                )),
        )
        .route("/admin/home/shots/{id}", delete(crate::home::remove))
        .route(
            "/admin/home/shots/{id}/large",
            put(crate::home::put_large).layer(DefaultBodyLimit::max(
                rustine_net::home::MAX_LARGE_BYTES + 1024,
            )),
        )
        .route("/admin/home/shots/{id}/alt", put(crate::home::put_alt))
        .route("/admin/keys", get(keys::list).post(keys::create))
        .route("/admin/keys/{id}", delete(keys::revoke))
        .route("/admin/users", get(admin::list))
        .route("/admin/users/{id}", delete(admin::delete))
        .route("/admin/users/{id}/approve", post(admin::approve))
        .route("/admin/users/{id}/avatar", delete(admin::delete_avatar))
        .route("/admin/users/{id}/reject", post(admin::reject))
        .route("/admin/users/{id}/disable", post(admin::disable))
        .route("/admin/users/{id}/enable", post(admin::enable))
        .route("/admin/users/{id}/strava", delete(admin::unlink_strava))
        .route("/admin/users/{id}/ban", post(admin::ban))
        .route("/admin/bans", get(admin::bans))
        .route("/admin/bans/{id}", delete(admin::lift_ban))
        .route("/admin/strava", get(admin::strava_capacity))
        .route("/admin/waiting", get(admin::waiting))
        .route("/admin/mails", get(admin::mails).put(admin::set_mails))
        .fallback(not_found)
}

/// An unknown API path answers in JSON, not with the website's page.
async fn not_found() -> ApiError {
    ApiError::not_found()
}

/// A user name as typed, checked.
pub(crate) fn username(input: &str) -> ApiResult<String> {
    let name = input.trim().to_string();
    rules::validate_username(&name)
        .map_err(|e| ApiError::bad_request(ErrorCode::InvalidUsername, e.to_string()))?;
    Ok(name)
}

fn password(input: &str) -> ApiResult<()> {
    rules::validate_password(input)
        .map_err(|e| ApiError::bad_request(ErrorCode::InvalidPassword, e.to_string()))
}

/// An e-mail address as typed, checked.
fn email(input: &str) -> ApiResult<String> {
    let address = input.trim().to_string();
    rules::validate_email(&address)
        .map_err(|e| ApiError::bad_request(ErrorCode::InvalidEmail, e.to_string()))?;
    Ok(address)
}

/// Text from outside, made fit to store and show: no control characters,
/// no more than `max` characters; nothing when nothing is left.
pub(crate) fn clean(input: Option<&str>, max: usize) -> Option<String> {
    let text: String = input?.chars().filter(|c| !c.is_control()).collect();
    let text: String = text.trim().chars().take(max).collect();
    (!text.is_empty()).then_some(text)
}

/// Text from outside of several lines: no control characters but the
/// line breaks and tabs, no more than `max` characters; nothing when
/// nothing is left.
pub(crate) fn written(input: &str, max: usize) -> Option<String> {
    let text: String = input
        .chars()
        .filter(|c| matches!(c, '\n' | '\t') || !c.is_control())
        .collect();
    let text: String = text.trim().chars().take(max).collect();
    (!text.is_empty()).then_some(text)
}

/// The name shown to other players: what was asked for, cleaned and cut to
/// 64 characters, or else the user name.
fn display_name(requested: Option<&str>, username: &str) -> String {
    clean(requested, 64).unwrap_or_else(|| username.to_string())
}

fn wrong_credentials() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        ErrorCode::WrongCredentials,
        "wrong user name or password",
    )
}

/// Checks the logged-in user's own password (or its proof) again, before
/// something that cannot be undone by whoever merely found the session
/// open: a few tries an hour, not a way to guess it.
async fn confirm_password(state: &AppState, user: &User, secret: auth::Secret) -> ApiResult<()> {
    state.limit("confirm", &user.username, 10, 3600)?;
    let creds = crate::db::credentials(&state.db(), user.id)?;
    let checked = state
        .hashing(move || auth::check(&secret, &creds.phc, creds.verifier.as_deref()))
        .await?;
    match checked {
        auth::Checked::Right => Ok(()),
        auth::Checked::OlderGame => Err(ApiError::new(
            StatusCode::FORBIDDEN,
            ErrorCode::UpdateRequired,
            "this account no longer takes its password this way: update your game",
        )),
        auth::Checked::Wrong => {
            state.fail_slowly().await;
            Err(wrong_credentials())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_from_outside() {
        assert_eq!(display_name(None, "seb"), "seb");
        assert_eq!(display_name(Some("  "), "seb"), "seb");
        assert_eq!(display_name(Some(" Séb "), "seb"), "Séb");
        assert_eq!(display_name(Some("Sé\u{0007}b\n"), "seb"), "Séb");
        assert_eq!(display_name(Some(&"x".repeat(80)), "seb").len(), 64);
        assert_eq!(clean(Some("a\r\nb\u{0000}c"), 10).as_deref(), Some("abc"));
        assert_eq!(clean(Some(" \n "), 10), None);
        assert_eq!(clean(None, 10), None);
        // Several lines keep theirs.
        assert_eq!(
            written(" Ligne 1\r\nLigne\t2\u{0007} \n", 100).as_deref(),
            Some("Ligne 1\nLigne\t2")
        );
        assert_eq!(written(" \n ", 100), None);
        assert_eq!(written("abcdef", 3).as_deref(), Some("abc"));
    }
}
