//! What riders achieve (`rustine_net::achievements`): measured from what
//! the server keeps (what rides add up to and their bests, the sessions
//! they followed as it judged them, the boards, bravos, proposals and
//! fitness marks), never from what a game says.
//! A tier is kept with when it was first reached and never lost, and so
//! is the gold of the Col du Lurenberg ridden under an hour; a rider is
//! measured again when a ride of theirs comes, when they or another
//! member look, and every hour (`maintenance.rs`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::OnceLock;

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use rustine_net::achievements::{
    Audience, CATALOGUE, Choice, EVEREST_M, Got, Key, Mine, Progress, SHOWCASE, Shown,
};
use rustine_net::fitness::Bests;

/// The Col du Lurenberg's room: the game names it from the file it makes.
fn col_room() -> &'static str {
    static ROOM: OnceLock<String> = OnceLock::new();
    ROOM.get_or_init(|| {
        let json = rustine_world::listenbourg::col_du_lurenberg();
        let length = rustine_world::Route::summary(&json).map_or(0.0, |s| s.length);
        rustine_net::ride::route_room(rustine_world::listenbourg::NAME, length)
    })
}

/// The rooms of Listenbourg's own roads: the col's, and those
/// `rustine_world::corridor` makes.
fn listenbourg_rooms() -> &'static [String] {
    static ROOMS: OnceLock<Vec<String>> = OnceLock::new();
    ROOMS.get_or_init(|| {
        std::iter::once(col_room().to_string())
            .chain(
                rustine_world::corridor::roads()
                    .iter()
                    .map(|(name, length)| rustine_net::ride::route_room(name, *length)),
            )
            .collect()
    })
}

/// A week, Monday to Sunday, of a time where the rider was.
fn week_of(at: i64, offset_s: i64) -> i64 {
    // 1970-01-01 was a Thursday: three days on, a Monday.
    (at + offset_s + 3 * 86_400).div_euclid(7 * 86_400)
}

/// The share of a session ridden for it to count, thousandths.
const SESSION_DONE_PM: i64 = 800;
/// A session held to its powers this share of its seconds on the road…
const ON_TARGET_PCT: i64 = 95;
/// …of this many at least.
const ON_TARGET_S: i64 = 20 * 60;
/// A session counts its hard minutes when ridden at this share of the
/// FTP of its day at least, percent.
const HARD_FTP_PCT: i64 = 95;

/// The most weeks in a row with a ride.
fn weeks_in_a_row(mut weeks: Vec<i64>) -> f64 {
    weeks.sort_unstable();
    weeks.dedup();
    let (mut best, mut run) = (0, 0);
    for (k, week) in weeks.iter().enumerate() {
        run = if k > 0 && weeks[k - 1] + 1 == *week {
            run + 1
        } else {
            1
        };
        best = best.max(run);
    }
    f64::from(best)
}

