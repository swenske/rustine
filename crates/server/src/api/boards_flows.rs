//! A route's board as its riders meet it: the times their rides make,
//! the best of each rider over 90 days and since the beginning, and the
//! stars they give it.

use axum::http::StatusCode;
use rustine_net::activity::{NewActivity, Samples, Source};
use rustine_net::api::{ErrorCode, ServerInfo, ServerStats, Session};
use rustine_net::ride::{TRACK_ROUTE, route_room, track_room};
use rustine_net::routes::{Board, Rating};
use rustine_net::social::{NoticeKind, Notices};
use serde_json::json;

use super::flows::{code, open_server};
use super::routes_flows::{VILLAGE, sharing};
use crate::db;
use crate::testutil::{TestServer, parse};

const ROUTE: &str = "Tour du lac";
const LENGTH_M: u32 = 2000;

/// A ride round the route at `dm_per_s` decimetres a second, from
/// `started_at`, for `seconds`, its power from `source`.
fn lapping(id: u32, started_at: i64, dm_per_s: u32, seconds: u32, source: Source) -> NewActivity {
    let count = seconds as usize;
    NewActivity {
        together: false,
        workout: None,
        souvenirs: Vec::new(),
        climbs: Vec::new(),
        sealed: None,
        id: format!("{id:032x}"),
        started_at,
        utc_offset_s: None,
        title: ROUTE.to_string(),
        route: Some(ROUTE.to_string()),
        country: Some("FR".to_string()),
        source,
        route_length_m: Some(LENGTH_M),
        route_from_m: None,
        samples: Samples {
            distance_dm: (0..seconds).map(|k| k * dm_per_s).collect(),
            speed_cms: vec![(dm_per_s * 10) as u16; count],
            power_w: vec![220; count],
            cadence_rpm: vec![90; count],
            grade_pct: vec![50; count],
            ..Samples::default()
        },
    }
}

