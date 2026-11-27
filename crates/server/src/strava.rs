//! Strava, as this server talks to it: linking a player's account there
//! (OAuth, with the application an administrator registered for this
//! server), and sending rides on as FIT files.
//!
//! The calls block: they run on the blocking pool, never on a thread that
//! serves requests. What Strava gives to act for a member (two tokens) is
//! kept in the database and goes nowhere else: not to the API, not to the
//! log.
//!
//! Rides on their way are a queue in the database (`activity_exports`),
//! worked by one task: a file is sent, then asked after until Strava has
//! read it. What cannot be done now is tried again, further and further
//! apart; what Strava refuses is not.

use std::fmt;
use std::io::Write;
use std::sync::LazyLock;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rustine_i18n::Lang;
use rustine_net::connections::ExportError;
use serde::Deserialize;

use crate::db::{self, DueExport, StravaTokens};
use crate::state::AppState;

/// Where Strava is.
pub const SITE: &str = "https://www.strava.com";
/// What a link asks of a member: to add rides, nothing else. The server
/// reads nothing of theirs.
pub const SCOPE: &str = "activity:write";
/// How the tables and the linking's states name it.
pub const SERVICE: &str = "strava";

/// A token this close to its end is renewed before it is used.
const RENEW_BEFORE_S: i64 = 600;
/// Tries before a ride that cannot be sent is given up.
const MAX_ATTEMPTS: u32 = 12;
/// Rides worked at each look.
const AT_ONCE: i64 = 10;
/// How often the queue is looked at when nothing wakes its task.
const EVERY: Duration = Duration::from_secs(30);

/// This server's application at Strava.
#[derive(Clone, PartialEq, Eq)]
pub struct App {
    pub client_id: String,
    pub client_secret: String,
    /// Where Strava is: [`SITE`], except in tests.
    pub site: String,
    /// How many athletes it takes (`--strava-athletes`), where it is said.
    pub athletes: Option<u32>,
}

// The secret stays out of whatever prints the settings.
impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("App")
            .field("client_id", &self.client_id)
            .field("site", &self.site)
            .finish_non_exhaustive()
    }
}

/// Why a call to Strava gave nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Strava no longer takes these tokens: the member took the link back.
    Unauthorized,
    /// Too many calls: later.
    Busy,
    /// Strava understood and said no, in these words.
    Refused(String),
    /// No answer, or one that is not Strava's.
    Unreachable(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unauthorized => write!(f, "not authorized"),
            Self::Busy => write!(f, "too many requests"),
            Self::Refused(words) => write!(f, "refused: {words}"),
            Self::Unreachable(why) => write!(f, "no answer: {why}"),
        }
    }
}

/// A link that was just made.
pub struct Granted {
    pub tokens: StravaTokens,
    pub athlete_id: i64,
    pub athlete_name: String,
    /// What the member allowed, when Strava's answer says it.
    pub scope: Option<String>,
}

/// A file Strava was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    pub id: i64,
    /// The ride it became, once read.
    pub activity_id: Option<i64>,
    /// Why it became none.
    pub error: Option<String>,
}

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into()
});

/// A value fit for a query string.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A ride's page at Strava.
pub fn activity_url(id: i64) -> String {
    format!("{SITE}/activities/{id}")
}

/// Where a member is asked whether this server may add rides for them.
/// Strava always asks: a link is never made behind a member's back.
pub fn authorize_url(app: &App, redirect: &str, state: &str) -> String {
    format!(
        "{}/oauth/authorize?client_id={}&redirect_uri={}&response_type=code\
         &approval_prompt=force&scope={}&state={}",
        app.site,
        encode(&app.client_id),
        encode(redirect),
        encode(SCOPE),
        encode(state)
    )
}

/// Whether what a member allowed lets rides be added.
pub fn may_upload(scope: &str) -> bool {
    scope.split([',', ' ']).any(|part| part == SCOPE)
}

/// What an answer of Strava's says went wrong, short enough to keep.
fn words(text: &str) -> String {
    #[derive(Deserialize)]
    struct Problem {
        error: Option<String>,
        message: Option<String>,
    }
    let said = serde_json::from_str::<Problem>(text)
        .ok()
        .and_then(|problem| problem.error.or(problem.message))
        .unwrap_or_else(|| text.to_string());
    let clean: String = said.chars().filter(|c| !c.is_control()).collect();
    clean.trim().chars().take(200).collect()
}

