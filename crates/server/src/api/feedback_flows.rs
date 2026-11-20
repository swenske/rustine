//! What players tell the administrators, as both meet it: a game sends a
//! problem or a comment, the administrators are mailed and read it on the
//! website.

use axum::http::StatusCode;
use rustine_net::api::{ErrorCode, ServerInfo};
use rustine_net::feedback::{Report, ReportKind};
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

    // A comment, from the website's session as well.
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
}
