//! Tracks members propose for routes, as a member and an administrator
//! meet them: proposed, mailed, downloaded, published as a route that
//! says whose it was, or declined.

use axum::http::StatusCode;
use rustine_net::api::{ErrorCode, Registration, ServerInfo};
use rustine_net::keys::MadeKey;
use rustine_net::routes::{Proposal, ProposalState, SharedRoute};
use serde_json::json;

use super::flows::{SITE, code};
use crate::state::Settings;
use crate::testutil::{TestServer, parse, temp_dir};

/// A route of a village that does not exist (the importer's own test).
const VILLAGE: &[u8] = include_bytes!("../../../../scripts/tests/village.route.json");

fn sharing(dir: &std::path::Path) -> TestServer {
    TestServer::with(Settings {
        name: "Test".into(),
        public_url: Some(SITE.into()),
        registration: Registration::Approval,
        routes_dir: Some(dir.to_path_buf()),
        ..Settings::default()
    })
}

/// A track `km` long, due north from a place that is nobody's, a point
/// every hundred metres.
fn track(name: &str, km: f64) -> String {
    let points: String = (0..=(km * 10.0) as usize)
        .map(|k| {
            format!(
                r#"<trkpt lat="{:.6}" lon="6.000000"><ele>400</ele></trkpt>"#,
                45.0 + k as f64 * 0.000_899_3
            )
        })
        .collect();
    format!(
        r#"<?xml version="1.0"?><gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1"><trk><name>{name}</name><trkseg>{points}</trkseg></trk></gpx>"#
    )
}

