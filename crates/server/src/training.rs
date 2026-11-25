//! A rider's training plan (`rustine_net::training`), as the server keeps
//! it: the plan followed and what of it was done, the plans finished; a
//! session counts when the server judged it, in the plan's order
//! ([`ride_kept`]), its test when an FTP is taken from one
//! ([`test_taken`]); and the reminders, a mail on a day a session is
//! suggested at the hour the rider chose ([`remind`], every minute). For
//! the rider alone.

use std::time::Duration;

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use rustine_net::activity::SessionResult;
use rustine_net::api::AccountState;
use rustine_net::training::{DONE_PM, Done, Enrol, Finished, Following, Training};
use rustine_workout::plans::Item;

use crate::db;
use crate::state::AppState;

/// The plan `user` follows.
pub fn following(conn: &Connection, user: i64) -> Result<Option<Following>> {
    let row = conn
        .query_row(
            "SELECT key, version, started_at, days, done, reminder_hour, utc_offset_s \
             FROM plan_enrolments WHERE user_id = ?1",
            [user],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<i64>>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            },
        )
        .optional()?;
    Ok(row.map(
        |(key, version, started_at, days, done, reminder_hour, utc_offset_s)| Following {
            key,
            version: version.clamp(0, i64::from(u16::MAX)) as u16,
            started_at,
            days: days.clamp(0, 0x7f) as u8,
            done: serde_json::from_str(&done).unwrap_or_default(),
            reminder_hour: reminder_hour.map(|h| h.clamp(0, 23) as u8),
            utc_offset_s: utc_offset_s.clamp(-14 * 3600, 14 * 3600) as i32,
        },
    ))
}

/// What `user` follows and finished.
pub fn training(conn: &Connection, user: i64) -> Result<Training> {
    let finished = conn
        .prepare(
            "SELECT key, finished_at FROM plans_finished WHERE user_id = ?1 ORDER BY finished_at",
        )?
        .query_map([user], |r| {
            Ok(Finished {
                key: r.get(0)?,
                at: r.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Training {
        plan: following(conn, user)?,
        finished,
    })
}

/// `user` follows `enrol`'s plan from `now`: afresh, unless it is the one
/// they follow, whose days and reminder change.
pub fn enrol(conn: &Connection, user: i64, enrol: &Enrol, now: i64) -> Result<()> {
    let Some(plan) = rustine_workout::plans::find(&enrol.key) else {
        anyhow::bail!("no plan {}", enrol.key);
    };
    let same = following(conn, user)?.is_some_and(|f| f.key == plan.key && !f.over());
    if same {
        conn.execute(
            "UPDATE plan_enrolments SET days = ?2, reminder_hour = ?3, utc_offset_s = ?4 \
             WHERE user_id = ?1",
            params![user, enrol.days, enrol.reminder_hour, enrol.utc_offset_s],
        )?;
    } else {
        conn.execute(
            "INSERT OR REPLACE INTO plan_enrolments (user_id, key, version, started_at, days, \
             done, reminder_hour, utc_offset_s, reminded_day) \
             VALUES (?1, ?2, ?3, ?4, ?5, '[]', ?6, ?7, NULL)",
            params![
                user,
                plan.key,
                plan.version,
                now,
                enrol.days,
                enrol.reminder_hour,
                enrol.utc_offset_s
            ],
        )?;
    }
    Ok(())
}

/// `user` follows no plan any more: what they did of it goes with it.
pub fn leave(conn: &Connection, user: i64) -> Result<()> {
    conn.execute("DELETE FROM plan_enrolments WHERE user_id = ?1", [user])?;
    Ok(())
}

/// The next item of `user`'s plan is done at `at`, if `fits` it: kept,
/// and the plan finished once it was its last. Whether it counted.
fn advance(
    conn: &Connection,
    user: i64,
    at: i64,
    done: Done,
    fits: impl Fn(Item) -> bool,
) -> Result<bool> {
    let Some(mut following) = following(conn, user)? else {
        return Ok(false);
    };
    let Some(plan) = following.plan() else {
        return Ok(false);
    };
    let next = plan.next(following.done.len());
    if at < following.started_at || !next.is_some_and(|(_, item)| fits(item)) {
        return Ok(false);
    }
    following.done.push(done);
    conn.execute(
        "UPDATE plan_enrolments SET done = ?2 WHERE user_id = ?1",
        params![user, serde_json::to_string(&following.done)?],
    )?;
    if following.over() {
        conn.execute(
            "INSERT INTO plans_finished (user_id, key, finished_at) VALUES (?1, ?2, ?3)",
            params![user, following.key, at],
        )?;
    }
    Ok(true)
}

/// A ride of `user`'s that started at `at`, kept as `ride`, followed the
/// session the server judged `result`: the plan's next one, ridden enough,
/// counts.
pub fn ride_kept(
    conn: &Connection,
    user: i64,
    ride: i64,
    at: i64,
    result: &SessionResult,
) -> Result<bool> {
    if result.key.is_empty() || result.completion_pm < DONE_PM {
        return Ok(false);
    }
    let done = Done {
        at,
        ride: Some(ride),
        score: Some(result.score),
    };
    advance(conn, user, at, done, |item| {
        item.key() == Some(result.key.as_str())
    })
}

/// `user` took an FTP from a test at `now`: the plan's next test counts.
pub fn test_taken(conn: &Connection, user: i64, now: i64) -> Result<bool> {
    let done = Done {
        at: now,
        ride: None,
        score: None,
    };
    advance(conn, user, now, done, |item| item == Item::Test)
}

/// How many plans `user` finished.
pub fn finished(conn: &Connection, user: i64) -> Result<f64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM plans_finished WHERE user_id = ?1",
        [user],
        |r| r.get::<_, i64>(0),
    )? as f64)
}

