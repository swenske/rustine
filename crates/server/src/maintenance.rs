//! Housekeeping while the server runs: expired sessions go, and so do
//! the security journal's events older than a year, the database is
//! copied once a day, the rides of older games go on the
//! board of their route once it is shared, what older rides say of their
//! riders is worked out once, and what is new is mailed on Monday
//! mornings (`news.rs`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use rustine_net::security::EventKind;

use crate::db;
use crate::security::{self, Happened};
use crate::state::AppState;

const EVERY: Duration = Duration::from_secs(3600);

/// Daily copies kept.
const DAILY_COPIES: usize = 14;
/// How long a copy made before a migration is kept: going back to the
/// release before is for the days after an update, not for ever, and
/// what was sealed since is still in it.
const SCHEMA_COPY_S: i64 = 30 * 86_400;

/// Runs the housekeeping now, then every hour, for as long as the server
/// lives.
pub fn spawn(state: AppState, backups: PathBuf) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(EVERY);
        loop {
            tick.tick().await;
            let (state, backups) = (state.clone(), backups.clone());
            let done = tokio::task::spawn_blocking(move || run(&state, &backups, db::now())).await;
            match done {
                Ok(Ok(())) => {}
                Ok(Err(e)) => tracing::error!("housekeeping failed: {e:#}"),
                Err(e) => tracing::error!("housekeeping stopped: {e}"),
            }
        }
    });
}

fn run(state: &AppState, backups: &Path, now: i64) -> Result<()> {
    let purged = db::purge_expired_sessions(&state.db())?;
    if purged > 0 {
        tracing::info!(purged, "expired sessions removed");
    }
    db::purge_expired_tokens(&state.db())?;
    db::purge_old_events(&state.db(), now)?;
    let forgotten = db::forget_unkept_settings(&state.db())?;
    if forgotten > 0 {
        tracing::info!(
            forgotten,
            "weights older games told erased from their reports"
        );
    }
    run_mfa(state, now)?;
    let forgotten = db::purge_unverified(&state.db(), crate::api::UNVERIFIED_SECONDS)?;
    if forgotten > 0 {
        tracing::info!(forgotten, "accounts asked for and never verified removed");
    }
    let file = backups.join(format!("rustine-{}.db", date_stamp(now)));
    if !file.exists() {
        db::backup_to(&state.db(), &file)?;
        tracing::info!(file = %file.display(), "daily copy of the database written");
    }
    db::forget_old_meetups(&state.db(), now)?;
    // Rides of older games whose route came to be shared since.
    if let Err(e) = crate::api::place_old_rides(state) {
        tracing::error!("old rides not put on their boards: {e:#}");
    }
    // Best laps of rides kept before they were traced, to ride against.
    if let Err(e) = crate::api::trace_old_laps(state) {
        tracing::error!("old laps not traced: {e:#}");
    }
    // Rides kept before the server said what they say of their riders.
    if let Err(e) = crate::api::measure_old_rides(state) {
        tracing::error!("what older rides say not worked out: {e:#}");
    }
    // The peaks of power of rides kept before they were worked out.
    if let Err(e) = crate::api::peak_old_rides(state) {
        tracing::error!("the peaks of power of older rides not worked out: {e:#}");
    }
    // The turns of the pedals of rides kept before they were counted.
    if let Err(e) = crate::api::count_old_turns(state) {
        tracing::error!("the turns of the pedals of older rides not counted: {e:#}");
    }
    // What riders reached since (bravos, boards, proposals, fitness).
    match crate::achievements::update_all(&state.db(), now) {
        Ok(0) => {}
        Ok(riders) => tracing::info!(riders, "achievements reached"),
        Err(e) => tracing::error!("achievements not measured: {e:#}"),
    }
    // What is new, on Monday mornings.
    match crate::news::run(state, now) {
        Ok(0) => {}
        Ok(sent) => tracing::info!(sent, "what is new mailed"),
        Err(e) => tracing::error!("what is new not mailed: {e:#}"),
    }
    // Rides sent to Strava, or that will not be: their copy goes.
    let pruned = db::prune_clear_samples(&state.db())?;
    if pruned > 0 {
        tracing::info!(pruned, "copies of sealed rides kept for Strava let go");
    }
    prune(backups, DAILY_COPIES, now)
}