impl TestServer {
    async fn keep_lapping(&self, rider: &Session, ride: NewActivity) {
        let (status, _) = self
            .call(
                "POST",
                "/activities",
                Some(&rider.token),
                Some(serde_json::to_value(ride).unwrap()),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }

    async fn board(&self, rider: &Session) -> Board {
        self.board_of(rider, &route_room(ROUTE, LENGTH_M as f32))
            .await
    }

    async fn board_of(&self, rider: &Session, room: &str) -> Board {
        let (status, board) = self
            .call(
                "GET",
                &format!("/routes/board?route={room}"),
                Some(&rider.token),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        parse(board)
    }

    async fn rate(&self, rider: &Session, stars: u8) -> (StatusCode, serde_json::Value) {
        let room = route_room(ROUTE, LENGTH_M as f32);
        self.call(
            "PUT",
            "/routes/rating",
            Some(&rider.token),
            Some(json!({ "route": room, "stars": stars })),
        )
        .await
    }
}

fn names(times: &[rustine_net::routes::Time]) -> Vec<(&str, u32)> {
    times
        .iter()
        .map(|t| (t.rider.username.as_str(), t.time_s))
        .collect()
}

#[tokio::test]
async fn the_best_of_each_rider_over_90_days_and_ever() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let ana = server.player(&admin, "ana").await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).boards);

    let now = db::now();
    let day = 86_400;
    // Léa: 10 m/s a week ago (laps of 200 s), and 15 m/s a hundred days
    // ago (133 s), which counts since the beginning only.
    server
        .keep_lapping(&lea, lapping(1, now - 7 * day, 100, 700, Source::Trainer))
        .await;
    server
        .keep_lapping(&lea, lapping(2, now - 100 * day, 150, 700, Source::Trainer))
        .await;
    // Tom: 8 m/s (250 s), twice: his best is shown once.
    server
        .keep_lapping(&tom, lapping(3, now - 2 * day, 80, 600, Source::Trainer))
        .await;
    server
        .keep_lapping(&tom, lapping(4, now - day, 80, 600, Source::Trainer))
        .await;
    // Ana: faster than both, but on the keys; then a ride that stops
    // short of a lap.
    server
        .keep_lapping(&ana, lapping(5, now - day, 300, 300, Source::Keyboard))
        .await;
    server
        .keep_lapping(&ana, lapping(6, now - day, 100, 150, Source::Trainer))
        .await;
    // And one where her trainer followed less than half the grade.
    let mut easy = lapping(7, now - day, 400, 300, Source::Trainer);
    easy.samples.grade_pct = vec![30; 300];
    server.keep_lapping(&ana, easy).await;

    let board = server.board(&tom).await;
    assert_eq!(names(&board.recent), [("lea", 200), ("tom", 250)]);
    assert_eq!(names(&board.ever), [("lea", 133), ("tom", 250)]);
    assert_eq!(board.recent[1].rank, 2);
    assert_eq!(board.ever[0].at, now - 100 * day, "when it was ridden");
    assert_eq!(board.recent[0].rider.display_name, "lea");
    let mine = board.mine_recent.unwrap();
    assert_eq!((mine.rank, mine.time_s), (2, 250));
    // Who has no time has none of their own.
    let board = server.board(&ana).await;
    assert_eq!((board.mine_recent, board.mine_ever), (None, None));

    // Another route, or the same name at another length, has a board of
    // its own; a room that is not one is refused.
    let other = route_room(ROUTE, 2500.0);
    let (_, empty) = server
        .call(
            "GET",
            &format!("/routes/board?route={other}"),
            Some(&lea.token),
            None,
        )
        .await;
    assert!(parse::<Board>(empty).ever.is_empty());
    let (status, err) = server
        .call("GET", "/routes/board?route=Tour", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(err), Some(ErrorCode::InvalidRating));
    let (status, _) = server
        .call("GET", &format!("/routes/board?route={other}"), None, None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // A disabled rider's times are not shown.
    let id = server.id_of(&admin, "lea").await;
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/users/{id}/disable"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let board = server.board(&tom).await;
    assert_eq!(names(&board.ever), [("tom", 250)]);
    assert_eq!(board.mine_ever.unwrap().rank, 1);
}

