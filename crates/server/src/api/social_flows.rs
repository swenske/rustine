//! Riders who follow each other and cheer each other's rides, as their
//! games meet the server.

use axum::http::StatusCode;
use rustine_net::activity::{ActivityDetail, ActivitySummary};
use rustine_net::api::{ErrorCode, ServerInfo, Session};
use rustine_net::social::{
    Bravos, Circle, FeedRide, Found, MailSettings, NoticeKind, Notices, Relation, RidingNow,
};
use serde_json::Value;

use super::flows::{code, open_server, ride, sent};
use crate::mail::Mail;
use crate::testutil::{TestServer, parse};

impl TestServer {
    async fn social(&self, method: &str, path: &str, who: &Session) -> (StatusCode, Value) {
        self.call(method, path, Some(&who.token), None).await
    }

    async fn circle(&self, who: &Session) -> Circle {
        let (status, circle) = self.social("GET", "/social", who).await;
        assert_eq!(status, StatusCode::OK);
        parse(circle)
    }

    async fn feed(&self, who: &Session) -> Vec<FeedRide> {
        let (status, feed) = self.social("GET", "/social/feed", who).await;
        assert_eq!(status, StatusCode::OK);
        parse(feed)
    }

    async fn search(&self, who: &Session, typed: &str) -> Vec<Found> {
        let (status, found) = self
            .social("GET", &format!("/social/riders?q={typed}"), who)
            .await;
        assert_eq!(status, StatusCode::OK);
        parse(found)
    }

    async fn keep(&self, who: &Session, name: u32, started_at: i64) -> ActivitySummary {
        self.keep_titled(who, name, started_at, "Sortie du soir")
            .await
    }

    async fn keep_titled(
        &self,
        who: &Session,
        name: u32,
        started_at: i64,
        title: &str,
    ) -> ActivitySummary {
        let mut kept = ride(name, started_at, 120);
        kept.title = title.to_string();
        let (status, kept) = self
            .call("POST", "/activities", Some(&who.token), sent(&kept))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        parse(kept)
    }

    async fn notices(&self, who: &Session) -> Notices {
        let (status, notices) = self.social("GET", "/social/notices", who).await;
        assert_eq!(status, StatusCode::OK);
        parse(notices)
    }

    /// `follower` follows `followed`, who said yes; what either was told
    /// of is mailed already.
    async fn follows(&self, follower: &Session, followed: &Session) {
        let (them, us) = (&followed.user.username, &follower.user.username);
        let (status, _) = self
            .social("PUT", &format!("/social/following/{them}"), follower)
            .await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = self
            .social("PUT", &format!("/social/followers/{us}"), followed)
            .await;
        assert_eq!(status, StatusCode::OK);
        self.notices_mailed(60);
    }

    /// The notices' mails, as the worker sends them `minutes` from now.
    fn notices_mailed(&self, minutes: i64) -> Vec<Mail> {
        crate::notices::run(&self.state, crate::db::now() + minutes * 60).unwrap();
        self.new_mails()
    }
}

fn names(riders: &[rustine_net::social::Rider]) -> Vec<&str> {
    riders.iter().map(|r| r.username.as_str()).collect()
}

