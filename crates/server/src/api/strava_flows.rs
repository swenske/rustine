//! Rides going on to Strava, as their riders meet it: whole journeys
//! through the real router, against a Strava that is ours and answers on
//! a local port what the real one would.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use rustine_net::activity::{ActivityDetail, ActivitySummary, Source, fit};
use rustine_net::api::{AdminUser, ErrorCode, Registration, ServerInfo, Session, StravaCapacity};
use rustine_net::connections::{
    Connections, Export, ExportError, ExportState, LinkStart, PendingLink,
};
use serde_json::{Value, json};

use super::flows::{PASSWORD, SITE, code, ride, sent};
use crate::state::Settings;
use crate::strava::{self, App};
use crate::testutil::{TestServer, parse};

/// A file our Strava was handed.
struct Received {
    bearer: String,
    body: Vec<u8>,
}

/// A Strava for tests: what it was asked, and what it is to answer.
#[derive(Default)]
struct Fake {
    /// Links and renewals so far: the n-th gives `access-n` and
    /// `refresh-n`, and only the last pair works.
    issued: AtomicUsize,
    revoked: Mutex<Vec<String>>,
    uploads: Mutex<Vec<Received>>,
    /// What the next file is answered instead of being taken.
    refuse_next: Mutex<Option<(u16, Value)>>,
    /// What those who ask after a file are told, in turn; once empty,
    /// the ride is ready.
    polls: Mutex<VecDeque<Value>>,
}

fn bad_request(resource: &str) -> Response {
    let body = json!({ "message": "Bad Request",
        "errors": [{ "resource": resource, "field": "code", "code": "invalid" }] });
    (StatusCode::BAD_REQUEST, Json(body)).into_response()
}

