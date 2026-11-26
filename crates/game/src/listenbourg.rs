//! The Col du Lurenberg on this computer: the route the game makes
//! (`rustine_world::listenbourg`), written once into the data directory
//! (again when the game makes it otherwise, `VERSION`), listed with the
//! routes of Listenbourg beside the velodrome; the FTP test is ridden on
//! it (`ftp_test.rs`). Its posters, the website's, go beside it
//! (`poster.rs`). And the other routes of Listenbourg the game makes
//! (`rustine_world::corridor`): the Col du Firn, under the Firnenhorn's
//! glacier, its posters those of the series « Les routes du Listenbourg »
//! (N° 3).

use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use rustine_world::{Route, listenbourg};
use tracing::{info, warn};

use crate::i18n::Lang;
use crate::route::Found;

/// What stands for Listenbourg where a country's code goes (the pacers'),
/// for its flag (`crates/godot`'s `flags.rs`): no country a rider may
/// say they are from.
pub const FLAG: &str = "listenbourg";

/// The col's poster in each language: N° 2 of « Les routes du
/// Listenbourg » (`assets/posters/`), as the website shows it too.
const POSTERS: [(Lang, &[u8]); 3] = [
    (
        Lang::Fr,
        include_bytes!("../../server/web/img/affiches/fr/col-lurenberg-large.webp"),
    ),
    (
        Lang::En,
        include_bytes!("../../server/web/img/affiches/en/col-lurenberg-large.webp"),
    ),
    (
        Lang::De,
        include_bytes!("../../server/web/img/affiches/de/col-lurenberg-large.webp"),
    ),
];

/// The Col du Firn's poster in each language, of the series « Les routes
/// du Listenbourg » (`assets/posters/`).
const FIRN_POSTERS: [(Lang, &[u8]); 3] = [
    (
        Lang::Fr,
        include_bytes!("../../server/web/img/affiches/fr/firn-large.webp"),
    ),
    (
        Lang::En,
        include_bytes!("../../server/web/img/affiches/en/firn-large.webp"),
    ),
    (
        Lang::De,
        include_bytes!("../../server/web/img/affiches/de/firn-large.webp"),
    ),
];

/// The Grand Erg's, N° 4.
const ERG_POSTERS: [(Lang, &[u8]); 3] = [
    (
        Lang::Fr,
        include_bytes!("../../server/web/img/affiches/fr/erg-large.webp"),
    ),
    (
        Lang::En,
        include_bytes!("../../server/web/img/affiches/en/erg-large.webp"),
    ),
    (
        Lang::De,
        include_bytes!("../../server/web/img/affiches/de/erg-large.webp"),
    ),
];

/// The Glutberg's, N° 5.
const GLUT_POSTERS: [(Lang, &[u8]); 3] = [
    (
        Lang::Fr,
        include_bytes!("../../server/web/img/affiches/fr/glutberg-large.webp"),
    ),
    (
        Lang::En,
        include_bytes!("../../server/web/img/affiches/en/glutberg-large.webp"),
    ),
    (
        Lang::De,
        include_bytes!("../../server/web/img/affiches/de/glutberg-large.webp"),
    ),
];

/// The Voie céleste's, N° 6.
const LUMEN_POSTERS: [(Lang, &[u8]); 3] = [
    (
        Lang::Fr,
        include_bytes!("../../server/web/img/affiches/fr/lumen-large.webp"),
    ),
    (
        Lang::En,
        include_bytes!("../../server/web/img/affiches/en/lumen-large.webp"),
    ),
    (
        Lang::De,
        include_bytes!("../../server/web/img/affiches/de/lumen-large.webp"),
    ),
];

/// Where the routes the game makes go.
fn dir() -> Option<PathBuf> {
    ProjectDirs::from("", "", "Rustine").map(|dirs| dirs.data_local_dir().join("generated"))
}

/// The col, written if it is not there yet, as the list of routes shows
/// it; none when it cannot be written.
pub fn col() -> Option<Found> {
    let dir = dir()?;
    match col_in(&dir) {
        Ok(found) => Some(found),
        Err(e) => {
            warn!("the {} could not be made: {e}", listenbourg::NAME);
            None
        }
    }
}

fn col_in(dir: &Path) -> Result<Found, String> {
    let path = dir.join(format!(
        "col-du-lurenberg-{}.route.json",
        listenbourg::VERSION
    ));
    let json = match std::fs::read_to_string(&path) {
        Ok(json) => json,
        Err(_) => {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            let json = listenbourg::col_du_lurenberg();
            // Whole or not at all: written aside, then renamed.
            let aside = path.with_extension("part");
            std::fs::write(&aside, &json).map_err(|e| e.to_string())?;
            std::fs::rename(&aside, &path).map_err(|e| e.to_string())?;
            info!("{} written to {}", listenbourg::NAME, path.display());
            // Those an older game made go.
            for old in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = old.file_name().to_string_lossy().to_string();
                if name.starts_with("col-du-lurenberg-") && old.path() != path {
                    let _ = std::fs::remove_file(old.path());
                }
            }
            json
        }
    };
    // Its posters, as this game has them.
    posters_beside(&path, &POSTERS, listenbourg::NAME);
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