#[tokio::test]
async fn a_rider_is_followed_once_they_said_yes_and_sees_who_cheered() {
    let server = open_server();
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).social);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let ride = server.keep(&lea, 1, 1_790_000_000).await;
    assert_eq!(ride.bravos, 0);

    // Tom finds Léa by the start of her user name, never himself.
    let found = server.search(&tom, "le").await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].rider.username, "lea");
    assert_eq!(found[0].relation, Relation::None);
    assert!(server.search(&tom, "tom").await.is_empty());
    // One letter is too few to look for anyone.
    assert!(server.search(&tom, "l").await.is_empty());

    // He asks: nothing of hers shows before she says yes.
    let (status, circle) = server.social("PUT", "/social/following/lea", &tom).await;
    assert_eq!(status, StatusCode::OK);
    let circle: Circle = parse(circle);
    assert_eq!(names(&circle.asked), ["lea"]);
    assert!(circle.following.is_empty());
    assert!(server.feed(&tom).await.is_empty());
    let path = format!("/activities/{}/bravo", ride.id);
    let (status, _) = server.social("PUT", &path, &tom).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        server.search(&tom, "lea").await[0].relation,
        Relation::Asked
    );
    // Asking again changes nothing.
    let (status, _) = server.social("PUT", "/social/following/lea", &tom).await;
    assert_eq!(status, StatusCode::OK);
    let hers = server.circle(&lea).await;
    assert_eq!(names(&hers.requests), ["tom"]);
    assert!(hers.followers.is_empty());
    assert!(server.search(&lea, "to").await[0].follows_you);

    // She says yes: he sees what her ride adds up to.
    let (status, circle) = server.social("PUT", "/social/followers/tom", &lea).await;
    assert_eq!(status, StatusCode::OK);
    let circle: Circle = parse(circle);
    assert_eq!(names(&circle.followers), ["tom"]);
    assert!(circle.requests.is_empty());
    assert_eq!(names(&server.circle(&tom).await.following), ["lea"]);
    let feed = server.feed(&tom).await;
    assert_eq!(feed.len(), 1);
    assert_eq!(feed[0].id, ride.id);
    assert_eq!(feed[0].rider.username, "lea");
    assert_eq!(feed[0].title, "Sortie du soir");
    assert_eq!(feed[0].bravos, Bravos::default());
    // Not its seconds, nor its file: those stay hers.
    for path in [
        format!("/activities/{}", ride.id),
        format!("/activities/{}/fit", ride.id),
        format!("/activities/{}/bravos", ride.id),
    ] {
        let (status, _) = server.social("GET", &path, &tom).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }

    // A bravo, once however many times it is given; she sees who.
    for _ in 0..2 {
        let (status, bravos) = server.social("PUT", &path, &tom).await;
        assert_eq!(status, StatusCode::OK);
        let bravos: Bravos = parse(bravos);
        assert_eq!((bravos.count, bravos.given), (1, true));
        assert!(bravos.who.is_empty());
    }
    assert_eq!(server.feed(&tom).await[0].bravos.count, 1);
    let (status, bravos) = server
        .social("GET", &format!("/activities/{}/bravos", ride.id), &lea)
        .await;
    assert_eq!(status, StatusCode::OK);
    let bravos: Bravos = parse(bravos);
    assert_eq!((bravos.count, bravos.given), (1, false));
    assert_eq!(names(&bravos.who), ["tom"]);
    let (_, list) = server.social("GET", "/activities", &lea).await;
    assert_eq!(parse::<Vec<ActivitySummary>>(list)[0].bravos, 1);
    let (_, one) = server
        .social("GET", &format!("/activities/{}", ride.id), &lea)
        .await;
    assert_eq!(parse::<ActivityDetail>(one).summary.bravos, 1);
    // None to one's own ride.
    let (status, body) = server.social("PUT", &path, &lea).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(body), Some(ErrorCode::Forbidden));
    // Taken back.
    let (_, bravos) = server.social("DELETE", &path, &tom).await;
    assert_eq!(parse::<Bravos>(bravos).count, 0);

    // The administrator follows nobody: nothing shows to them either.
    assert!(server.feed(&admin).await.is_empty());
    let (status, _) = server.social("PUT", &path, &admin).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // She lets him go: her rides no longer show to him.
    let (status, _) = server.social("DELETE", "/social/followers/tom", &lea).await;
    assert_eq!(status, StatusCode::OK);
    assert!(server.feed(&tom).await.is_empty());
    assert_eq!(server.circle(&tom).await, Circle::default());
    let (status, _) = server.social("PUT", &path, &tom).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn who_says_yes_may_follow_back_at_once() {
    let server = open_server();
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).follow_back);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let his = server.keep(&tom, 1, 1_790_000_000).await;

    // Tom asks; Léa says yes and follows him back: his yes is his asking.
    server.social("PUT", "/social/following/lea", &tom).await;
    let (status, circle) = server
        .social("PUT", "/social/followers/tom?follow_back=true", &lea)
        .await;
    assert_eq!(status, StatusCode::OK);
    let circle: Circle = parse(circle);
    assert_eq!(names(&circle.followers), ["tom"]);
    assert_eq!(names(&circle.following), ["tom"]);
    let feed = server.feed(&lea).await;
    assert_eq!(feed.len(), 1);
    assert_eq!(feed[0].id, his.id);
    let theirs = server.circle(&tom).await;
    assert_eq!(names(&theirs.following), ["lea"]);
    assert_eq!(names(&theirs.followers), ["lea"]);
    assert!(theirs.requests.is_empty());
    // He hears she said yes; nobody asks him anything.
    let told = server.notices(&tom).await;
    assert_eq!(told.notices.len(), 1);
    assert_eq!(told.notices[0].kind, NoticeKind::Accepted);
    // Saying yes again changes nothing.
    let (status, again) = server
        .social("PUT", "/social/followers/tom?follow_back=true", &lea)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<Circle>(again), circle);

    // Where she had asked him already, her asking is answered at once,
    // and what he was told of it seen.
    let max = server.player(&admin, "max").await;
    server.social("PUT", "/social/following/max", &lea).await;
    server.social("PUT", "/social/following/lea", &max).await;
    server
        .social("PUT", "/social/followers/max?follow_back=true", &lea)
        .await;
    let his = server.circle(&max).await;
    assert_eq!(names(&his.followers), ["lea"]);
    assert_eq!(names(&his.following), ["lea"]);
    assert!(his.requests.is_empty());
    let told = server.notices(&max).await;
    let kind_seen = |kind| told.notices.iter().find(|n| n.kind == kind).map(|n| n.seen);
    assert_eq!(kind_seen(NoticeKind::Asked), Some(true));
    assert_eq!(kind_seen(NoticeKind::Accepted), Some(false));
    assert_eq!(told.unseen, 1);

    // Without it, a yes only, as games before it say it.
    let zoe = server.player(&admin, "zoe").await;
    server.social("PUT", "/social/following/lea", &zoe).await;
    let (_, circle) = server.social("PUT", "/social/followers/zoe", &lea).await;
    let circle: Circle = parse(circle);
    assert!(names(&circle.followers).contains(&"zoe"));
    assert!(!names(&circle.following).contains(&"zoe"));
    // Nobody who did not ask is followed back.
    let path = format!("/social/followers/{}?follow_back=true", admin.user.username);
    let (status, _) = server.social("PUT", &path, &lea).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let mut hers = names(&server.circle(&lea).await.following)
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
    hers.sort();
    assert_eq!(hers, ["max", "tom"]);
}