/// An answer's text, or why there is none to go by.
fn answer(sent: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<String, Failure> {
    let mut response = sent.map_err(|e| Failure::Unreachable(e.to_string()))?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|e| Failure::Unreachable(e.to_string()))?;
    match status {
        200..=299 => Ok(text),
        401 => Err(Failure::Unauthorized),
        429 => Err(Failure::Busy),
        500..=599 => Err(Failure::Unreachable(format!("status {status}"))),
        _ => Err(Failure::Refused(words(&text))),
    }
}

fn read<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, Failure> {
    serde_json::from_str(text).map_err(|e| Failure::Unreachable(format!("not Strava's words: {e}")))
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    refresh_token: String,
    expires_at: i64,
    athlete: Option<AthleteAnswer>,
    scope: Option<String>,
}

#[derive(Deserialize)]
struct AthleteAnswer {
    id: i64,
    firstname: Option<String>,
    lastname: Option<String>,
    username: Option<String>,
}

impl TokenAnswer {
    fn tokens(&self) -> StravaTokens {
        StravaTokens {
            access: self.access_token.clone(),
            refresh: self.refresh_token.clone(),
            expires_at: self.expires_at,
        }
    }
}

fn token(app: &App, grant: &[(&str, &str)]) -> Result<TokenAnswer, Failure> {
    let mut form = vec![
        ("client_id", app.client_id.as_str()),
        ("client_secret", app.client_secret.as_str()),
    ];
    form.extend_from_slice(grant);
    let sent = AGENT
        .post(&format!("{}/oauth/token", app.site))
        .send_form(form);
    read(&answer(sent)?)
}

