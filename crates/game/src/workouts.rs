//! What the player reads of the catalogue's sessions
//! (`rustine_workout::catalogue`): each one's name, what it is, and where
//! it comes from (the study it was written from), in the game's
//! languages; each family's name; and each plan's
//! (`rustine_workout::plans`). And the player's own sessions: `.zwo` files
//! imported (`rustine_workout::zwo`), copied into the data directory
//! (`workouts/`), listed with their name and what they say of themselves.

use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use rustine_workout::catalogue::Family;
use rustine_workout::{Workout, zwo};

use crate::i18n::t;
use crate::{tr, trn};

/// A session's key, and the keys of its name, of what it is and of its
/// source.
const TEXTS: [(&str, &str, &str, &str); 15] = [
    (
        "recovery",
        "workouts.recovery",
        "workouts.recovery_about",
        "workouts.recovery_source",
    ),
    (
        "endurance_60",
        "workouts.endurance_60",
        "workouts.endurance_60_about",
        "workouts.endurance_60_source",
    ),
    (
        "endurance_90",
        "workouts.endurance_90",
        "workouts.endurance_90_about",
        "workouts.endurance_90_source",
    ),
    (
        "sweet_spot_3x15",
        "workouts.sweet_spot_3x15",
        "workouts.sweet_spot_3x15_about",
        "workouts.sweet_spot_3x15_source",
    ),
    (
        "threshold_2x20",
        "workouts.threshold_2x20",
        "workouts.threshold_2x20_about",
        "workouts.threshold_2x20_source",
    ),
    (
        "over_unders",
        "workouts.over_unders",
        "workouts.over_unders_about",
        "workouts.over_unders_source",
    ),
    (
        "seiler_4x8",
        "workouts.seiler_4x8",
        "workouts.seiler_4x8_about",
        "workouts.seiler_4x8_source",
    ),
    (
        "seiler_4x4",
        "workouts.seiler_4x4",
        "workouts.seiler_4x4_about",
        "workouts.seiler_4x4_source",
    ),
    (
        "ronnestad_30_15",
        "workouts.ronnestad_30_15",
        "workouts.ronnestad_30_15_about",
        "workouts.ronnestad_30_15_source",
    ),
    (
        "thirty_thirty",
        "workouts.thirty_thirty",
        "workouts.thirty_thirty_about",
        "workouts.thirty_thirty_source",
    ),
    (
        "tabata",
        "workouts.tabata",
        "workouts.tabata_about",
        "workouts.tabata_source",
    ),
    (
        "sprints_6x15",
        "workouts.sprints_6x15",
        "workouts.sprints_6x15_about",
        "workouts.sprints_6x15_source",
    ),
    (
        "cadence",
        "workouts.cadence",
        "workouts.cadence_about",
        "workouts.cadence_source",
    ),
    (
        "strength",
        "workouts.strength",
        "workouts.strength_about",
        "workouts.strength_source",
    ),
    (
        "ramp_test",
        "workouts.ramp_test",
        "workouts.ramp_test_about",
        "workouts.ramp_test_source",
    ),
];

fn texts(key: &str) -> Option<&'static (&'static str, &'static str, &'static str, &'static str)> {
    TEXTS.iter().find(|(k, ..)| *k == key)
}

/// A session's name; its key for one the game has no words for.
pub fn name(key: &str) -> &str {
    texts(key).map_or(key, |(_, name, ..)| t(name))
}

/// The emoji a ride that followed it is called with (its title, as on
/// Strava): its family's, the target for the player's own (no key).
/// None asks a mail reader for a colour picture (U+FE0F), which the
/// game's fonts draw as a box.
pub fn emoji(key: &str) -> &'static str {
    use rustine_workout::catalogue::{Family, find};
    match find(key).map(|entry| entry.family) {
        Some(Family::Endurance) => "🚴",
        Some(Family::Threshold) => "🔥",
        Some(Family::Vo2) => "💨",
        Some(Family::Sprint) => "⚡",
        Some(Family::Technique) => "🔄",
        Some(Family::Test) => "📈",
        None => "🎯",
    }
}