#[tokio::test]
async fn a_follower_is_told_who_rides_now_and_nobody_else_is() {
    let server = open_server();
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).riding_now);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let max = server.player(&admin, "max").await;
    server.follows(&tom, &lea).await;
    let riding = |who: Session| {
        let server = &server;
        async move {
            let (status, riding) = server.social("GET", "/social/riding", &who).await;
            assert_eq!(status, StatusCode::OK);
            parse::<Vec<RidingNow>>(riding)
        }
    };
    // Nobody rides.
    assert!(riding(tom.clone()).await.is_empty());
    // Léa gets on a route: seated, she has not said where she is yet.
    let user = |name: &str| {
        crate::db::find_user(&server.state.db(), name)
            .unwrap()
            .unwrap()
            .0
    };
    let room = rustine_net::ride::route_room("Le tour du Lac", 10_480.0);
    let (seat, _inbox) = server
        .state
        .room()
        .join(&user("lea"), Some(room.clone()))
        .unwrap();
    assert!(riding(tom.clone()).await.is_empty());
    server.state.room().update(
        seat,
        rustine_net::ride::RiderState {
            distance_m: 4_300.0,
            lateral_m: 1.0,
            heading: 0.0,
            speed_mps: 8.5,
            power_w: 180.0,
            cadence_rpm: 88.0,
            at_s: Some(12.0),
        },
    );
    // Tom, who follows her, is told where; Max, who does not, nothing,
    // nor Léa of herself; and nobody without a session.
    let told = riding(tom.clone()).await;
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].rider.username, "lea");
    assert_eq!(told[0].room.as_deref(), Some(room.as_str()));
    assert_eq!((told[0].distance_m, told[0].speed_mps), (4_300.0, 8.5));
    assert!(riding(max.clone()).await.is_empty());
    assert!(riding(lea.clone()).await.is_empty());
    let (status, _) = server.call("GET", "/social/riding", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Max asked to follow her and she has not said yes: still nothing.
    let (status, _) = server.social("PUT", "/social/following/lea", &max).await;
    assert_eq!(status, StatusCode::OK);
    assert!(riding(max).await.is_empty());
    // She takes Tom's follow back, or gets off: nothing more.
    let (status, _) = server.social("DELETE", "/social/followers/tom", &lea).await;
    assert_eq!(status, StatusCode::OK);
    assert!(riding(tom.clone()).await.is_empty());
    server.follows(&tom, &lea).await;
    assert_eq!(riding(tom.clone()).await.len(), 1);
    server.state.room().leave(seat);
    assert!(riding(tom).await.is_empty());
}

