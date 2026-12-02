//! What the server mails its administrators as such: what each version
//! changes for whoever runs it, turned off and on again from the
//! administration's page.

use axum::http::StatusCode;
use rustine_net::api::AdminMails;
use serde_json::json;

use super::flows::open_server;
use crate::db;
use crate::testutil::parse;

/// 2026-11-16, a Monday, at 07:00 UTC.
const MONDAY: i64 = 1_794_812_400;
const DAY_S: i64 = 86_400;
const WEEK_S: i64 = 7 * DAY_S;

#[tokio::test]
async fn an_administrator_turns_the_administrators_letter_off_and_on() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    server.new_mails();
    server
        .state
        .db()
        .execute("UPDATE users SET created_at = ?1", [MONDAY - 30 * DAY_S])
        .unwrap();

    // Wanted at first; a player has no such thing.
    let (status, mails) = server
        .call("GET", "/admin/mails", Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<AdminMails>(mails).news, Some(true));
    for method in ["GET", "PUT"] {
        let (status, _) = server
            .call(
                method,
                "/admin/mails",
                Some(&lea.token),
                Some(json!({ "news": false })),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method}");
    }

    // Turned off: nothing on the Monday after a version that says
    // something to the administrators, whatever the players hear.
    let (status, mails) = server
        .call(
            "PUT",
            "/admin/mails",
            Some(&admin.token),
            Some(json!({ "news": false })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<AdminMails>(mails).news, Some(false));
    // A change that says nothing changes nothing.
    let (status, mails) = server
        .call("PUT", "/admin/mails", Some(&admin.token), Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<AdminMails>(mails).news, Some(false));
    db::keep_release(
        &server.state.db(),
        "0.60.0",
        r#"{"fr":"🚴 Des virages\n🛠️ Une variable de plus"}"#,
        MONDAY + DAY_S,
    )
    .unwrap();
    crate::news::run(&server.state, MONDAY + WEEK_S).unwrap();
    let mails = server.new_mails();
    assert_eq!(mails.len(), 2);
    assert!(
        mails
            .iter()
            .all(|mail| mail.body.contains("🚴 Des virages") && !mail.body.contains("🛠"))
    );

    // On again: the next version's lines come, and only them.
    let (status, mails) = server
        .call(
            "PUT",
            "/admin/mails",
            Some(&admin.token),
            Some(json!({ "news": true })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<AdminMails>(mails).news, Some(true));
    db::keep_release(
        &server.state.db(),
        "0.61.0",
        r#"{"fr":"🛠️ Les sauvegardes, ailleurs"}"#,
        MONDAY + WEEK_S + DAY_S,
    )
    .unwrap();
    crate::news::run(&server.state, MONDAY + 2 * WEEK_S).unwrap();
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "seb@example.org");
    assert!(
        mails[0].subject.contains("administrateurs"),
        "{}",
        mails[0].subject
    );
    assert!(
        mails[0].body.contains("🛠️ Les sauvegardes, ailleurs"),
        "{}",
        mails[0].body
    );
    assert!(!mails[0].body.contains("Une variable"), "{}", mails[0].body);
    assert!(
        mails[0].body.contains("/fr/admin#mails"),
        "{}",
        mails[0].body
    );
}
