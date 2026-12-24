//! What riders achieve, as they and the other members meet it: reached
//! from their rides, shown on their card, the rest to whom they let.

use axum::http::StatusCode;
use rustine_net::achievements::{Audience, Choice, Key, Metal, Mine, Shown};
use rustine_net::activity::{NewActivity, Samples, Source};
use rustine_net::api::{ErrorCode, ServerInfo, Session};
use serde_json::json;

use super::flows::{code, open_server};
use crate::testutil::{TestServer, parse};

/// A ride of 100.4 km in three hours, climbing 1 100 m, on a route.
fn a_long_climb(id: u32, started_at: i64) -> NewActivity {
    let seconds = 10_800u32;
    let count = seconds as usize;
    NewActivity {
        together: false,
        workout: None,
        souvenirs: Vec::new(),
        climbs: Vec::new(),
        sealed: None,
        id: format!("{id:032x}"),
        started_at,
        utc_offset_s: Some(3600),
        title: "Le grand tour".to_string(),
        route: Some("Le grand tour".to_string()),
        country: Some("FR".to_string()),
        source: Source::Trainer,
        route_length_m: None,
        route_from_m: None,
        samples: Samples {
            distance_dm: (0..seconds).map(|k| k * 93).collect(),
            speed_cms: vec![930; count],
            power_w: vec![200; count],
            cadence_rpm: vec![88; count],
            altitude_dm: (0..seconds)
                .map(|k| (k * 11_000 / seconds) as i32)
                .collect(),
            ..Samples::default()
        },
    }
}

