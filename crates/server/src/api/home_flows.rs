//! The home page's pictures, as an administrator gives them and a visitor
//! sees them.

use axum::http::StatusCode;
use rustine_net::api::{ErrorBody, ErrorCode, Registration};
use rustine_net::home::{MAX_SHOTS, Shot, Shown};
use serde_json::json;

use super::flows::{SITE, open_server};
use crate::picture::tests::{jpeg_of, webp_of};
use crate::state::Settings;
use crate::testutil::{Answer, TestServer, parse, temp_dir};

fn showing(dir: &std::path::Path) -> TestServer {
    TestServer::with(Settings {
        name: "Test".into(),
        public_url: Some(SITE.into()),
        registration: Registration::Approval,
        home_dir: Some(dir.to_path_buf()),
        ..Settings::default()
    })
}

fn code(body: &[u8]) -> Option<ErrorCode> {
    serde_json::from_slice::<ErrorBody>(body).ok()?.code
}

fn text(answer: Answer) -> String {
    String::from_utf8(answer.body).unwrap()
}

fn holds(bytes: &[u8], what: &[u8]) -> bool {
    bytes.windows(what.len()).any(|window| window == what)
}

#[tokio::test]
async fn an_administrator_gives_the_home_page_its_pictures() {
    let dir = temp_dir("home-shots");
    let server = showing(&dir);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;

    // Before any: the game's own two, as ever.
    let home = text(server.get("/").await);
    assert!(home.contains("<img class=\"shot\" src=\"/img/opening.webp\" srcset="));
    assert!(home.contains("<img class=\"shot\" src=\"/img/velodrome.webp\" srcset="));
    assert!(home.contains("loading=\"lazy\" alt=\"Un cycliste passe la ligne"));
    assert!(!home.contains("data-shots") && !home.contains("{{"));

    // Only an administrator sees the list and adds to it.
    let (status, _) = server.call("GET", "/admin/home/shots", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server
        .call("GET", "/admin/home/shots", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let picture = webp_of(1240, 698, true);
    let refused = server
        .send("POST", "/admin/home/shots", &lea.token, picture.clone())
        .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    let (_, list) = server
        .call("GET", "/admin/home/shots", Some(&admin.token), None)
        .await;
    assert_eq!(parse::<Vec<Shot>>(list), Vec::new());
    // Nor does the game, before anyone is in: it shows its own.
    let (status, list) = server.call("GET", "/home/shots", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<Vec<Shown>>(list), Vec::new());

    // What is no picture of the page's is refused: not a picture, not its
    // size.
    for (path, body) in [
        ("/admin/home/shots", b"<svg/>".to_vec()),
        ("/admin/home/shots", b"\x89PNG\r\n\x1a\n0000".to_vec()),
        ("/admin/home/shots", webp_of(1280, 720, false)),
        ("/admin/home/shots", webp_of(2480, 1396, false)),
    ] {
        let refused = server.send("POST", path, &admin.token, body).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{path}");
        assert_eq!(code(&refused.body), Some(ErrorCode::InvalidPicture));
    }
    assert!(!dir.exists() || std::fs::read_dir(&dir).unwrap().next().is_none());

    // Given: kept with nothing but the picture in it, and served to
    // everyone as the website's own pictures are.
    let added = server
        .send("POST", "/admin/home/shots", &admin.token, picture.clone())
        .await;
    assert_eq!(added.status, StatusCode::CREATED);
    let shot: Shot = serde_json::from_slice(&added.body).unwrap();
    assert_eq!(shot.src, format!("/img/shots/{}.webp", shot.id));
    assert_eq!((shot.large.as_deref(), shot.alts.len()), (None, 0));
    let served = server.get(&shot.src).await;
    assert_eq!(served.status, StatusCode::OK);
    assert_eq!(served.header("content-type"), "image/webp");
    assert_eq!(served.header("x-content-type-options"), "nosniff");
    assert_eq!(served.body, webp_of(1240, 698, false));
    assert!(holds(&picture, b"48.8566") && !holds(&served.body, b"48.8566"));
    assert_eq!(
        std::fs::read(dir.join(format!("{}.webp", shot.id))).unwrap(),
        served.body
    );

    // The page shows it at its opening, and still the velodrome at its
    // close; what it shows is said in the page's own words for now.
    let home = text(server.get("/").await);
    assert!(
        home.contains(&format!(
            "<img class=\"shot\" src=\"{}\" sizes=\"(min-width: 1100px) 570px, 100vw\" \
             width=\"1240\" height=\"698\" alt=\"Une image du jeu Rustine.\">",
            shot.src
        )),
        "{home}"
    );
    assert!(!home.contains("/img/opening.webp") && home.contains("src=\"/img/velodrome.webp\""));
    // The game's Accueil has it from anyone's hands, with nothing of an
    // administrator's: no number, no size, no date.
    let (status, list) = server.call("GET", "/home/shots", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list, json!([{ "src": shot.src }]));
    assert_eq!(parse::<Vec<Shown>>(list)[0].src, shot.src);

    // The same twice as large, of that size only, a JPEG as well.
    let large = format!("/admin/home/shots/{}/large", shot.id);
    let refused = server
        .send("PUT", &large, &admin.token, picture.clone())
        .await;
    assert_eq!(code(&refused.body), Some(ErrorCode::InvalidPicture));
    let refused = server
        .send("PUT", &large, &lea.token, jpeg_of(2480, 1396, true))
        .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    let given = server
        .send("PUT", &large, &admin.token, jpeg_of(2480, 1396, true))
        .await;
    assert_eq!(given.status, StatusCode::OK);
    let shot: Shot = serde_json::from_slice(&given.body).unwrap();
    assert_eq!(shot.large, Some(format!("/img/shots/{}-2x.jpg", shot.id)));
    let served = server.get(shot.large.as_deref().unwrap()).await;
    assert_eq!(served.header("content-type"), "image/jpeg");
    assert_eq!(served.body, jpeg_of(2480, 1396, false));
    // Given again as a WebP: the JPEG serves no more.
    let given = server
        .send("PUT", &large, &admin.token, webp_of(2480, 1396, false))
        .await;
    let shot: Shot = serde_json::from_slice(&given.body).unwrap();
    assert_eq!(shot.large, Some(format!("/img/shots/{}-2x.webp", shot.id)));
    let gone = server.get(&format!("/img/shots/{}-2x.jpg", shot.id)).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    let home = text(server.get("/").await);
    assert!(
        home.contains(&format!(
            "srcset=\"{0} 1240w, /img/shots/{1}-2x.webp 2480w\"",
            shot.src, shot.id
        )),
        "{home}"
    );

    // What it shows, in the languages given: text, never HTML.
    let alt = format!("/admin/home/shots/{}/alt", shot.id);
    let (status, refused) = server
        .call(
            "PUT",
            &alt,
            Some(&admin.token),
            Some(json!({ "alts": { "es": "Hola" } })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        parse::<ErrorBody>(refused).code,
        Some(ErrorCode::InvalidPicture)
    );
    let words = json!({ "alts": { "fr": " Le col <du> \"Firn\"\u{0007} ", "en": "  " } });
    let (status, _) = server
        .call("PUT", &alt, Some(&lea.token), Some(words.clone()))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, said) = server
        .call("PUT", &alt, Some(&admin.token), Some(words))
        .await;
    assert_eq!(status, StatusCode::OK);
    let shot: Shot = parse(said);
    assert_eq!(shot.alts.len(), 1);
    assert_eq!(shot.alts["fr"], "Le col <du> \"Firn\"");
    let home = text(server.get("/fr/").await);
    assert!(
        home.contains("alt=\"Le col &lt;du&gt; &quot;Firn&quot;\""),
        "{home}"
    );
    // A language without words has the page's own.
    let home = text(server.get("/de/").await);
    assert!(home.contains("alt=\"Ein Bild aus dem Spiel Rustine.\""));

    // A second one: the page shows one at its opening and the other at
    // its close, with nothing to change to.
    let added = server
        .send(
            "POST",
            "/admin/home/shots",
            &admin.token,
            jpeg_of(1240, 698, false),
        )
        .await;
    assert_eq!(added.status, StatusCode::CREATED);
    let second: Shot = serde_json::from_slice(&added.body).unwrap();
    assert_eq!(second.src, format!("/img/shots/{}.jpg", second.id));
    assert!(second.id > shot.id);
    let home = text(server.get("/").await);
    assert!(home.contains(&format!("src=\"{}\"", shot.src)), "{home}");
    assert!(home.contains(&format!("src=\"{}\"", second.src)), "{home}");
    assert!(!home.contains("data-shots") && !home.contains("/img/velodrome.webp"));
    // A third: two of them shown, never the same, and all three named
    // at both places for the page's script to change one then the other.
    let added = server
        .send(
            "POST",
            "/admin/home/shots",
            &admin.token,
            webp_of(1240, 698, false),
        )
        .await;
    assert_eq!(added.status, StatusCode::CREATED);
    let extra: Shot = serde_json::from_slice(&added.body).unwrap();
    for _ in 0..8 {
        let home = text(server.get("/").await);
        assert_eq!(home.matches("data-shots").count(), 2);
        let shown: Vec<&str> = home
            .split("<img class=\"shot\" src=\"")
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
            .collect();
        assert_eq!(shown.len(), 2);
        assert_ne!(shown[0], shown[1]);
        let listed = home
            .split("data-shots=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .expect("the pictures of the page");
        for src in [&shot.src, &second.src, &extra.src] {
            assert!(listed.contains(src.as_str()));
        }
    }
    let gone = format!("/admin/home/shots/{}", extra.id);
    let (status, _) = server.call("DELETE", &gone, Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, list) = server
        .call("GET", "/admin/home/shots", Some(&admin.token), None)
        .await;
    assert_eq!(parse::<Vec<Shot>>(list), vec![shot.clone(), second.clone()]);

    // Taken back: its files with it, and once only.
    let one = format!("/admin/home/shots/{}", shot.id);
    let (status, _) = server.call("DELETE", &one, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.call("DELETE", &one, Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.call("DELETE", &one, Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for gone in [shot.src.as_str(), shot.large.as_deref().unwrap()] {
        assert_eq!(server.get(gone).await.status, StatusCode::NOT_FOUND);
    }
    assert!(!dir.join(format!("{}.webp", shot.id)).exists());
    assert!(!dir.join(format!("{}-2x.webp", shot.id)).exists());
    let home = text(server.get("/").await);
    assert!(home.contains(&second.src) && !home.contains("data-shots"));
    // The last one gone: the game's own again. A number never serves
    // twice.
    let other = format!("/admin/home/shots/{}", second.id);
    let (status, _) = server
        .call("DELETE", &other, Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let home = text(server.get("/").await);
    assert!(home.contains("src=\"/img/opening.webp\""));
    let added = server
        .send("POST", "/admin/home/shots", &admin.token, picture.clone())
        .await;
    let third: Shot = serde_json::from_slice(&added.body).unwrap();
    assert!(third.id > second.id);
    let home = text(server.get("/").await);
    assert!(home.contains(&format!("<img class=\"shot\" src=\"{}\" sizes=", third.src)));
    assert!(home.contains("src=\"/img/velodrome.webp\""));

    // The page holds so many, no more.
    for _ in 1..MAX_SHOTS {
        let added = server
            .send("POST", "/admin/home/shots", &admin.token, picture.clone())
            .await;
        assert_eq!(added.status, StatusCode::CREATED);
    }
    let refused = server
        .send("POST", "/admin/home/shots", &admin.token, picture.clone())
        .await;
    assert_eq!(code(&refused.body), Some(ErrorCode::InvalidPicture));

    // What is no picture's name is nothing.
    for path in [
        "/img/shots/",
        "/img/shots/0.webp",
        "/img/shots/999.webp",
        "/img/shots/../rustine.db",
        "/img/shots/1.webp.part",
        &format!("/de/img/shots/{}.webp", third.id),
    ] {
        let answer = server.get(path).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn a_server_that_keeps_no_pictures_shows_the_game_s_own() {
    let server = open_server();
    let admin = server.admin().await;
    let (status, _) = server
        .call("GET", "/admin/home/shots", Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let refused = server
        .send(
            "POST",
            "/admin/home/shots",
            &admin.token,
            webp_of(1240, 698, false),
        )
        .await;
    assert_eq!(refused.status, StatusCode::NOT_FOUND);
    assert_eq!(
        server.get("/img/shots/1.webp").await.status,
        StatusCode::NOT_FOUND
    );
    let home = text(server.get("/").await);
    assert!(home.contains("src=\"/img/opening.webp\""));
    // The game's Accueil shows its own too.
    let (status, list) = server.call("GET", "/home/shots", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<Vec<Shown>>(list), Vec::new());
}