#[tokio::test]
async fn nobody_else_is_found_nor_followed() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    for path in [
        "/social/following/nobody",
        "/social/following/lea",
        "/social/followers/tom",
        "/social/followers/nobody",
    ] {
        let (status, _) = server.social("PUT", path, &lea).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    // Nothing without a session.
    for path in ["/social", "/social/feed", "/social/riders?q=lea"] {
        let (status, _) = server.call("GET", path, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }
    // A search takes what it is given as letters: none of LIKE's own.
    assert!(server.search(&lea, "%25%25").await.is_empty());
    assert!(server.search(&lea, "t_m").await.is_empty());

    // A rider switched off is out of every list, and so are their rides.
    server.social("PUT", "/social/following/tom", &lea).await;
    server.social("PUT", "/social/followers/lea", &tom).await;
    server.keep(&tom, 2, 1_790_000_000).await;
    assert_eq!(server.feed(&lea).await.len(), 1);
    let tom_id = server.id_of(&admin, "tom").await;
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/users/{tom_id}/disable"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(server.feed(&lea).await.is_empty());
    assert_eq!(server.circle(&lea).await, Circle::default());
    assert!(server.search(&lea, "tom").await.is_empty());
}

#[tokio::test]
async fn the_feed_goes_from_the_latest_ride_back() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let max = server.player(&admin, "max").await;
    for who in [&lea, &max] {
        server.social("PUT", "/social/following/tom", who).await;
    }
    server.social("PUT", "/social/followers/lea", &tom).await;
    server.social("PUT", "/social/followers/max", &tom).await;
    server.social("PUT", "/social/following/max", &lea).await;
    server.social("PUT", "/social/followers/lea", &max).await;
    server.keep(&tom, 1, 1_790_000_000).await;
    server.keep(&max, 2, 1_790_003_600).await;
    server.keep(&tom, 3, 1_790_007_200).await;
    // Léa's own rides are not in her feed.
    server.keep(&lea, 4, 1_790_010_800).await;
    let feed = server.feed(&lea).await;
    let order: Vec<(&str, i64)> = feed
        .iter()
        .map(|r| (r.rider.username.as_str(), r.started_at))
        .collect();
    assert_eq!(
        order,
        [
            ("tom", 1_790_007_200),
            ("max", 1_790_003_600),
            ("tom", 1_790_000_000)
        ]
    );
    let (_, page) = server
        .social("GET", "/social/feed?limit=1&before=1790007200", &lea)
        .await;
    let page: Vec<FeedRide> = parse(page);
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].rider.username, "max");
    // Each sees only those they follow.
    assert_eq!(server.feed(&max).await.len(), 2);
    assert!(server.feed(&tom).await.is_empty());
}

