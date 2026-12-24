//! A rider's fitness as they meet it: the year they were born and their
//! sex on their profile, the FTP and highest heart rate they take, what
//! their rides say of them, the offers they take or decline, all for
//! them alone and gone with their account.

use axum::http::StatusCode;
use rustine_net::activity::{ActivitySummary, NewActivity, Samples, Source};
use rustine_net::api::{ErrorCode, ServerInfo, Session, UserInfo};
use rustine_net::fitness::{Fitness, How, Kind};
use serde_json::{Value, json};

use super::flows::{PASSWORD, code, open_server, sent};
use crate::testutil::{TestServer, parse};

/// A ride of five minutes easy then twenty hard at `watts`, the heart
/// going up to `bpm`, its power from `source`.
fn effort(id: u32, started_at: i64, watts: u16, bpm: u8, source: Source) -> NewActivity {
    let count = 1500;
    let hard = |k: usize| k >= 300;
    NewActivity {
        together: false,
        workout: None,
        souvenirs: Vec::new(),
        climbs: Vec::new(),
        sealed: None,
        id: format!("{id:032x}"),
        started_at,
        utc_offset_s: None,
        title: "Effort".to_string(),
        route: None,
        country: Some("XL".to_string()),
        source,
        route_length_m: None,
        route_from_m: None,
        samples: Samples {
            distance_dm: (1..=count as u32).map(|k| k * 90).collect(),
            speed_cms: vec![900; count],
            power_w: (0..count)
                .map(|k| if hard(k) { watts } else { 150 })
                .collect(),
            cadence_rpm: vec![90; count],
            heart_bpm: (0..count)
                .map(|k| if hard(k) { bpm } else { 130 })
                .collect(),
            ..Samples::default()
        },
    }
}

impl TestServer {
    async fn fitness(&self, who: &Session) -> Fitness {
        let (status, fitness) = self
            .call("GET", "/me/fitness", Some(&who.token), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        parse(fitness)
    }

    async fn take(&self, who: &Session, body: Value) -> (StatusCode, Value) {
        self.call("PUT", "/me/fitness", Some(&who.token), Some(body))
            .await
    }

    async fn keep_ride(&self, who: &Session, ride: &NewActivity) -> ActivitySummary {
        let (status, kept) = self
            .call("POST", "/activities", Some(&who.token), sent(ride))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        parse(kept)
    }

    /// Makes what a rider took a day older.
    fn age_marks(&self) {
        self.state
            .db()
            .execute("UPDATE fitness_marks SET at = at - 86400", [])
            .unwrap();
    }
}

fn offers(fitness: &Fitness) -> Vec<(Kind, u16, u16)> {
    fitness
        .offers
        .iter()
        .map(|o| (o.kind, o.value, o.was))
        .collect()
}

#[tokio::test]
async fn a_rider_says_their_year_and_sex_for_themselves() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).fitness);

    let profile = |body: Value| server.call("PUT", "/me/profile", Some(&lea.token), Some(body));
    let (status, me) = profile(json!({ "birth_year": 1984, "sex": "female" })).await;
    assert_eq!(status, StatusCode::OK);
    let me: UserInfo = parse(me);
    assert_eq!(
        (me.birth_year, me.sex.as_deref()),
        (Some(1984), Some("female"))
    );
    // Born next year, a century and a half ago, or of no sex a rider may
    // say: nothing changes.
    for wrong in [
        json!({ "birth_year": 2090 }),
        json!({ "birth_year": 1870 }),
        json!({ "sex": "x", "birth_year": 1990 }),
    ] {
        let (status, answer) = profile(wrong).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(code(answer), Some(ErrorCode::InvalidFitness));
    }
    // She no longer says.
    let (_, me) = profile(json!({ "birth_year": 0, "sex": "" })).await;
    let me: UserInfo = parse(me);
    assert_eq!((me.birth_year, me.sex), (None, None));
}