/// Turns the code a member came back with into a link.
pub fn exchange(app: &App, code: &str) -> Result<Granted, Failure> {
    let granted = token(app, &[("code", code), ("grant_type", "authorization_code")])?;
    let athlete = granted
        .athlete
        .as_ref()
        .ok_or_else(|| Failure::Unreachable("no athlete in Strava's answer".to_string()))?;
    let full = [athlete.firstname.as_deref(), athlete.lastname.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    let name = crate::api::clean(Some(&full), 80)
        .or_else(|| crate::api::clean(athlete.username.as_deref(), 80))
        .unwrap_or_else(|| format!("#{}", athlete.id));
    Ok(Granted {
        tokens: granted.tokens(),
        athlete_id: athlete.id,
        athlete_name: name,
        scope: granted.scope.clone(),
    })
}

/// New tokens for old: the refresh token may change each time, and the
/// old one stops working at once.
fn refresh(app: &App, refresh_token: &str) -> Result<StravaTokens, Failure> {
    let grant = [
        ("refresh_token", refresh_token),
        ("grant_type", "refresh_token"),
    ];
    match token(app, &grant) {
        Ok(renewed) => Ok(renewed.tokens()),
        // A refresh token Strava does not know is a link taken back.
        Err(Failure::Refused(_)) => Err(Failure::Unauthorized),
        Err(other) => Err(other),
    }
}

/// Gives a link back to Strava: its tokens stop working there.
pub fn revoke(app: &App, tokens: &StravaTokens) -> Result<(), Failure> {
    let basic = STANDARD.encode(format!("{}:{}", app.client_id, app.client_secret));
    for (token, kind) in [
        (&tokens.refresh, "refresh_token"),
        (&tokens.access, "access_token"),
    ] {
        let sent = AGENT
            .post(&format!("{}/oauth/revoke", app.site))
            .header("Authorization", &format!("Basic {basic}"))
            .send_form([("token", token.as_str()), ("token_type_hint", kind)]);
        answer(sent)?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct UploadAnswer {
    id: i64,
    activity_id: Option<i64>,
    error: Option<String>,
}

fn upload_of(text: &str) -> Result<Upload, Failure> {
    let said: UploadAnswer = read(text)?;
    Ok(Upload {
        id: said.id,
        activity_id: said.activity_id,
        error: said
            .error
            .map(|error| words(&error))
            .filter(|e| !e.is_empty()),
    })
}

/// What a ride says on Strava under its name, in its rider's language:
/// that it was ridden with Rustine, and where Rustine is to be had, this
/// server's site. Nothing where the server was not told its address.
pub fn description(site: &str, lang: Lang) -> Option<String> {
    let site = site.trim_end_matches('/');
    (!site.is_empty()).then(|| crate::i18n::format(lang, "strava.description", &[("site", &site)]))
}

/// Hands Strava a ride's file: a virtual ride, under the name the game
/// gave it and with `description` under it. `external_id` is ours for
/// it: Strava takes the same one once. Not flagged `trainer`, as Zwift's
/// are not: Strava takes such a ride for one without a road, and leaves
/// its map out of the feed.
pub fn upload(
    app: &App,
    access_token: &str,
    file: &[u8],
    name: &str,
    description: Option<&str>,
    external_id: &str,
) -> Result<Upload, Failure> {
    let boundary = format!(
        "rustine-{}",
        crate::auth::new_token().map_err(|e| Failure::Unreachable(e.to_string()))?
    );
    let mut body = Vec::with_capacity(file.len() + 1024);
    let fields = [
        ("data_type", "fit"),
        ("sport_type", "VirtualRide"),
        ("name", name),
        ("external_id", external_id),
    ];
    let about = description.map(|text| ("description", text));
    for (field, value) in fields.into_iter().chain(about) {
        let _ = write!(
            body,
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n{value}\r\n"
        );
    }
    let _ = write!(
        body,
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; \
         filename=\"{external_id}.fit\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    );
    body.extend_from_slice(file);
    let _ = write!(body, "\r\n--{boundary}--\r\n");
    let sent = AGENT
        .post(&format!("{}/api/v3/uploads", app.site))
        .header("Authorization", &format!("Bearer {access_token}"))
        .header(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        )
        .send(&body[..]);
    upload_of(&answer(sent)?)
}

/// Asks what became of a file.
pub fn upload_status(app: &App, access_token: &str, id: i64) -> Result<Upload, Failure> {
    let sent = AGENT
        .get(&format!("{}/api/v3/uploads/{id}", app.site))
        .header("Authorization", &format!("Bearer {access_token}"))
        .call();
    upload_of(&answer(sent)?)
}

/// The ride Strava already has, when that is why it refused a file:
/// "… duplicate of activity 123", with or without a link around it.
fn duplicate_of(error: &str) -> Option<i64> {
    let rest = &error[error.find("duplicate of")?..];
    let from = rest.find(|c: char| c.is_ascii_digit())?;
    let digits: String = rest[from..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// What working a ride came to.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// Strava has the file under this number: to be asked after.
    Uploaded(i64),
    /// The ride is there, under this number.
    Sent(i64),
    /// Not now: again in so many seconds.
    Later(i64),
    Failed(ExportError, Option<String>),
}

fn refused(words: String) -> Step {
    match duplicate_of(&words) {
        // Already there: that is what was wanted.
        Some(id) => Step::Sent(id),
        None => Step::Failed(ExportError::Refused, Some(words)),
    }
}

/// The access token to use for an account, renewed when it is about to
/// end.
fn fresh(
    state: &AppState,
    app: &App,
    user_id: i64,
    tokens: &StravaTokens,
) -> Result<String, Failure> {
    if tokens.expires_at - db::now() > RENEW_BEFORE_S {
        return Ok(tokens.access.clone());
    }
    let renewed = refresh(app, &tokens.refresh)?;
    // The old refresh token is dead already: the new one must be kept.
    db::set_strava_tokens(&state.db(), &state.keys().strava(), user_id, &renewed)
        .map_err(|e| Failure::Unreachable(format!("tokens not kept: {e:#}")))?;
    Ok(renewed.access)
}

fn file_of(state: &AppState, export: &DueExport) -> anyhow::Result<Vec<u8>> {
    let ride = crate::api::read_activity(state, export.user_id, export.activity_id)?
        .ok_or_else(|| anyhow::anyhow!("ride {} is gone", export.activity_id))?;
    let position = db::export_position(&state.db(), export.user_id)?;
    Ok(rustine_net::activity::fit(&ride, position))
}

fn step(state: &AppState, app: &App, export: &DueExport) -> Step {
    let link = match db::strava_link(&state.db(), &state.keys().strava(), export.user_id) {
        Ok(link) => link.filter(|row| !row.link.broken),
        Err(e) => {
            tracing::error!("strava: {e:#}");
            return Step::Later(60);
        }
    };
    let Some(link) = link else {
        return Step::Failed(ExportError::NotLinked, None);
    };
    // In the rider's language, as their mails are.
    let lang = db::lang_of(&state.db(), export.user_id).unwrap_or_default();
    let texts = state.texts().speaking(lang);
    let about = description(texts.site, texts.lang);
    let asked =
        fresh(state, app, export.user_id, &link.tokens).and_then(|access| match export.upload_id {
            Some(id) => upload_status(app, &access, id),
            None => {
                let file = file_of(state, export)
                    .map_err(|e| Failure::Refused(format!("no file: {e:#}")))?;
                let ours = format!("rustine-{}", export.client_id);
                upload(app, &access, &file, &export.title, about.as_deref(), &ours)
            }
        });
    match asked {
        Ok(Upload {
            activity_id: Some(id),
            ..
        }) => Step::Sent(id),
        Ok(Upload {
            error: Some(error), ..
        }) => refused(error),
        Ok(upload) => Step::Uploaded(upload.id),
        Err(Failure::Refused(words)) => refused(words),
        Err(Failure::Unauthorized) => {
            if let Err(e) = db::break_strava_link(&state.db(), export.user_id) {
                tracing::error!("strava: {e:#}");
            }
            Step::Failed(ExportError::Unauthorized, None)
        }
        Err(Failure::Busy) => Step::Later(15 * 60),
        Err(Failure::Unreachable(why)) => {
            tracing::warn!(ride = export.activity_id, "strava: {why}");
            // One minute, two, four… up to an hour.
            Step::Later(60 << export.attempts.min(6))
        }
    }
}

fn settle(state: &AppState, export: &DueExport, step: Step) -> anyhow::Result<()> {
    let conn = state.db();
    let ride = export.activity_id;
    let spent = export.attempts + 1 >= MAX_ATTEMPTS;
    match step {
        Step::Sent(id) => {
            tracing::info!(ride, "ride sent to Strava");
            db::export_sent(&conn, ride, id)
        }
        Step::Failed(error, detail) => {
            tracing::warn!(ride, ?error, detail, "ride not sent to Strava");
            db::export_failed(&conn, ride, error, detail.as_deref())
        }
        Step::Uploaded(_) | Step::Later(_) if spent => {
            tracing::warn!(ride, "ride not sent to Strava: given up");
            db::export_failed(&conn, ride, ExportError::Unreachable, None)
        }
        // Strava reads a file in a couple of seconds, usually.
        Step::Uploaded(id) => db::retry_export(&conn, ride, Some(id), 2 << export.attempts.min(7)),
        Step::Later(seconds) => db::retry_export(&conn, ride, export.upload_id, seconds),
    }
}

/// Works the rides whose turn it is. Blocks: Strava is asked for each.
pub fn run_due(state: &AppState) {
    let Some(app) = state.settings().strava.clone() else {
        return;
    };
    let due = match db::due_exports(&state.db(), AT_ONCE) {
        Ok(due) => due,
        Err(e) => {
            tracing::error!("strava: {e:#}");
            return;
        }
    };
    let worked = !due.is_empty();
    for export in due {
        let step = step(state, &app, &export);
        if let Err(e) = settle(state, &export, step) {
            tracing::error!("strava: {e:#}");
        }
    }
    // Sealed rides sent, or that will not be: their copy goes at once.
    if worked && let Err(e) = db::prune_clear_samples(&state.db()) {
        tracing::error!("strava: copies not let go: {e:#}");
    }
}

/// How long until the queue needs a look.
fn until_due(state: &AppState) -> Duration {
    let next = db::next_export_at(&state.db()).ok().flatten();
    match next {
        Some(at) => Duration::from_secs((at - db::now()).clamp(1, EVERY.as_secs() as i64) as u64),
        None => EVERY,
    }
}

/// Works the queue for as long as the server lives, on a server that has
/// an application at Strava.
pub fn spawn(state: AppState) {
    if state.settings().strava.is_none() {
        return;
    }
    tokio::spawn(async move {
        loop {
            let wait = until_due(&state);
            tokio::select! {
                () = state.exports().notified() => {}
                () = tokio::time::sleep(wait) => {}
            }
            let worker = state.clone();
            if let Err(e) = tokio::task::spawn_blocking(move || run_due(&worker)).await {
                tracing::error!("strava: the queue's worker stopped: {e}");
            }
        }
    });
}

/// Unlinks an account: here at once, and at Strava, where the tokens are
/// given back. Gives the task that tells Strava, for who wants to wait
/// for it; none when there was no link. It takes the database itself:
/// not to be called by who holds it.
pub fn unlink(
    state: &AppState,
    user_id: i64,
) -> anyhow::Result<Option<tokio::task::JoinHandle<()>>> {
    let Some(row) = db::strava_link(&state.db(), &state.keys().strava(), user_id)? else {
        return Ok(None);
    };
    db::delete_strava_link(&state.db(), user_id)?;
    let app = state.settings().strava.clone();
    Ok(Some(tokio::task::spawn_blocking(move || {
        let Some(app) = app else {
            return;
        };
        // Whatever Strava answers, the link is gone from here.
        if let Err(failure) = revoke(&app, &row.tokens) {
            tracing::warn!("strava: a link's tokens were not given back: {failure}");
        }
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ride_says_where_rustine_is_to_be_had() {
        for lang in Lang::ALL {
            let said = description("https://rustine.example.org/", lang).unwrap();
            assert!(said.ends_with("https://rustine.example.org"), "{said}");
            assert!(said.contains("Rustine"), "{said}");
            assert!(!said.contains('{'), "{said}");
        }
        assert_eq!(
            description("https://rustine.example.org", Lang::Fr).as_deref(),
            Some(
                "Roulé avec Rustine, le jeu libre de home-trainer pour Linux et Windows : \
                 https://rustine.example.org"
            )
        );
        // A server that does not know its address says nothing.
        assert_eq!(description("", Lang::En), None);
    }

    #[test]
    fn the_way_to_strava_names_what_is_asked() {
        let app = App {
            athletes: None,
            client_id: "1234".into(),
            client_secret: "hush".into(),
            site: SITE.into(),
        };
        let url = authorize_url(&app, "https://rustine.example.org/fr/strava", "a b&c");
        assert_eq!(
            url,
            "https://www.strava.com/oauth/authorize?client_id=1234\
             &redirect_uri=https%3A%2F%2Frustine.example.org%2Ffr%2Fstrava&response_type=code\
             &approval_prompt=force&scope=activity%3Awrite&state=a%20b%26c"
        );
        // The secret is in no address, and in nothing that prints.
        assert!(!url.contains("hush"));
        assert!(!format!("{app:?}").contains("hush"));
        assert_eq!(activity_url(42), "https://www.strava.com/activities/42");
    }

    #[test]
    fn what_a_member_allowed_is_read() {
        assert!(may_upload("read,activity:write"));
        assert!(may_upload("activity:write"));
        assert!(may_upload("read activity:write"));
        // Reading rides is not adding some.
        assert!(!may_upload("read,activity:read_all"));
        assert!(!may_upload("read"));
        assert!(!may_upload(""));
    }

    #[test]
    fn stravas_refusals_are_read() {
        assert_eq!(
            duplicate_of("rustine-ab.fit duplicate of activity 21234316"),
            Some(21_234_316)
        );
        assert_eq!(
            duplicate_of("rustine-12.fit duplicate of <a href='/activities/987'>Ride</a>"),
            Some(987)
        );
        // A number in the file's own name is not the ride's.
        assert_eq!(duplicate_of("rustine-12.fit is empty"), None);
        assert_eq!(refused("x duplicate of activity 5".into()), Step::Sent(5));
        assert_eq!(
            refused("The file is empty".into()),
            Step::Failed(ExportError::Refused, Some("The file is empty".into()))
        );
        // Strava's errors come in two shapes, and sometimes in none.
        assert_eq!(words(r#"{"error":"bad\nfile"}"#), "badfile");
        assert_eq!(
            words(r#"{"message":"Bad Request","errors":[]}"#),
            "Bad Request"
        );
        assert_eq!(words("<html>oops</html>"), "<html>oops</html>");
        assert_eq!(words(&"x".repeat(500)).len(), 200);
        let done = upload_of(r#"{"id":7,"id_str":"7","activity_id":9,"error":null}"#).unwrap();
        assert_eq!((done.id, done.activity_id, done.error), (7, Some(9), None));
        assert!(matches!(upload_of("nope"), Err(Failure::Unreachable(_))));
    }
}