#[tokio::test]
async fn a_rider_is_told_of_requests_answers_and_bravos_in_the_game_and_by_mail() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    assert_eq!(server.notices(&lea).await, Notices::default());

    // Tom asks: Léa is told in the game at once, by mail a little later;
    // once.
    for _ in 0..2 {
        server.social("PUT", "/social/following/lea", &tom).await;
    }
    let told = server.notices(&lea).await;
    assert_eq!(told.unseen, 1);
    assert_eq!(told.notices[0].kind, NoticeKind::Asked);
    assert_eq!(told.notices[0].rider.username, "tom");
    assert!(server.new_mails().is_empty());
    assert!(server.notices_mailed(1).is_empty());
    let mails = server.notices_mailed(6);
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");
    assert_eq!(mails[0].subject, "Test : tom veut te suivre");
    assert!(server.notices_mailed(60).is_empty());
    // He takes it back: nothing left to tell.
    server.social("DELETE", "/social/following/lea", &tom).await;
    assert_eq!(server.notices(&lea).await, Notices::default());

    // He asks again: the same asking, not mailed again. She says yes:
    // her notice is seen, he is told.
    server.social("PUT", "/social/following/lea", &tom).await;
    assert_eq!(server.notices(&lea).await.unseen, 1);
    assert!(server.notices_mailed(60).is_empty());
    server.social("PUT", "/social/followers/tom", &lea).await;
    assert_eq!(server.notices(&lea).await.unseen, 0);
    let his = server.notices(&tom).await;
    assert_eq!((his.unseen, his.notices[0].kind), (1, NoticeKind::Accepted));
    let mails = server.notices_mailed(6);
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "tom@example.org");
    assert_eq!(mails[0].subject, "Test : lea a accepté ta demande");

    // A bravo: told once, with the ride; taken back, no longer.
    let ride = server.keep(&lea, 1, 1_790_000_000).await;
    let path = format!("/activities/{}/bravo", ride.id);
    for _ in 0..2 {
        server.social("PUT", &path, &tom).await;
    }
    let told = server.notices(&lea).await;
    assert_eq!(told.unseen, 1);
    assert_eq!(told.notices[0].kind, NoticeKind::Bravo);
    assert_eq!(
        told.notices[0].ride,
        Some((ride.id, "Sortie du soir".to_string()))
    );
    let mails = server.notices_mailed(6);
    assert_eq!(mails.len(), 1);
    assert!(mails[0].body.contains("« Sortie du soir »"));
    server.social("DELETE", &path, &tom).await;
    assert_eq!(server.notices(&lea).await.unseen, 0);
    // Given again: the same bravo, still unseen, never mailed twice.
    server.social("PUT", &path, &tom).await;
    let told = server.notices(&lea).await;
    assert_eq!((told.unseen, told.notices.len()), (1, 2));
    assert!(server.notices_mailed(60).is_empty());
    server.social("DELETE", &path, &tom).await;

    // She wants no more bravos by mail: told in the game only, and what
    // she was told meanwhile is not mailed once she wants them again.
    let bravos_by_mail = |bravos: bool| {
        let (server, token) = (&server, lea.token.clone());
        async move {
            let change = serde_json::json!({ "bravos": bravos });
            let (status, settings) = server
                .call("PUT", "/me/mails", Some(&token), Some(change))
                .await;
            assert_eq!(status, StatusCode::OK);
            parse::<MailSettings>(settings)
        }
    };
    assert_eq!(
        bravos_by_mail(false).await,
        MailSettings {
            follows: true,
            bravos: false,
            news: Some(true),
            firsts: Some(true),
        }
    );
    let second = server.keep(&lea, 2, 1_790_003_600).await;
    server
        .social("PUT", &format!("/activities/{}/bravo", second.id), &tom)
        .await;
    assert_eq!(server.notices(&lea).await.unseen, 1);
    assert!(server.notices_mailed(6).is_empty());
    assert!(bravos_by_mail(true).await.bravos);
    assert!(server.notices_mailed(60).is_empty());

    // Seen, all of it.
    let (status, seen) = server.social("POST", "/social/notices/seen", &lea).await;
    assert_eq!(status, StatusCode::OK);
    let seen: Notices = parse(seen);
    assert_eq!(seen.unseen, 0);
    assert!(seen.notices.iter().all(|n| n.seen));
    // Nobody else's, and nothing without a session.
    for path in ["/social/notices", "/me/mails"] {
        let (status, _) = server.call("GET", path, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }
}

