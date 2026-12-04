//! What players tell the administrators, as both meet it: a game sends a
//! problem, a comment, or what it saw wrong on a route with its picture,
//! the administrators are mailed and read it on the website, and answer;
//! its sender reads it again.

use axum::http::StatusCode;
use rustine_net::api::{AdminWaiting, ErrorCode, ServerInfo};
use rustine_net::feedback::{MAX_PICTURE_BYTES, OwnReport, Report, ReportKind, ReportStatus, Sent};
use serde_json::json;

use super::flows::{PASSWORD, SITE, code, open_server};
use crate::testutil::parse;

#[tokio::test]
async fn a_problem_and_a_comment_reach_the_administrators() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;

    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).feedback);

    // Only a member tells the administrators anything.
    let comment = json!({ "kind": "comment", "text": "Super jeu !\nMerci.", "version": "0.49.0" });
    let (status, _) = server
        .call("POST", "/feedback", None, Some(comment.clone()))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // A problem the game met, with the end of its log.
    let log = "INFO la course commence\nPANIC: index out of bounds\n";
    let problem = json!({
        "kind": "problem",
        "version": "0.49.0",
        "system": "Windows 11 · Vulkan",
        "route": "Route des Crêtes",
        "problem": "panicked at crates/game/src/roundabout.rs:120: index out of bounds\nstack…",
        "log": log,
    });
    let (status, _) = server
        .call("POST", "/feedback", Some(&lea.token), Some(problem))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1, "one mail for the one administrator");
    assert_eq!(mails[0].to, "seb@example.org");
    assert!(mails[0].subject.contains("lea"), "{}", mails[0].subject);
    assert!(
        mails[0]
            .body
            .contains("roundabout.rs:120: index out of bounds"),
        "{}",
        mails[0].body
    );
    assert!(!mails[0].body.contains("stack…"), "only the first line");
    assert!(mails[0].body.contains(&format!("{SITE}/fr/admin#feedback")));

    // A comment, from the website's session as well (a service to link,
    // proposed from the account's page): whatever the page says of a
    // game's version and a system, it is kept as the website's.
    let comment = json!({
        "kind": "comment", "text": "Super jeu !\nMerci.", "version": "9.9.9", "system": "Windows 11",
    });
    let answer = server
        .request(
            "POST",
            "/api/v1/web/login",
            &[("origin", SITE)],
            Some(json!({ "username": "lea", "password": PASSWORD })),
        )
        .await;
    let cookie = answer
        .header("set-cookie")
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let answer = server
        .request(
            "POST",
            "/api/v1/feedback",
            &[("cookie", cookie.as_str()), ("origin", SITE)],
            Some(comment),
        )
        .await;
    assert_eq!(answer.status, StatusCode::CREATED);
    let mails = server.new_mails();
    assert!(
        mails[0].body.contains("Super jeu !\nMerci."),
        "{}",
        mails[0].body
    );
    assert!(mails[0].body.contains("(version web)"), "{}", mails[0].body);

    // Nothing said is no report, and a kind the server does not know
    // neither.
    for empty in [
        json!({ "kind": "comment", "text": "  \n ", "version": "0.49.0" }),
        json!({ "kind": "problem", "version": "0.49.0" }),
        json!({ "kind": "idea", "text": "Des pistes !", "version": "0.49.0" }),
    ] {
        let (status, err) = server
            .call("POST", "/feedback", Some(&lea.token), Some(empty))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(code(err), Some(ErrorCode::InvalidReport));
    }
    assert!(server.new_mails().is_empty());

    // Only an administrator reads them: the latest first, without logs.
    let (status, _) = server
        .call("GET", "/admin/feedback", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, list) = server
        .call("GET", "/admin/feedback", Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let list: Vec<Report> = parse(list);
    assert_eq!(list.len(), 2);
    let (comment, problem) = (&list[0], &list[1]);
    assert_eq!(comment.kind, ReportKind::Comment);
    assert_eq!(comment.text, "Super jeu !\nMerci.");
    assert_eq!(
        (comment.version.as_str(), comment.system.as_str()),
        ("web", "")
    );
    assert!(!comment.has_log);
    assert_eq!(problem.kind, ReportKind::Problem);
    assert_eq!(problem.from.username, "lea");
    assert_eq!(problem.route.as_deref(), Some("Route des Crêtes"));
    assert_eq!(problem.system, "Windows 11 · Vulkan");
    assert!(problem.has_log && problem.log.is_none());

    // One, with its log; dealt with; forgotten.
    let path = format!("/admin/feedback/{}", problem.id);
    let (status, one) = server.call("GET", &path, Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<Report>(one).log.as_deref(), Some(log.trim()));
    let (status, _) = server
        .call("POST", &format!("{path}/done"), Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, list) = server
        .call("GET", "/admin/feedback", Some(&admin.token), None)
        .await;
    assert!(parse::<Vec<Report>>(list)[1].done);
    let (status, _) = server.call("DELETE", &path, Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.call("GET", &path, Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A deleted account takes its reports along.
    let id = server.id_of(&admin, "lea").await;
    let (status, _) = server
        .call(
            "DELETE",
            &format!("/admin/users/{id}"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, list) = server
        .call("GET", "/admin/feedback", Some(&admin.token), None)
        .await;
    assert!(parse::<Vec<Report>>(list).is_empty());
}

/// A JPEG's first bytes, and something of a picture after them.
fn jpeg() -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10];
    bytes.extend(b"JFIF\0 un peu de photo".iter());
    bytes
}

#[tokio::test]
async fn a_route_s_problem_comes_with_its_picture_and_is_answered() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    server.new_mails();

    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).route_reports);

    // Seen from the photo mode: what is wrong, where, and how it looked.
    let seen = json!({
        "kind": "route",
        "text": "Un arbre pousse au milieu de la route.",
        "version": "0.73.0",
        "system": "Linux · llvmpipe",
        "route": "Tour du lac",
        "place": {
            "road_m": 12345.6, "length_m": 24600.0,
            "rider": [45.123456, 5.654321], "camera": [45.1235, 5.6542],
            "looked_at": [45.1234, 5.6543],
            "eye": [10.0, 3.5, -4.0], "target": [12.0, 1.0, -8.0],
            "focal_mm": 35.0, "hour": 14.5, "weather": "fine", "season": "summer"
        },
        // A log or a stack goes with a problem of the game, not this.
        "problem": "une pile",
    });
    let (status, sent) = server
        .call("POST", "/feedback", Some(&lea.token), Some(seen))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = parse::<Sent>(sent).id;
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert!(
        mails[0].subject.contains("Tour du lac"),
        "{}",
        mails[0].subject
    );
    assert!(mails[0].body.contains("km 12.35"), "{}", mails[0].body);
    assert!(mails[0].body.contains("Un arbre pousse"));

    // Nothing to say is no report.
    let (status, err) = server
        .call(
            "POST",
            "/feedback",
            Some(&lea.token),
            Some(json!({ "kind": "route", "text": " ", "version": "0.73.0" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(err), Some(ErrorCode::InvalidReport));

    // Its picture, from its sender only, a picture only, once.
    let path = format!("/feedback/{id}/picture");
    let answer = server.send("PUT", &path, &tom.token, jpeg()).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    let answer = server
        .send("PUT", &path, &lea.token, b"<svg onload=alert(1)>".to_vec())
        .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    let answer = server.send("PUT", &path, &lea.token, jpeg()).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    let answer = server.send("PUT", &path, &lea.token, jpeg()).await;
    assert_eq!(answer.status, StatusCode::CONFLICT);
    let too_large = [jpeg(), vec![0; MAX_PICTURE_BYTES]].concat();
    let answer = server
        .send("PUT", "/feedback/9999/picture", &lea.token, too_large)
        .await;
    assert_ne!(answer.status, StatusCode::NO_CONTENT);

    // The administrators read where it was and see it.
    let (_, list) = server
        .call("GET", "/admin/feedback", Some(&admin.token), None)
        .await;
    let report = parse::<Vec<Report>>(list).remove(0);
    assert_eq!(report.kind, ReportKind::Route);
    assert_eq!(report.status, ReportStatus::Received);
    assert!(report.has_picture && !report.has_log && report.problem.is_none());
    let place = report.place.expect("its place");
    assert_eq!(place.road_m, 12345.6);
    assert_eq!(place.looked_at, Some([45.1234, 5.6543]));
    assert_eq!((place.weather.as_str(), place.focal_mm), ("fine", 35.0));
    let picture = format!("/api/v1/admin/feedback/{id}/picture");
    let bearer = |token: &str| format!("Bearer {token}");
    let answer = server
        .request(
            "GET",
            &picture,
            &[("authorization", &bearer(&admin.token))],
            None,
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.header("content-type"), "image/jpeg");
    assert_eq!(answer.header("x-content-type-options"), "nosniff");
    assert_eq!(answer.body, jpeg());
    let answer = server
        .request(
            "GET",
            &picture,
            &[("authorization", &bearer(&lea.token))],
            None,
        )
        .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);

    // Its sender reads it again, and sees its picture; nobody else.
    let (status, mine) = server
        .call("GET", "/me/feedback", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let mine: Vec<OwnReport> = parse(mine);
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].road_m, Some(12345.6));
    assert_eq!(mine[0].route.as_deref(), Some("Tour du lac"));
    assert!(mine[0].has_picture && mine[0].answer.is_none());
    let (_, theirs) = server
        .call("GET", "/me/feedback", Some(&tom.token), None)
        .await;
    assert!(parse::<Vec<OwnReport>>(theirs).is_empty());
    let own = format!("/api/v1/me/feedback/{id}/picture");
    let answer = server
        .request("GET", &own, &[("authorization", &bearer(&lea.token))], None)
        .await;
    assert_eq!((answer.status, answer.body), (StatusCode::OK, jpeg()));
    let answer = server
        .request("GET", &own, &[("authorization", &bearer(&tom.token))], None)
        .await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);

    // An administrator says where it stands, with a word: its sender is
    // told, in their language, and reads it on their account.
    let answer_path = format!("/admin/feedback/{id}/answer");
    let (status, _) = server
        .call(
            "POST",
            &answer_path,
            Some(&lea.token),
            Some(json!({ "status": "done" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, answered) = server
        .call(
            "POST",
            &answer_path,
            Some(&admin.token),
            Some(json!({ "status": "in_progress", "answer": " Je regarde ce virage.\n " })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let answered: Report = parse(answered);
    assert_eq!(answered.status, ReportStatus::InProgress);
    assert!(!answered.done);
    assert_eq!(answered.answer.as_deref(), Some("Je regarde ce virage."));
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");
    assert!(
        mails[0]
            .body
            .contains("Un arbre pousse au milieu de la route.")
    );
    assert!(
        mails[0].body.contains("ils s'en occupent"),
        "{}",
        mails[0].body
    );
    assert!(mails[0].body.contains("Je regarde ce virage."));
    assert!(mails[0].body.contains(&format!("{SITE}/fr/compte#reports")));
    let (_, mine) = server
        .call("GET", "/me/feedback", Some(&lea.token), None)
        .await;
    let mine: Vec<OwnReport> = parse(mine);
    assert_eq!(mine[0].status, ReportStatus::InProgress);
    assert_eq!(mine[0].answer.as_deref(), Some("Je regarde ce virage."));
    assert!(mine[0].answered_at.is_some());

    // Done, without a word: the word before is taken back.
    let (_, answered) = server
        .call(
            "POST",
            &answer_path,
            Some(&admin.token),
            Some(json!({ "status": "done" })),
        )
        .await;
    let answered: Report = parse(answered);
    assert!(answered.done && answered.answer.is_none());
    assert!(server.new_mails()[0].body.contains("c'est fait"));
    // A status this server does not know, or a report that is not, no.
    let (status, _) = server
        .call(
            "POST",
            &answer_path,
            Some(&admin.token),
            Some(json!({ "status": "lost" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .call(
            "POST",
            "/admin/feedback/9999/answer",
            Some(&admin.token),
            Some(json!({ "status": "done" })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(server.new_mails().is_empty());

    // A report of the old kind, marked done as before, reads as done.
    let comment = json!({ "kind": "comment", "text": "Merci !", "version": "0.49.0" });
    let (_, sent) = server
        .call("POST", "/feedback", Some(&tom.token), Some(comment))
        .await;
    let comment = parse::<Sent>(sent).id;
    server
        .call(
            "POST",
            &format!("/admin/feedback/{comment}/done"),
            Some(&admin.token),
            None,
        )
        .await;
    let (_, theirs) = server
        .call("GET", "/me/feedback", Some(&tom.token), None)
        .await;
    assert_eq!(
        parse::<Vec<OwnReport>>(theirs)[0].status,
        ReportStatus::Done
    );

    // A deleted report takes its picture along.
    server
        .call(
            "DELETE",
            &format!("/admin/feedback/{id}"),
            Some(&admin.token),
            None,
        )
        .await;
    let answer = server
        .request(
            "GET",
            &picture,
            &[("authorization", &bearer(&admin.token))],
            None,
        )
        .await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_game_that_keeps_reporting_is_held_back() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let comment = json!({ "kind": "comment", "text": "Encore moi.", "version": "0.49.0" });
    for _ in 0..10 {
        let (status, _) = server
            .call("POST", "/feedback", Some(&lea.token), Some(comment.clone()))
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let (status, err) = server
        .call("POST", "/feedback", Some(&lea.token), Some(comment))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(code(err), Some(ErrorCode::RateLimited));
    assert_eq!(server.new_mails().len(), 10);
    // The problems a player finds on a route are counted apart: more of
    // them in an hour.
    let route = json!({ "kind": "route", "text": "Un arbre sur la route.", "version": "0.74.0",
                        "route": "Le grand tour", "place": { "road_m": 1200.0, "length_m": 30000.0 } });
    for _ in 0..30 {
        let (status, _) = server
            .call("POST", "/feedback", Some(&lea.token), Some(route.clone()))
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let (status, _) = server
        .call("POST", "/feedback", Some(&lea.token), Some(route))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn an_administrator_is_not_mailed_of_their_own_report() {
    let server = open_server();
    let admin = server.admin().await;
    let comment = json!({ "kind": "comment", "text": "Note pour moi.", "version": "0.74.0" });
    let (status, _) = server
        .call("POST", "/feedback", Some(&admin.token), Some(comment))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(server.new_mails().is_empty());
}

/// What waits for an administrator, counted.
async fn waiting(server: &crate::testutil::TestServer, token: &str) -> AdminWaiting {
    let (status, body) = server
        .call("GET", "/admin/waiting", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    parse(body)
}

#[tokio::test]
async fn the_administrators_hear_what_waits_for_them() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).admin_waiting);
    assert_eq!(
        waiting(&server, &admin.token).await,
        AdminWaiting::default()
    );
    // An administrator's, only.
    let (status, _) = server
        .call("GET", "/admin/waiting", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // An account asked for: counted once its address is verified.
    let (status, _) = server.register("max", "max@example.org").await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(waiting(&server, &admin.token).await.accounts, 0);
    let token = super::flows::token_of(&server.new_mails()[0]);
    let (status, _) = server
        .call(
            "POST",
            "/email/verify",
            None,
            Some(json!({ "token": token })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let max = server.id_of(&admin, "max").await;
    let now = waiting(&server, &admin.token).await;
    assert_eq!((now.accounts, now.newest_account), (1, Some(max)));

    // A report: counted until an administrator says something of it.
    let comment = json!({ "kind": "comment", "text": "Merci !", "version": "0.92.0" });
    let (status, sent) = server
        .call("POST", "/feedback", Some(&lea.token), Some(comment))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let report = parse::<Sent>(sent).id;
    server.new_mails();
    let now = waiting(&server, &admin.token).await;
    assert_eq!((now.reports, now.newest_report), (1, Some(report)));
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/feedback/{report}/answer"),
            Some(&admin.token),
            Some(json!({ "status": "in_progress" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/users/{max}/approve"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let now = waiting(&server, &admin.token).await;
    assert_eq!((now.accounts, now.reports), (0, 0));
}