#[tokio::test]
async fn rides_offer_what_they_say_and_the_rider_decides() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let now = crate::db::now();
    assert_eq!(server.fitness(&lea).await, Fitness::default());

    // She says her FTP and her highest heart rate; the same again is
    // nothing new.
    let said = json!({ "ftp_w": 250, "max_heart_bpm": 180, "how": "entered" });
    let (status, fitness) = server.take(&lea, said.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let fitness: Fitness = parse(fitness);
    assert_eq!(
        fitness.ftp.map(|m| (m.value, m.how)),
        Some((250, How::Entered))
    );
    assert_eq!(fitness.max_heart.map(|m| m.value), Some(180));
    server.take(&lea, said).await;
    assert_eq!(server.fitness(&lea).await.history.len(), 2);
    // Values no rider has, or that come from nowhere: refused.
    for wrong in [
        json!({ "ftp_w": 5000, "how": "entered" }),
        json!({ "max_heart_bpm": 40, "how": "entered" }),
        json!({ "ftp_w": 260, "how": "guessed" }),
    ] {
        let (status, answer) = server.take(&lea, wrong).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(code(answer), Some(ErrorCode::InvalidFitness));
    }
    server.age_marks();

    // Twenty minutes at 280 W say 266 W, and her heart went to 185.
    let ride = server
        .keep_ride(&lea, &effort(1, now - 3600, 280, 185, Source::Trainer))
        .await;
    let fitness = server.fitness(&lea).await;
    assert_eq!(
        offers(&fitness),
        [(Kind::Ftp, 266, 250), (Kind::MaxHeart, 185, 180)]
    );
    assert_eq!(fitness.offers[0].ride, ride.id);
    assert_eq!(fitness.ftp_estimate.map(|e| e.value), Some(266));
    assert!(fitness.curve.iter().any(|b| (b.s, b.w) == (1200, 280)));
    // Nobody else sees any of it.
    assert_eq!(server.fitness(&tom).await, Fitness::default());

    // She says no to the FTP: it is not offered again.
    let (status, _) = server
        .call(
            "POST",
            "/me/fitness/decline",
            Some(&lea.token),
            Some(json!({ "kind": "ftp", "value": 266 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        offers(&server.fitness(&lea).await),
        [(Kind::MaxHeart, 185, 180)]
    );
    // She takes the heart rate her ride said; a ride that is not hers
    // says nothing.
    let tom_ride = server
        .keep_ride(&tom, &effort(2, now - 3600, 200, 170, Source::Trainer))
        .await;
    let (_, fitness) = server
        .take(
            &lea,
            json!({ "max_heart_bpm": 185, "how": "rides", "ride": ride.id }),
        )
        .await;
    let fitness: Fitness = parse(fitness);
    let taken = fitness.max_heart.unwrap();
    assert_eq!(
        (taken.value, taken.how, taken.ride),
        (185, How::Rides, Some(ride.id))
    );
    assert!(fitness.offers.is_empty());
    let (_, fitness) = server
        .take(
            &lea,
            json!({ "ftp_w": 255, "how": "test", "ride": tom_ride.id }),
        )
        .await;
    assert_eq!(parse::<Fitness>(fitness).ftp.unwrap().ride, None);

    // The keys say nothing of her legs.
    server
        .keep_ride(&lea, &effort(3, now - 1800, 400, 150, Source::Keyboard))
        .await;
    assert_eq!(
        server.fitness(&lea).await.ftp_estimate.map(|e| e.value),
        Some(266)
    );

    // Rides kept before the server said what they say get it once.
    server
        .state
        .db()
        .execute("UPDATE activities SET bests = NULL", [])
        .unwrap();
    assert_eq!(crate::api::measure_old_rides(&server.state).unwrap(), 3);
    assert_eq!(crate::api::measure_old_rides(&server.state).unwrap(), 0);
    assert_eq!(
        server.fitness(&lea).await.ftp_estimate.map(|e| e.value),
        Some(266)
    );

    // Gone with her account.
    let (status, _) = server
        .call(
            "POST",
            "/me/delete",
            Some(&lea.token),
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let left: i64 = server
        .state
        .db()
        .query_row(
            "SELECT (SELECT COUNT(*) FROM fitness_marks) + (SELECT COUNT(*) FROM fitness_declined)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(left, 0);
}
