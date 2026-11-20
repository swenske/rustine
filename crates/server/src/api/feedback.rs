//! What players tell the administrators (`rustine_net::feedback`): a
//! problem their game met, or a comment they wrote. Each is kept, and the
//! administrators are told of it by mail; only they read them, on the
//! website's admin page.

use std::io::{Read, Write};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use rustine_net::api::ErrorCode;
use rustine_net::feedback::{
    MAX_LOG_BYTES, MAX_PROBLEM_BYTES, MAX_TEXT_CHARS, NewReport, Report, ReportKind, cut,
};

use super::clean;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::{Admin, Auth};
use crate::state::AppState;

/// The largest body a report comes in: its log, its stack, its words.
pub const MAX_BODY_BYTES: usize = 512 << 10;
/// As many reports as an account sends in an hour.
const HOURLY: u32 = 10;
/// As many as the admin page lists.
const LISTED: i64 = 300;
/// As much of a problem as a mail quotes.
const QUOTED_CHARS: usize = 400;

fn invalid(what: &str) -> ApiError {
    ApiError::bad_request(ErrorCode::InvalidReport, what)
}

/// Text from outside of several lines: no control characters but the
/// line breaks and tabs, no more than `max` characters; nothing when
/// nothing is left.
fn written(input: &str, max: usize) -> Option<String> {
    let text: String = input
        .chars()
        .filter(|c| matches!(c, '\n' | '\t') || !c.is_control())
        .collect();
    let text: String = text.trim().chars().take(max).collect();
    (!text.is_empty()).then_some(text)
}

fn compress(text: &str) -> anyhow::Result<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(text.as_bytes())?;
    Ok(encoder.finish()?)
}

fn expand(data: &[u8]) -> anyhow::Result<String> {
    let mut text = Vec::new();
    // No log is larger: a blob that claims to be is cut.
    ZlibDecoder::new(data)
        .take(MAX_LOG_BYTES as u64)
        .read_to_end(&mut text)?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// A player tells the administrators.
pub async fn send(
    State(state): State<AppState>,
    auth: Auth,
    Json(mut report): Json<NewReport>,
) -> ApiResult<StatusCode> {
    state.limit("feedback", &auth.user.username, HOURLY, 3600)?;
    // What people typed, or their game said, goes in as text, bounded.
    report.text = written(&report.text, MAX_TEXT_CHARS).unwrap_or_default();
    report.version = clean(Some(&report.version), 32).unwrap_or_default();
    report.system = clean(Some(&report.system), 200).unwrap_or_default();
    report.route = clean(report.route.as_deref(), 120);
    report.problem = report
        .problem
        .as_deref()
        .and_then(|p| written(cut(p, MAX_PROBLEM_BYTES, false), usize::MAX));
    let log = report
        .log
        .take()
        .and_then(|log| written(cut(&log, MAX_LOG_BYTES, true), usize::MAX));
    match report.kind {
        ReportKind::Problem if report.problem.is_none() && report.text.is_empty() => {
            return Err(invalid("a problem needs saying what it is"));
        }
        ReportKind::Comment if report.text.is_empty() => {
            return Err(invalid("a comment needs words"));
        }
        ReportKind::Unknown => return Err(invalid("a kind of report this server does not know")),
        _ => {}
    }
    let log = log.as_deref().map(compress).transpose()?;
    let texts = state.texts();
    let mails = {
        let conn = state.db();
        let id = db::keep_report(&conn, auth.user.id, &report, log.as_deref(), db::now())?;
        tracing::info!(
            id,
            user = %auth.user.username,
            kind = report.kind.as_str(),
            version = %report.version,
            "report kept"
        );
        let quoted: String = report
            .problem
            .as_deref()
            .and_then(|p| p.lines().next())
            .unwrap_or_default()
            .chars()
            .take(QUOTED_CHARS)
            .collect();
        db::admin_mailboxes(&conn)?
            .iter()
            .map(|(_, to, lang)| {
                let texts = texts.speaking(*lang);
                let who = &auth.user.username;
                match report.kind {
                    ReportKind::Comment => texts.comment(to, who, &report.version, &report.text),
                    _ => texts.problem_reported(to, who, &report.version, &quoted, &report.text),
                }
            })
            .collect::<Vec<_>>()
    };
    for mail in mails {
        state.mailer().send(mail, db::now());
    }
    Ok(StatusCode::CREATED)
}

/// The reports, the latest first, for an administrator.
pub async fn list(State(state): State<AppState>, _admin: Admin) -> ApiResult<Json<Vec<Report>>> {
    Ok(Json(db::reports(&state.db(), LISTED)?))
}

/// One report, with its log, for an administrator.
pub async fn one(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i64>,
) -> ApiResult<Json<Report>> {
    let (mut report, log) = db::report(&state.db(), id)?.ok_or_else(ApiError::not_found)?;
    report.log = log.as_deref().map(expand).transpose()?;
    Ok(Json(report))
}

/// An administrator dealt with a report.
pub async fn done(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    if db::set_report_done(&state.db(), id, true)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found())
    }
}

/// An administrator forgets a report.
pub async fn remove(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    if db::delete_report(&state.db(), id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_text_keeps_its_lines() {
        assert_eq!(
            written(" Ligne 1\r\nLigne\t2\u{0007} \n", 100).as_deref(),
            Some("Ligne 1\nLigne\t2")
        );
        assert_eq!(written(" \n ", 100), None);
        assert_eq!(written("abcdef", 3).as_deref(), Some("abc"));
    }

    #[test]
    fn a_log_goes_in_and_comes_back() {
        let log = "INFO une ligne\nWARN une autre\n".repeat(100);
        assert_eq!(expand(&compress(&log).unwrap()).unwrap(), log);
    }
}
