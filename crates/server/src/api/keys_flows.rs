//! The API keys, as an administrator and their tool meet them: made on
//! the admin page and shown once, the key reads and answers the players'
//! reports and does nothing else, and taken back it does nothing at all.

use axum::http::StatusCode;
use rustine_net::api::ErrorCode;
use rustine_net::feedback::Report;
use rustine_net::keys::{ApiKey, KEY_PREFIX, MadeKey, Scope};
use rustine_net::security::{Event, EventKind};
use rustine_net::social::RidingCount;
use serde_json::json;

use super::flows::{code, heard, open_server, ride_on, say};
use super::push_flows::follow;
use crate::testutil::parse;

#[tokio::test]
async fn a_key_reads_and_answers_the_reports_and_nothing_else() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    server.new_mails();

    // A player makes no key; an administrator does, with a name.
    let ask = json!({ "name": "Outils de Claude", "scope": "feedback" });
    let (status, _) = server
        .call("POST", "/admin/keys", Some(&lea.token), Some(ask.clone()))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, err) = server
        .call(
            "POST",
            "/admin/keys",
            Some(&admin.token),
            Some(json!({ "name": " ", "scope": "feedback" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(err), Some(ErrorCode::InvalidKey));
    let (status, made) = server
        .call("POST", "/admin/keys", Some(&admin.token), Some(ask))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let made: MadeKey = parse(made);
    assert!(made.api_key.starts_with(KEY_PREFIX));
    // Listed without itself, and its making in its maker's journal and
    // mailed to them.
    let (_, keys) = server
        .call("GET", "/admin/keys", Some(&admin.token), None)
        .await;
    let keys: Vec<ApiKey> = parse(keys);
    assert_eq!(keys.len(), 1);
    assert_eq!(
        (keys[0].name.as_str(), keys[0].scope),
        ("Outils de Claude", Scope::Feedback)
    );
    assert!(keys[0].used_at.is_none());
    assert!(
        !serde_json::to_string(&keys)
            .unwrap()
            .contains(&made.api_key)
    );
    let (_, journal) = server
        .call("GET", "/me/security", Some(&admin.token), None)
        .await;
    let journal: Vec<Event> = parse(journal);
    assert_eq!(journal[0].kind, EventKind::ApiKeyCreated);
    assert_eq!(server.new_mails().len(), 1);

    // A report to read.
    let (status, _) = server
        .call(
            "POST",
            "/feedback",
            Some(&lea.token),
            Some(json!({ "kind": "comment", "text": "Super !", "version": "0.74.0" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    server.new_mails();
    let key = Some(made.api_key.as_str());
    let (status, reports) = server.call("GET", "/admin/feedback", key, None).await;
    assert_eq!(status, StatusCode::OK);
    let reports: Vec<Report> = parse(reports);
    assert_eq!(reports.len(), 1);
    let id = reports[0].id;
    let (status, _) = server
        .call("GET", &format!("/admin/feedback/{id}"), key, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    // Answered by the key: its sender is told.
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/feedback/{id}/answer"),
            key,
            Some(json!({ "status": "done", "answer": "Merci !" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(server.new_mails().len(), 1);
    // Its use is seen.
    let (_, keys) = server
        .call("GET", "/admin/keys", Some(&admin.token), None)
        .await;
    assert!(parse::<Vec<ApiKey>>(keys)[0].used_at.is_some());

    // Nothing else: no report deleted, no key made or listed, no account.
    for (method, path) in [
        ("DELETE", format!("/admin/feedback/{id}")),
        ("GET", "/admin/keys".to_string()),
        ("GET", "/admin/users".to_string()),
        ("GET", "/me".to_string()),
    ] {
        let (status, _) = server.call(method, &path, key, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
    }

    // Taken back, it reads nothing; the journal says so.
    let (status, _) = server
        .call(
            "DELETE",
            &format!("/admin/keys/{}", made.id),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.call("GET", "/admin/feedback", key, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, journal) = server
        .call("GET", "/me/security", Some(&admin.token), None)
        .await;
    assert_eq!(
        parse::<Vec<Event>>(journal)[0].kind,
        EventKind::ApiKeyRevoked
    );
}

#[tokio::test]
async fn a_key_is_worth_what_its_maker_is() {
    let server = open_server();
    let admin = server.admin().await;
    let other = server.player(&admin, "tom").await;
    // Tom made an administrator, makes a key, and is one no more.
    let tom_id: i64 = server
        .state
        .db()
        .query_row("SELECT id FROM users WHERE username = 'tom'", [], |r| {
            r.get(0)
        })
        .unwrap();
    server
        .state
        .db()
        .execute("UPDATE users SET is_admin = 1 WHERE id = ?1", [tom_id])
        .unwrap();
    let (status, made) = server
        .call(
            "POST",
            "/admin/keys",
            Some(&other.token),
            Some(json!({ "name": "Le script de Tom", "scope": "feedback" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let made: MadeKey = parse(made);
    let key = Some(made.api_key.as_str());
    let (status, _) = server.call("GET", "/admin/feedback", key, None).await;
    assert_eq!(status, StatusCode::OK);
    server
        .state
        .db()
        .execute("UPDATE users SET is_admin = 0 WHERE id = ?1", [tom_id])
        .unwrap();
    let (status, _) = server.call("GET", "/admin/feedback", key, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // A scope this server does not know makes no key.
    let (status, err) = server
        .call(
            "POST",
            "/admin/keys",
            Some(&admin.token),
            Some(json!({ "name": "Tout", "scope": "everything" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(err), Some(ErrorCode::InvalidKey));
}

#[tokio::test]
async fn a_key_counts_who_rides_and_names_only_those_its_maker_follows() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    follow(&server, &admin, &lea).await;
    let mut keys = Vec::new();
    for scope in ["riding", "feedback"] {
        let ask = json!({ "name": scope, "scope": scope });
        let (status, made) = server
            .call("POST", "/admin/keys", Some(&admin.token), Some(ask))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        keys.push(parse::<MadeKey>(made).api_key);
    }
    let key = Some(keys[0].as_str());
    let (status, nobody) = server.call("GET", "/admin/riding", key, None).await;
    assert_eq!(status, StatusCode::OK);
    let nobody: RidingCount = parse(nobody);
    assert_eq!((nobody.riders, nobody.known.len()), (0, 0));

    // Léa, whom the administrator follows, and Tom, whom they do not.
    let addr = server.listen().await;
    let mut sockets = Vec::new();
    for rider in [&lea, &tom] {
        let bearer = format!("Bearer {}", rider.token);
        let mut socket = ride_on(addr, "", &[("authorization", &bearer)])
            .await
            .unwrap();
        heard(&mut socket, |_| true).await;
        say(&mut socket, 420.0).await;
        sockets.push(socket);
    }
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let (_, riding) = server.call("GET", "/admin/riding", key, None).await;
    let riding: RidingCount = parse(riding);
    assert_eq!(riding.riders, 2);
    assert_eq!(riding.known.len(), 1);
    assert_eq!(riding.known[0].rider.username, "lea");

    // That key opens nothing else, and no other key nor a player this.
    for path in ["/admin/feedback", "/admin/proposals", "/social/riding"] {
        let (status, _) = server.call("GET", path, key, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }
    let (status, _) = server
        .call("GET", "/admin/riding", Some(&keys[1]), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server
        .call("GET", "/admin/riding", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
