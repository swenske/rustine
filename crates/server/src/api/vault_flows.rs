//! Vaults as players meet them: made once, its items kept by revision, its
//! key wrapped anew with a new password, locked by a reset until the
//! recovery key opens it again, given up. The server never opens anything:
//! these tests send made-up wrapped keys and envelopes.

use axum::http::StatusCode;
use rustine_net::api::{ErrorCode, Session};
use rustine_net::security::{Event, EventKind};
use rustine_net::vault::{Item, MAX_ITEMS, Vault};
use serde_json::json;

use super::flows::{code, open_server, token_of};
use super::proof_flows::{admin_with_keys, keys, proof};
use crate::testutil::{TestServer, parse};

async fn journal(server: &TestServer, session: &Session) -> Vec<EventKind> {
    let (_, events) = server
        .call("GET", "/me/security", Some(&session.token), None)
        .await;
    parse::<Vec<Event>>(events).iter().map(|e| e.kind).collect()
}

async fn vault(server: &TestServer, session: &Session) -> (StatusCode, Option<Vault>) {
    let (status, vault) = server
        .call("GET", "/me/vault", Some(&session.token), None)
        .await;
    (status, (status == StatusCode::OK).then(|| parse(vault)))
}

async fn put(
    server: &TestServer,
    session: &Session,
    kind: &str,
    revision: i64,
    envelope: &str,
) -> (StatusCode, serde_json::Value) {
    let body = json!({ "revision": revision, "envelope": envelope });
    server
        .call(
            "PUT",
            &format!("/me/vault/items/{kind}"),
            Some(&session.token),
            Some(body),
        )
        .await
}