/// What it is, in a sentence.
pub fn about(key: &str) -> &'static str {
    texts(key).map_or("", |(_, _, about, _)| t(about))
}

/// Where it comes from.
pub fn source(key: &str) -> &'static str {
    texts(key).map_or("", |(.., source)| t(source))
}

/// A plan's key, and the keys of its name and of what it is.
const PLANS: [(&str, &str, &str); 4] = [
    ("comeback", "plans.comeback", "plans.comeback_about"),
    (
        "foundations",
        "plans.foundations",
        "plans.foundations_about",
    ),
    ("threshold", "plans.threshold", "plans.threshold_about"),
    ("vo2", "plans.vo2", "plans.vo2_about"),
];

/// A plan's name; its key for one the game has no words for.
pub fn plan_name(key: &str) -> &str {
    PLANS
        .iter()
        .find(|(k, ..)| *k == key)
        .map_or(key, |(_, name, _)| t(name))
}

/// What a plan is, in a sentence or two.
pub fn plan_about(key: &str) -> &'static str {
    PLANS
        .iter()
        .find(|(k, ..)| *k == key)
        .map_or("", |(.., about)| t(about))
}

/// A family's name.
pub fn family(family: Family) -> &'static str {
    match family {
        Family::Endurance => t("workouts.family_endurance"),
        Family::Threshold => t("workouts.family_threshold"),
        Family::Vo2 => t("workouts.family_vo2"),
        Family::Sprint => t("workouts.family_sprint"),
        Family::Technique => t("workouts.family_technique"),
        Family::Test => t("workouts.family_test"),
    }
}

/// A session of the player's own, from a `.zwo` file of theirs.
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    pub path: PathBuf,
    /// Its name (the file's, else its file name), and what it says of
    /// itself.
    pub name: String,
    pub about: String,
    pub workout: Workout,
}

/// The largest file taken, bytes.
pub const MAX_FILE_BYTES: u64 = 1 << 20;

/// Where the player's own sessions are kept.
pub fn own_dir() -> Option<PathBuf> {
    ProjectDirs::from("", "", "Rustine").map(|dirs| dirs.data_local_dir().join("workouts"))
}

/// Why a file was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotTaken {
    Unreadable,
    TooLarge,
    Zwo(zwo::Error),
}

/// Why a file was not taken, in words.
pub fn not_taken_words(why: NotTaken) -> &'static str {
    t(match why {
        NotTaken::Unreadable => "training.import_unreadable",
        NotTaken::TooLarge => "training.import_too_large",
        NotTaken::Zwo(zwo::Error::NotXml | zwo::Error::NotAWorkout) => {
            "training.import_not_workout"
        }
        NotTaken::Zwo(zwo::Error::Bad) => "training.import_bad",
        NotTaken::Zwo(zwo::Error::Empty) => "training.import_empty",
    })
}

/// A `.zwo` file read as a session, and the blocks it let go.
fn read_own(path: &Path) -> Result<(Own, usize), NotTaken> {
    let size = fs::metadata(path).map_err(|_| NotTaken::Unreadable)?.len();
    if size > MAX_FILE_BYTES {
        return Err(NotTaken::TooLarge);
    }
    let text = fs::read_to_string(path).map_err(|_| NotTaken::Unreadable)?;
    let read = zwo::read(&text).map_err(NotTaken::Zwo)?;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = if read.name.is_empty() {
        stem
    } else {
        read.name
    };
    Ok((
        Own {
            path: path.to_path_buf(),
            name,
            about: read.description,
            workout: read.workout,
        },
        read.skipped,
    ))
}