#[tokio::test]
async fn four_bravos_are_one_mail_and_none_is_mailed_twice() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let yann = server.player(&admin, "yann").await;
    server.follows(&yann, &lea).await;
    let titles = ["Tour du lac", "Col de la Croix", "Vallée", "Retour"];
    let mut rides = Vec::new();
    for (n, title) in (1..).zip(titles) {
        let started_at = 1_790_000_000 + i64::from(n) * 3600;
        rides.push(server.keep_titled(&lea, n, started_at, title).await);
    }

    // Yann cheers them all: no mail at once, nor while he goes on.
    for ride in &rides {
        let path = format!("/activities/{}/bravo", ride.id);
        let (status, _) = server.social("PUT", &path, &yann).await;
        assert_eq!(status, StatusCode::OK);
    }
    assert!(server.new_mails().is_empty());
    assert!(server.notices_mailed(4).is_empty());
    // Once he is done, one mail names the four rides.
    let mails = server.notices_mailed(6);
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");
    assert_eq!(
        mails[0].subject,
        "Test : yann a donné 4 bravos à tes sorties"
    );
    for title in titles {
        let line = format!("• yann a donné un bravo à ta sortie « {title} ».\n");
        assert!(mails[0].body.contains(&line), "{}", mails[0].body);
    }

    // Taken back and given again: the same bravo, never mailed again.
    let path = format!("/activities/{}/bravo", rides[0].id);
    for _ in 0..3 {
        server.social("DELETE", &path, &yann).await;
        server.social("PUT", &path, &yann).await;
        assert!(server.notices_mailed(6).is_empty());
    }
    assert!(server.notices_mailed(24 * 60).is_empty());
    let told = server.notices(&lea).await;
    let bravos = told
        .notices
        .iter()
        .filter(|n| n.kind == NoticeKind::Bravo)
        .count();
    assert_eq!((told.unseen, bravos), (4, 4));
}

#[tokio::test]
async fn what_is_taken_back_or_seen_before_the_mail_is_not_in_it() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let max = server.player(&admin, "max").await;
    let yann = server.player(&admin, "yann").await;
    server.follows(&yann, &lea).await;
    server.follows(&yann, &max).await;
    let mut rides = Vec::new();
    for n in 1..=3 {
        let title = format!("Sortie {n}");
        let started_at = 1_790_000_000 + i64::from(n) * 3600;
        rides.push(server.keep_titled(&lea, n, started_at, &title).await);
    }
    let his = server.keep_titled(&max, 9, 1_790_000_000, "Côte").await;
    let bravo = |id: i64, given: bool| {
        let server = &server;
        let yann = yann.clone();
        async move {
            let method = if given { "PUT" } else { "DELETE" };
            let path = format!("/activities/{id}/bravo");
            let (status, _) = server.social(method, &path, &yann).await;
            assert_eq!(status, StatusCode::OK);
        }
    };

    // Three bravos to Léa, one taken back before the mail; one to Max.
    for ride in &rides {
        bravo(ride.id, true).await;
    }
    bravo(rides[1].id, false).await;
    bravo(his.id, true).await;
    // Each their own mail.
    let mut mails = server.notices_mailed(6);
    mails.sort_by(|a, b| a.to.cmp(&b.to));
    assert_eq!(mails.len(), 2);
    assert_eq!(mails[0].to, "lea@example.org");
    assert_eq!(
        mails[0].subject,
        "Test : yann a donné 2 bravos à tes sorties"
    );
    assert!(mails[0].body.contains("« Sortie 1 »"));
    assert!(mails[0].body.contains("« Sortie 3 »"));
    assert!(!mails[0].body.contains("« Sortie 2 »"));
    assert_eq!(mails[1].to, "max@example.org");
    assert_eq!(mails[1].subject, "Test : yann a donné un bravo à ta sortie");
    assert!(mails[1].body.contains("« Côte »"));

    // What was never mailed is, once given again.
    bravo(rides[1].id, true).await;
    let mails = server.notices_mailed(6);
    assert_eq!(mails.len(), 1);
    assert!(mails[0].body.contains("« Sortie 2 »"));

    // What Max saw in the game before the mail went is not mailed.
    server
        .social("DELETE", "/social/followers/yann", &max)
        .await;
    server.follows(&yann, &max).await;
    let other = server.keep_titled(&max, 10, 1_790_007_200, "Plat").await;
    bravo(other.id, true).await;
    let (status, _) = server.social("POST", "/social/notices/seen", &max).await;
    assert_eq!(status, StatusCode::OK);
    assert!(server.notices_mailed(60).is_empty());
    assert_eq!(server.notices(&max).await.unseen, 0);
}