/// What a rider's values are now, key by key, as their tiers count them.
pub fn measure(conn: &Connection, user: i64) -> Result<Vec<(Key, f64)>> {
    let one = |sql: &str| -> Result<f64> {
        Ok(conn
            .query_row(sql, [user], |r| r.get::<_, Option<f64>>(0))?
            .unwrap_or(0.0))
    };
    let rides = one("SELECT COUNT(*) FROM activities WHERE user_id = ?1")?;
    let km = one("SELECT SUM(distance_m) / 1000.0 FROM activities WHERE user_id = ?1")?;
    let centuries =
        one("SELECT COUNT(*) FROM activities WHERE user_id = ?1 AND distance_m >= 100000")?;
    let highest = one("SELECT MAX(climb_m) FROM activities WHERE user_id = ?1")?;
    let climbed = one("SELECT SUM(climb_m) FROM activities WHERE user_id = ?1")?;
    let month = one(
        "SELECT MAX(climbed) FROM (SELECT SUM(climb_m) AS climbed FROM activities \
         WHERE user_id = ?1 \
         GROUP BY strftime('%Y-%m', started_at + COALESCE(utc_offset_s, 0), 'unixepoch'))",
    )?;
    // The col, to its top (its gold, under an hour, is `col_under_an_hour`).
    let lurenberg: f64 = conn.query_row(
        "SELECT COUNT(*) FROM activities WHERE user_id = ?1 AND room = ?2 AND best_s IS NOT NULL",
        params![user, col_room()],
        |r| r.get::<_, i64>(0),
    )? as f64;
    // The laps of the velodrome: the whole laps of each ride without a
    // route, on a trainer (not at the keys, nor a power made up), from
    // the distance the server worked out.
    let track_laps: f64 = conn.query_row(
        "SELECT COALESCE(SUM(CAST(distance_m / ?2 AS INTEGER)), 0) FROM activities \
         WHERE user_id = ?1 AND route IS NULL AND source = 'trainer'",
        params![user, f64::from(rustine_net::activity::TRACK_LAP_M)],
        |r| r.get::<_, i64>(0),
    )? as f64;
    // The shared routes ridden whole: a country's, then all of them.
    let finished: Vec<String> = conn
        .prepare("SELECT DISTINCT room FROM activities WHERE user_id = ?1 AND best_s IS NOT NULL")?
        .query_map([user], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut countries: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut shared_rooms = Vec::new();
    let mut query = conn.prepare("SELECT name, length_m, COALESCE(country, '') FROM routes")?;
    for row in query.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, f64>(1)?,
            r.get::<_, String>(2)?,
        ))
    })? {
        let (name, length, country) = row?;
        let room = rustine_net::ride::route_room(&name, length as f32);
        let entry = countries.entry(country).or_default();
        entry.0 += 1;
        if finished.contains(&room) {
            entry.1 += 1;
        }
        shared_rooms.push(room);
    }
    let all_done = shared_rooms.len() >= 2 && shared_rooms.iter().all(|r| finished.contains(r));
    let a_country = countries
        .values()
        .any(|(routes, done)| *routes >= 2 && done == routes);
    let explorer = if all_done {
        2.0
    } else if a_country {
        1.0
    } else {
        0.0
    };
    // The first to ride a shared route whole.
    let mut pioneer = 0.0;
    for room in shared_rooms.iter().filter(|room| finished.contains(room)) {
        let first: Option<i64> = conn
            .query_row(
                "SELECT user_id FROM activities WHERE room = ?1 AND best_s IS NOT NULL \
                 ORDER BY started_at, id LIMIT 1",
                [room],
                |r| r.get(0),
            )
            .optional()?;
        if first == Some(user) {
            pioneer = 1.0;
            break;
        }
    }
    let builder = one("SELECT COUNT(*) FROM proposals WHERE user_id = ?1 AND state = 'published'")?;
    let weeks: Vec<i64> = conn
        .prepare("SELECT started_at, COALESCE(utc_offset_s, 0) FROM activities WHERE user_id = ?1")?
        .query_map([user], |r| Ok(week_of(r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let test = one(
        "SELECT COUNT(*) FROM fitness_marks WHERE user_id = ?1 AND kind = 'ftp' AND how = 'test'",
    )?;
    // The FTP over time, to measure each ride by the one of its day.
    let ftps: Vec<(i64, i64, String)> = conn
        .prepare(
            "SELECT at, value, how FROM fitness_marks WHERE user_id = ?1 AND kind = 'ftp' \
             ORDER BY at, id",
        )?
        .query_map([user], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let rises = ftps
        .windows(2)
        .filter(|w| w[1].2 == "rides" && w[1].1 > w[0].1)
        .count() as f64;
    let mut red_zone = 0.0;
    // The best watts held 3 s (`peak_w`; where a ride's seconds are
    // sealed, its 5 s, which it held at least), 20 minutes and an hour: a
    // trainer's alone (`Bests`).
    let (mut peak, mut twenty, mut hour) = (0u16, 0u16, 0u16);
    let mut query = conn.prepare(
        "SELECT started_at, bests, peak_w FROM activities \
         WHERE user_id = ?1 AND bests IS NOT NULL",
    )?;
    for row in query.query_map([user], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<i64>>(2)?,
        ))
    })? {
        let (at, bests, peak_w) = row?;
        let Ok(bests) = serde_json::from_str::<Bests>(&bests) else {
            continue;
        };
        let peak_w = peak_w.map_or(0, |w| w.clamp(0, i64::from(u16::MAX)) as u16);
        peak = peak.max(peak_w).max(bests.power_over(5).unwrap_or(0));
        twenty = twenty.max(bests.power_over(1200).unwrap_or(0));
        hour = hour.max(bests.power_over(3600).unwrap_or(0));
        let Some(five) = bests.power_over(300) else {
            continue;
        };
        let ftp = ftps.iter().rev().find(|(when, ..)| *when <= at);
        if ftp.is_some_and(|(_, ftp, _)| f64::from(five) >= 1.2 * *ftp as f64) {
            red_zone += 1.0;
        }
    }
    // What the trainer was turned with, kilowatt-hours.
    let kwh = one(
        "SELECT SUM(energy_kj) / 3600.0 FROM activities WHERE user_id = ?1 AND source = 'trainer'",
    )?;
    // The catalogue's sessions, as the server judged them (one of the
    // rider's own may ask anything).
    let sessions: f64 = conn.query_row(
        "SELECT COUNT(*) FROM session_results s JOIN activities a ON a.id = s.activity_id \
         WHERE a.user_id = ?1 AND s.known = 1 AND s.completion_pm >= ?2",
        params![user, SESSION_DONE_PM],
        |r| r.get::<_, i64>(0),
    )? as f64;
    let on_target: f64 = conn.query_row(
        "SELECT COUNT(*) FROM session_results s JOIN activities a ON a.id = s.activity_id \
         WHERE a.user_id = ?1 AND s.known = 1 AND s.road_judged_s >= ?2 \
         AND s.road_in_band_s * 100 >= s.road_judged_s * ?3",
        params![user, ON_TARGET_S, ON_TARGET_PCT],
        |r| r.get::<_, i64>(0),
    )? as f64;
    // Its hard minutes count where it was ridden at the FTP of its day.
    let mut hard_s = 0i64;
    let mut query = conn.prepare(
        "SELECT a.started_at, s.ftp_w, s.hard_s FROM session_results s \
         JOIN activities a ON a.id = s.activity_id \
         WHERE a.user_id = ?1 AND s.known = 1 AND s.hard_s > 0",
    )?;
    for row in query.query_map([user], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })? {
        let (at, ftp_w, seconds) = row?;
        let ftp = ftps.iter().rev().find(|(when, ..)| *when <= at);
        if ftp.is_some_and(|(_, ftp, _)| ftp_w * 100 >= *ftp * HARD_FTP_PCT) {
            hard_s += seconds;
        }
    }
    let given = one("SELECT COUNT(*) FROM bravos WHERE user_id = ?1")?;
    let received = one(
        "SELECT COUNT(*) FROM bravos b JOIN activities a ON a.id = b.activity_id \
         WHERE a.user_id = ?1",
    )?;
    // The routes whose board they led: once (lost since, by its name),
    // or now.
    let mut led: BTreeSet<String> = conn
        .prepare("SELECT DISTINCT route FROM firsts_lost WHERE user_id = ?1")?
        .query_map([user], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for room in &finished {
        let leader: Option<(i64, Option<String>)> = conn
            .query_row(
                &format!(
                    "SELECT a.user_id, a.route FROM activities a \
                     JOIN users u ON u.id = a.user_id AND u.state = 'active' \
                     WHERE a.room = ?1 AND a.best_s IS NOT NULL \
                     ORDER BY {}, a.started_at LIMIT 1",
                    crate::db::LAP_KEY
                ),
                [room],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((_, route)) = leader.filter(|(leader, _)| *leader == user) {
            // The velodrome's board: its track's name, as a first place
            // lost there says it.
            led.insert(route.unwrap_or_else(|| rustine_net::ride::TRACK_ROUTE.to_string()));
        }
    }
    let first = led.len() as f64;
    // The fastest up a climb of a route, ever (a tier is never lost).
    let climber = one("SELECT COUNT(*) FROM (SELECT c.room, c.from_m, c.to_m, \
         (SELECT a2.user_id FROM climb_times c2 JOIN activities a2 ON a2.id = c2.activity_id \
          JOIN users u2 ON u2.id = a2.user_id AND u2.state = 'active' \
          WHERE c2.room = c.room AND c2.from_m = c.from_m AND c2.to_m = c.to_m \
          ORDER BY c2.time_s, a2.started_at LIMIT 1) AS leader \
         FROM climb_times c JOIN activities a ON a.id = c.activity_id \
         WHERE a.user_id = ?1 GROUP BY c.room, c.from_m, c.to_m) WHERE leader = ?1")?;
    // Souvenirs: the rides whose game said it saw each.
    let mut seen: BTreeMap<String, f64> = BTreeMap::new();
    let mut query = conn
        .prepare("SELECT souvenirs FROM activities WHERE user_id = ?1 AND souvenirs IS NOT NULL")?;
    for row in query.query_map([user], |r| r.get::<_, String>(0))? {
        let said: Vec<String> = serde_json::from_str(&row?).unwrap_or_default();
        for souvenir in said {
            *seen.entry(souvenir).or_default() += 1.0;
        }
    }
    let rides_that_saw = |key: Key| {
        key.souvenir()
            .and_then(|s| seen.get(s.as_str()).copied())
            .unwrap_or(0.0)
    };
    Ok(vec![
        (Key::Rainbow, rides_that_saw(Key::Rainbow)),
        (Key::ShootingStar, rides_that_saw(Key::ShootingStar)),
        (Key::Storm, rides_that_saw(Key::Storm)),
        (Key::Snowfall, rides_that_saw(Key::Snowfall)),
        (Key::NightRide, rides_that_saw(Key::NightRide)),
        (Key::FirstRide, rides),
        (Key::Kilometres, km),
        (Key::Century, centuries),
        (Key::VerticalKm, highest),
        (Key::Everest, climbed),
        (Key::EverestMonth, month),
        (Key::Everesting, highest.min(EVEREST_M * 2.0)),
        (Key::Lurenberg, lurenberg),
        (
            Key::Listenbourg,
            listenbourg_rooms()
                .iter()
                .filter(|room| finished.contains(room))
                .count() as f64,
        ),
        (Key::TrackLaps, track_laps),
        (Key::Explorer, explorer),
        (Key::Pioneer, pioneer),
        (Key::Builder, builder),
        (Key::Regular, weeks_in_a_row(weeks)),
        (Key::Test, test),
        (Key::RedZone, red_zone),
        (Key::Rise, rises),
        (Key::Peak, f64::from(peak)),
        (Key::TwentyMinutes, f64::from(twenty)),
        (Key::HourPower, f64::from(hour)),
        (Key::Energy, kwh),
        (Key::Sessions, sessions),
        (Key::OnTarget, on_target),
        (Key::HardMinutes, (hard_s / 60) as f64),
        (Key::PlanDone, crate::training::finished(conn, user)?),
        (Key::Supporter, given),
        (Key::Popular, received),
        (Key::First, first),
        (Key::Climber, climber),
    ])
}

/// Whether a rider rode the Col du Lurenberg to its top under an hour:
/// its badge's gold.
fn col_under_an_hour(conn: &Connection, user: i64) -> Result<bool> {
    let best: Option<i64> = conn.query_row(
        "SELECT MIN(best_s) FROM activities WHERE user_id = ?1 AND room = ?2",
        params![user, col_room()],
        |r| r.get(0),
    )?;
    Ok(best.is_some_and(|s| s < 3600))
}

/// What a rider has reached, in the catalogue's order.
pub fn got(conn: &Connection, user: i64) -> Result<Vec<Got>> {
    let mut query =
        conn.prepare("SELECT key, tier, at, gold FROM achievements WHERE user_id = ?1")?;
    let mut all: Vec<Got> = query
        .query_map([user], |r| {
            Ok(Got {
                key: Key::from_text(&r.get::<_, String>(0)?),
                tier: r.get::<_, i64>(1)?.clamp(0, 255) as u8,
                at: r.get(2)?,
                gold: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|got| got.key != Key::Unknown)
        .collect();
    let order = |key: Key| CATALOGUE.iter().position(|def| def.key == key);
    all.sort_by_key(|got| order(got.key));
    Ok(all)
}

/// Measures a rider again and keeps what they reached since: what that
/// is, at `now`. The col's gold is a step up of its own.
pub fn update(conn: &Connection, user: i64, now: i64) -> Result<Vec<Got>> {
    let values = measure(conn, user)?;
    let had: HashMap<Key, Got> = got(conn, user)?
        .into_iter()
        .map(|got| (got.key, got))
        .collect();
    let mut reached = Vec::new();
    for (key, value) in values {
        let Some(def) = key.def() else { continue };
        let before = had.get(&key);
        let tier = def.tier(value).max(before.map_or(0, |g| g.tier));
        let gold = before.is_some_and(|g| g.gold)
            || (key == Key::Lurenberg && tier > 0 && col_under_an_hour(conn, user)?);
        if tier > before.map_or(0, |g| g.tier) || gold != before.is_some_and(|g| g.gold) {
            conn.execute(
                "INSERT INTO achievements (user_id, key, tier, at, gold) VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(user_id, key) DO UPDATE SET tier = excluded.tier, at = excluded.at, \
                 gold = excluded.gold",
                params![user, key.as_str(), i64::from(tier), now, gold],
            )?;
            reached.push(Got {
                key,
                tier,
                at: now,
                gold,
            });
        }
    }
    Ok(reached)
}

/// Who sees a rider's, and those on their card.
fn choice(conn: &Connection, user: i64) -> Result<Choice> {
    let (audience, showcase): (Option<String>, Option<String>) = conn.query_row(
        "SELECT achievements_audience, showcase FROM users WHERE id = ?1",
        [user],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(Choice {
        audience: match audience.as_deref() {
            Some("everyone") => Audience::Everyone,
            _ => Audience::Followers,
        },
        showcase: showcase
            .and_then(|json| serde_json::from_str::<Vec<String>>(&json).ok())
            .unwrap_or_default()
            .iter()
            .map(|key| Key::from_text(key))
            .filter(|key| *key != Key::Unknown)
            .collect(),
    })
}

/// What a rider is told of their own, measured now.
pub fn mine(conn: &Connection, user: i64, now: i64) -> Result<Mine> {
    update(conn, user, now)?;
    let got = got(conn, user)?;
    let choice = choice(conn, user)?;
    // A secret's progress is said once it is reached only.
    let progress = measure(conn, user)?
        .into_iter()
        .filter(|(key, _)| {
            !key.def().is_some_and(|def| def.secret) || got.iter().any(|g| g.key == *key)
        })
        .map(|(key, value)| Progress { key, value })
        .collect();
    Ok(Mine {
        showcase: choice
            .showcase
            .into_iter()
            .filter(|key| got.iter().any(|g| g.key == *key))
            .collect(),
        audience: choice.audience,
        got,
        progress,
    })
}

/// Whether a choice is one to keep: as many on the card as it holds at
/// most, each reached, none twice.
pub fn valid(choice: &Choice, got: &[Got]) -> bool {
    let mut keys = choice.showcase.clone();
    keys.sort_unstable();
    keys.dedup();
    keys.len() == choice.showcase.len()
        && keys.len() <= SHOWCASE
        && keys.iter().all(|key| got.iter().any(|g| g.key == *key))
}

/// Keeps what a rider chose.
pub fn choose(conn: &Connection, user: i64, choice: &Choice) -> Result<()> {
    let showcase: Vec<String> = choice.showcase.iter().map(|key| key.as_str()).collect();
    conn.execute(
        "UPDATE users SET achievements_audience = ?2, showcase = ?3 WHERE id = ?1",
        params![
            user,
            match choice.audience {
                Audience::Everyone => "everyone",
                Audience::Followers => "followers",
            },
            serde_json::to_string(&showcase)?
        ],
    )?;
    Ok(())
}

/// What `viewer` sees of `user`'s: their card's, and all of them when
/// `user` lets every member see them, or `viewer` is an accepted follower
/// (or themselves).
pub fn shown(conn: &Connection, viewer: i64, user: i64, now: i64) -> Result<Shown> {
    update(conn, user, now)?;
    let got = got(conn, user)?;
    let choice = choice(conn, user)?;
    let follows: bool = conn
        .query_row(
            "SELECT accepted FROM follows WHERE follower_id = ?1 AND followed_id = ?2",
            params![viewer, user],
            |r| r.get::<_, bool>(0),
        )
        .optional()?
        .unwrap_or(false);
    let all =
        (viewer == user || follows || choice.audience == Audience::Everyone).then(|| got.clone());
    Ok(Shown {
        showcase: choice
            .showcase
            .iter()
            .filter_map(|key| got.iter().find(|g| g.key == *key).copied())
            .collect(),
        all,
    })
}

/// Every active rider measured again: how many reached something.
pub fn update_all(conn: &Connection, now: i64) -> Result<usize> {
    let users: Vec<i64> = conn
        .prepare("SELECT id FROM users WHERE state = 'active'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut reached = 0;
    for user in users {
        if !update(conn, user, now)?.is_empty() {
            reached += 1;
        }
    }
    Ok(reached)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_in_a_row_are_counted_monday_to_sunday() {
        // 1970-01-05 was a Monday: one some 55 years on, at noon in Paris.
        let day = 86_400;
        let monday = 4 * day + 2900 * 7 * day + 12 * 3600 - 3600;
        let at = |days: i64| week_of(monday + days * day, 3600);
        assert_eq!(at(0), at(6), "a week");
        assert_ne!(at(6), at(7), "the next");
        // Three weeks, a gap, two weeks.
        let weeks = [0, 8, 15, 35, 43].map(at).to_vec();
        assert_eq!(weeks_in_a_row(weeks), 3.0);
        assert_eq!(weeks_in_a_row(Vec::new()), 0.0);
    }

    #[test]
    fn a_showcase_holds_three_reached_once_each() {
        let got = [Key::Century, Key::FirstRide, Key::Everest, Key::Test].map(|key| Got {
            key,
            tier: 1,
            at: 0,
            gold: false,
        });
        let choice = |keys: &[Key]| Choice {
            showcase: keys.to_vec(),
            audience: Audience::Followers,
        };
        assert!(valid(&choice(&[Key::Century, Key::Test]), &got));
        assert!(!valid(&choice(&[Key::Century, Key::Century]), &got));
        assert!(!valid(&choice(&[Key::Pioneer]), &got), "not reached");
        assert!(!valid(
            &choice(&[Key::Century, Key::FirstRide, Key::Everest, Key::Test]),
            &got
        ));
    }
}