async fn token(
    State(fake): State<Arc<Fake>>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let said = |key: &str| form.get(key).map(String::as_str).unwrap_or_default();
    if said("client_id") != "1234" || said("client_secret") != "hush" {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let last = fake.issued.load(Ordering::SeqCst);
    let athlete = match (said("grant_type"), said("code")) {
        ("authorization_code", "good") => {
            Some(json!({ "id": 42, "firstname": "Léa", "lastname": "D." }))
        }
        ("authorization_code", "nameless") => Some(json!({ "id": 43 })),
        ("authorization_code", _) => return bad_request("AuthorizationCode"),
        ("refresh_token", _) if said("refresh_token") == format!("refresh-{last}") => None,
        _ => return bad_request("RefreshToken"),
    };
    let n = fake.issued.fetch_add(1, Ordering::SeqCst) + 1;
    // No server's log may hold them, nor the application's secret.
    crate::testutil::secret(&format!("access-{n}"));
    crate::testutil::secret(&format!("refresh-{n}"));
    crate::testutil::secret("MTIzNDpodXNo");
    let mut answer = json!({
        "token_type": "Bearer",
        "access_token": format!("access-{n}"),
        "refresh_token": format!("refresh-{n}"),
        "expires_at": crate::db::now() + 21_600,
        "expires_in": 21_600,
    });
    if let Some(athlete) = athlete {
        answer["athlete"] = athlete;
    }
    Json(answer).into_response()
}

async fn revoke(
    State(fake): State<Arc<Fake>>,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> StatusCode {
    // "1234:hush", as HTTP Basic says it.
    if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some("Basic MTIzNDpodXNo") {
        return StatusCode::UNAUTHORIZED;
    }
    let token = form.get("token").cloned().unwrap_or_default();
    fake.revoked.lock().unwrap().push(token);
    StatusCode::OK
}

fn bearer(headers: &HeaderMap) -> String {
    headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default()
        .to_string()
}

impl Fake {
    fn takes(&self, headers: &HeaderMap) -> bool {
        bearer(headers) == format!("access-{}", self.issued.load(Ordering::SeqCst))
    }
}

async fn upload(
    State(fake): State<Arc<Fake>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    if !fake.takes(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if let Some((status, answer)) = fake.refuse_next.lock().unwrap().take() {
        return (StatusCode::from_u16(status).unwrap(), Json(answer)).into_response();
    }
    let mut uploads = fake.uploads.lock().unwrap();
    uploads.push(Received {
        bearer: bearer(&headers),
        body: body.to_vec(),
    });
    let id = 100 + uploads.len();
    let answer = json!({ "id": id, "id_str": id.to_string(), "external_id": null, "error": null,
        "status": "Your activity is still being processed.", "activity_id": null });
    (StatusCode::CREATED, Json(answer)).into_response()
}

async fn upload_status(
    State(fake): State<Arc<Fake>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if !fake.takes(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let scripted = fake.polls.lock().unwrap().pop_front();
    let answer = scripted.unwrap_or_else(|| {
        json!({ "id": id, "error": null, "status": "Your activity is ready.", "activity_id": 9000 + id })
    });
    Json(answer).into_response()
}

impl Fake {
    /// Starts it on a local port: itself, and where it is.
    async fn start() -> (Arc<Self>, String) {
        let fake = Arc::new(Self::default());
        let router = Router::new()
            .route("/oauth/token", post(token))
            .route("/oauth/revoke", post(revoke))
            .route("/api/v3/uploads", post(upload))
            .route("/api/v3/uploads/{id}", get(upload_status))
            .with_state(fake.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, router).await });
        (fake, url)
    }

    fn revoked(&self) -> Vec<String> {
        self.revoked.lock().unwrap().clone()
    }

    /// Waits for a token to be given back: who deletes an account does
    /// not wait for Strava.
    async fn wait_revoked(&self, token: &str) {
        for _ in 0..300 {
            if self.revoked().iter().any(|t| t == token) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{token} was never given back: {:?}", self.revoked());
    }
}

/// A server whose players can link their Strava account: ours.
fn linked_server(strava: &str) -> TestServer {
    taking(strava, None)
}

/// The same, its application at Strava taking so many athletes.
fn taking(strava: &str, athletes: Option<u32>) -> TestServer {
    TestServer::with(Settings {
        name: "Test".into(),
        public_url: Some(SITE.into()),
        registration: Registration::Approval,
        strava: Some(App {
            athletes,
            client_id: "1234".into(),
            client_secret: "hush".into(),
            site: strava.to_string(),
        }),
        ..Settings::default()
    })
}

impl TestServer {
    /// Starts a linking as the game does, and gives its state.
    async fn link_state(&self, who: &Session) -> String {
        let (status, start) = self
            .call("POST", "/connections/strava/link", Some(&who.token), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        let url = parse::<LinkStart>(start).url;
        url.split("&state=").nth(1).expect("a state").to_string()
    }

    /// What the page sends once its reader agreed.
    async fn link_answer(&self, state: &str, code: &str, scope: &str) -> (StatusCode, Value) {
        let body = json!({ "state": state, "code": code, "scope": scope });
        self.call("POST", "/connections/strava/callback", None, Some(body))
            .await
    }

    /// Links an account all the way.
    async fn link(&self, who: &Session) {
        let state = self.link_state(who).await;
        let (status, _) = self
            .link_answer(&state, "good", "read,activity:write")
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }

    async fn connections(&self, who: &Session) -> Connections {
        let (status, answer) = self
            .call("GET", "/connections", Some(&who.token), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        parse(answer)
    }

    /// Works the queue as its task would, without waiting for the turn
    /// of what is in it.
    async fn work(&self) {
        self.state
            .db()
            .execute(
                "UPDATE activity_exports SET next_try_at = 0 WHERE state = 'queued'",
                [],
            )
            .unwrap();
        let state = self.state.clone();
        tokio::task::spawn_blocking(move || strava::run_due(&state))
            .await
            .unwrap();
    }

    /// Has a ride kept, and gives what the server says of it.
    async fn ride(&self, who: &Session, name: u32, source: Source) -> ActivitySummary {
        let mut new = ride(name, crate::db::now() - 3600 + i64::from(name), 120);
        new.source = source;
        let (status, kept) = self
            .call("POST", "/activities", Some(&who.token), sent(&new))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        parse(kept)
    }

    /// Where a ride stands at Strava, as its rider is told.
    async fn export_of(&self, who: &Session, id: i64) -> Option<Export> {
        let (_, list) = self
            .call("GET", "/activities?limit=100", Some(&who.token), None)
            .await;
        let rides: Vec<ActivitySummary> = parse(list);
        rides.into_iter().find(|r| r.id == id).unwrap().strava
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[tokio::test]
async fn an_account_is_linked_by_who_owns_it_and_asked_for_it() {
    let (fake, url) = Fake::start().await;
    let server = linked_server(&url);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).strava);
    // Nothing linked, and rides say where they went, until told otherwise.
    assert_eq!(server.connections(&lea).await, Connections::default());

    // A linking is the logged-in player's to start.
    let (status, _) = server
        .call("POST", "/connections/strava/link", None, None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, start) = server
        .call("POST", "/connections/strava/link", Some(&lea.token), None)
        .await;
    let start = parse::<LinkStart>(start).url;
    // To Strava, for the right to add rides only, and back to this site.
    assert!(start.starts_with(&format!("{url}/oauth/authorize?client_id=1234&")));
    assert!(start.contains("&redirect_uri=https%3A%2F%2Frustine.example.org%2Ffr%2Fstrava&"));
    assert!(start.contains("&scope=activity%3Awrite&"));
    assert!(start.contains("&approval_prompt=force&"));
    assert!(!start.contains("hush"));
    let state = start.split("&state=").nth(1).unwrap().to_string();

    // The page says whose account it is about, to whoever holds the
    // state; a state nobody gave says nothing.
    let pending = |state: &str| {
        let body = json!({ "state": state });
        server.call("POST", "/connections/strava/pending", None, Some(body))
    };
    let (status, whose) = pending(&state).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<PendingLink>(whose).username, "lea");
    let (status, answer) = pending("made-up").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(answer), Some(ErrorCode::InvalidToken));
    // Looking is not linking.
    assert_eq!(server.connections(&lea).await.strava, None);

    // A code Strava does not know links nothing, and the state has served.
    let (status, answer) = server
        .link_answer(&state, "stale", "read,activity:write")
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(code(answer), Some(ErrorCode::StravaRefused));
    let (status, answer) = server
        .link_answer(&state, "good", "read,activity:write")
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(answer), Some(ErrorCode::InvalidToken));
    assert_eq!(server.connections(&lea).await.strava, None);

    // A member who did not let rides be added is not linked, and what
    // Strava gave goes back at once.
    let state = server.link_state(&lea).await;
    let (status, answer) = server.link_answer(&state, "good", "read").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(answer), Some(ErrorCode::MissingPermission));
    fake.wait_revoked("refresh-1").await;
    assert_eq!(server.connections(&lea).await.strava, None);

    // Only the last linking asked for works.
    let earlier = server.link_state(&lea).await;
    let state = server.link_state(&lea).await;
    let (status, _) = server
        .link_answer(&earlier, "good", "read,activity:write")
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .link_answer(&state, "good", "activity:write,read")
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let link = server.connections(&lea).await.strava.unwrap();
    assert_eq!(link.athlete, "Léa D.");
    assert!(link.auto && !link.broken);
    // Somebody else's account is not.
    assert_eq!(server.connections(&admin).await.strava, None);

    // What Strava gave stays in the server: the API says none of it.
    let (_, raw) = server
        .call("GET", "/connections", Some(&lea.token), None)
        .await;
    let raw = raw.to_string();
    assert!(
        !raw.contains("access-") && !raw.contains("refresh-"),
        "{raw}"
    );
    assert!(!format!("{:?}", server.state.settings()).contains("hush"));

    // Linking again, with another member: the first link goes back.
    let state = server.link_state(&lea).await;
    let (status, _) = server
        .link_answer(&state, "nameless", "activity:write")
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    fake.wait_revoked("refresh-2").await;
    assert_eq!(
        server.connections(&lea).await.strava.unwrap().athlete,
        "#43"
    );

    // Taken back: gone from here, and Strava told so, before the answer.
    let (status, _) = server
        .call("DELETE", "/connections/strava", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(fake.revoked().contains(&"refresh-3".to_string()));
    assert!(fake.revoked().contains(&"access-3".to_string()));
    assert_eq!(server.connections(&lea).await.strava, None);
    // Twice is as good as once.
    let (status, _) = server
        .call("DELETE", "/connections/strava", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // An account that goes takes its link with it, there too.
    server.link(&lea).await;
    let (status, _) = server
        .call(
            "POST",
            "/me/delete",
            Some(&lea.token),
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    fake.wait_revoked("refresh-4").await;
}

#[tokio::test]
async fn an_account_is_linked_from_the_website_as_from_the_game() {
    let (fake, url) = Fake::start().await;
    let server = linked_server(&url);
    let admin = server.admin().await;
    server.player(&admin, "lea").await;

    // The account's page, logged in: its session is a cookie.
    let answer = server
        .request(
            "POST",
            "/api/v1/web/login",
            &[("origin", SITE)],
            Some(json!({ "username": "lea", "password": PASSWORD })),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    let cookie = answer
        .header("set-cookie")
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let ours = [("cookie", cookie.as_str()), ("origin", SITE)];
    let connections = |answer: crate::testutil::Answer| {
        assert_eq!(answer.status, StatusCode::OK);
        serde_json::from_slice::<Connections>(&answer.body).unwrap()
    };

    // Only this site's own pages start a linking with it; the page the
    // member comes back to is in the language of the one they left.
    let elsewhere = [
        ("cookie", cookie.as_str()),
        ("origin", "https://evil.example"),
    ];
    for not_ours in [&[("cookie", cookie.as_str())][..], &elsewhere[..]] {
        let answer = server
            .request("POST", "/api/v1/connections/strava/link", not_ours, None)
            .await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN);
    }
    let german = [ours[0], ours[1], ("accept-language", "de")];
    let answer = server
        .request("POST", "/api/v1/connections/strava/link", &german, None)
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    let start = serde_json::from_slice::<LinkStart>(&answer.body)
        .unwrap()
        .url;
    assert!(start.starts_with(&format!("{url}/oauth/authorize?client_id=1234&")));
    assert!(start.contains("&redirect_uri=https%3A%2F%2Frustine.example.org%2Fde%2Fstrava&"));
    let state = start.split("&state=").nth(1).unwrap().to_string();

    // The page Strava sends back to names the account, and links it once
    // its reader agrees, as for a linking a game started.
    let body = json!({ "state": state });
    let (status, whose) = server
        .call("POST", "/connections/strava/pending", None, Some(body))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<PendingLink>(whose).username, "lea");
    let (status, _) = server
        .link_answer(&state, "good", "read,activity:write")
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // The account's page says whose account at Strava, and nothing of
    // what Strava gave.
    let answer = server
        .request("GET", "/api/v1/connections", &ours[..1], None)
        .await;
    let raw = String::from_utf8(answer.body.clone()).unwrap();
    assert!(
        !raw.contains("access-") && !raw.contains("refresh-"),
        "{raw}"
    );
    let link = connections(answer).strava.unwrap();
    assert_eq!(link.athlete, "Léa D.");
    assert!(link.auto && !link.broken);

    // What goes there is the member's to say, from the page too.
    let answer = server
        .request(
            "PUT",
            "/api/v1/connections",
            &ours,
            Some(json!({ "strava_auto": false, "export_position": false })),
        )
        .await;
    let said = connections(answer);
    assert!(!said.strava.unwrap().auto && !said.export_position);

    // Taken back from the page: gone from here, and Strava told so; not
    // by another site's page.
    let answer = server
        .request("DELETE", "/api/v1/connections/strava", &elsewhere, None)
        .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    let answer = server
        .request("DELETE", "/api/v1/connections/strava", &ours, None)
        .await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    assert!(fake.revoked().contains(&"refresh-1".to_string()));
    let answer = server
        .request("GET", "/api/v1/connections", &ours[..1], None)
        .await;
    assert_eq!(connections(answer).strava, None);
}

#[tokio::test]
async fn rides_on_a_trainer_go_on_to_strava() {
    let (fake, url) = Fake::start().await;
    let server = linked_server(&url);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;

    // Not linked: a ride is kept, and goes nowhere.
    let before = server.ride(&lea, 1, Source::Trainer).await;
    assert_eq!(before.strava, None);
    let path = format!("/activities/{}/exports/strava", before.id);
    let (status, answer) = server.call("POST", &path, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(answer), Some(ErrorCode::NotLinked));

    server.link(&lea).await;
    // A ride on a trainer is on its way as soon as it is kept.
    let first = server.ride(&lea, 2, Source::Trainer).await;
    assert_eq!(
        first.strava.as_ref().map(|e| e.state),
        Some(ExportState::Queued)
    );
    // Strava takes the file, reads it for a while, then has a ride.
    fake.polls
        .lock()
        .unwrap()
        .push_back(json!({ "id": 101, "error": null,
        "status": "Your activity is still being processed.", "activity_id": null }));
    server.work().await;
    assert_eq!(
        server.export_of(&lea, first.id).await.unwrap().state,
        ExportState::Queued
    );
    server.work().await;
    assert_eq!(
        server.export_of(&lea, first.id).await.unwrap().state,
        ExportState::Queued
    );
    server.work().await;
    let there = server.export_of(&lea, first.id).await.unwrap();
    assert_eq!(there.state, ExportState::Sent);
    assert_eq!(
        there.url.as_deref(),
        Some("https://www.strava.com/activities/9101")
    );
    // Once there, nothing more is asked of Strava about it.
    server.work().await;
    assert_eq!(fake.uploads.lock().unwrap().len(), 1);

    // What Strava got: the ride's own file, as a virtual ride, under its
    // title and the game's name for it, and a line about Rustine.
    let (_, detail) = server
        .call(
            "GET",
            &format!("/activities/{}", first.id),
            Some(&lea.token),
            None,
        )
        .await;
    let detail: ActivityDetail = parse(detail);
    {
        let uploads = fake.uploads.lock().unwrap();
        let got = &uploads[0];
        assert_eq!(got.bearer, "access-1");
        assert!(contains(&got.body, &fit(&detail, true)));
        for field in [
            "name=\"data_type\"\r\n\r\nfit\r\n",
            "name=\"sport_type\"\r\n\r\nVirtualRide\r\n",
            "name=\"name\"\r\n\r\nSortie du soir\r\n",
            "name=\"external_id\"\r\n\r\nrustine-00000000000000000000000000000002\r\n",
            // And where Rustine is to be had, in the rider's language.
            "name=\"description\"\r\n\r\nRoulé avec Rustine, le jeu libre de home-trainer pour Linux et Windows : https://rustine.example.org\r\n",
        ] {
            assert!(contains(&got.body, field.as_bytes()), "{field}");
        }
        // Not flagged as on a trainer: Strava would leave its map out of
        // the feed.
        assert!(!contains(&got.body, b"name=\"trainer\""));
    }

    // A ride on the keys only goes when asked; asked twice, it goes once.
    let keys = server.ride(&lea, 3, Source::Keyboard).await;
    assert_eq!(keys.strava, None);
    server.work().await;
    assert_eq!(fake.uploads.lock().unwrap().len(), 1);
    let path = format!("/activities/{}/exports/strava", keys.id);
    for _ in 0..2 {
        let (status, queued) = server.call("POST", &path, Some(&lea.token), None).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(parse::<Export>(queued).state, ExportState::Queued);
    }
    server.work().await;
    server.work().await;
    assert_eq!(
        server.export_of(&lea, keys.id).await.unwrap().state,
        ExportState::Sent
    );
    assert_eq!(fake.uploads.lock().unwrap().len(), 2);
    // A ride that is there is not sent again; a game that waits for one
    // asks where it stands.
    let (status, again) = server.call("POST", &path, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(parse::<Export>(again).state, ExportState::Sent);
    let (status, stands) = server.call("GET", &path, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(parse::<Export>(stands).url.is_some());
    let never = format!("/activities/{}/exports/strava", before.id);
    let (status, _) = server.call("GET", &never, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.call("GET", &path, Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Nor is somebody else's ride anybody's to send.
    let (status, _) = server.call("POST", &path, Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Without where it went, for who would rather not say; the file to
    // save says the same.
    let settings = json!({ "export_position": false });
    let (status, now) = server
        .call("PUT", "/connections", Some(&lea.token), Some(settings))
        .await;
    assert_eq!(status, StatusCode::OK);
    let now: Connections = parse(now);
    assert!(!now.export_position && now.strava.is_some());
    let quiet = server.ride(&lea, 4, Source::Trainer).await;
    server.work().await;
    server.work().await;
    let (_, detail) = server
        .call(
            "GET",
            &format!("/activities/{}", quiet.id),
            Some(&lea.token),
            None,
        )
        .await;
    let detail: ActivityDetail = parse(detail);
    assert_ne!(fit(&detail, false), fit(&detail, true));
    assert!(contains(
        &fake.uploads.lock().unwrap()[2].body,
        &fit(&detail, false)
    ));
    let bearer = format!("Bearer {}", lea.token);
    let file = server
        .request(
            "GET",
            &format!("/api/v1/activities/{}/fit", quiet.id),
            &[("authorization", &bearer)],
            None,
        )
        .await;
    assert_eq!(file.body, fit(&detail, false));

    // Strava's tokens last six hours: a ride after that goes with new
    // ones, and the new ones are kept.
    server
        .state
        .db()
        .execute("UPDATE strava_links SET expires_at = 0", [])
        .unwrap();
    let later = server.ride(&lea, 5, Source::Trainer).await;
    server.work().await;
    server.work().await;
    assert_eq!(
        server.export_of(&lea, later.id).await.unwrap().state,
        ExportState::Sent
    );
    assert_eq!(fake.uploads.lock().unwrap()[3].bearer, "access-2");
    // The renewed token is kept, sealed: the database says nothing of it.
    let (column, sealed): (String, Vec<u8>) = server
        .state
        .db()
        .query_row(
            "SELECT refresh_token, tokens_sealed FROM strava_links",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(column, "");
    assert!(!contains(&sealed, b"refresh-2") && !contains(&sealed, b"access-2"));
    let row = crate::db::strava_link(&server.state.db(), &server.state.keys().strava(), 2)
        .unwrap()
        .unwrap();
    assert_eq!(row.tokens.refresh, "refresh-2");

    // "By themselves" can be turned off.
    let settings = json!({ "strava_auto": false });
    let (_, now) = server
        .call("PUT", "/connections", Some(&lea.token), Some(settings))
        .await;
    let now: Connections = parse(now);
    assert!(!now.strava.unwrap().auto && !now.export_position);
    assert_eq!(server.ride(&lea, 6, Source::Trainer).await.strava, None);
}

#[tokio::test]
async fn what_strava_refuses_is_said_and_not_tried_for_ever() {
    let (fake, url) = Fake::start().await;
    let server = linked_server(&url);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    server.link(&lea).await;

    // A ride Strava already has is there: that is what was wanted.
    let twice = server.ride(&lea, 1, Source::Trainer).await;
    fake.polls
        .lock()
        .unwrap()
        .push_back(json!({ "id": 101, "activity_id": null,
        "status": "There was an error processing your activity.",
        "error": "rustine-01.fit duplicate of activity 777" }));
    server.work().await;
    server.work().await;
    let there = server.export_of(&lea, twice.id).await.unwrap();
    assert_eq!(there.state, ExportState::Sent);
    assert_eq!(
        there.url.as_deref(),
        Some("https://www.strava.com/activities/777")
    );

    // A file Strava will not have: said in Strava's words, and left there.
    let bad = server.ride(&lea, 2, Source::Trainer).await;
    *fake.refuse_next.lock().unwrap() = Some((400, json!({ "error": "The file is empty" })));
    server.work().await;
    let failed = server.export_of(&lea, bad.id).await.unwrap();
    assert_eq!(failed.state, ExportState::Failed);
    assert_eq!(failed.error, Some(ExportError::Refused));
    assert_eq!(failed.detail.as_deref(), Some("The file is empty"));
    server.work().await;
    assert_eq!(fake.uploads.lock().unwrap().len(), 1);
    // Asked again by its rider, it goes.
    let path = format!("/activities/{}/exports/strava", bad.id);
    let (status, _) = server.call("POST", &path, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    server.work().await;
    server.work().await;
    assert_eq!(
        server.export_of(&lea, bad.id).await.unwrap().state,
        ExportState::Sent
    );

    // Strava in trouble: later, again and again, then given up.
    let unlucky = server.ride(&lea, 3, Source::Trainer).await;
    for attempt in 0..12 {
        let still = server.export_of(&lea, unlucky.id).await.unwrap();
        assert_eq!(still.state, ExportState::Queued, "attempt {attempt}");
        *fake.refuse_next.lock().unwrap() = Some((503, json!({})));
        server.work().await;
    }
    let gone = server.export_of(&lea, unlucky.id).await.unwrap();
    assert_eq!(gone.state, ExportState::Failed);
    assert_eq!(gone.error, Some(ExportError::Unreachable));
    *fake.refuse_next.lock().unwrap() = None;

    // A member who took the link back at Strava: the ride stays here, the
    // link is said broken, and nothing more goes until it is made again.
    let orphan = server.ride(&lea, 4, Source::Trainer).await;
    fake.issued.fetch_add(1, Ordering::SeqCst);
    server.work().await;
    let failed = server.export_of(&lea, orphan.id).await.unwrap();
    assert_eq!(failed.state, ExportState::Failed);
    assert_eq!(failed.error, Some(ExportError::Unauthorized));
    assert!(server.connections(&lea).await.strava.unwrap().broken);
    assert_eq!(server.ride(&lea, 5, Source::Trainer).await.strava, None);
    let path = format!("/activities/{}/exports/strava", orphan.id);
    let (status, answer) = server.call("POST", &path, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(answer), Some(ErrorCode::NotLinked));
    server.link(&lea).await;
    assert!(!server.connections(&lea).await.strava.unwrap().broken);
    let (status, _) = server.call("POST", &path, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::ACCEPTED);

    // Unlinked with a ride on its way: it stops there.
    let (status, _) = server
        .call("DELETE", "/connections/strava", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let stopped = server.export_of(&lea, orphan.id).await.unwrap();
    assert_eq!(stopped.state, ExportState::Failed);
    assert_eq!(stopped.error, Some(ExportError::NotLinked));
}

#[tokio::test]
async fn a_full_application_links_nobody_more_and_an_administrator_frees_a_place() {
    let (fake, url) = Fake::start().await;
    let server = taking(&url, Some(1));
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    server.link(&lea).await;
    // Full: Tom is told so before going to Strava for nothing; Léa may
    // link again.
    let (status, answer) = server
        .call("POST", "/connections/strava/link", Some(&tom.token), None)
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(answer), Some(ErrorCode::StravaFull));
    let _ = server.link_state(&lea).await;

    // The administrators see how many of how many, and who.
    let at = &server;
    let capacity = |who: &Session| {
        let token = who.token.clone();
        async move { at.call("GET", "/admin/strava", Some(&token), None).await }
    };
    let (status, _) = capacity(&tom).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, said) = capacity(&admin).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        parse::<StravaCapacity>(said),
        StravaCapacity {
            linked: 1,
            athletes: Some(1)
        }
    );
    let users = || async {
        let (_, users) = server
            .call("GET", "/admin/users", Some(&admin.token), None)
            .await;
        parse::<Vec<AdminUser>>(users)
    };
    let listed = users().await;
    let of = |name: &str| listed.iter().find(|u| u.username == name).unwrap().clone();
    assert!(of("lea").strava);
    assert!(!of("tom").strava);

    // A member may not take a link back; an administrator does, and
    // Strava has its tokens back, as when its owner does.
    let revoke = |who: &Session, id: i64| {
        let token = who.token.clone();
        async move {
            let path = format!("/admin/users/{id}/strava");
            at.call("DELETE", &path, Some(&token), None).await
        }
    };
    let (status, _) = revoke(&tom, of("lea").id).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = revoke(&admin, of("lea").id).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    fake.wait_revoked("access-1").await;
    assert_eq!(server.connections(&lea).await.strava, None);
    assert!(!users().await.iter().any(|u| u.strava));
    // Nothing more to take back.
    let (status, _) = revoke(&admin, of("lea").id).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // A place again: Tom links.
    let state = server.link_state(&tom).await;
    let (status, _) = server
        .link_answer(&state, "nameless", "read,activity:write")
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // Without a capacity said, nothing is counted against.
    let (_, said) = capacity(&admin).await;
    assert_eq!(parse::<StravaCapacity>(said).linked, 1);
    let unbounded = linked_server(&url);
    let admin = unbounded.admin().await;
    let (_, said) = unbounded
        .call("GET", "/admin/strava", Some(&admin.token), None)
        .await;
    assert_eq!(parse::<StravaCapacity>(said).athletes, None);
}

#[tokio::test]
async fn a_server_without_an_application_links_nothing() {
    let server = TestServer::with(Settings {
        public_url: Some(SITE.into()),
        ..Settings::default()
    });
    let admin = server.admin().await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(!parse::<ServerInfo>(info).strava);
    for (method, path) in [
        ("POST", "/connections/strava/link"),
        ("POST", "/activities/1/exports/strava"),
    ] {
        let (status, answer) = server.call(method, path, Some(&admin.token), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(code(answer), Some(ErrorCode::StravaUnavailable), "{path}");
    }
    let body = json!({ "state": "s", "code": "c" });
    let (status, answer) = server
        .call("POST", "/connections/strava/callback", None, Some(body))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(code(answer), Some(ErrorCode::StravaUnavailable));
    // The setting about where rides went is the player's all the same:
    // the file to save follows it.
    assert_eq!(server.connections(&admin).await, Connections::default());
    let kept = server.ride(&admin, 1, Source::Trainer).await;
    assert_eq!(kept.strava, None);
}

#[tokio::test]
async fn a_sealed_ride_goes_on_to_strava_and_its_copy_then_goes() {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    let (fake, url) = Fake::start().await;
    let server = linked_server(&url);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    server.link(&lea).await;

    // Sent sealed: the server reads it, keeps the seal, and a copy as it
    // came for Strava.
    let mut new = ride(7, crate::db::now() - 3600, 120);
    let envelope = URL_SAFE_NO_PAD.encode([7u8; 96]);
    new.sealed = Some(envelope.clone());
    let (status, kept) = server
        .call("POST", "/activities", Some(&lea.token), sent(&new))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let kept: ActivitySummary = parse(kept);
    assert!(kept.sealed && kept.avg_power_w == Some(200));
    let copies = || -> i64 {
        server
            .state
            .db()
            .query_row("SELECT COUNT(*) FROM clear_samples", [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(copies(), 1);
    for _ in 0..5 {
        server.work().await;
    }
    assert_eq!(
        server.export_of(&lea, kept.id).await.unwrap().state,
        ExportState::Sent
    );
    // Strava has the ride as it came; the copy is gone.
    let detail = ActivityDetail {
        summary: kept.clone(),
        samples: new.samples.clone(),
        client_id: None,
        seal: None,
    };
    assert!(contains(
        &fake.uploads.lock().unwrap()[0].body,
        &fit(&detail, true)
    ));
    assert_eq!(copies(), 0);

    // Sent again on demand: its samples come with it, the ones sealed.
    let path = format!("/activities/{}/exports/strava", kept.id);
    let (status, answer) = server.call("POST", &path, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(answer), Some(ErrorCode::UpdateRequired));
    let mut other = new.samples.clone();
    other.power_w[0] = 999;
    let (status, _) = server
        .call(
            "POST",
            &path,
            Some(&lea.token),
            Some(json!({ "samples": other })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .call(
            "POST",
            &path,
            Some(&lea.token),
            Some(json!({ "samples": new.samples })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
}