/// Removes the oldest daily copies beyond `keep`, and the copies made
/// before a migration once they are a month old. Other files are left
/// alone.
fn prune(backups: &Path, keep: usize, now: i64) -> Result<()> {
    for entry in std::fs::read_dir(backups)
        .with_context(|| format!("cannot list {}", backups.display()))?
        .flatten()
    {
        let path = entry.path();
        let made = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(schema_copy_made);
        if made.is_some_and(|made| now - made > SCHEMA_COPY_S) {
            std::fs::remove_file(&path)
                .with_context(|| format!("cannot remove {}", path.display()))?;
            tracing::info!(file = %path.display(), "copy made before a migration removed");
        }
    }
    let mut daily: Vec<PathBuf> = std::fs::read_dir(backups)
        .with_context(|| format!("cannot list {}", backups.display()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_daily_copy)
        })
        .collect();
    // The date in the name sorts as text.
    daily.sort();
    let excess = daily.len().saturating_sub(keep);
    for old in &daily[..excess] {
        std::fs::remove_file(old).with_context(|| format!("cannot remove {}", old.display()))?;
        tracing::info!(file = %old.display(), "old daily copy removed");
    }
    Ok(())
}

/// When a copy made before a migration was made: `rustine-schema<N>-<unix>.db`.
fn schema_copy_made(name: &str) -> Option<i64> {
    let rest = name.strip_prefix("rustine-schema")?.strip_suffix(".db")?;
    let (version, made) = rest.split_once('-')?;
    version.parse::<u32>().ok()?;
    made.parse().ok()
}

fn is_daily_copy(name: &str) -> bool {
    name.strip_prefix("rustine-")
        .and_then(|rest| rest.strip_suffix(".db"))
        .is_some_and(|date| date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()))
}

/// Sign-ins and trusted devices whose time is over go; so do the second
/// factors whose owners did not keep them, three days after whoever runs
/// the server asked for them to go, with the trusted devices and every
/// session: their owners are told.
pub(crate) fn run_mfa(state: &AppState, now: i64) -> Result<()> {
    let conn = state.db();
    db::purge_mfa(&conn, now)?;
    for id in db::mfa_resets_due(&conn, now)? {
        db::remove_second_factors(&conn, id)?;
        db::delete_sessions(&conn, id, None)?;
        if let Some(user) = db::user_by_id(&conn, id)? {
            let happened = Happened::by_operator(EventKind::MfaResetDone);
            security::record(&conn, state, &user, happened)?;
        }
    }
    Ok(())
}

/// The UTC date of a Unix time, as `YYYYMMDD`.
fn date_stamp(unix: i64) -> String {
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm),
    // counting from 0000-03-01 so that leap days end their year.
    let days = unix.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{TestServer, temp_dir};

    #[test]
    fn dates() {
        assert_eq!(date_stamp(0), "19700101");
        assert_eq!(date_stamp(86_399), "19700101");
        assert_eq!(date_stamp(86_400), "19700102");
        assert_eq!(date_stamp(951_782_400), "20000229");
        assert_eq!(date_stamp(1_709_164_800), "20240229");
        assert_eq!(date_stamp(1_709_251_200), "20240301");
        assert_eq!(date_stamp(1_767_225_599), "20251231");
        assert_eq!(date_stamp(1_767_225_600), "20260101");
    }

    #[test]
    fn daily_copy_names() {
        assert!(is_daily_copy("rustine-20261110.db"));
        assert!(!is_daily_copy("rustine-schema1-1762790000.db"));
        assert!(!is_daily_copy("rustine-2026111.db"));
        assert!(!is_daily_copy("rustine.db"));
    }

    #[test]
    fn one_copy_a_day_and_old_ones_go() {
        let server = TestServer::new();
        let dir = temp_dir("backups");
        let day = 86_400;
        let start = 1_767_225_600; // 2026-01-01
        // A copy made before a migration: kept a month, then let go.
        std::fs::write(dir.join(format!("rustine-schema1-{}.db", start)), b"kept").unwrap();
        std::fs::write(dir.join("rustine-schema1-1.db"), b"gone").unwrap();
        for n in 0..(DAILY_COPIES as i64 + 3) {
            run(&server.state, &dir, start + n * day).unwrap();
            // A second run the same day writes nothing more.
            run(&server.state, &dir, start + n * day + 3600).unwrap();
        }
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names.len(), DAILY_COPIES + 1);
        assert_eq!(names[0], "rustine-20260104.db");
        assert_eq!(names[DAILY_COPIES - 1], "rustine-20260117.db");
        assert_eq!(names[DAILY_COPIES], format!("rustine-schema1-{start}.db"));
        // A copy opens as a database of the current schema.
        let copy = db::open_existing(&dir.join(&names[0])).unwrap();
        assert!(!db::has_admin(&copy).unwrap());
        drop(copy);
        // A month on, the copy made before a migration goes.
        run(&server.state, &dir, start + 31 * day).unwrap();
        assert!(!dir.join(format!("rustine-schema1-{start}.db")).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