#[tokio::test]
async fn a_member_proposes_a_track_and_an_administrator_publishes_it() {
    let dir = temp_dir("proposals");
    let server = sharing(&dir);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).proposals);

    // What is not a track, or too short a one, is refused.
    for (gpx, name) in [
        ("<html>nope</html>".to_string(), "Rien"),
        (track("Court", 0.5), "Court"),
        (track("Sans nom", 3.0), " "),
    ] {
        let (status, err) = server
            .call(
                "POST",
                "/routes/proposals",
                Some(&lea.token),
                Some(json!({ "name": name, "gpx": gpx })),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(code(err), Some(ErrorCode::InvalidTrack));
    }
    let gpx = track("Ma boucle", 3.0);
    let (status, proposed) = server
        .call(
            "POST",
            "/routes/proposals",
            Some(&lea.token),
            Some(json!({ "name": " Tour du lac ", "note": "Ma boucle\ndu dimanche.", "gpx": gpx })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let proposed: Proposal = parse(proposed);
    assert_eq!(proposed.name, "Tour du lac");
    assert_eq!(proposed.state, ProposalState::Waiting);
    assert_eq!(proposed.points, 31);
    assert!(
        (proposed.length_m - 3000.0).abs() < 10.0,
        "{}",
        proposed.length_m
    );
    assert_eq!(proposed.from, None, "a member is not told who they are");
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "seb@example.org");
    assert!(mails[0].body.contains("Tour du lac") && mails[0].body.contains("3.0 km"));
    assert!(
        mails[0]
            .body
            .contains(&format!("{SITE}/fr/admin#proposals"))
    );

    // The member sees theirs; only an administrator sees them all, and
    // downloads the track as it was sent.
    let (_, mine) = server
        .call("GET", "/routes/proposals/mine", Some(&lea.token), None)
        .await;
    assert_eq!(parse::<Vec<Proposal>>(mine), vec![proposed.clone()]);
    let (status, _) = server
        .call("GET", "/admin/proposals", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, all) = server
        .call("GET", "/admin/proposals", Some(&admin.token), None)
        .await;
    let all: Vec<Proposal> = parse(all);
    assert_eq!(all[0].from.as_ref().unwrap().username, "lea");
    assert_eq!(all[0].note, "Ma boucle\ndu dimanche.");
    let download = server
        .request(
            "GET",
            &format!("/api/v1/admin/proposals/{}/gpx", proposed.id),
            &[("authorization", &format!("Bearer {}", admin.token))],
            None,
        )
        .await;
    assert_eq!(download.status, StatusCode::OK);
    assert_eq!(String::from_utf8(download.body.clone()).unwrap(), gpx);
    assert!(
        download
            .header("content-disposition")
            .contains("Tour-du-lac.gpx")
    );

    // Published: the route made of it says whose track it was.
    let path = format!("/admin/routes?proposal={}", proposed.id);
    let added = server
        .send("POST", &path, &admin.token, VILLAGE.to_vec())
        .await;
    assert_eq!(added.status, StatusCode::CREATED);
    let route: SharedRoute = serde_json::from_slice(&added.body).unwrap();
    assert_eq!(route.author.as_deref(), Some("lea"));
    let (_, list) = server.call("GET", "/routes", Some(&lea.token), None).await;
    assert_eq!(
        parse::<Vec<SharedRoute>>(list)[0].author.as_deref(),
        Some("lea")
    );
    let (_, mine) = server
        .call("GET", "/routes/proposals/mine", Some(&lea.token), None)
        .await;
    let mine: Vec<Proposal> = parse(mine);
    assert_eq!(mine[0].state, ProposalState::Published);
    assert_eq!(mine[0].route.as_deref(), Some(route.name.as_str()));
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");
    assert!(mails[0].body.contains(&route.name), "{}", mails[0].body);
    // Its track is let go, and it is not published twice.
    let (status, _) = server
        .call(
            "GET",
            &format!("/admin/proposals/{}/gpx", proposed.id),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let again = server
        .send("POST", &path, &admin.token, VILLAGE.to_vec())
        .await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    // Replaced from the admin page as any other route, it still says whose.
    let replaced = server
        .send("POST", "/admin/routes", &admin.token, VILLAGE.to_vec())
        .await;
    assert_eq!(replaced.status, StatusCode::CREATED);
    let replaced: SharedRoute = serde_json::from_slice(&replaced.body).unwrap();
    assert_eq!(replaced.author.as_deref(), Some("lea"));

    // Another, declined with a word: the member is told.
    let (_, other) = server
        .call(
            "POST",
            "/routes/proposals",
            Some(&lea.token),
            Some(json!({ "name": "Col", "gpx": track("Col", 2.0) })),
        )
        .await;
    let other: Proposal = parse(other);
    server.new_mails();
    let decline = format!("/admin/proposals/{}/decline", other.id);
    let (status, declined) = server
        .call(
            "POST",
            &decline,
            Some(&admin.token),
            Some(json!({ "answer": "Trop de nationales." })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let declined: Proposal = parse(declined);
    assert_eq!(declined.state, ProposalState::Declined);
    assert_eq!(declined.answer.as_deref(), Some("Trop de nationales."));
    let mails = server.new_mails();
    assert_eq!(mails[0].to, "lea@example.org");
    assert!(mails[0].body.contains("Trop de nationales."));
    let (status, err) = server
        .call("POST", &decline, Some(&admin.token), Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(err), Some(ErrorCode::AlreadyDecided));

    // A deleted account takes its proposals along; its route stays, no
    // longer saying whose.
    let id = server.id_of(&admin, "lea").await;
    server
        .call(
            "DELETE",
            &format!("/admin/users/{id}"),
            Some(&admin.token),
            None,
        )
        .await;
    let (_, all) = server
        .call("GET", "/admin/proposals", Some(&admin.token), None)
        .await;
    assert!(parse::<Vec<Proposal>>(all).is_empty());
    let (_, list) = server
        .call("GET", "/routes", Some(&admin.token), None)
        .await;
    let list: Vec<SharedRoute> = parse(list);
    assert_eq!((list.len(), list[0].author.as_ref()), (1, None));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_key_reads_and_downloads_the_proposals_and_decides_nothing() {
    let dir = temp_dir("proposals-key");
    let server = sharing(&dir);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let gpx = track("Ma boucle", 3.0);
    let (_, proposed) = server
        .call(
            "POST",
            "/routes/proposals",
            Some(&lea.token),
            Some(json!({ "name": "Tour du lac", "gpx": gpx })),
        )
        .await;
    let proposed: Proposal = parse(proposed);
    let make = |scope: &str| json!({ "name": format!("Outil {scope}"), "scope": scope });
    let (status, made) = server
        .call(
            "POST",
            "/admin/keys",
            Some(&admin.token),
            Some(make("proposals")),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let key: MadeKey = parse(made);
    let (_, made) = server
        .call(
            "POST",
            "/admin/keys",
            Some(&admin.token),
            Some(make("feedback")),
        )
        .await;
    let reports_key: MadeKey = parse(made);

    // The key lists them, as the admin page does, and downloads a track
    // as it was sent.
    let (status, all) = server
        .call("GET", "/admin/proposals", Some(&key.api_key), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let all: Vec<Proposal> = parse(all);
    assert_eq!(all[0].from.as_ref().unwrap().username, "lea");
    let download = server
        .request(
            "GET",
            &format!("/api/v1/admin/proposals/{}/gpx", proposed.id),
            &[("authorization", &format!("Bearer {}", key.api_key))],
            None,
        )
        .await;
    assert_eq!(download.status, StatusCode::OK);
    assert_eq!(String::from_utf8(download.body).unwrap(), gpx);

    // It decides nothing and reads no report; a key of the reports reads
    // no proposal.
    let decline = format!("/admin/proposals/{}/decline", proposed.id);
    let publish = format!("/admin/routes?proposal={}", proposed.id);
    let (status, _) = server
        .call("POST", &decline, Some(&key.api_key), Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let published = server
        .send("POST", &publish, &key.api_key, VILLAGE.to_vec())
        .await;
    assert_eq!(published.status, StatusCode::UNAUTHORIZED);
    let (status, _) = server
        .call("GET", "/admin/feedback", Some(&key.api_key), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server
        .call("GET", "/admin/proposals", Some(&reports_key.api_key), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, mine) = server
        .call("GET", "/routes/proposals/mine", Some(&lea.token), None)
        .await;
    assert_eq!(
        parse::<Vec<Proposal>>(mine)[0].state,
        ProposalState::Waiting
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_member_has_a_few_proposals_waiting_at_most() {
    let dir = temp_dir("proposals-few");
    let server = sharing(&dir);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let propose = |k: usize| json!({ "name": format!("Boucle {k}"), "gpx": track("B", 1.5) });
    for k in 0..5 {
        let (status, _) = server
            .call(
                "POST",
                "/routes/proposals",
                Some(&lea.token),
                Some(propose(k)),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let (status, err) = server
        .call(
            "POST",
            "/routes/proposals",
            Some(&lea.token),
            Some(propose(5)),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(err), Some(ErrorCode::TooManyProposals));
    let _ = std::fs::remove_dir_all(&dir);

    // A server that shares no routes takes no proposal.
    let bare = super::flows::open_server();
    let admin = bare.admin().await;
    let lea = bare.player(&admin, "lea").await;
    let (_, info) = bare.call("GET", "/server", None, None).await;
    assert!(!parse::<ServerInfo>(info).proposals);
    let (status, _) = bare
        .call(
            "POST",
            "/routes/proposals",
            Some(&lea.token),
            Some(propose(0)),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
