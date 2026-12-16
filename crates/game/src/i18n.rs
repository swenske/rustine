//! The language the game speaks: French, English or German. Signed in,
//! the account's (`Menus::rider_in`); before, what was chosen on this
//! computer last, else its own language, else English. The texts are in `locales/`, one catalogue per language, and
//! are asked for with [`t`], [`tr!`](crate::tr) and [`trn!`](crate::trn).
//! On a touch screen ([`crate::TOUCH`]: Android), a text that says it
//! otherwise there has its own, its key with `_touch` after
//! (`home.ride_hint_touch`: "this tablet", not "this computer"; a tap,
//! not a key), with the same values; the three ask for it by the key
//! they always ask for.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

pub use rustine_i18n::Lang;
use rustine_i18n::{Catalogue, Value};

use crate::countries::KEYS;

static CATALOGUE: LazyLock<Catalogue> = LazyLock::new(|| {
    Catalogue::parse(&[
        (Lang::Fr, include_str!("../locales/fr.toml")),
        (Lang::En, include_str!("../locales/en.toml")),
        (Lang::De, include_str!("../locales/de.toml")),
    ])
    .expect("the game's catalogues, which its tests read")
});

/// The language in use, as its place in `Lang::ALL`. Tests read French:
/// what they expect is written in it (the game shell's tests too, through
/// the `testing` feature).
static CURRENT: AtomicU8 = AtomicU8::new(if cfg!(any(test, feature = "testing")) {
    0
} else {
    1
});

pub fn language() -> Lang {
    Lang::ALL
        .get(usize::from(CURRENT.load(Ordering::Relaxed)))
        .copied()
        .unwrap_or_default()
}

pub fn set_language(lang: Lang) {
    let place = Lang::ALL.iter().position(|l| *l == lang).unwrap_or(1);
    CURRENT.store(place as u8, Ordering::Relaxed);
}

/// Chooses the language at start: the player's choice if they made one,
/// else the computer's, else English.
pub fn start(chosen: Option<&str>) -> Lang {
    let lang = chosen
        .and_then(Lang::from_tag)
        .or_else(|| sys_locale::get_locale().as_deref().and_then(Lang::from_tag))
        .unwrap_or_default();
    set_language(lang);
    lang
}

/// What a text is asked for by: on a touch screen, its own there where it
/// has one.
fn keyed(key: &str) -> std::borrow::Cow<'_, str> {
    if crate::TOUCH {
        let touch = format!("{key}{TOUCH}");
        if CATALOGUE.has(&touch) {
            return touch.into();
        }
    }
    key.into()
}

/// What the key of a text's own on a touch screen ends with.
const TOUCH: &str = "_touch";

/// A text that takes no value. A key the catalogues lack shows as itself.
pub fn t(key: &'static str) -> &'static str {
    CATALOGUE.get(language(), &keyed(key)).unwrap_or(key)
}

/// A text with its values: see [`tr`].
pub fn format(key: &str, values: &[Value<'_>]) -> String {
    CATALOGUE.format(language(), &keyed(key), values)
}

/// A text about a number of things: see [`trn`].
pub fn count(key: &str, n: u64, values: &[Value<'_>]) -> String {
    CATALOGUE.count(language(), &keyed(key), n, values)
}

/// A number as the language writes it: `17,6` in French and German.
pub fn number(value: f64, decimals: usize) -> String {
    language().number(value, decimals)
}

/// A whole number in the player's language, its thousands apart.
pub fn whole(value: f64) -> String {
    language().whole(value)
}

/// The name of a country, from its code (`FR`): none for a code the
/// game does not know.
pub fn country(code: &str) -> Option<&'static str> {
    let at = KEYS
        .binary_search_by(|(known, _)| (*known).cmp(code))
        .ok()?;
    Some(t(KEYS[at].1))
}

/// Every country, as its code and its name, in the order of their names
/// (accents aside, as a list in that language has them).
pub fn countries() -> Vec<(&'static str, &'static str)> {
    let mut all: Vec<(&'static str, &'static str)> =
        KEYS.iter().map(|(code, key)| (*code, t(key))).collect();
    all.sort_by_cached_key(|(_, name)| plain(name));
    all
}

/// A name as one sorts it: in lower case, without its accents.
fn plain(name: &str) -> String {
    name.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => 'a',
            'ç' | 'č' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
            'š' => 's',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            'ž' => 'z',
            c => c,
        })
        .collect()
}

/// A text with its values: `tr!("menu.hello", name = display)`.
#[macro_export]
macro_rules! tr {
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::format(
            $key,
            &[$((stringify!($name), &$value as &dyn std::fmt::Display)),+],
        )
    };
}

