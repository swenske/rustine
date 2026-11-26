//! What players tell the administrators (`rustine_net::feedback`): a
//! problem their game met, a comment they wrote, or something wrong they
//! saw on a route, with its picture and its place. Each is kept, and the
//! administrators are told of it by mail; only they read them, on the
//! website's admin page, and say where each stands, with a word to its
//! sender, who is mailed and reads their own again on their account's
//! page.

use std::io::{Read, Write};

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use rustine_net::api::ErrorCode;
use rustine_net::feedback::{
    MAX_ANSWER_CHARS, MAX_LOG_BYTES, MAX_PICTURE_BYTES, MAX_PROBLEM_BYTES, MAX_TEXT_CHARS,
    NewReport, OwnReport, Place, Report, ReportAnswer, ReportKind, ReportStatus, Sent, cut,
    picture_type,
};

use super::{clean, written};
use crate::db::{self, PictureKept};
use crate::error::{ApiError, ApiResult};
use crate::extract::{Admin, Auth, FeedbackReader};
use crate::state::AppState;

/// The largest body a report comes in: its log, its stack, its words.
pub const MAX_BODY_BYTES: usize = 512 << 10;
/// The largest body a report's picture comes in.
pub const MAX_PICTURE_BODY_BYTES: usize = MAX_PICTURE_BYTES + 1024;
/// As many reports as an account sends in an hour; and of a problem on a
/// route, which a player looking a route over finds one after another,
/// counted apart.
const HOURLY: u32 = 10;
const ROUTE_HOURLY: u32 = 30;
/// As many as the admin page lists, and a player's own.
const LISTED: i64 = 300;
const OWN_LISTED: i64 = 100;
/// As much of a problem as a mail quotes, and of what a player wrote
/// when they are told of the answer.
const QUOTED_CHARS: usize = 400;
const RECALLED_CHARS: usize = 120;
/// What a report sent from the website's pages (a service to link,
/// proposed from the account's page) says in place of a game's version.
const FROM_WEBSITE: &str = "web";

fn invalid(what: &str) -> ApiError {
    ApiError::bad_request(ErrorCode::InvalidReport, what)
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

/// A place as it is kept: its numbers finite, its coordinates on Earth,
/// its words short.
fn kept_place(place: Place) -> Place {
    let finite = |n: f32| if n.is_finite() { n } else { 0.0 };
    let on_earth =
        |at: Option<[f64; 2]>| at.filter(|[lat, lon]| lat.abs() <= 90.0 && lon.abs() <= 180.0);
    let word = |text: &str| clean(Some(text), 20).unwrap_or_default();
    Place {
        road_m: if place.road_m.is_finite() {
            place.road_m.max(0.0)
        } else {
            0.0
        },
        length_m: if place.length_m.is_finite() {
            place.length_m.max(0.0)
        } else {
            0.0
        },
        rider: on_earth(place.rider),
        camera: on_earth(place.camera),
        looked_at: on_earth(place.looked_at),
        eye: place.eye.map(finite),
        target: place.target.map(finite),
        focal_mm: finite(place.focal_mm),
        hour: finite(place.hour).rem_euclid(24.0),
        weather: word(&place.weather),
        season: word(&place.season),
    }
}

/// A player tells the administrators: the report's number, which its
/// picture goes to.
pub async fn send(
    State(state): State<AppState>,
    auth: Auth,
    Json(mut report): Json<NewReport>,
) -> ApiResult<(StatusCode, Json<Sent>)> {
    match report.kind {
        ReportKind::Route => {
            state.limit("route_reports", &auth.user.username, ROUTE_HOURLY, 3600)?
        }
        _ => state.limit("feedback", &auth.user.username, HOURLY, 3600)?,
    }
    // What a page of the website sends is no game's: it says so where a
    // game says its version, and nothing of a system.
    if auth.by_cookie {
        report.version = FROM_WEBSITE.to_string();
        report.system.clear();
    }
    // What people typed, or their game said, goes in as text, bounded.
    report.text = written(&report.text, MAX_TEXT_CHARS).unwrap_or_default();
    report.version = clean(Some(&report.version), 32).unwrap_or_default();
    report.system = clean(Some(&report.system), 200).unwrap_or_default();
    report.route = clean(report.route.as_deref(), 120);
    report.problem = report
        .problem
        .as_deref()
        .and_then(|p| written(cut(p, MAX_PROBLEM_BYTES, false), usize::MAX));
    // Only a report of a route says where it was seen, and only a
    // problem of the game what went wrong in it.
    report.place = match report.kind {
        ReportKind::Route => report.place.take().map(kept_place),
        _ => None,
    };
    if report.kind == ReportKind::Route {
        report.problem = None;
    }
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
        ReportKind::Route if report.text.is_empty() => {
            return Err(invalid("a report of a route needs saying what is wrong"));
        }
        ReportKind::Unknown => return Err(invalid("a kind of report this server does not know")),
        _ => {}
    }
    let log = log.as_deref().map(compress).transpose()?;
    let texts = state.texts();
    let (id, mails) = {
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
        // Every administrator but the one who sent it.
        let mails = db::admin_mailboxes(&conn)?
            .iter()
            .filter(|(_, to, _)| auth.user.email.as_deref() != Some(to.as_str()))
            .map(|(_, to, lang)| {
                let texts = texts.speaking(*lang);
                let who = &auth.user.username;
                match report.kind {
                    ReportKind::Comment => texts.comment(to, who, &report.version, &report.text),
                    ReportKind::Route => texts.route_reported(
                        to,
                        who,
                        report.route.as_deref().unwrap_or_default(),
                        report.place.as_ref().map_or(0.0, |place| place.road_m),
                        &report.text,
                    ),
                    _ => texts.problem_reported(to, who, &report.version, &quoted, &report.text),
                }
            })
            .collect::<Vec<_>>();
        (id, mails)
    };
    for mail in mails {
        state.mailer().send(mail, db::now());
    }
    Ok((StatusCode::CREATED, Json(Sent { id })))
}

