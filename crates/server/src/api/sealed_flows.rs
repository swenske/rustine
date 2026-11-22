//! Rides kept sealed in their rider's vault (`rustine_net::vault`): what
//! the server works out of a ride as it comes, then keeps only its seal;
//! a game too old to open one told so; rides kept before sealed again once
//! the server needs them no more. The server never opens a seal: these
//! tests send made-up ones.

use axum::http::StatusCode;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rustine_net::activity::{ActivityDetail, ActivitySummary};
use rustine_net::api::ErrorCode;
use serde_json::json;

use super::flows::{code, open_server, ride, sent};
use crate::testutil::parse;

#[tokio::test]
async fn a_sealed_ride_is_kept_sealed_and_given_back_so() {
    let server = open_server();
    let admin = server.admin().await;
    let mut new = ride(1, crate::db::now() - 3600, 300);
    let envelope = URL_SAFE_NO_PAD.encode([1u8; 80]);
    new.sealed = Some(envelope.clone());
    let (status, kept) = server
        .call("POST", "/activities", Some(&admin.token), sent(&new))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let kept: ActivitySummary = parse(kept);
    // What it adds up to, worked out as it came.
    assert!(kept.sealed);
    assert_eq!((kept.elapsed_s, kept.avg_power_w), (300, Some(200)));
    let path = format!("/activities/{}", kept.id);

    // A game that does not open seals is told to update.
    let (status, answer) = server.call("GET", &path, Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(answer), Some(ErrorCode::UpdateRequired));
    let (status, _) = server
        .call("GET", &format!("{path}/fit"), Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // One that does gets the seal, and the ride's own name.
    let (status, detail) = server
        .call("GET", &format!("{path}?sealed=1"), Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let detail: ActivityDetail = parse(detail);
    assert_eq!(detail.seal.as_deref(), Some(envelope.as_str()));
    assert_eq!(detail.client_id.as_deref(), Some(new.id.as_str()));
    assert!(detail.samples.distance_dm.is_empty());
    // Nothing as it came is left.
    let copies: i64 = server
        .state
        .db()
        .query_row("SELECT COUNT(*) FROM clear_samples", [], |r| r.get(0))
        .unwrap();
    assert_eq!(copies, 0);

    // What is not a seal is refused.
    let mut odd = ride(2, crate::db::now() - 3000, 300);
    odd.sealed = Some("not base64!".into());
    let (status, _) = server
        .call("POST", "/activities", Some(&admin.token), sent(&odd))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_ride_kept_before_is_sealed_again_once_it_is_needed_no_more() {
    let server = open_server();
    let admin = server.admin().await;
    // On a route the server knows nothing of yet: it may still go on its
    // board, so it stays as it came.
    let (_, waiting) = server
        .call(
            "POST",
            "/activities",
            Some(&admin.token),
            sent(&ride(1, crate::db::now() - 7200, 300)),
        )
        .await;
    let waiting: ActivitySummary = parse(waiting);
    // On the velodrome: nothing more to work out.
    let mut track = ride(2, crate::db::now() - 3600, 300);
    track.route = None;
    let (_, kept) = server
        .call("POST", "/activities", Some(&admin.token), sent(&track))
        .await;
    let kept: ActivitySummary = parse(kept);
    assert!(!kept.sealed);
    let path = format!("/activities/{}", kept.id);
    let (_, detail) = server.call("GET", &path, Some(&admin.token), None).await;
    let detail: ActivityDetail = parse(detail);
    assert_eq!(detail.client_id.as_deref(), Some(track.id.as_str()));
    let digest = URL_SAFE_NO_PAD.encode(detail.samples.digest());
    let envelope = URL_SAFE_NO_PAD.encode([2u8; 80]);

    // Not the samples kept: refused.
    let wrong = URL_SAFE_NO_PAD.encode([0u8; 32]);
    let body = json!({ "sealed": envelope, "digest": wrong });
    let (status, _) = server
        .call(
            "PUT",
            &format!("{path}/sealed"),
            Some(&admin.token),
            Some(body),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Still needed as it came: refused.
    let body = json!({ "sealed": envelope, "digest": digest });
    let waiting_path = format!("/activities/{}/sealed", waiting.id);
    let (status, answer) = server
        .call("PUT", &waiting_path, Some(&admin.token), Some(body.clone()))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(answer), Some(ErrorCode::StaleRevision));
    // Sealed: what it was goes.
    let (status, _) = server
        .call(
            "PUT",
            &format!("{path}/sealed"),
            Some(&admin.token),
            Some(body.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, detail) = server
        .call("GET", &format!("{path}?sealed=1"), Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        parse::<ActivityDetail>(detail).seal.as_deref(),
        Some(envelope.as_str())
    );
    let (format, digest_kept): (i64, Vec<u8>) = server
        .state
        .db()
        .query_row(
            "SELECT format, plain_sha256 FROM activity_samples WHERE activity_id = ?1",
            [kept.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(format, crate::db::SAMPLES_SEALED);
    assert_eq!(digest_kept, track.samples.digest().to_vec());
    // Once.
    let (status, _) = server
        .call(
            "PUT",
            &format!("{path}/sealed"),
            Some(&admin.token),
            Some(body),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