/// The player's own sessions kept in `dir`, by name; a file that does
/// not read is left out.
pub fn own_in(dir: &Path) -> Vec<Own> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut own: Vec<Own> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zwo")))
        .filter_map(|p| read_own(&p).ok().map(|(own, _)| own))
        .collect();
    own.sort_by_key(|own| own.name.to_lowercase());
    own
}

/// Takes the file `from` among the player's sessions in `dir`: read,
/// then copied there under a name of its own. What it said once taken.
pub fn import_into(dir: &Path, from: &Path) -> Result<String, NotTaken> {
    let (own, skipped) = read_own(from)?;
    fs::create_dir_all(dir).map_err(|_| NotTaken::Unreadable)?;
    let stem: String = from
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "session".to_string())
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .take(60)
        .collect();
    let stem = if stem.trim().is_empty() {
        "session".to_string()
    } else {
        stem
    };
    let mut to = dir.join(format!("{stem}.zwo"));
    let mut k = 2;
    while to.exists() {
        to = dir.join(format!("{stem} ({k}).zwo"));
        k += 1;
    }
    fs::copy(from, &to).map_err(|_| NotTaken::Unreadable)?;
    Ok(if skipped == 0 {
        tr!("training.imported", name = own.name)
    } else {
        trn!("training.imported_skipped", skipped as u64, name = own.name)
    })
}

#[cfg(test)]
mod tests {
    use rustine_workout::catalogue::CATALOGUE;

    use super::*;

    #[test]
    fn a_session_s_ride_is_called_with_its_family_s_emoji() {
        for entry in &CATALOGUE {
            let emoji = emoji(entry.key);
            assert_ne!(emoji, "🎯", "{}", entry.key);
            assert!(!emoji.contains('\u{fe0f}'), "{}", entry.key);
        }
        assert_eq!(emoji("seiler_4x8"), "💨");
        assert_eq!(emoji("ramp_test"), "📈");
        // The player's own.
        assert_eq!(emoji(""), "🎯");
    }

    #[test]
    fn a_file_of_the_player_s_is_taken_and_listed() {
        let dir = std::env::temp_dir().join(format!("rustine-own-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let outside = dir.join("downloads");
        fs::create_dir_all(&outside).unwrap();
        let file = outside.join("Mardi soir.zwo");
        fs::write(
            &file,
            r#"<workout_file><name>Pyramide</name><workout>
                <SteadyState Duration="600" Power="0.6"/><Unknown/>
            </workout></workout_file>"#,
        )
        .unwrap();
        let kept = dir.join("workouts");
        let said = import_into(&kept, &file).unwrap();
        assert!(said.contains("Pyramide"), "{said}");
        // Twice: two files, the same name.
        import_into(&kept, &file).unwrap();
        let own = own_in(&kept);
        assert_eq!(own.len(), 2);
        assert_eq!(own[0].name, "Pyramide");
        assert_eq!(own[0].workout.length_s(), 600);
        // Not a session: not taken, said why.
        let gpx = outside.join("trace.zwo");
        fs::write(&gpx, "<gpx/>").unwrap();
        assert_eq!(
            import_into(&kept, &gpx),
            Err(NotTaken::Zwo(zwo::Error::NotAWorkout))
        );
        assert!(!not_taken_words(NotTaken::Zwo(zwo::Error::NotAWorkout)).is_empty());
        assert_eq!(own_in(&kept).len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_session_of_the_catalogue_has_its_words() {
        assert_eq!(TEXTS.len(), CATALOGUE.len());
        for (entry, (key, ..)) in CATALOGUE.iter().zip(TEXTS) {
            assert_eq!(entry.key, key, "in the catalogue's order");
            assert!(!about(key).is_empty() && !source(key).is_empty());
            assert_ne!(name(key), key);
        }
        // Tests read French.
        assert_eq!(name("cadence"), "Vélocité");
        assert_eq!(name("nothing_such"), "nothing_such");
    }
}