#[tokio::test]
async fn rides_of_older_games_go_on_the_board_of_their_route_once_shared() {
    let dir = std::env::temp_dir().join(format!("rustine-old-rides-{}", std::process::id()));
    let server = sharing(&dir);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let village = rustine_world::Route::summary(std::str::from_utf8(VILLAGE).unwrap()).unwrap();
    let length_m = village.length.round() as u32;
    let room = route_room(&village.name, length_m as f32);
    // A ride as a game before 0.49 sent it: its route's name, not its
    // length; some three laps at `dm_per_s`.
    let older = |id: u32, dm_per_s: u32, source: Source| NewActivity {
        souvenirs: Vec::new(),
        climbs: Vec::new(),
        sealed: None,
        title: village.name.clone(),
        route: Some(village.name.clone()),
        route_length_m: None,
        route_from_m: None,
        ..lapping(
            id,
            db::now() - 86_400,
            dm_per_s,
            length_m * 30 / dm_per_s,
            source,
        )
    };
    let lap_s = |dm_per_s: u32| (f64::from(length_m) * 10.0 / f64::from(dm_per_s)).round() as u32;

    // Kept before the route is shared here: on no board, its length
    // unknown.
    server
        .keep_lapping(&lea, older(1, 100, Source::Trainer))
        .await;
    server
        .keep_lapping(&tom, older(2, 300, Source::Keyboard))
        .await;
    assert!(server.board_of(&lea, &room).await.ever.is_empty());

    // Shared: what was kept goes on its board, a trainer's ride only.
    let added = server
        .send("POST", "/admin/routes", &admin.token, VILLAGE.to_vec())
        .await;
    assert_eq!(added.status, StatusCode::CREATED);
    let board = server.board_of(&lea, &room).await;
    assert_eq!(names(&board.ever), [("lea", lap_s(100))]);

    // Sent by an older game once it is shared: on it at once.
    server
        .keep_lapping(&tom, older(3, 125, Source::Trainer))
        .await;
    let board = server.board_of(&lea, &room).await;
    assert_eq!(
        names(&board.recent),
        [("tom", lap_s(125)), ("lea", lap_s(100))]
    );
    // Each ride found its place once.
    assert_eq!(crate::api::place_old_rides(&server.state).unwrap(), 0);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn the_velodrome_has_its_board_timed_from_the_line_to_the_hundredth() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let ana = server.player(&admin, "ana").await;
    // A ride on the track: no route, set off `from_m` past the line.
    let track = |id: u32, dm_per_s: u32, from_m: Option<u32>, source: Source| NewActivity {
        title: "Vélodrome".to_string(),
        route: None,
        country: None,
        route_length_m: None,
        route_from_m: from_m,
        ..lapping(id, db::now() - 86_400, dm_per_s, 120, source)
    };
    // Léa at 13.7 m/s, set off 20 m before the line as a game says it:
    // laps of 18.25 s. Tom at 14 m/s (17.86 s), as a game before 0.89
    // sent it, which says nothing of where it set off: the same 20 m.
    server
        .keep_lapping(&lea, track(1, 137, Some(230), Source::Trainer))
        .await;
    server
        .keep_lapping(&tom, track(2, 140, None, Source::Trainer))
        .await;
    // Ana at the keys: no time.
    server
        .keep_lapping(&ana, track(3, 200, Some(230), Source::Keyboard))
        .await;
    let board = server.board_of(&lea, &track_room()).await;
    // The same whole seconds, told apart by their tenths, and their
    // hundredths for the games that know them.
    assert_eq!(names(&board.recent), [("tom", 18), ("lea", 18)]);
    let tenths: Vec<_> = board.recent.iter().map(|t| t.time_ds).collect();
    assert_eq!(tenths, [Some(179), Some(182)]);
    let hundredths: Vec<_> = board.recent.iter().map(|t| t.time_cs).collect();
    assert_eq!(hundredths, [Some(1786), Some(1825)]);
    assert_eq!(board.mine_ever.as_ref().map(|t| t.rank), Some(2));
    // No route's board takes them.
    assert!(server.board(&lea).await.ever.is_empty());
    // Tom took Léa's first place: she is told, the track named (it was
    // unsaid up to 0.93, a ride on it having no route).
    let (status, told) = server
        .call("GET", "/social/notices", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let told = parse::<Notices>(told);
    assert_eq!(told.unseen, 1);
    assert_eq!(told.notices[0].kind, NoticeKind::FirstLost);
    assert_eq!(told.notices[0].route.as_deref(), Some(TRACK_ROUTE));
    assert_eq!(told.notices[0].rider.username, "tom");
    assert_eq!(
        crate::notices::run(&server.state, db::now() + 600).unwrap(),
        1
    );
    let mail = server
        .new_mails()
        .into_iter()
        .find(|mail| mail.to == "lea@example.org")
        .unwrap();
    assert!(
        mail.subject
            .contains("première place sur « Vélodrome de Lurenberg »"),
        "{}",
        mail.subject
    );

    // A ride on the track kept before it had a board goes on it, timed
    // from the line where the games of then set off.
    server
        .keep_lapping(&ana, track(4, 150, None, Source::Trainer))
        .await;
    server
        .state
        .db()
        .execute(
            "UPDATE activities SET room = NULL, best_s = NULL, best_ds = NULL WHERE client_id = ?1",
            [format!("{:032x}", 4)],
        )
        .unwrap();
    assert_eq!(server.board_of(&lea, &track_room()).await.ever.len(), 2);
    assert_eq!(crate::api::place_old_rides(&server.state).unwrap(), 1);
    let board = server.board_of(&lea, &track_room()).await;
    assert_eq!(
        board
            .ever
            .iter()
            .map(|t| (t.rider.username.as_str(), t.time_ds))
            .collect::<Vec<_>>(),
        [("ana", Some(167)), ("tom", Some(179)), ("lea", Some(182))]
    );
    assert_eq!(crate::api::place_old_rides(&server.state).unwrap(), 0);

    // A lap kept to the tenth only, before the hundredths, ranks by its
    // tenths: 17.9 s behind Tom's 17.86 s.
    server
        .state
        .db()
        .execute(
            "UPDATE activities SET best_s = 18, best_ds = 179, best_cs = NULL WHERE client_id = ?1",
            [format!("{:032x}", 4)],
        )
        .unwrap();
    let board = server.board_of(&lea, &track_room()).await;
    assert_eq!(
        board
            .ever
            .iter()
            .map(|t| (t.rider.username.as_str(), t.time_ds, t.time_cs))
            .collect::<Vec<_>>(),
        [
            ("tom", Some(179), Some(1786)),
            ("ana", Some(179), None),
            ("lea", Some(182), Some(1825))
        ]
    );
}

#[tokio::test]
async fn whoever_loses_a_first_place_is_told_and_all_rides_add_up() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let now = db::now();
    // Léa first (200 s), Tom behind (250 s): nobody is told.
    server
        .keep_lapping(&lea, lapping(1, now - 3600, 100, 700, Source::Trainer))
        .await;
    server
        .keep_lapping(&tom, lapping(2, now - 1800, 80, 600, Source::Trainer))
        .await;
    let notices = |rider: &Session| {
        let token = rider.token.clone();
        let server = &server;
        async move {
            let (status, notices) = server
                .call("GET", "/social/notices", Some(&token), None)
                .await;
            assert_eq!(status, StatusCode::OK);
            parse::<Notices>(notices)
        }
    };
    assert_eq!(notices(&lea).await.unseen, 0);
    // Tom takes both her first places (90 days, ever): one notice.
    server
        .keep_lapping(&tom, lapping(3, now - 60, 150, 600, Source::Trainer))
        .await;
    let told = notices(&lea).await;
    assert_eq!(told.unseen, 1);
    let notice = &told.notices[0];
    assert_eq!(notice.kind, NoticeKind::FirstLost);
    assert_eq!(notice.route.as_deref(), Some(ROUTE));
    assert_eq!(notice.rider.username, "tom");
    assert_eq!(notices(&tom).await.unseen, 0, "nobody to tell");
    // Mailed once it has settled, as the other notices.
    assert_eq!(
        crate::notices::run(&server.state, db::now() + 600).unwrap(),
        1
    );
    let mail = server
        .new_mails()
        .into_iter()
        .find(|mail| mail.to == "lea@example.org")
        .unwrap();
    assert!(mail.subject.contains("première place"), "{}", mail.subject);

    // What everyone rode, for a member.
    let (status, stats) = server.call("GET", "/stats", Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::OK);
    let stats: ServerStats = parse(stats);
    assert_eq!((stats.members, stats.rides), (3, 3));
    assert!(stats.distance_m > 15_000.0 && stats.moving_s > 1800);
    let (status, _) = server.call("GET", "/stats", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Their sum, and nothing else, on the home page for everybody.
    let home = String::from_utf8(server.get("/").await.body).unwrap();
    let km = crate::i18n::Lang::Fr.whole(stats.distance_m / 1000.0);
    assert!(
        home.contains(&format!("<strong>{km}</strong> <span>kilomètres</span>")),
        "{home}"
    );
    let band = &home[home.find("<section class=\"together\"").unwrap()..];
    let band = &band[..band.find("</section>").unwrap()];
    assert!(!band.contains("lea") && !band.contains("tom"), "{band}");
}

#[tokio::test]
async fn stars_are_counted_once_per_rider_and_shown_as_their_average() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;

    let (status, rating) = server.rate(&lea, 5).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        parse::<Rating>(rating),
        Rating {
            count: 1,
            average: 5.0,
            mine: Some(5)
        }
    );
    server.rate(&tom, 3).await;
    // Léa thinks again: her last word counts.
    server.rate(&lea, 4).await;
    let rating = server.board(&tom).await.rating;
    assert_eq!(
        (rating.count, rating.average, rating.mine),
        (2, 3.5, Some(3))
    );
    for wrong in [0, 6] {
        let (status, err) = server.rate(&lea, wrong).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(code(err), Some(ErrorCode::InvalidRating));
    }
    // An account that goes takes its stars along.
    let id = server.id_of(&admin, "tom").await;
    server
        .call(
            "DELETE",
            &format!("/admin/users/{id}"),
            Some(&admin.token),
            None,
        )
        .await;
    let rating = server.board(&lea).await.rating;
    assert_eq!(
        (rating.count, rating.average, rating.mine),
        (1, 4.0, Some(4))
    );
}

