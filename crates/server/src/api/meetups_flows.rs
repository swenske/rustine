//! Rides with friends as their host and their guests meet them: made,
//! answered, called off, and told to the phones of those concerned.

use axum::http::StatusCode;
use rustine_net::api::{ServerInfo, Session};
use rustine_net::meetups::{Answer, Meetup, News, REMIND_BEFORE_S};
use rustine_net::push::Pushed;
use rustine_net::ride::{route_room, track_room};
use serde_json::{Value, json};

use super::flows::open_server;
use super::push_flows::{Phone, Service, follow, push, pushing};
use crate::db;
use crate::testutil::{TestServer, parse};

fn lake() -> String {
    route_room("Tour du lac", 10_480.0)
}

/// A meetup on the lake's road, an hour from now, with these guests.
fn sunday(guests: &[&str]) -> Value {
    json!({
        "title": "  Dimanche matin\u{0007} ",
        "route": "Tour du lac",
        "room": lake(),
        "starts_at": db::now() + 3600,
        "together": true,
        "guests": guests,
    })
}

async fn listed(server: &TestServer, who: &Session) -> Vec<Meetup> {
    let (status, meetups) = server.call("GET", "/meetups", Some(&who.token), None).await;
    assert_eq!(status, StatusCode::OK);
    parse(meetups)
}

