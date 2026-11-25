//! The sessions rides follow (`rustine_workout`), as the server meets
//! them: judged again on the ride's samples whatever the game says, a
//! session the catalogue does not hold as sent judged as the rider's own,
//! one that is not to be judged let go with the ride kept; given back
//! with the ride, to its rider alone; and what they make a rider achieve.

use axum::http::StatusCode;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rustine_net::achievements::{Key, Mine};
use rustine_net::activity::{ActivityDetail, ActivitySummary, NewActivity, SessionResult};
use rustine_net::api::{ServerInfo, Session};
use rustine_workout::model::{Role, Target, Workout, steady};
use rustine_workout::{WorkoutRun, catalogue};
use serde_json::json;

use super::flows::{open_server, ride, sent};
use crate::testutil::{TestServer, parse};

/// The catalogue's `key` as ridden at `ftp_w`.
fn run_of(key: &str, ftp_w: u16) -> WorkoutRun {
    let entry = catalogue::find(key).unwrap();
    WorkoutRun {
        key: entry.key.to_string(),
        version: entry.version,
        ftp_w,
        workout: entry.workout(),
        skips: Vec::new(),
        erg: Vec::new(),
    }
}

/// A ride that follows `run` as it asks, a little over, `name`d.
fn following(name: u32, started_at: i64, run: WorkoutRun) -> NewActivity {
    let ftp = u32::from(run.ftp_w);
    let mut power = Vec::new();
    for flat in run.workout.steps() {
        for k in 0..flat.step.seconds {
            let pm = match flat.step.target {
                Target::Power { .. } => u32::from(flat.step.target_at(k).unwrap_or(0)) + 10,
                Target::Max { floor } => u32::from(floor) + 100,
                Target::Free => 600,
            };
            power.push((ftp * pm / 1000) as u16);
        }
    }
    let mut new = ride(name, started_at, power.len() as u32);
    new.samples.power_w = power;
    new.workout = Some(run);
    new
}

impl TestServer {
    async fn keep_session(&self, who: &Session, ride: &NewActivity) -> ActivitySummary {
        let (status, kept) = self
            .call("POST", "/activities", Some(&who.token), sent(ride))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        parse(kept)
    }