#[tokio::test]
async fn a_best_lap_is_a_ghost_to_ride_against() {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use rustine_net::routes::{Ghost, Untraced};

    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).ghosts);
    let room = route_room(ROUTE, LENGTH_M as f32);
    let now = db::now();
    let ghost = |rider: &str, recent: bool| {
        format!(
            "/routes/ghost?route={room}&rider={rider}&recent={}",
            u8::from(recent)
        )
    };

    // Léa's laps of 200 s, as they went: 10 m a second from the line.
    server
        .keep_lapping(&lea, lapping(1, now - 86_400, 100, 700, Source::Trainer))
        .await;
    let (status, got) = server
        .call("GET", &ghost("lea", true), Some(&tom.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let got: Ghost = parse(got);
    assert_eq!((got.rider.username.as_str(), got.time_s), ("lea", 200));
    assert_eq!(got.trace_dm.len(), 201);
    assert_eq!(got.trace_dm[10], 1000);
    assert_eq!(*got.trace_dm.last().unwrap(), 20_000);
    // Whoever has no lap there has no ghost; nor has a room that is not
    // one, nor a stranger.
    let (status, _) = server
        .call("GET", &ghost("tom", false), Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .call(
            "GET",
            "/routes/ghost?route=Tour&rider=lea",
            Some(&tom.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server.call("GET", &ghost("lea", false), None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // A lap kept before laps were traced is traced by the hour's
    // housekeeping, from the samples the server keeps.
    server
        .state
        .db()
        .execute("DELETE FROM lap_traces", [])
        .unwrap();
    let (status, _) = server
        .call("GET", &ghost("lea", false), Some(&tom.token), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(crate::api::trace_old_laps(&server.state).unwrap(), 1);
    assert_eq!(crate::api::trace_old_laps(&server.state).unwrap(), 0);
    let (status, _) = server
        .call("GET", &ghost("lea", false), Some(&tom.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);

    // A sealed ride's lap is traced as it comes, read once.
    let mut sealed = lapping(2, now - 3600, 125, 700, Source::Trainer);
    sealed.sealed = Some(URL_SAFE_NO_PAD.encode([1u8; 80]));
    server.keep_lapping(&tom, sealed).await;
    let (_, got) = server
        .call("GET", &ghost("tom", true), Some(&lea.token), None)
        .await;
    assert_eq!(parse::<Ghost>(got).time_s, 160);
    // One sealed before laps were traced: only its game can say how its
    // lap went, and the server takes it where it is the lap it knows.
    server
        .state
        .db()
        .execute("DELETE FROM lap_traces", [])
        .unwrap();
    assert_eq!(
        crate::api::trace_old_laps(&server.state).unwrap(),
        1,
        "Léa's"
    );
    let (status, untraced) = server
        .call("GET", "/activities/untraced", Some(&tom.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let untraced: Vec<Untraced> = parse(untraced);
    assert_eq!(untraced.len(), 1);
    assert_eq!(untraced[0].length_m, LENGTH_M);
    let lap = format!("/activities/{}/lap", untraced[0].id);
    let slower: Vec<u32> = (0..=200).map(|k| k * 100).collect();
    let (status, _) = server
        .call(
            "PUT",
            &lap,
            Some(&tom.token),
            Some(json!({ "trace_dm": slower })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "not his lap");
    let (status, _) = server
        .call(
            "PUT",
            &lap,
            Some(&lea.token),
            Some(json!({ "trace_dm": slower })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "not her ride");
    let his: Vec<u32> = (0..=160).map(|k| k * 125).collect();
    let (status, _) = server
        .call(
            "PUT",
            &lap,
            Some(&tom.token),
            Some(json!({ "trace_dm": his })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, got) = server
        .call("GET", &ghost("tom", false), Some(&lea.token), None)
        .await;
    assert_eq!(parse::<Ghost>(got).trace_dm, his);
    let (_, untraced) = server
        .call("GET", "/activities/untraced", Some(&tom.token), None)
        .await;
    assert!(parse::<Vec<Untraced>>(untraced).is_empty());
    let (status, _) = server
        .call(
            "PUT",
            &lap,
            Some(&tom.token),
            Some(json!({ "trace_dm": his })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "traced already");
}

#[tokio::test]
async fn the_climbs_of_a_route_have_their_fastest() {
    use rustine_net::activity::Climb;
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let now = db::now();
    let climb = Climb {
        from_m: 500,
        to_m: 1500,
    };
    // As the games found them: one the route cannot have is let go.
    let climbing = |id, dm_per_s, source| {
        let mut ride = lapping(id, now - 3600, dm_per_s, 600, source);
        ride.climbs = vec![
            climb,
            Climb {
                from_m: 1500,
                to_m: 4000,
            },
        ];
        ride
    };
    server
        .keep_lapping(&lea, climbing(1, 100, Source::Trainer))
        .await;
    server
        .keep_lapping(&tom, climbing(2, 80, Source::Trainer))
        .await;
    // On the keys, faster than anyone: no time.
    server
        .keep_lapping(&tom, climbing(3, 300, Source::Keyboard))
        .await;
    let board = server.board(&tom).await;
    assert_eq!(board.climbs.len(), 1);
    let up = &board.climbs[0];
    assert_eq!(up.climb, climb);
    assert_eq!(
        (up.leader.rider.username.as_str(), up.leader.time_s),
        ("lea", 100)
    );
    let mine = up.mine.as_ref().unwrap();
    assert_eq!((mine.rank, mine.time_s), (2, 125));
    let board = server.board(&lea).await;
    assert_eq!(board.climbs[0].mine.as_ref().unwrap().rank, 1);
    // The fastest up it has the polka-dot jersey; Tom has not.
    let climber = |rider: &Session| {
        let token = rider.token.clone();
        let server = &server;
        async move {
            let (_, mine) = server
                .call("GET", "/me/achievements", Some(&token), None)
                .await;
            parse::<rustine_net::achievements::Mine>(mine)
                .got
                .iter()
                .any(|got| got.key == rustine_net::achievements::Key::Climber)
        }
    };
    assert!(climber(&lea).await);
    assert!(!climber(&tom).await);
}

#[tokio::test]
async fn a_ride_whose_riders_stayed_together_makes_no_time() {
    use rustine_net::activity::Climb;
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let now = db::now();
    let climb = Climb {
        from_m: 500,
        to_m: 1500,
    };
    // Tom on his own, at 8 m/s: 250 s a lap.
    let mut alone = lapping(1, now - 7200, 80, 600, Source::Trainer);
    alone.climbs = vec![climb];
    server.keep_lapping(&tom, alone).await;
    // Léa faster, on a trainer too, but in a ride with friends who stay
    // together, each drawn towards the others: neither a lap nor a climb
    // of hers is timed.
    let mut drawn = lapping(2, now - 3600, 120, 600, Source::Trainer);
    drawn.together = true;
    drawn.climbs = vec![climb];
    server.keep_lapping(&lea, drawn).await;
    let board = server.board(&lea).await;
    assert_eq!(names(&board.recent), [("tom", 250)]);
    assert_eq!(names(&board.ever), [("tom", 250)]);
    assert_eq!((board.mine_recent, board.mine_ever), (None, None));
    assert_eq!(board.climbs.len(), 1);
    assert_eq!(board.climbs[0].leader.rider.username, "tom");
    assert_eq!(board.climbs[0].mine, None);
    // It is a ride of hers all the same: kept, and what it adds up to.
    let (status, mine) = server
        .call("GET", "/activities", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mine.as_array().map(Vec::len), Some(1));
    // The same ride on her own would have led.
    server
        .keep_lapping(&lea, lapping(3, now - 1800, 120, 600, Source::Trainer))
        .await;
    let board = server.board(&tom).await;
    assert_eq!(names(&board.recent)[0].0, "lea");
}

#[tokio::test]
async fn virtual_riders_ride_again_the_laps_of_the_board() {
    use rustine_net::ride::{RoomCount, ServerMessage};

    use super::flows::{heard, ride_on, say};

    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).virtual_riders);
    // Léa's laps of the route, 200 s each.
    server
        .keep_lapping(
            &lea,
            lapping(1, db::now() - 86_400, 100, 700, Source::Trainer),
        )
        .await;
    let room = route_room(ROUTE, LENGTH_M as f32);
    let addr = server.listen().await;
    let bearer = format!("Bearer {}", tom.token);
    let asking = format!("?route={room}&virtual=1");
    let rooms = || async {
        let (status, rooms) = server
            .call("GET", "/ride/rooms", Some(&lea.token), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        parse::<Vec<RoomCount>>(rooms)
    };

    // Tom rides it, asking for them: they come once he says where he is.
    let mut socket = ride_on(addr, &asking, &[("authorization", &bearer)])
        .await
        .unwrap();
    let ServerMessage::Welcome { riders, .. } = heard(&mut socket, |_| true).await else {
        panic!("no welcome");
    };
    assert!(riders.is_empty());
    say(&mut socket, 500.0).await;
    let ServerMessage::Joined { rider } =
        heard(&mut socket, |m| matches!(m, ServerMessage::Joined { .. })).await
    else {
        panic!("nobody came");
    };
    // Nobody's: a name made up, not Léa's.
    assert!(rider.virtual_rider);
    assert!(!rider.display_name.to_lowercase().contains("lea"));
    let ServerMessage::States { riders } =
        heard(&mut socket, |m| matches!(m, ServerMessage::States { .. })).await
    else {
        panic!("nowhere");
    };
    assert_eq!(riders.len(), 3);
    // Every member is told how many ride the route; a stranger is not.
    assert_eq!(
        rooms().await,
        vec![RoomCount {
            room,
            riders: 1,
            virtual_riders: 3
        }]
    );
    let (status, _) = server.call("GET", "/ride/rooms", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Gone with him.
    drop(socket);
    for _ in 0..50 {
        if rooms().await.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(rooms().await.is_empty());

    // A route nobody has a lap of: nothing to ride again.
    let elsewhere = route_room("Ailleurs", 3_000.0);
    let mut socket = ride_on(
        addr,
        &format!("?route={elsewhere}&virtual=1"),
        &[("authorization", &bearer)],
    )
    .await
    .unwrap();
    heard(&mut socket, |_| true).await;
    say(&mut socket, 500.0).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(
        rooms().await,
        vec![RoomCount {
            room: elsewhere,
            riders: 1,
            virtual_riders: 0
        }]
    );
}