/// A text about `n` things, in the singular or the plural as the language
/// has it: `trn!("menu.requests", waiting)`.
#[macro_export]
macro_rules! trn {
    ($key:literal, $n:expr $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::i18n::count(
            $key,
            $n as u64,
            &[$((stringify!($name), &$value as &dyn std::fmt::Display)),*],
        )
    };
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use rustine_i18n::literals_after;

    use super::*;

    /// Every source file of the game, as one text: this crate's, and
    /// those of the shells that draw it (their Rust, their scenes).
    fn sources() -> String {
        fn read(dir: &Path, into: &mut String) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    read(&path, into);
                } else if path
                    .extension()
                    .is_some_and(|e| e == "rs" || e == "tscn" || e == "gd")
                {
                    into.push_str(&std::fs::read_to_string(&path).unwrap());
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut all = String::new();
        for dir in ["crates/game/src", "crates/godot/src", "godot"] {
            read(&root.join(dir), &mut all);
        }
        all
    }

    #[test]
    fn the_three_languages_say_the_same_things() {
        assert_eq!(CATALOGUE.problems(), Vec::<String>::new());
    }

    #[test]
    fn every_text_asked_for_exists_and_every_text_is_asked_for() {
        let sources = sources();
        let mut asked = 0;
        for marker in ["t(\"", "tr!(\"", "trn!(\""] {
            for key in literals_after(&sources, marker) {
                assert!(CATALOGUE.has(key), "no text for {key}");
                asked += 1;
            }
        }
        assert!(
            asked > 100,
            "only {asked} keys found: the markers no longer match"
        );
        // A text nobody asks for is one nobody will think of updating;
        // a touch screen's own is asked for by its text's key.
        for (key, _) in CATALOGUE.entries(Lang::Fr, "") {
            let asked = key.strip_suffix(TOUCH).unwrap_or(key);
            assert!(
                sources.contains(&format!("\"{asked}\"")),
                "{key} is not used"
            );
        }
    }

    /// A touch screen's own text takes the values of the one it stands
    /// for.
    #[test]
    fn a_touch_screens_text_takes_what_its_text_takes() {
        let values = |text: &str| {
            let mut names: Vec<String> = text
                .split('{')
                .skip(1)
                .filter_map(|rest| rest.split_once('}').map(|(name, _)| name.to_string()))
                .collect();
            names.sort();
            names
        };
        let mut touch = 0;
        for (key, _) in CATALOGUE.entries(Lang::Fr, "") {
            let Some(base) = key.strip_suffix(TOUCH) else {
                continue;
            };
            touch += 1;
            assert!(CATALOGUE.has(base), "{key} stands for no text");
            for lang in Lang::ALL {
                let (Some(own), Some(text)) = (CATALOGUE.get(lang, key), CATALOGUE.get(lang, base))
                else {
                    panic!("{key} or {base} lacks in {lang:?}");
                };
                assert_eq!(values(own), values(text), "{key} in {lang:?}");
            }
        }
        assert!(touch > 10, "only {touch} texts of a touch screen");
    }

    #[test]
    fn texts_come_in_the_language_asked_for() {
        // Through the catalogue, not the game's own language: tests run
        // together.
        let said = |lang| CATALOGUE.count(lang, "menu.requests", 2, &[]);
        assert_eq!(said(Lang::Fr), "2 demandes de compte en attente");
        assert_eq!(said(Lang::En), "2 account requests waiting");
        assert_eq!(said(Lang::De), "2 Kontoanfragen warten");
        assert_eq!(
            CATALOGUE.count(Lang::De, "menu.requests", 1, &[]),
            "1 Kontoanfrage wartet"
        );
        assert_eq!(
            CATALOGUE.format(Lang::En, "menu.hello", &[("name", &"Léa")]),
            "Hi Léa!"
        );
        // Tests read French.
        assert_eq!(t("menu.locker"), "Vestiaire");
        assert_eq!(tr!("menu.hello", name = "Léa"), "Salut Léa !");
        assert_eq!(trn!("menu.requests", 1), "1 demande de compte en attente");
        assert_eq!(number(17.64, 1), "17,6");
        // A key the catalogues lack shows as itself (named apart, so that
        // the test of the keys does not look for it).
        let absent = "no.such.text";
        assert_eq!(t(absent), absent);
    }

    #[test]
    fn every_country_has_its_name_in_the_order_of_names() {
        let codes: Vec<&str> = KEYS.iter().map(|(code, _)| *code).collect();
        assert_eq!(codes, rustine_net::countries::CODES);
        for (code, key) in KEYS {
            assert_eq!(key, format!("countries.{code}"));
        }
        // Tests read French.
        assert_eq!(country("FR"), Some("France"));
        assert_eq!(country("DE"), Some("Allemagne"));
        assert_eq!(country("XL"), None);
        let all = countries();
        assert_eq!(all.len(), KEYS.len());
        let at = |code: &str| all.iter().position(|(c, _)| *c == code).unwrap();
        // An accent sorts as its letter: Égypte, Équateur, Érythrée.
        assert!(at("EG") < at("EC") && at("EC") < at("ER"));
        assert!(at("AF") < at("ZA") && at("DE") < at("AD"));
    }

    #[test]
    fn the_language_follows_the_choice_then_the_computer() {
        // A choice wins whatever the computer speaks; nonsense is no choice.
        assert_eq!(
            Some("de").and_then(Lang::from_tag).unwrap_or_default(),
            Lang::De
        );
        assert_eq!(
            Some("klingon").and_then(Lang::from_tag).unwrap_or_default(),
            Lang::En
        );
    }
}