impl TestServer {
    async fn mine(&self, rider: &Session) -> Mine {
        let (status, mine) = self
            .call("GET", "/me/achievements", Some(&rider.token), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        parse(mine)
    }

    async fn shown(&self, viewer: &Session, of: &str) -> Shown {
        let path = format!("/riders/{of}/achievements");
        let (status, shown) = self.call("GET", &path, Some(&viewer.token), None).await;
        assert_eq!(status, StatusCode::OK);
        parse(shown)
    }
}

#[tokio::test]
async fn a_rider_reaches_shows_and_lets_see_what_they_achieve() {
    let server = open_server();
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).achievements);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;

    // Nothing before a ride; what there is to reach, but no secret.
    let none = server.mine(&lea).await;
    assert!(none.got.is_empty());
    assert!(none.progress.iter().any(|p| p.key == Key::Kilometres));
    assert!(!none.progress.iter().any(|p| p.key == Key::Everesting));
    assert_eq!(none.audience, Audience::Followers);

    // A hundred kilometres, a thousand metres up, three hours at 200 W:
    // five reached at once (not the kilometres', whose first is 250 km).
    let (status, _) = server
        .call(
            "POST",
            "/activities",
            Some(&lea.token),
            Some(serde_json::to_value(a_long_climb(1, crate::db::now() - 20_000)).unwrap()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let mine = server.mine(&lea).await;
    let keys: Vec<Key> = mine.got.iter().map(|g| g.key).collect();
    for key in [
        Key::FirstRide,
        Key::Century,
        Key::VerticalKm,
        Key::TwentyMinutes,
        Key::HourPower,
    ] {
        assert!(keys.contains(&key), "{key:?} in {keys:?}");
    }
    assert!(!keys.contains(&Key::Kilometres));
    // A ride of a hundred kilometres: the centurion's first star, in
    // silver.
    let century = mine.got.iter().find(|g| g.key == Key::Century).unwrap();
    assert_eq!((century.tier, century.metal()), (1, Metal::Silver));
    // Not 300 W for three seconds, nor a kilowatt-hour: 0.6.
    assert!(!keys.contains(&Key::Peak) && !keys.contains(&Key::Energy));
    assert!(!keys.contains(&Key::Everest));
    let km = mine
        .progress
        .iter()
        .find(|p| p.key == Key::Kilometres)
        .unwrap();
    assert!((km.value - 100.4).abs() < 0.2, "{}", km.value);

    // Her card: two of them; what she has not reached, or too many, refused.
    let choose = |showcase: Vec<Key>, audience: Audience| {
        let token = lea.token.clone();
        let server = &server;
        async move {
            let choice = serde_json::to_value(Choice { showcase, audience }).unwrap();
            server
                .call("PUT", "/me/achievements", Some(&token), Some(choice))
                .await
        }
    };
    for wrong in [
        vec![Key::Pioneer],
        vec![Key::Century, Key::Century],
        vec![
            Key::FirstRide,
            Key::TwentyMinutes,
            Key::Century,
            Key::VerticalKm,
        ],
    ] {
        let (status, body) = choose(wrong, Audience::Followers).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(code(body), Some(ErrorCode::InvalidProfile));
    }
    let (status, chosen) = choose(vec![Key::Century, Key::VerticalKm], Audience::Followers).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        parse::<Mine>(chosen).showcase,
        [Key::Century, Key::VerticalKm]
    );

    // Tom, who does not follow her: her card's, not the rest.
    let seen = server.shown(&tom, "lea").await;
    let card: Vec<Key> = seen.showcase.iter().map(|g| g.key).collect();
    assert_eq!(card, [Key::Century, Key::VerticalKm]);
    assert_eq!(seen.all, None);
    // She lets every member see them: all of them.
    choose(vec![Key::Century], Audience::Everyone).await;
    assert_eq!(server.shown(&tom, "lea").await.all.unwrap().len(), 5);
    // Back to her followers: Tom follows her, she says yes.
    choose(vec![Key::Century], Audience::Followers).await;
    assert_eq!(server.shown(&tom, "lea").await.all, None);
    server
        .call(
            "PUT",
            "/social/following/lea",
            Some(&tom.token),
            Some(json!({})),
        )
        .await;
    server
        .call(
            "PUT",
            "/social/followers/tom",
            Some(&lea.token),
            Some(json!({})),
        )
        .await;
    assert_eq!(server.shown(&tom, "lea").await.all.unwrap().len(), 5);

    // Nobody of that name.
    let (status, _) = server
        .call("GET", "/riders/nobody/achievements", Some(&tom.token), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.call("GET", "/me/achievements", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn what_a_ride_saw_is_a_souvenir_as_its_game_said() {
    use rustine_net::activity::Souvenir;
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let ride = |id: u32, souvenirs: Vec<Souvenir>| {
        let mut ride = a_long_climb(id, crate::db::now() - 20_000 * i64::from(id));
        ride.souvenirs = souvenirs;
        serde_json::to_value(ride).unwrap()
    };
    // A rainbow said twice, and what a newer game saw: once, known.
    let mut said = ride(1, vec![Souvenir::Rainbow, Souvenir::Night]);
    said["souvenirs"] = json!(["rainbow", "rainbow", "aurora", "night"]);
    let (status, _) = server
        .call("POST", "/activities", Some(&lea.token), Some(said))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let kept: Option<String> = server
        .state
        .db()
        .query_row("SELECT souvenirs FROM activities", [], |r| r.get(0))
        .unwrap();
    assert_eq!(kept.as_deref(), Some(r#"["rainbow","night"]"#));
    let (status, _) = server
        .call(
            "POST",
            "/activities",
            Some(&lea.token),
            Some(ride(2, vec![Souvenir::Rainbow])),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let mine = server.mine(&lea).await;
    let tier = |key: Key| mine.got.iter().find(|g| g.key == key).map(|g| g.tier);
    assert_eq!(tier(Key::Rainbow), Some(1));
    assert_eq!(tier(Key::NightRide), Some(1));
    assert_eq!(tier(Key::Storm), None);
    let rainbows = mine.progress.iter().find(|p| p.key == Key::Rainbow);
    assert_eq!(rainbows.map(|p| p.value), Some(2.0));
}

#[tokio::test]
async fn the_col_counts_its_climbs_and_is_gold_under_an_hour() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let json = rustine_world::listenbourg::col_du_lurenberg();
    let length = rustine_world::Route::summary(&json).unwrap().length;
    // The col to its top in `minutes`.
    let climb = |id: u32, minutes: u32| {
        let metres = length as u32 + 20;
        let cms = metres * 100 / (minutes * 60);
        let seconds = metres * 100 / cms + 2;
        let count = seconds as usize;
        NewActivity {
            title: rustine_world::listenbourg::NAME.to_string(),
            route: Some(rustine_world::listenbourg::NAME.to_string()),
            country: Some(rustine_world::LISTENBOURG.to_string()),
            route_length_m: Some(length.round() as u32),
            route_from_m: None,
            samples: Samples {
                distance_dm: (0..seconds)
                    .map(|k| (k * cms / 10).min(metres * 10))
                    .collect(),
                speed_cms: vec![cms as u16; count],
                power_w: vec![230; count],
                cadence_rpm: vec![80; count],
                altitude_dm: Vec::new(),
                ..Samples::default()
            },
            ..a_long_climb(id, crate::db::now() - 20_000 * i64::from(id))
        }
    };
    let post = |ride: NewActivity| {
        let token = lea.token.clone();
        let server = &server;
        async move {
            let (status, _) = server
                .call(
                    "POST",
                    "/activities",
                    Some(&token),
                    Some(serde_json::to_value(ride).unwrap()),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED);
        }
    };
    // An hour and a half up: its first star, in silver.
    post(climb(1, 90)).await;
    let col = |mine: &Mine| *mine.got.iter().find(|g| g.key == Key::Lurenberg).unwrap();
    let first = col(&server.mine(&lea).await);
    assert_eq!(
        (first.tier, first.gold, first.metal()),
        (1, false, Metal::Silver)
    );
    // Then 50 minutes: a climb more, short of the second star, and its
    // gold, kept.
    post(climb(2, 50)).await;
    let mine = server.mine(&lea).await;
    let climbs = mine.progress.iter().find(|p| p.key == Key::Lurenberg);
    assert_eq!(climbs.map(|p| p.value), Some(2.0));
    let gold = col(&mine);
    assert_eq!((gold.tier, gold.gold, gold.metal()), (1, true, Metal::Gold));
    assert!(gold.at >= first.at);
    // Asked again, nothing new.
    assert_eq!(col(&server.mine(&lea).await), gold);
}

#[tokio::test]
async fn the_laps_of_the_velodrome_are_counted_from_its_rides() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    // On the track (no route): 160 whole laps, then 42.9 (a warm-up kept,
    // its last lap not done); the long climb, on a route, counts none,
    // nor do 40 laps ridden at the keys.
    let track = |id: u32, metres: u32| {
        let seconds = metres / 10 + 1;
        let count = seconds as usize;
        NewActivity {
            title: "Vélodrome de Lurenberg".to_string(),
            route: None,
            country: Some(rustine_world::LISTENBOURG.to_string()),
            samples: Samples {
                distance_dm: (0..seconds).map(|k| (k * 100).min(metres * 10)).collect(),
                speed_cms: vec![1000; count],
                power_w: vec![220; count],
                cadence_rpm: vec![90; count],
                altitude_dm: Vec::new(),
                ..Samples::default()
            },
            ..a_long_climb(id, crate::db::now() - 20_000 * i64::from(id))
        }
    };
    for ride in [
        track(1, 40_000),
        track(2, 10_725),
        a_long_climb(3, crate::db::now() - 100_000),
        NewActivity {
            source: Source::Keyboard,
            ..track(4, 10_000)
        },
    ] {
        let (status, _) = server
            .call(
                "POST",
                "/activities",
                Some(&lea.token),
                Some(serde_json::to_value(ride).unwrap()),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let mine = server.mine(&lea).await;
    let laps = mine.progress.iter().find(|p| p.key == Key::TrackLaps);
    assert_eq!(laps.map(|p| p.value), Some(202.0));
    let got = mine.got.iter().find(|g| g.key == Key::TrackLaps);
    assert_eq!(got.map(|g| g.tier), Some(1));
}

#[tokio::test]
async fn listenbourg_s_own_roads_ridden_whole_are_counted() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let roads = rustine_world::corridor::roads();
    // A road of Listenbourg's, so many metres of it ridden.
    let ride = |id: u32, (name, length): (&str, f32), ridden_m: u32| {
        let seconds = ridden_m / 8 + 2;
        let count = seconds as usize;
        NewActivity {
            title: name.to_string(),
            route: Some(name.to_string()),
            country: Some(rustine_world::LISTENBOURG.to_string()),
            route_length_m: Some(length.round() as u32),
            route_from_m: None,
            samples: Samples {
                distance_dm: (0..seconds).map(|k| (k * 80).min(ridden_m * 10)).collect(),
                speed_cms: vec![800; count],
                power_w: vec![230; count],
                cadence_rpm: vec![88; count],
                altitude_dm: Vec::new(),
                ..Samples::default()
            },
            ..a_long_climb(id, crate::db::now() - 20_000 * i64::from(id))
        }
    };
    // The Glutberg to its crater; the Grand Erg not to its end.
    let glutberg = roads[2];
    let erg = roads[1];
    for activity in [
        ride(1, glutberg, glutberg.1 as u32 + 20),
        ride(2, erg, 10_000),
    ] {
        let (status, _) = server
            .call(
                "POST",
                "/activities",
                Some(&lea.token),
                Some(serde_json::to_value(activity).unwrap()),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let mine = server.mine(&lea).await;
    let roads_done = mine.progress.iter().find(|p| p.key == Key::Listenbourg);
    assert_eq!(roads_done.map(|p| p.value), Some(1.0));
    let got = mine.got.iter().find(|g| g.key == Key::Listenbourg);
    assert_eq!(got.map(|g| g.tier), Some(1));
}

#[tokio::test]
async fn the_power_held_and_the_energy_made_on_a_trainer_are_counted() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    // Three hours at 200 W, with a sprint of 3 s at 850 W and twenty
    // minutes at 260 W; the same ride without them; and at the keys,
    // a power made up that counts for nothing.
    let mut strong = a_long_climb(1, crate::db::now() - 200_000);
    strong.samples.power_w[100..103].fill(850);
    strong.samples.power_w[5000..6200].fill(260);
    let keys = NewActivity {
        source: Source::Keyboard,
        samples: Samples {
            power_w: vec![1400; 10_800],
            ..a_long_climb(3, 0).samples
        },
        ..a_long_climb(3, crate::db::now() - 50_000)
    };
    for ride in [strong, a_long_climb(2, crate::db::now() - 100_000), keys] {
        let (status, _) = server
            .call(
                "POST",
                "/activities",
                Some(&lea.token),
                Some(serde_json::to_value(ride).unwrap()),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let mine = server.mine(&lea).await;
    let value = |key: Key| mine.progress.iter().find(|p| p.key == key).map(|p| p.value);
    let tier = |key: Key| mine.got.iter().find(|g| g.key == key).map(|g| g.tier);
    // A toaster's 800 W: the sixth tier.
    assert_eq!(value(Key::Peak), Some(850.0));
    assert_eq!(tier(Key::Peak), Some(6));
    assert_eq!(value(Key::TwentyMinutes), Some(260.0));
    assert_eq!(tier(Key::TwentyMinutes), Some(2));
    // The best hour holds the twenty minutes: 220 W.
    assert_eq!(value(Key::HourPower), Some(220.0));
    assert_eq!(tier(Key::HourPower), Some(2));
    // 2 235 kJ and 2 160 kJ: 1.22 kWh, short of the first tier's 2.
    let kwh = value(Key::Energy).unwrap();
    assert!((1.2..1.25).contains(&kwh), "{kwh}");
    assert_eq!(tier(Key::Energy), None);
    // The toaster in gold: two machines a metal.
    let peak = mine.got.iter().find(|g| g.key == Key::Peak).unwrap();
    assert_eq!(peak.metal(), Metal::Gold);

    // Rides kept before their peak was worked out get it, where the
    // server reads their seconds (the trainer's two)…
    let peak = |db: &rusqlite::Connection| -> f64 {
        let id = crate::db::active_user_id(db, "lea").unwrap().unwrap();
        crate::achievements::measure(db, id)
            .unwrap()
            .into_iter()
            .find(|(key, _)| *key == Key::Peak)
            .unwrap()
            .1
    };
    let forget = "UPDATE activities SET peak_w = NULL";
    server.state.db().execute(forget, []).unwrap();
    assert_eq!(crate::api::peak_old_rides(&server.state).unwrap(), 2);
    assert_eq!(crate::api::peak_old_rides(&server.state).unwrap(), 0);
    assert_eq!(peak(&server.state.db()), 850.0);
    // …and where it no longer does, sealed since, the five seconds of
    // their bests stand for it: 590 W.
    server.state.db().execute(forget, []).unwrap();
    server
        .state
        .db()
        .execute("UPDATE activity_samples SET format = 99", [])
        .unwrap();
    assert_eq!(crate::api::peak_old_rides(&server.state).unwrap(), 0);
    assert_eq!(peak(&server.state.db()), 590.0);
    // A tier reached is not lost.
    assert_eq!(
        server
            .mine(&lea)
            .await
            .got
            .iter()
            .find(|g| g.key == Key::Peak)
            .map(|g| g.tier),
        Some(6)
    );
}
