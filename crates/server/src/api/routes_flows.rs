//! Routes shared with the members, as an administrator and a member meet
//! them: added from the website, listed and downloaded by a game.

use axum::http::StatusCode;
use rustine_net::api::{ErrorBody, ErrorCode, Registration, ServerInfo};
use rustine_net::routes::SharedRoute;
use sha2::{Digest, Sha256};

use super::flows::SITE;
use super::routes::unpack;
use crate::state::Settings;
use crate::testutil::{TestServer, parse};

/// A route of a village that does not exist (the importer's own test):
/// nobody's track.
pub(super) const VILLAGE: &[u8] = include_bytes!("../../../../scripts/tests/village.route.json");

pub(super) fn sharing(dir: &std::path::Path) -> TestServer {
    TestServer::with(Settings {
        name: "Test".into(),
        public_url: Some(SITE.into()),
        registration: Registration::Approval,
        routes_dir: Some(dir.to_path_buf()),
        ..Settings::default()
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn code(body: &[u8]) -> Option<ErrorCode> {
    serde_json::from_slice::<ErrorBody>(body).ok()?.code
}

#[tokio::test]
async fn an_administrator_shares_a_route_and_every_member_gets_it() {
    let dir = std::env::temp_dir().join(format!("rustine-routes-{}", std::process::id()));
    let server = sharing(&dir);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;

    // The server says it shares routes.
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).routes);

    // Nobody but a member sees the list; only an administrator adds.
    let (status, _) = server.call("GET", "/routes", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let refused = server
        .send("POST", "/admin/routes", &lea.token, VILLAGE.to_vec())
        .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);

    // What is not a route file is refused, and nothing is kept.
    for junk in [b"not json".to_vec(), br#"{"format":1}"#.to_vec()] {
        let refused = server
            .send("POST", "/admin/routes", &admin.token, junk)
            .await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST);
        assert_eq!(code(&refused.body), Some(ErrorCode::InvalidRoute));
    }

    // Shared: named and measured as the file says, with its fingerprint.
    let added = server
        .send("POST", "/admin/routes", &admin.token, VILLAGE.to_vec())
        .await;
    assert_eq!(added.status, StatusCode::CREATED);
    let route: SharedRoute = serde_json::from_slice(&added.body).unwrap();
    let summary = rustine_world::Route::summary(std::str::from_utf8(VILLAGE).unwrap()).unwrap();
    assert_eq!(route.name, summary.name);
    assert_eq!(route.length_m, summary.length);
    assert_eq!(route.sha256, hex(&Sha256::digest(VILLAGE)));
    assert_eq!(route.size, VILLAGE.len() as u64);

    // A member's game lists it, and downloads the very same file.
    let (status, list) = server.call("GET", "/routes", Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::OK);
    let list: Vec<SharedRoute> = parse(list);
    assert_eq!(list, vec![route.clone()]);
    let file = server
        .request(
            "GET",
            &format!("/api/v1/routes/{}", route.id),
            &[("authorization", &format!("Bearer {}", lea.token))],
            None,
        )
        .await;
    assert_eq!(file.status, StatusCode::OK);
    assert_eq!(file.header("content-type"), "application/gzip");
    assert_eq!(unpack(&file.body).unwrap(), VILLAGE);

    // Added again under the same name: the same route, replaced.
    let again = server
        .send("POST", "/admin/routes", &admin.token, VILLAGE.to_vec())
        .await;
    let replaced: SharedRoute = serde_json::from_slice(&again.body).unwrap();
    assert_eq!(replaced.id, route.id);
    let (_, list) = server.call("GET", "/routes", Some(&lea.token), None).await;
    assert_eq!(parse::<Vec<SharedRoute>>(list).len(), 1);

    // A route file is far larger than what the server takes elsewhere.
    let mut larger: serde_json::Value = serde_json::from_slice(VILLAGE).unwrap();
    larger["padding"] = "x".repeat(1 << 20).into();
    let larger = serde_json::to_vec(&larger).unwrap();
    let added = server
        .send("POST", "/admin/routes", &admin.token, larger.clone())
        .await;
    assert_eq!(added.status, StatusCode::CREATED);
    let replaced: SharedRoute = serde_json::from_slice(&added.body).unwrap();
    assert_eq!(
        (replaced.id, replaced.size),
        (route.id, larger.len() as u64)
    );
    let file = server
        .request(
            "GET",
            &format!("/api/v1/routes/{}", route.id),
            &[("authorization", &format!("Bearer {}", lea.token))],
            None,
        )
        .await;
    assert_eq!(unpack(&file.body).unwrap(), larger);

    // Removed: gone from the list, its file gone from the disk.
    let path = format!("/admin/routes/{}", route.id);
    let (status, _) = server.call("DELETE", &path, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.call("DELETE", &path, Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, list) = server.call("GET", "/routes", Some(&lea.token), None).await;
    assert!(parse::<Vec<SharedRoute>>(list).is_empty());
    let (status, _) = server
        .call(
            "GET",
            &format!("/routes/{}", route.id),
            Some(&lea.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_server_without_a_place_for_them_shares_none() {
    let server = TestServer::new();
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(!parse::<ServerInfo>(info).routes);
}

/// A poster of the website's, in French.
const POSTER: &[u8] = include_bytes!("../../web/img/affiches/fr/cesar-large.webp");

#[tokio::test]
async fn an_administrator_gives_a_route_its_posters_and_games_get_them() {
    let dir = std::env::temp_dir().join(format!("rustine-posters-{}", std::process::id()));
    let server = sharing(&dir);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let added = server
        .send("POST", "/admin/routes", &admin.token, VILLAGE.to_vec())
        .await;
    let route: SharedRoute = serde_json::from_slice(&added.body).unwrap();
    assert!(route.posters.is_empty());
    let poster = |lang: &str| format!("/admin/routes/{}/poster?lang={lang}", route.id);

    // Only an administrator gives one; only an upright WebP of a poster's
    // width is taken, in one of the game's languages.
    let refused = server
        .send("PUT", &poster("fr"), &lea.token, POSTER.to_vec())
        .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    let lying_down = include_bytes!("../../web/img/opening.webp").to_vec();
    for (lang, picture) in [
        ("fr", b"not a picture".to_vec()),
        ("fr", lying_down),
        ("it", POSTER.to_vec()),
    ] {
        let refused = server
            .send("PUT", &poster(lang), &admin.token, picture)
            .await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{lang}");
        assert_eq!(code(&refused.body), Some(ErrorCode::InvalidPoster));
    }
    let given = server
        .send("PUT", &poster("fr"), &admin.token, POSTER.to_vec())
        .await;
    assert_eq!(given.status, StatusCode::OK);
    let given: SharedRoute = serde_json::from_slice(&given.body).unwrap();
    let fingerprint = hex(&Sha256::digest(POSTER));
    assert_eq!(given.posters.len(), 1);
    assert_eq!(
        (
            given.posters[0].lang.as_str(),
            given.posters[0].sha256.as_str()
        ),
        ("fr", fingerprint.as_str())
    );
    assert_eq!(given.posters[0].size, POSTER.len() as u64);

    // A member's game sees it in the list, and downloads that very picture;
    // none in a language it was not given in.
    let (_, list) = server.call("GET", "/routes", Some(&lea.token), None).await;
    assert_eq!(parse::<Vec<SharedRoute>>(list)[0].posters, given.posters);
    let get = |lang: &str| {
        let path = format!("/api/v1/routes/{}/poster?lang={lang}", route.id);
        let auth = format!("Bearer {}", lea.token);
        let server = &server;
        async move {
            server
                .request("GET", &path, &[("authorization", &auth)], None)
                .await
        }
    };
    let picture = get("fr").await;
    assert_eq!(picture.status, StatusCode::OK);
    assert_eq!(picture.header("content-type"), "image/webp");
    assert_eq!(picture.body, POSTER);
    assert_eq!(get("de").await.status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .call(
            "GET",
            &format!("/routes/{}/poster?lang=fr", route.id),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // The route's file replaced, its posters stay.
    let again = server
        .send("POST", "/admin/routes", &admin.token, VILLAGE.to_vec())
        .await;
    let replaced: SharedRoute = serde_json::from_slice(&again.body).unwrap();
    assert_eq!(replaced.posters, given.posters);

    // Taken back: no longer listed nor served.
    let (status, back) = server
        .call("DELETE", &poster("fr"), Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(parse::<SharedRoute>(back).posters.is_empty());
    assert_eq!(get("fr").await.status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .call("DELETE", &poster("fr"), Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A route that goes takes its posters along.
    server
        .send("PUT", &poster("de"), &admin.token, POSTER.to_vec())
        .await;
    let (status, _) = server
        .call(
            "DELETE",
            &format!("/admin/routes/{}", route.id),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_route_shared_new_is_told_with_its_poster_in_the_weekly_mail() {
    let dir = std::env::temp_dir().join(format!("rustine-route-news-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let server = sharing(&dir);
    let admin = server.admin().await;
    let _lea = server.player(&admin, "lea").await;
    // Members since a while: what is shared from now on is new to them.
    let now = crate::db::now();
    server
        .state
        .db()
        .execute("UPDATE users SET created_at = ?1", [now - 86_400])
        .unwrap();
    let shared = server
        .send("POST", "/admin/routes", &admin.token, VILLAGE.to_vec())
        .await;
    assert_eq!(shared.status, StatusCode::CREATED);
    let route: SharedRoute = serde_json::from_slice(&shared.body).unwrap();
    // Shared again (replaced): not new a second time.
    let again = server
        .send("POST", "/admin/routes", &admin.token, VILLAGE.to_vec())
        .await;
    assert!(again.status.is_success());
    let told = crate::db::route_news(&server.state.db(), 0, i64::MAX).unwrap();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].name, route.name);
    // Its poster, in French only (an English reader gets it all the same).
    let mut webp = Vec::new();
    let picture = image::RgbImage::from_pixel(600, 848, image::Rgb([231, 111, 81]));
    image::codecs::webp::WebPEncoder::new_lossless(&mut webp)
        .encode(&picture, 600, 848, image::ExtendedColorType::Rgb8)
        .unwrap();
    std::fs::write(dir.join(format!("{}.poster.fr.webp", route.id)), &webp).unwrap();
    server.new_mails();
    // The Monday after: the route, its poster made small.
    let sent = crate::news::run(&server.state, now + 8 * 86_400).unwrap();
    assert!(sent >= 1);
    let mails = server.new_mails();
    let lea = mails
        .iter()
        .find(|mail| mail.to == "lea@example.org")
        .expect("Léa's mail");
    assert!(lea.body.contains(&route.name), "{}", lea.body);
    assert_eq!(lea.pictures.len(), 1);
    let (name, jpeg) = &lea.pictures[0];
    assert!(lea.html.contains(&format!("src=\"cid:{name}\"")));
    assert_eq!(&jpeg[..2], &[0xff, 0xd8]);
    let small = image::load_from_memory(jpeg).unwrap();
    assert_eq!(small.width(), 280);
    // Told once.
    assert_eq!(
        crate::news::run(&server.state, now + 8 * 86_400 + 60).unwrap(),
        0
    );
    let _ = std::fs::remove_dir_all(&dir);
}
