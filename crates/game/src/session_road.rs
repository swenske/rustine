//! The road of a session: made for it (`rustine_workout::road`: its grade
//! follows what the session asks, a climb topping out as each effort ends
//! for a rider who holds what is asked, at the FTP and the weight it is
//! ridden at), laid in the mountains of Listenbourg
//! (`rustine_world::corridor`), kept in the data directory
//! (`generated/sessions/`, the last [`KEPT`] made) and ridden as any
//! route, alone: no board, no climb timed, no stars (`Route::session`).

use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use rustine_world::Route;
use rustine_world::corridor::{self, Landscape};
use tracing::info;

use crate::route::Found;
use crate::tr;

/// As many roads as are kept: the latest.
pub const KEPT: usize = 4;
/// The bike's share of what is moved, kg: as the game's own.
const BIKE_KG: f32 = 8.0;

fn dir() -> Option<PathBuf> {
    ProjectDirs::from("", "", "Rustine")
        .map(|dirs| dirs.data_local_dir().join("generated").join("sessions"))
}

/// The road of the session `name`d, its steps `workout`, at `ftp_w` for a
/// rider of `weight_kg`, in `land`: made, or found made already.
pub fn road_for(
    name: &str,
    workout: &rustine_workout::Workout,
    ftp_w: u16,
    weight_kg: f32,
    land: Landscape,
) -> Result<Found, String> {
    let dir = dir().ok_or("no data directory")?;
    road_in(&dir, name, workout, ftp_w, weight_kg, land)
}

/// A number that says what the road is made of.
fn seed_of(workout: &rustine_workout::Workout, ftp_w: u16, weight_kg: f32, land: Landscape) -> u64 {
    let said = format!(
        "{}|{ftp_w}|{:.0}|{}|{}",
        serde_json::to_string(workout).unwrap_or_default(),
        weight_kg,
        corridor::VERSION,
        land.tag()
    );
    said.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn road_in(
    dir: &Path,
    name: &str,
    workout: &rustine_workout::Workout,
    ftp_w: u16,
    weight_kg: f32,
    land: Landscape,
) -> Result<Found, String> {
    let seed = seed_of(workout, ftp_w, weight_kg, land);
    let path = dir.join(format!(
        "{seed:016x}-{}-{}.route.json",
        land.tag(),
        crate::i18n::language().code()
    ));
    let json = match std::fs::read_to_string(&path) {
        Ok(json) => json,
        Err(_) => {
            let rider = rustine_sim::Rider {
                mass_kg: weight_kg + BIKE_KG,
                ..rustine_sim::Rider::default()
            };
            let profile = rustine_workout::road::profile(workout, ftp_w, &rider, corridor::STEP_M);
            let title = tr!("routes.session_road", session = name);
            let json = corridor::session_road(&title, &profile.grades, seed as u32, land);
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            let aside = path.with_extension("part");
            std::fs::write(&aside, &json).map_err(|e| e.to_string())?;
            std::fs::rename(&aside, &path).map_err(|e| e.to_string())?;
            info!("the road of {name} written to {}", path.display());
            forget_older(dir, &path);
            json
        }
    };
    let route = Route::summary(&json)?;
    Ok(Found {
        path,
        unpaved: Some(route.unpaved()),
        name: route.name,
        length_m: route.length,
        climb_m: route.climb,
        country: route.country,
        author: None,
    })
}

/// The roads made before the last [`KEPT`] go.
fn forget_older(dir: &Path, kept: &Path) {
    let mut made: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().to_string_lossy().ends_with(".route.json") && e.path() != kept)
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    made.sort();
    let over = made.len().saturating_sub(KEPT - 1);
    for (_, path) in made.into_iter().take(over) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_s_road_is_made_once_and_the_last_ones_kept() {
        let dir = std::env::temp_dir().join(format!("rustine-roads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let workout = rustine_workout::catalogue::find("seiler_4x4")
            .unwrap()
            .workout();
        let found = road_in(
            &dir,
            "Seiler 4 × 4",
            &workout,
            250,
            72.0,
            Landscape::Mountains,
        )
        .unwrap();
        assert!(found.path.is_file());
        assert!(found.name.contains("Seiler 4 × 4"), "{}", found.name);
        assert!(found.climb_m > 100.0, "{}", found.climb_m);
        let route = crate::route::read(&found.path).unwrap();
        assert!(route.session);
        // The same again: found, not made.
        let written = std::fs::metadata(&found.path).unwrap().modified().unwrap();
        assert_eq!(
            road_in(
                &dir,
                "Seiler 4 × 4",
                &workout,
                250,
                72.0,
                Landscape::Mountains
            )
            .unwrap()
            .path,
            found.path
        );
        assert_eq!(
            std::fs::metadata(&found.path).unwrap().modified().unwrap(),
            written
        );
        // Another FTP, another road; the last few kept.
        for ftp in [200, 210, 220, 230, 240] {
            road_in(
                &dir,
                "Seiler 4 × 4",
                &workout,
                ftp,
                72.0,
                Landscape::Mountains,
            )
            .unwrap();
        }
        let left = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(left, KEPT);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