#[tokio::test]
async fn a_vault_is_made_once_and_keeps_its_items_by_revision() {
    let server = open_server();
    let admin = admin_with_keys(&server).await;
    let (status, _) = vault(&server, &admin).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .call("GET", "/me/vault/items", Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Made: what comes is kept as it came.
    let body = json!({ "by_password": "cGFzc3dvcmQ", "by_recovery": "cmVjb3Zlcnk" });
    let (status, made) = server
        .call("POST", "/me/vault", Some(&admin.token), Some(body.clone()))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let made: Vault = parse(made);
    assert_eq!(
        (made.by_password.as_str(), made.locked),
        ("cGFzc3dvcmQ", false)
    );
    assert_eq!(vault(&server, &admin).await.1, Some(made));
    // Once.
    let (status, answer) = server
        .call("POST", "/me/vault", Some(&admin.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(answer), Some(ErrorCode::VaultExists));
    assert!(
        journal(&server, &admin)
            .await
            .contains(&EventKind::VaultCreated)
    );

    // An item, by revision: a computer that read an older one is told.
    let (status, item) = put(&server, &admin, "profile", 0, "c2VhbGVk").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<Item>(item).revision, 1);
    let (status, answer) = put(&server, &admin, "profile", 0, "b3RoZXI").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(answer), Some(ErrorCode::StaleRevision));
    let (status, item) = put(&server, &admin, "profile", 1, "bmV3ZXI").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<Item>(item).revision, 2);
    let (_, items) = server
        .call("GET", "/me/vault/items", Some(&admin.token), None)
        .await;
    let items: Vec<Item> = parse(items);
    assert_eq!(items.len(), 1);
    assert_eq!(
        (items[0].kind.as_str(), items[0].envelope.as_str()),
        ("profile", "bmV3ZXI")
    );

    // What is not an item is refused.
    for (kind, envelope) in [
        ("Profile", "YQ"),
        ("a/b", "YQ"),
        ("profile2", "not base64!"),
        ("profile2", ""),
    ] {
        let (status, answer) = put(&server, &admin, kind, 0, envelope).await;
        assert!(
            status == StatusCode::BAD_REQUEST || status == StatusCode::NOT_FOUND,
            "{kind}"
        );
        if status == StatusCode::BAD_REQUEST {
            assert_eq!(code(answer), Some(ErrorCode::InvalidVault));
        }
    }
    let (status, _) = put(&server, &admin, "big", 0, &"A".repeat(32 * 1024 + 4)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // As many as it may.
    for n in 1..MAX_ITEMS {
        let kind = format!("k{}", "a".repeat(n));
        let (status, _) = put(&server, &admin, &kind[..kind.len().min(32)], 0, "YQ").await;
        assert_eq!(status, StatusCode::OK, "{n}");
    }
    let (status, _) = put(&server, &admin, "one_too_many", 0, "YQ").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_account_that_takes_its_password_has_no_vault() {
    let server = open_server();
    let admin = server.admin().await;
    let body = json!({ "by_password": "cGFzc3dvcmQ", "by_recovery": "cmVjb3Zlcnk" });
    let (status, answer) = server
        .call("POST", "/me/vault", Some(&admin.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(answer), Some(ErrorCode::UpdateRequired));
}

#[tokio::test]
async fn a_new_password_wraps_the_key_a_reset_locks_it() {
    let server = open_server();
    let admin = admin_with_keys(&server).await;
    let body = json!({ "by_password": "b2xk", "by_recovery": "cmVjb3Zlcnk" });
    server
        .call("POST", "/me/vault", Some(&admin.token), Some(body))
        .await;
    put(&server, &admin, "profile", 0, "c2VhbGVk").await;

    // A new password with the key wrapped by it: open still.
    let body =
        json!({ "current_proof": proof('s'), "new_password": keys('t'), "by_password": "bmV3" });
    let (status, _) = server
        .call("POST", "/me/password", Some(&admin.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let now = vault(&server, &admin).await.1.unwrap();
    assert_eq!((now.by_password.as_str(), now.locked), ("bmV3", false));

    // Without: locked, the recovery key's wrapping kept, the items too.
    let body = json!({ "current_proof": proof('t'), "new_password": keys('u') });
    let (status, _) = server
        .call("POST", "/me/password", Some(&admin.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let now = vault(&server, &admin).await.1.unwrap();
    assert!(now.locked);
    assert_eq!(now.by_recovery, "cmVjb3Zlcnk");
    assert!(
        journal(&server, &admin)
            .await
            .contains(&EventKind::VaultLocked)
    );

    // The recovery key opened it: wrapped by the password again.
    let body = json!({ "by_password": "YWdhaW4" });
    let (status, _) = server
        .call("POST", "/me/vault/recover", Some(&admin.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let now = vault(&server, &admin).await.1.unwrap();
    assert_eq!((now.by_password.as_str(), now.locked), ("YWdhaW4", false));
    assert!(
        journal(&server, &admin)
            .await
            .contains(&EventKind::VaultUnlocked)
    );
    server.new_mails();

    // A reset knows nothing of the key: locked.
    let (status, _) = server
        .call(
            "POST",
            "/password/forgot",
            None,
            Some(json!({ "email": "seb@example.org" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let token = token_of(&server.new_mails()[0]);
    let body = json!({ "token": token, "new_password": keys('v') });
    let (status, _) = server
        .call("POST", "/password/reset", None, Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, answer) = server
        .call(
            "POST",
            "/sign-in",
            None,
            Some(json!({ "username": "seb", "proof": proof('v') })),
        )
        .await;
    let session: Session = parse(answer);
    let now = vault(&server, &session).await.1.unwrap();
    assert!(now.locked);
    let (_, items) = server
        .call("GET", "/me/vault/items", Some(&session.token), None)
        .await;
    assert_eq!(parse::<Vec<Item>>(items).len(), 1, "nothing lost");
}

#[tokio::test]
async fn a_new_recovery_key_and_a_vault_given_up_are_mailed() {
    let server = open_server();
    let admin = admin_with_keys(&server).await;
    let body = json!({ "by_password": "b2xk", "by_recovery": "cmVjb3Zlcnk" });
    server
        .call("POST", "/me/vault", Some(&admin.token), Some(body))
        .await;
    put(&server, &admin, "profile", 0, "c2VhbGVk").await;
    server.new_mails();

    let body = json!({ "by_recovery": "bmV3IHJlY292ZXJ5" });
    let (status, _) = server
        .call("PUT", "/me/vault/recovery", Some(&admin.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        vault(&server, &admin).await.1.unwrap().by_recovery,
        "bmV3IHJlY292ZXJ5"
    );
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert!(
        mails[0].subject.contains("clé de récupération"),
        "{}",
        mails[0].subject
    );

    let (status, _) = server
        .call("DELETE", "/me/vault", Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(vault(&server, &admin).await.0, StatusCode::NOT_FOUND);
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert!(
        mails[0].subject.contains("effacées"),
        "{}",
        mails[0].subject
    );
    let kinds = journal(&server, &admin).await;
    assert!(
        kinds.contains(&EventKind::RecoveryKeyRenewed) && kinds.contains(&EventKind::VaultDeleted)
    );
    // Made again, empty.
    let body = json!({ "by_password": "b2xk", "by_recovery": "cmVjb3Zlcnk" });
    let (status, _) = server
        .call("POST", "/me/vault", Some(&admin.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, items) = server
        .call("GET", "/me/vault/items", Some(&admin.token), None)
        .await;
    assert!(parse::<Vec<Item>>(items).is_empty());
}
