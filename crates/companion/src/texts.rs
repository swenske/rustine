//! The app's texts, in French, English and German: `locales/`, one
//! catalogue per language, as the game's and the server's. Kotlin is
//! handed them whole in the language in use (`Ask::Texts`) and reads them
//! with its own `t`, `tr` and `trn`; this crate with [`t`] and [`tr`]. The language is the game's own (`rustine_game::i18n`): the
//! account's once it is known, the phone's until then.
//!
//! The name under the app's icon is the one text that is not here:
//! Android reads it before the app runs (`companion/app/src/main/res/`).

use std::sync::LazyLock;

use rustine_game::i18n::{Lang, language};
use rustine_i18n::{Catalogue, Entry, Value};
use serde_json::{Map, json};

static CATALOGUE: LazyLock<Catalogue> = LazyLock::new(|| {
    Catalogue::parse(&[
        (Lang::Fr, include_str!("../locales/fr.toml")),
        (Lang::En, include_str!("../locales/en.toml")),
        (Lang::De, include_str!("../locales/de.toml")),
    ])
    .expect("the app's catalogues, which its tests read")
});

/// A text that takes no value. A key the catalogues lack shows as itself.
pub fn t(key: &'static str) -> &'static str {
    CATALOGUE.get(language(), key).unwrap_or(key)
}

/// A text with its values: `tr("reach.too_old", &[("needed", &version)])`.
pub fn tr(key: &str, values: &[Value<'_>]) -> String {
    CATALOGUE.format(language(), key, values)
}

/// Whether nothing takes the singular in this language, as one thing
/// does: what Kotlin needs to choose a number's form as
/// `rustine_i18n` does (tested).
fn none_is_one(lang: Lang) -> bool {
    lang == Lang::Fr
}

/// Every text in the language in use, for Kotlin: a string each, or its
/// two forms where it is about a number.
pub fn all() -> serde_json::Value {
    let lang = language();
    let texts: Map<String, serde_json::Value> = CATALOGUE
        .entries(lang, "")
        .map(|(key, entry)| {
            let text = match entry {
                Entry::Plain(text) => json!(text),
                Entry::Forms { one, other } => json!({ "one": one, "other": other }),
            };
            (key.to_string(), text)
        })
        .collect();
    json!({ "lang": lang.code(), "none_is_one": none_is_one(lang), "texts": texts })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use rustine_i18n::literals_after;

    use super::*;

    /// What reads the texts: the app's Kotlin, and this crate.
    fn sources() -> String {
        fn read(dir: &Path, into: &mut String) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    read(&path, into);
                } else if path.extension().is_some_and(|e| e == "kt" || e == "rs") {
                    into.push_str(&std::fs::read_to_string(&path).unwrap());
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut all = String::new();
        for dir in ["companion/app/src/main", "crates/companion/src"] {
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
        for marker in ["t(\"", "tr(\"", "trn(\""] {
            for key in literals_after(&sources, marker) {
                assert!(CATALOGUE.has(key), "no text for {key}");
                asked += 1;
            }
        }
        assert!(
            asked > 20,
            "only {asked} keys found: the markers no longer match"
        );
        for (key, _) in CATALOGUE.entries(Lang::Fr, "") {
            assert!(sources.contains(&format!("\"{key}\"")), "{key} is not used");
        }
    }

    /// Kotlin chooses a number's form by what `all` says: as the
    /// catalogue itself does.
    #[test]
    fn kotlin_is_told_how_each_language_counts() {
        let key = CATALOGUE
            .entries(Lang::Fr, "")
            .find_map(|(key, entry)| matches!(entry, Entry::Forms { .. }).then_some(key))
            .expect("a text about a number");
        for lang in Lang::ALL {
            let Some((_, Entry::Forms { one, other })) =
                CATALOGUE.entries(lang, "").find(|(k, _)| *k == key)
            else {
                panic!("{key} has no forms in {lang:?}");
            };
            let fill = |text: &str, n: u64| text.replace("{n}", &n.to_string());
            for n in [0u64, 1, 2, 11] {
                let takes_one = n == 1 || (n == 0 && none_is_one(lang));
                let expected = fill(if takes_one { one } else { other }, n);
                assert_eq!(CATALOGUE.count(lang, key, n, &[]), expected, "{lang:?} {n}");
            }
        }
    }

    #[test]
    fn kotlin_is_handed_the_texts_of_the_language_in_use() {
        // Tests read French.
        let all = all();
        assert_eq!(all["lang"], "fr");
        assert_eq!(all["none_is_one"], true);
        assert_eq!(all["texts"]["sign_in.title"], "Connexion");
        assert_eq!(t("sign_in.title"), "Connexion");
    }
}
