//! What players let their game tell the administrators about how it is
//! played (`rustine_net::telemetry`): kind by kind, only once they said
//! yes; a report keeps only what the account consents to, per computer,
//! and what they say no to again is erased. Only the administrators read
//! it, on the admin page.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use rustine_net::api::ErrorCode;
use rustine_net::telemetry::{
    Consent, Device, Kept, MAX_DEVICES, MAX_SETTINGS, Report, System, UNKEPT, valid_computer,
};

use super::clean;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::{Admin, Auth};
use crate::state::AppState;

/// As many reports as an account sends in an hour.
const HOURLY: u32 = 120;
/// As many computers as the admin page lists.
const LISTED: i64 = 500;
/// The longest a report may say was played since the one before, seconds.
const LONGEST_S: u32 = 24 * 3600;

/// What a player lets their game tell.
pub async fn consent(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Consent>> {
    Ok(Json(db::consent(&state.db(), auth.user.id)?))
}

/// What a player now lets their game tell; what was kept of a kind they
/// no longer do is erased.
pub async fn set_consent(
    State(state): State<AppState>,
    auth: Auth,
    Json(consent): Json<Consent>,
) -> ApiResult<Json<Consent>> {
    let conn = state.db();
    db::set_consent(&conn, auth.user.id, consent)?;
    tracing::info!(user = %auth.user.username, consent = consent.bits(), "telemetry consent");
    Ok(Json(db::consent(&conn, auth.user.id)?))
}

/// Words a game says, bounded.
fn word(text: &str) -> String {
    clean(Some(text), 120).unwrap_or_default()
}

fn word_of(text: Option<&str>) -> Option<String> {
    clean(text, 120)
}

/// What a game says of its computer, bounded.
fn system(system: System) -> System {
    System {
        os: word(&system.os),
        os_version: word(&system.os_version),
        cpu: word(&system.cpu),
        threads: system.threads.min(4096),
        ram_mb: system.ram_mb.min(1 << 24),
        gpu: word(&system.gpu),
        gpu_vendor: word(&system.gpu_vendor),
        graphics_api: word(&system.graphics_api),
        screen: word(&system.screen),
        fps: system
            .fps
            .filter(|fps| fps.is_finite() && (0.0..=1000.0).contains(fps)),
        bluetooth: word_of(system.bluetooth.as_deref()),
    }
}

/// What a game says of a device, bounded.
fn device(device: Device) -> Device {
    Device {
        kind: word(&device.kind),
        name: word(&device.name),
        manufacturer: word_of(device.manufacturer.as_deref()),
        model: word_of(device.model.as_deref()),
        firmware: word_of(device.firmware.as_deref()),
        hardware: word_of(device.hardware.as_deref()),
        software: word_of(device.software.as_deref()),
        protocol: word_of(device.protocol.as_deref()),
    }
}

/// A game tells what it was let: only what the account consents to now is
/// kept.
pub async fn report(
    State(state): State<AppState>,
    auth: Auth,
    Json(report): Json<Report>,
) -> ApiResult<StatusCode> {
    state.limit("telemetry", &auth.user.username, HOURLY, 3600)?;
    if !valid_computer(&report.computer) {
        return Err(ApiError::bad_request(
            ErrorCode::InvalidReport,
            "a computer is named by 16 hexadecimal digits",
        ));
    }
    let conn = state.db();
    let consent = db::consent(&conn, auth.user.id)?;
    if !consent.any() {
        return Ok(StatusCode::NO_CONTENT);
    }
    let system = report
        .system
        .filter(|_| consent.system)
        .map(system)
        .map(|s| json(&s));
    let devices = report
        .devices
        .filter(|devices| consent.devices && !devices.is_empty())
        .map(|devices| {
            devices
                .into_iter()
                .take(MAX_DEVICES)
                .map(device)
                .collect::<Vec<_>>()
        })
        .map(|d| json(&d));
    let usage = report.usage.filter(|_| consent.usage);
    let settings = usage.as_ref().map(|usage| {
        let settings: BTreeMap<String, String> = usage
            .settings
            .iter()
            .take(MAX_SETTINGS)
            .map(|(k, v)| (word(k), word(v)))
            // The weight is the player's vault's (`rustine_net::vault`),
            // not something a server keeps: older games told it.
            .filter(|(k, _)| !k.is_empty() && !UNKEPT.contains(&k.as_str()))
            .collect();
        json(&settings)
    });
    let usage = usage.unwrap_or_default();
    let version = word(&report.version);
    let told = db::Telemetry {
        computer: &report.computer.to_lowercase(),
        version: &version,
        system: system.transpose()?,
        devices: devices.transpose()?,
        settings: settings.transpose()?,
        menus_s: usage.menus_s.min(LONGEST_S),
        riding_s: usage.riding_s.min(LONGEST_S),
        rides: usage.rides.min(1000),
    };
    db::keep_telemetry(&conn, auth.user.id, &told, db::now())?;
    Ok(StatusCode::NO_CONTENT)
}

/// What is kept of the players' computers, for an administrator.
pub async fn list(State(state): State<AppState>, _admin: Admin) -> ApiResult<Json<Vec<Kept>>> {
    Ok(Json(db::kept_telemetry(&state.db(), LISTED)?))
}

/// What goes into the database as JSON.
fn json<T: serde::Serialize>(value: &T) -> anyhow::Result<String> {
    Ok(serde_json::to_string(value)?)
}