#[tokio::test]
async fn the_roads_a_meetup_may_be_on_are_named_for_who_holds_no_file() {
    use rustine_net::meetups::Road;
    let server = open_server();
    let seb = server.admin().await;
    let (status, roads) = server
        .call("GET", "/meetups/roads", Some(&seb.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let roads: Vec<Road> = parse(roads);
    // The track first, which who reads it names; then Listenbourg's own
    // roads, by the rooms riding together names them by.
    assert_eq!(
        roads[0],
        Road {
            room: track_room(),
            route: None
        }
    );
    let col = Road {
        room: route_room(
            rustine_world::listenbourg::NAME,
            rustine_world::listenbourg::LENGTH_M,
        ),
        route: Some("Col du Lurenberg".into()),
    };
    assert_eq!(roads[1], col);
    assert_eq!(roads.len(), 2 + rustine_world::corridor::roads().len());
    for (name, length_m) in rustine_world::corridor::roads() {
        assert!(roads.contains(&Road {
            room: route_room(name, length_m),
            route: Some(name.to_string()),
        }));
    }
    // A member's only.
    let (status, _) = server.call("GET", "/meetups/roads", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_rider_hosts_a_ride_with_friends_who_say_whether_they_come() {
    let server = open_server();
    let seb = server.admin().await;
    let lea = server.player(&seb, "lea").await;
    let tom = server.player(&seb, "tom").await;
    let zoe = server.player(&seb, "zoe").await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).meetups);
    // Seb follows Léa; Tom follows Seb: either way links them. Zoé is a
    // stranger to him.
    follow(&server, &seb, &lea).await;
    follow(&server, &tom, &seb).await;

    // A stranger, nobody, oneself: none may be asked along.
    for wrong in [vec!["zoe"], vec!["lea", "nobody"], vec!["seb"], vec![]] {
        let (status, _) = server
            .call("POST", "/meetups", Some(&seb.token), Some(sunday(&wrong)))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong:?}");
    }
    // Nor a meetup in the past, without a title, or on no road.
    let mut past = sunday(&["lea"]);
    past["starts_at"] = json!(db::now() - 60);
    let mut untitled = sunday(&["lea"]);
    untitled["title"] = json!("  ");
    let mut nowhere = sunday(&["lea"]);
    nowhere["room"] = json!("Tour du lac");
    for wrong in [past, untitled, nowhere] {
        let (status, _) = server
            .call("POST", "/meetups", Some(&seb.token), Some(wrong))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    assert!(listed(&server, &seb).await.is_empty());

    let (status, made) = server
        .call(
            "POST",
            "/meetups",
            Some(&seb.token),
            Some(sunday(&["lea", "Tom ", "lea"])),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let made: Meetup = parse(made);
    assert_eq!(made.title, "Dimanche matin");
    assert_eq!(made.route.as_deref(), Some("Tour du lac"));
    assert_eq!(made.room, lake());
    assert!(made.together && made.yours);
    assert_eq!(made.answer, None);
    let names: Vec<&str> = made
        .guests
        .iter()
        .map(|g| g.rider.username.as_str())
        .collect();
    assert_eq!(names, ["lea", "tom"]);

    // Host and guests see it; nobody else does.
    let hers = listed(&server, &lea).await;
    assert_eq!(hers.len(), 1);
    assert!(!hers[0].yours && !hers[0].going());
    assert_eq!(hers[0].answer, Some(Answer::Invited));
    assert_eq!(hers[0].host.username, "seb");
    assert!(listed(&server, &zoe).await.is_empty());
    let answer = format!("/meetups/{}/answer", made.id);
    let (status, _) = server
        .call(
            "PUT",
            &answer,
            Some(&zoe.token),
            Some(json!({ "answer": "yes" })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // A host does not answer their own.
    let (status, _) = server
        .call(
            "PUT",
            &answer,
            Some(&seb.token),
            Some(json!({ "answer": "yes" })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Léa comes, Tom does not; each may say otherwise.
    let (status, hers) = server
        .call(
            "PUT",
            &answer,
            Some(&lea.token),
            Some(json!({ "answer": "yes" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(parse::<Meetup>(hers).going());
    server
        .call(
            "PUT",
            &answer,
            Some(&tom.token),
            Some(json!({ "answer": "no" })),
        )
        .await;
    let (status, _) = server
        .call(
            "PUT",
            &answer,
            Some(&tom.token),
            Some(json!({ "answer": "perhaps" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let his = listed(&server, &seb).await;
    let said: Vec<Answer> = his[0].guests.iter().map(|g| g.answer).collect();
    assert_eq!(said, [Answer::Yes, Answer::No]);

    // Only its host calls it off; then it is nobody's any more.
    let one = format!("/meetups/{}", made.id);
    let (status, _) = server.call("DELETE", &one, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.call("DELETE", &one, Some(&seb.token), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(listed(&server, &seb).await.is_empty());
    assert!(listed(&server, &lea).await.is_empty());
    let (status, _) = server
        .call(
            "PUT",
            &answer,
            Some(&lea.token),
            Some(json!({ "answer": "no" })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_phones_of_those_concerned_are_told_of_a_meetup() {
    let service = Service::start();
    let server = pushing(&service);
    let seb = server.admin().await;
    let lea = server.player(&seb, "lea").await;
    let tom = server.player(&seb, "tom").await;
    follow(&server, &seb, &lea).await;
    follow(&server, &seb, &tom).await;
    let phones: Vec<(Session, Phone)> = [(&seb, "SEB"), (&lea, "LEA"), (&tom, "TOM")]
        .into_iter()
        .map(|(who, token)| (who.clone(), Phone::new(token)))
        .collect();
    for (who, phone) in &phones {
        server
            .call(
                "PUT",
                "/me/push/subscription",
                Some(&who.token),
                Some(phone.subscription()),
            )
            .await;
    }
    push(&server).await;
    service.handed();
    // What each phone was handed since the last look, opened.
    let told = |service: &Service| -> Vec<(String, News, String)> {
        let mut all: Vec<(String, News, String)> = service
            .handed()
            .iter()
            .map(|handed| {
                let (who, phone) = phones
                    .iter()
                    .find(|(_, phone)| {
                        handed
                            .path
                            .ends_with(&phone.subscription()["endpoint"].as_str().unwrap()[35..])
                    })
                    .expect("a phone of the test");
                match phone.opens(handed) {
                    Pushed::Meetup { news, meetup } => {
                        (who.user.username.clone(), news, meetup.title)
                    }
                    other => panic!("not a meetup: {other:?}"),
                }
            })
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    };

    // On the track, in a few minutes: its guests are asked along, once.
    let soon = json!({
        "title": "Piste ce soir", "room": track_room(),
        "starts_at": db::now() + REMIND_BEFORE_S + 600, "guests": ["lea", "tom"],
    });
    let (status, made) = server
        .call("POST", "/meetups", Some(&seb.token), Some(soon))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let made: Meetup = parse(made);
    assert_eq!(made.route, None);
    assert_eq!(push(&server).await, 2);
    assert_eq!(
        told(&service),
        [
            (
                "lea".to_string(),
                News::Invited,
                "Piste ce soir".to_string()
            ),
            (
                "tom".to_string(),
                News::Invited,
                "Piste ce soir".to_string()
            ),
        ]
    );
    assert_eq!(push(&server).await, 0);

    // Léa comes; Tom says nothing. A quarter of an hour before, its host
    // and who comes are reminded, once.
    let answer = format!("/meetups/{}/answer", made.id);
    server
        .call(
            "PUT",
            &answer,
            Some(&lea.token),
            Some(json!({ "answer": "yes" })),
        )
        .await;
    let state = server.state.clone();
    let later = db::now() + 700;
    let reminded = tokio::task::spawn_blocking(move || crate::push::run(&state, 0, later))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reminded, 2);
    assert_eq!(
        told(&service),
        [
            ("lea".to_string(), News::Soon, "Piste ce soir".to_string()),
            ("seb".to_string(), News::Soon, "Piste ce soir".to_string()),
        ]
    );
    assert_eq!(push(&server).await, 0);

    // Called off: who was asked along and did not say no is told.
    let (status, _) = server
        .call(
            "DELETE",
            &format!("/meetups/{}", made.id),
            Some(&seb.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(push(&server).await, 2);
    assert_eq!(
        told(&service),
        [
            (
                "lea".to_string(),
                News::CalledOff,
                "Piste ce soir".to_string()
            ),
            (
                "tom".to_string(),
                News::CalledOff,
                "Piste ce soir".to_string()
            ),
        ]
    );

    // Who would rather not hear of meetups hears of none.
    server
        .call(
            "PUT",
            "/me/push",
            Some(&tom.token),
            Some(json!({ "meetups": false })),
        )
        .await;
    let mut again = sunday(&["tom"]);
    again["title"] = json!("Sans Tom");
    server
        .call("POST", "/meetups", Some(&seb.token), Some(again))
        .await;
    assert_eq!(push(&server).await, 0);
    assert!(service.handed().is_empty());
}
