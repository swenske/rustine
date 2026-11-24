//! The Col du Lurenberg on this computer: the route the game makes
//! (`rustine_world::listenbourg`), written once into the data directory
//! (again when the game makes it otherwise, `VERSION`), listed with the
//! routes of Listenbourg beside the velodrome; the FTP test is ridden on
//! it (`ftp_test.rs`). Its posters, the website's, go beside it
//! (`poster.rs`).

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

/// The col's poster in each language: the website's.
const POSTERS: [(Lang, &[u8]); 3] = [
    (
        Lang::Fr,
        include_bytes!("../../server/web/img/affiches/fr/lurenberg-large.webp"),
    ),
    (
        Lang::En,
        include_bytes!("../../server/web/img/affiches/en/lurenberg-large.webp"),
    ),
    (
        Lang::De,
        include_bytes!("../../server/web/img/affiches/de/lurenberg-large.webp"),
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
    for (lang, picture) in POSTERS {
        if let Some(poster) = crate::poster::beside(&path, lang)
            && std::fs::read(&poster).ok().as_deref() != Some(picture)
        {
            let aside = poster.with_extension("part");
            let written =
                std::fs::write(&aside, picture).and_then(|()| std::fs::rename(&aside, &poster));
            if let Err(e) = written {
                warn!("the poster of the {}: {e}", listenbourg::NAME);
            }
        }
    }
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
}
