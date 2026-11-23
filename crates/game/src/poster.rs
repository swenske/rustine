//! A route's travel poster, shown while the route gets ready: a WebP
//! picture beside its file, a language each (`<stem>.poster.<lang>.webp`
//! beside `<stem>.route.json`). The server gives its shared routes theirs
//! (`shared_routes.rs`), the game writes the Col du Lurenberg's
//! (`listenbourg.rs`), and a player may put one beside a route of their
//! own. A route without one has the poster the game draws.

use std::path::{Path, PathBuf};

use crate::i18n::Lang;

/// Where the poster in `lang` of the route whose file is `file` goes; none
/// for what is not named as a route file.
pub fn beside(file: &Path, lang: Lang) -> Option<PathBuf> {
    let name = file.file_name()?.to_str()?;
    let stem = name
        .strip_suffix(".route.json")
        .or_else(|| name.strip_suffix(".json"))?;
    Some(file.with_file_name(format!("{stem}.poster.{}.webp", lang.code())))
}

/// The poster of the route whose file is `file`: in `lang`, else in the
/// first of the game's languages it has.
pub fn of(file: &Path, lang: Lang) -> Option<PathBuf> {
    std::iter::once(lang)
        .chain(Lang::ALL)
        .filter_map(|lang| beside(file, lang))
        .find(|poster| poster.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_poster_is_beside_its_route_in_a_language() {
        let file = Path::new("/routes/srv/12.route.json");
        assert_eq!(
            beside(file, Lang::De),
            Some(PathBuf::from("/routes/srv/12.poster.de.webp"))
        );
        assert_eq!(
            beside(Path::new("/mine/Boucle.json"), Lang::Fr),
            Some(PathBuf::from("/mine/Boucle.poster.fr.webp"))
        );
        assert_eq!(beside(Path::new("/mine/Boucle.gpx"), Lang::Fr), None);

        let dir = std::env::temp_dir().join(format!("rustine-posters-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("col.route.json");
        assert_eq!(of(&file, Lang::En), None, "none yet");
        std::fs::write(dir.join("col.poster.de.webp"), b"de").unwrap();
        assert_eq!(of(&file, Lang::En), Some(dir.join("col.poster.de.webp")));
        std::fs::write(dir.join("col.poster.fr.webp"), b"fr").unwrap();
        assert_eq!(
            of(&file, Lang::En),
            Some(dir.join("col.poster.fr.webp")),
            "French first, when the reader's is missing"
        );
        std::fs::write(dir.join("col.poster.en.webp"), b"en").unwrap();
        assert_eq!(of(&file, Lang::En), Some(dir.join("col.poster.en.webp")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