/// A route of Listenbourg's made in code, written if it is not there yet
/// with its posters beside it, as the list of routes shows it; none when
/// it cannot be written.
fn region(
    stem: &str,
    version: u32,
    make: fn() -> String,
    posters: &[(Lang, &[u8])],
    name: &str,
) -> Option<Found> {
    let dir = dir()?;
    match made_in(&dir, stem, version, make) {
        Ok(found) => {
            posters_beside(&found.path, posters, name);
            Some(found)
        }
        Err(e) => {
            warn!("the {name} could not be made: {e}");
            None
        }
    }
}

/// The Col du Firn.
pub fn firn() -> Option<Found> {
    use rustine_world::corridor::{FIRN_NAME, FIRN_VERSION, col_du_firn};
    region(
        "col-du-firn",
        FIRN_VERSION,
        col_du_firn,
        &FIRN_POSTERS,
        FIRN_NAME,
    )
}

/// The Glutberg, in the Monts Brûlés.
pub fn glutberg() -> Option<Found> {
    use rustine_world::corridor::{GLUT_NAME, GLUT_VERSION, le_glutberg};
    region(
        "le-glutberg",
        GLUT_VERSION,
        le_glutberg,
        &GLUT_POSTERS,
        GLUT_NAME,
    )
}

/// La Voie céleste, over Lumenstadt.
pub fn lumen() -> Option<Found> {
    use rustine_world::corridor::{LUMEN_NAME, LUMEN_VERSION, la_voie_celeste};
    region(
        "la-voie-celeste",
        LUMEN_VERSION,
        la_voie_celeste,
        &LUMEN_POSTERS,
        LUMEN_NAME,
    )
}

/// The Grand Erg.
pub fn erg() -> Option<Found> {
    use rustine_world::corridor::{ERG_NAME, ERG_VERSION, grand_erg};
    region("grand-erg", ERG_VERSION, grand_erg, &ERG_POSTERS, ERG_NAME)
}

/// A route's posters beside its file, as this game has them.
fn posters_beside(path: &Path, posters: &[(Lang, &[u8])], name: &str) {
    for (lang, picture) in posters {
        if let Some(poster) = crate::poster::beside(path, *lang)
            && std::fs::read(&poster).ok().as_deref() != Some(*picture)
        {
            let aside = poster.with_extension("part");
            let written =
                std::fs::write(&aside, picture).and_then(|()| std::fs::rename(&aside, &poster));
            if let Err(e) = written {
                warn!("the poster of the {name}: {e}");
            }
        }
    }
}

/// A route the game makes, `stem`d, at its `version`: written once into
/// `dir` by `make` (those of older versions go), read after.
fn made_in(dir: &Path, stem: &str, version: u32, make: fn() -> String) -> Result<Found, String> {
    let path = dir.join(format!("{stem}-{version}.route.json"));
    let json = match std::fs::read_to_string(&path) {
        Ok(json) => json,
        Err(_) => {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            let json = make();
            let aside = path.with_extension("part");
            std::fs::write(&aside, &json).map_err(|e| e.to_string())?;
            std::fs::rename(&aside, &path).map_err(|e| e.to_string())?;
            info!("{stem} written to {}", path.display());
            for old in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = old.file_name().to_string_lossy().to_string();
                if name.starts_with(&format!("{stem}-")) && old.path() != path {
                    let _ = std::fs::remove_file(old.path());
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_col_is_written_once_and_listed_in_listenbourg() {
        let dir = std::env::temp_dir().join(format!("rustine-col-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("col-du-lurenberg-0.route.json"), "older").unwrap();
        let found = col_in(&dir).unwrap();
        assert_eq!(found.name, listenbourg::NAME);
        assert_eq!(found.country.as_deref(), Some(rustine_world::LISTENBOURG));
        assert!(found.path.is_file());
        assert!(!dir.join("col-du-lurenberg-0.route.json").exists());
        // Its posters beside it, in each language.
        for lang in Lang::ALL {
            let poster = crate::poster::of(&found.path, lang).unwrap();
            assert!(
                poster
                    .to_string_lossy()
                    .ends_with(&format!(".{}.webp", lang.code()))
            );
        }
        // Read again, not made again.
        let written = std::fs::metadata(&found.path).unwrap().modified().unwrap();
        assert_eq!(col_in(&dir).unwrap().path, found.path);
        assert_eq!(
            std::fs::metadata(&found.path).unwrap().modified().unwrap(),
            written
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_col_du_firn_is_written_once_beside_the_lurenberg() {
        let dir = std::env::temp_dir().join(format!("rustine-firn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("col-du-firn-0.route.json"), "older").unwrap();
        let make = rustine_world::corridor::col_du_firn;
        let found = made_in(&dir, "col-du-firn", 1, make).unwrap();
        assert_eq!(found.name, rustine_world::corridor::FIRN_NAME);
        assert!(!dir.join("col-du-firn-0.route.json").exists());
        assert_eq!(
            made_in(&dir, "col-du-firn", 1, make).unwrap().path,
            found.path
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