/// The picture of a report, from its sender, once: a JPEG, a WebP or a
/// PNG, as it came.
pub async fn put_picture(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    body: Bytes,
) -> ApiResult<StatusCode> {
    if body.len() > MAX_PICTURE_BYTES {
        return Err(invalid("too large a picture"));
    }
    let media_type = picture_type(&body).ok_or_else(|| invalid("not a picture"))?;
    let kept =
        db::keep_report_picture(&state.db(), id, auth.user.id, media_type, &body, db::now())?;
    match kept {
        PictureKept::Kept => {
            tracing::info!(id, user = %auth.user.username, bytes = body.len(), "report's picture kept");
            Ok(StatusCode::NO_CONTENT)
        }
        PictureKept::NoReport => Err(ApiError::not_found()),
        PictureKept::Already => Err(ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::WrongState,
            "this report has its picture",
        )),
    }
}

/// A picture as it is served: only to whom it is for, never kept by
/// what lies between.
fn picture_response((media_type, data): (String, Vec<u8>)) -> Response {
    (
        [
            (header::CONTENT_TYPE, media_type),
            (header::CACHE_CONTROL, "private, no-store".to_string()),
        ],
        data,
    )
        .into_response()
}

/// The reports a player sent, the latest first: where each stands and
/// what the administrators answered.
pub async fn mine(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Vec<OwnReport>>> {
    Ok(Json(db::reports_of(&state.db(), auth.user.id, OWN_LISTED)?))
}

/// The picture of one of a player's own reports.
pub async fn my_picture(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let picture =
        db::report_picture(&state.db(), id, Some(auth.user.id))?.ok_or_else(ApiError::not_found)?;
    Ok(picture_response(picture))
}

/// The reports, the latest first, for an administrator.
pub async fn list(
    State(state): State<AppState>,
    _admin: FeedbackReader,
) -> ApiResult<Json<Vec<Report>>> {
    Ok(Json(db::reports(&state.db(), LISTED)?))
}

/// One report, with its log, for an administrator.
pub async fn one(
    State(state): State<AppState>,
    _admin: FeedbackReader,
    Path(id): Path<i64>,
) -> ApiResult<Json<Report>> {
    let (mut report, log) = db::report(&state.db(), id)?.ok_or_else(ApiError::not_found)?;
    report.log = log.as_deref().map(expand).transpose()?;
    Ok(Json(report))
}

/// A report's picture, for an administrator.
pub async fn picture(
    State(state): State<AppState>,
    _admin: FeedbackReader,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let picture = db::report_picture(&state.db(), id, None)?.ok_or_else(ApiError::not_found)?;
    Ok(picture_response(picture))
}

/// An administrator says where a report stands, with a word to its
/// sender or not; its sender is told by mail.
pub async fn answer(
    State(state): State<AppState>,
    FeedbackReader(admin): FeedbackReader,
    Path(id): Path<i64>,
    Json(answer): Json<ReportAnswer>,
) -> ApiResult<Json<Report>> {
    if answer.status == ReportStatus::Unknown {
        return Err(invalid("a status this server does not know"));
    }
    let words = written(&answer.answer, MAX_ANSWER_CHARS);
    let texts = state.texts();
    let (report, mail) = {
        let conn = state.db();
        let user_id = db::answer_report(&conn, id, answer.status, words.as_deref(), db::now())?
            .ok_or_else(ApiError::not_found)?;
        let (report, _) = db::report(&conn, id)?.ok_or_else(ApiError::not_found)?;
        let recalled: String = match report.text.trim() {
            "" => report.problem.as_deref().unwrap_or_default(),
            text => text,
        }
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(RECALLED_CHARS)
        .collect();
        // Its sender is told, unless they answered it themselves.
        let mail = db::user_by_id(&conn, user_id)?.and_then(|user| {
            if user.id == admin.id {
                return None;
            }
            let to = user.email.clone()?;
            Some(texts.speaking(user.lang).report_answered(
                &to,
                &user.display_name,
                &recalled,
                report.status,
                words.as_deref(),
            ))
        });
        (report, mail)
    };
    tracing::info!(id, by = %admin.username, status = answer.status.as_str(), "report answered");
    if let Some(mail) = mail {
        state.mailer().notify(mail, db::now());
    }
    Ok(Json(report))
}

/// An administrator dealt with a report.
pub async fn done(
    State(state): State<AppState>,
    _admin: FeedbackReader,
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
    fn a_log_goes_in_and_comes_back() {
        let log = "INFO une ligne\nWARN une autre\n".repeat(100);
        assert_eq!(expand(&compress(&log).unwrap()).unwrap(), log);
    }

    #[test]
    fn a_place_is_kept_as_it_can_be() {
        let place = kept_place(Place {
            road_m: f64::NAN,
            rider: Some([45.5, 5.25]),
            camera: Some([95.0, 5.0]),
            eye: [1.0, f32::INFINITY, 3.0],
            hour: 25.5,
            weather: "rain\u{0007}".to_string(),
            season: "x".repeat(50),
            ..Place::default()
        });
        assert_eq!(place.road_m, 0.0);
        assert_eq!(place.rider, Some([45.5, 5.25]));
        assert_eq!(place.camera, None, "not on Earth");
        assert_eq!(place.eye, [1.0, 0.0, 3.0]);
        assert_eq!(place.hour, 1.5);
        assert_eq!(place.weather, "rain");
        assert_eq!(place.season.len(), 20);
    }
}