const EVERY: Duration = Duration::from_secs(60);

/// Mails the reminders every minute, for as long as the server lives.
pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(EVERY);
        loop {
            tick.tick().await;
            let worker = state.clone();
            match tokio::task::spawn_blocking(move || remind(&worker, db::now())).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => tracing::error!("training reminders not mailed: {e:#}"),
                Err(e) => tracing::error!("the training reminders stopped: {e}"),
            }
        }
    });
}

/// Mails the riders whose hour it is at `now`, on a day their plan
/// suggests a session they have not ridden yet, once that day. How many.
pub fn remind(state: &AppState, now: i64) -> Result<usize> {
    let due: Vec<i64> = state
        .db()
        .prepare("SELECT user_id FROM plan_enrolments WHERE reminder_hour IS NOT NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut sent = 0;
    for user_id in due {
        let (following, reminded, user) = {
            let conn = state.db();
            let Some(following) = following(&conn, user_id)? else {
                continue;
            };
            let reminded: Option<i64> = conn.query_row(
                "SELECT reminded_day FROM plan_enrolments WHERE user_id = ?1",
                [user_id],
                |r| r.get(0),
            )?;
            (following, reminded, db::user_by_id(&conn, user_id)?)
        };
        let (Some(hour), Some(user)) = (following.reminder_hour, user) else {
            continue;
        };
        let local = now + i64::from(following.utc_offset_s);
        let today = local.div_euclid(86_400);
        let now_hour = local.rem_euclid(86_400) / 3600;
        if now_hour != i64::from(hour) || reminded == Some(today) {
            continue;
        }
        // A session suggested today, not ridden yet.
        if following.schedule(now).first() != Some(&today) {
            continue;
        }
        state.db().execute(
            "UPDATE plan_enrolments SET reminded_day = ?2 WHERE user_id = ?1",
            params![user_id, today],
        )?;
        let (AccountState::Active, Some(address)) = (user.state, user.email.as_deref()) else {
            continue;
        };
        let mail = state
            .texts()
            .speaking(user.lang)
            .training_reminder(address, &user.display_name);
        state.mailer().notify(mail, now);
        sent += 1;
    }
    Ok(sent)
}