    async fn achieved(&self, who: &Session) -> Mine {
        let (status, mine) = self
            .call("GET", "/me/achievements", Some(&who.token), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        parse(mine)
    }
}

fn tier(mine: &Mine, key: Key) -> u8 {
    mine.got
        .iter()
        .find(|got| got.key == key)
        .map_or(0, |got| got.tier)
}

fn value(mine: &Mine, key: Key) -> f64 {
    mine.progress
        .iter()
        .find(|p| p.key == key)
        .map_or(0.0, |p| p.value)
}

#[tokio::test]
async fn a_session_s_ride_is_judged_again_by_the_server() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).training);
    let now = crate::db::now();

    // Seiler's 4 × 8 ridden as asked: the server's own score, as the
    // crate works it out.
    let new = following(1, now - 4 * 86_400, run_of("seiler_4x8", 250));
    let kept = server.keep_session(&lea, &new).await;
    let session = kept.session.clone().expect("judged");
    let (expected, score) =
        SessionResult::judge(new.workout.as_ref().unwrap(), &new.samples).unwrap();
    assert_eq!(session, expected);
    assert_eq!(session.key, "seiler_4x8");
    assert_eq!((session.score, session.completion_pm), (100, 1000));
    assert_eq!(session.erg_pm, 0);
    assert!(score.road_judged_s >= 20 * 60);

    // Given back with the ride, in the list and alone; to its rider only.
    let path = format!("/activities/{}", kept.id);
    let (_, detail) = server.call("GET", &path, Some(&lea.token), None).await;
    assert_eq!(
        parse::<ActivityDetail>(detail).summary.session,
        Some(expected.clone())
    );
    let (_, listed) = server
        .call("GET", "/activities", Some(&lea.token), None)
        .await;
    let listed: Vec<ActivitySummary> = parse(listed);
    assert_eq!(listed[0].session, Some(expected));
    let (status, _) = server.call("GET", &path, Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // A plain ride says none.
    let plain = server
        .keep_session(&lea, &ride(2, now - 3 * 86_400, 600))
        .await;
    assert_eq!(plain.session, None);

    // A session, held on the road 95 % of twenty minutes and more; no
    // hard minutes yet, without an FTP of its day.
    let mine = server.achieved(&lea).await;
    assert_eq!(tier(&mine, Key::Sessions), 1);
    assert_eq!(tier(&mine, Key::OnTarget), 1);
    assert_eq!(value(&mine, Key::HardMinutes), 0.0);

    // With her FTP said the day before (after that first one), two more:
    // their efforts at 105 % count, over the hour.
    let said = json!({ "ftp_w": 250, "how": "entered" });
    let (status, _) = server
        .call("PUT", "/me/fitness", Some(&lea.token), Some(said))
        .await;
    assert_eq!(status, StatusCode::OK);
    server
        .state
        .db()
        .execute("UPDATE fitness_marks SET at = at - 86400", [])
        .unwrap();
    server
        .keep_session(
            &lea,
            &following(3, now - 3600 * 5, run_of("seiler_4x8", 250)),
        )
        .await;
    // Ridden at an FTP well under hers: its minutes do not count.
    server
        .keep_session(
            &lea,
            &following(4, now - 3600 * 3, run_of("seiler_4x8", 200)),
        )
        .await;
    let mine = server.achieved(&lea).await;
    assert_eq!(value(&mine, Key::Sessions), 3.0);
    assert_eq!(value(&mine, Key::HardMinutes), 31.0);
    assert_eq!(tier(&mine, Key::HardMinutes), 0);
    server
        .keep_session(&lea, &following(5, now - 3600, run_of("seiler_4x8", 250)))
        .await;
    let mine = server.achieved(&lea).await;
    assert_eq!(value(&mine, Key::HardMinutes), 63.0);
    assert_eq!(tier(&mine, Key::HardMinutes), 1);

    // Gone with the ride.
    let (status, _) = server.call("DELETE", &path, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let left: i64 = server
        .state
        .db()
        .query_row("SELECT COUNT(*) FROM session_results", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 3);
}

#[tokio::test]
async fn what_the_game_says_of_a_session_is_not_taken_on_trust() {
    let server = open_server();
    let admin = server.admin().await;
    let tom = server.player(&admin, "tom").await;
    let now = crate::db::now();

    // Seiler's name on an hour at half the FTP: judged as his own.
    let mut forged = run_of("seiler_4x8", 250);
    forged.workout = Workout {
        parts: vec![steady(3600, Role::Work, 50)],
    };
    let kept = server
        .keep_session(&tom, &following(1, now - 3 * 86_400, forged))
        .await;
    let session = kept.session.expect("judged");
    assert_eq!(session.key, "");
    assert_eq!(session.score, 100);

    // A session not to be judged (an FTP no rider has): the ride is kept,
    // without it.
    let mut new = following(2, now - 2 * 86_400, run_of("tabata", 250));
    new.workout.as_mut().unwrap().ftp_w = 20;
    let kept = server.keep_session(&tom, &new).await;
    assert_eq!(kept.session, None);

    // Ridden short of its powers: the samples say so, whatever the game
    // thinks.
    let mut short = following(3, now - 86_400, run_of("threshold_2x20", 250));
    for w in &mut short.samples.power_w {
        *w = *w * 3 / 4;
    }
    let session = server.keep_session(&tom, &short).await.session.unwrap();
    assert!(session.score < 75, "{session:?}");

    // The trainer holding the power all along: the same score, said, and
    // no twenty minutes on the road for the achievement. His own hour,
    // however well held, counts for none: the catalogue's only.
    let mut held = run_of("seiler_4x8", 250);
    held.erg = vec![0];
    let session = server
        .keep_session(&tom, &following(4, now - 3600, held))
        .await
        .session
        .unwrap();
    assert_eq!((session.score, session.erg_pm), (100, 1000));
    let mine = server.achieved(&tom).await;
    assert_eq!(tier(&mine, Key::OnTarget), 0);
    assert_eq!(value(&mine, Key::Sessions), 2.0);
}

#[tokio::test]
async fn a_sealed_ride_s_session_is_judged_as_it_comes() {
    let server = open_server();
    let admin = server.admin().await;
    let mut new = following(1, crate::db::now() - 7200, run_of("ronnestad_30_15", 260));
    new.sealed = Some(URL_SAFE_NO_PAD.encode([1u8; 80]));
    let kept = server.keep_session(&admin, &new).await;
    assert!(kept.sealed);
    let session = kept.session.expect("judged as it came");
    assert_eq!(
        (session.key.as_str(), session.score),
        ("ronnestad_30_15", 100)
    );
}

/// Lea's plan, as she reads it.
async fn plan_of(server: &TestServer, who: &Session) -> rustine_net::training::Training {
    let (status, training) = server
        .call("GET", "/me/training", Some(&who.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    parse(training)
}

#[tokio::test]
async fn a_plan_goes_in_its_order_and_ends() {
    use rustine_net::training::Training;
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let now = crate::db::now();
    assert_eq!(plan_of(&server, &lea).await, Training::default());

    // Back after a break, on Tuesdays, Thursdays and Saturdays, reminded
    // at six in the evening, an hour east of UTC.
    let enrol = json!({ "key": "comeback", "days": 0b0010_1010, "reminder_hour": 18, "utc_offset_s": 3600 });
    let (status, training) = server
        .call(
            "PUT",
            "/me/training/plan",
            Some(&lea.token),
            Some(enrol.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let followed = parse::<Training>(training).plan.expect("followed");
    assert_eq!(
        (followed.key.as_str(), followed.done.len()),
        ("comeback", 0)
    );
    // A plan the server does not have, or no day at all.
    for wrong in [
        json!({ "key": "moon", "days": 1 }),
        json!({ "key": "comeback", "days": 0 }),
    ] {
        let (status, answer) = server
            .call("PUT", "/me/training/plan", Some(&lea.token), Some(wrong))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            super::flows::code(answer),
            Some(rustine_net::api::ErrorCode::InvalidPlan)
        );
    }

    // It starts with a test: a session first does not count.
    server
        .keep_session(&lea, &following(1, now + 60, run_of("endurance_60", 250)))
        .await;
    assert!(plan_of(&server, &lea).await.plan.unwrap().done.is_empty());
    let said = json!({ "ftp_w": 240, "how": "test" });
    let (status, _) = server
        .call("PUT", "/me/fitness", Some(&lea.token), Some(said))
        .await;
    assert_eq!(status, StatusCode::OK);
    let done = plan_of(&server, &lea).await.plan.unwrap().done;
    assert_eq!((done.len(), done[0].ride), (1, None));
    // Then its endurance hour: counted, with its ride and its score.
    let kept = server
        .keep_session(&lea, &following(2, now + 120, run_of("endurance_60", 240)))
        .await;
    let done = plan_of(&server, &lea).await.plan.unwrap().done;
    assert_eq!(done.len(), 2);
    assert_eq!(
        (done[1].ride, done[1].score),
        (Some(kept.id), kept.session.map(|s| s.score))
    );
    // Its cadence, ridden half way: not yet.
    let mut half = following(3, now + 7200, run_of("cadence", 240));
    let keep = half.samples.power_w.len() / 2;
    half.samples.power_w.truncate(keep);
    half.samples.speed_cms.truncate(keep);
    half.samples.cadence_rpm.truncate(keep);
    half.samples.distance_dm.truncate(keep);
    half.samples.heart_bpm.truncate(keep);
    half.samples.altitude_dm.truncate(keep);
    half.samples.lat_e7.truncate(keep);
    half.samples.lon_e7.truncate(keep);
    half.samples.grade_pct.truncate(keep);
    server.keep_session(&lea, &half).await;
    assert_eq!(plan_of(&server, &lea).await.plan.unwrap().done.len(), 2);

    // Other days, the same plan: what was done stays.
    let mondays =
        json!({ "key": "comeback", "days": 1, "reminder_hour": 18, "utc_offset_s": 3600 });
    let (_, training) = server
        .call("PUT", "/me/training/plan", Some(&lea.token), Some(mondays))
        .await;
    let followed = parse::<Training>(training).plan.unwrap();
    assert_eq!((followed.days, followed.done.len()), (1, 2));

    // At six on the next Monday in her time: reminded, once.
    let next = followed.schedule(now)[0];
    let at_six = next * 86_400 - 3600 + 18 * 3600 + 60;
    server.new_mails();
    assert_eq!(
        crate::training::remind(&server.state, at_six - 3600).unwrap(),
        0
    );
    assert_eq!(crate::training::remind(&server.state, at_six).unwrap(), 1);
    assert_eq!(
        crate::training::remind(&server.state, at_six + 120).unwrap(),
        0
    );
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");
    assert!(
        mails[0].subject.contains("séance du jour"),
        "{}",
        mails[0].subject
    );

    // All but its last test done: the test ends it.
    let plan = rustine_workout::plans::find("comeback").unwrap();
    let all: Vec<_> = std::iter::repeat_n(done[1], plan.len() - 1).collect();
    server
        .state
        .db()
        .execute(
            "UPDATE plan_enrolments SET done = ?1",
            [serde_json::to_string(&all).unwrap()],
        )
        .unwrap();
    let said = json!({ "ftp_w": 255, "how": "test" });
    server
        .call("PUT", "/me/fitness", Some(&lea.token), Some(said))
        .await;
    let training = plan_of(&server, &lea).await;
    assert!(training.plan.unwrap().over());
    assert_eq!(training.finished[0].key, "comeback");
    assert_eq!(tier(&server.achieved(&lea).await, Key::PlanDone), 1);
    // A reminder no more: nothing is left of it.
    assert_eq!(
        crate::training::remind(&server.state, at_six + 7 * 86_400).unwrap(),
        0
    );

    // Left: nothing followed, what was finished kept.
    let (status, training) = server
        .call("DELETE", "/me/training/plan", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let training: Training = parse(training);
    assert_eq!((training.plan, training.finished.len()), (None, 1));
    // For her alone: nobody else's to read.
    let (status, _) = server.call("GET", "/me/training", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
