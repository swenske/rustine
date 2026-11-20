//! The languages of Rustine: French, English and German.
//!
//! A catalogue holds every text a player reads, by key, in each language.
//! Catalogues are TOML. Tables give the keys their dots: `ride = "…"` under
//! `[menu]` is `menu.ride`. `{name}` marks a value filled in at run time.
//! A text that depends on a number is a table of its forms, `one` and
//! `other`, and `{n}` in them is that number:
//!
//! ```toml
//! [menu]
//! ride = "Rouler au vélodrome"
//! hello = "Salut {name} !"
//! requests = { one = "{n} demande en attente", other = "{n} demandes en attente" }
//! ```
//!
//! No I/O here: the game and the server each embed their own catalogues,
//! and check them with [`Catalogue::problems`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;

/// A language Rustine speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Lang {
    Fr,
    /// What a player gets when nothing says which language they read.
    #[default]
    En,
    De,
}

impl Lang {
    pub const ALL: [Self; 3] = [Self::Fr, Self::En, Self::De];

    /// Its tag: `fr`, `en`, `de`.
    pub fn code(self) -> &'static str {
        match self {
            Self::Fr => "fr",
            Self::En => "en",
            Self::De => "de",
        }
    }

    /// Its name, in itself.
    pub fn name(self) -> &'static str {
        match self {
            Self::Fr => "Français",
            Self::En => "English",
            Self::De => "Deutsch",
        }
    }

    /// The language of a tag or of a locale's name, whatever the country
    /// and the spelling: `fr`, `fr-FR`, `de_DE.UTF-8`, `EN`.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let primary = tag
            .trim()
            .split(['-', '_', '.', '@'])
            .next()
            .unwrap_or_default();
        Self::ALL
            .into_iter()
            .find(|lang| lang.code().eq_ignore_ascii_case(primary))
    }

    /// The language an `Accept-Language` header prefers, among ours:
    /// `de-CH,de;q=0.9,en;q=0.8` is German. `None` when it names none.
    pub fn accepted(header: &str) -> Option<Self> {
        let mut wanted: Vec<(f32, usize, Self)> = header
            .split(',')
            .enumerate()
            .filter_map(|(position, item)| {
                let mut parts = item.split(';');
                let lang = Self::from_tag(parts.next()?)?;
                let weight = parts
                    .find_map(|p| p.trim().strip_prefix("q="))
                    .map_or(Some(1.0), |q| q.trim().parse::<f32>().ok())?;
                (weight > 0.0).then_some((weight, position, lang))
            })
            .collect();
        // The heaviest first; as written between equals.
        wanted.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        wanted.first().map(|(_, _, lang)| *lang)
    }

    fn index(self) -> usize {
        self as usize
    }

    /// Whether `n` things take the singular: one in English and German,
    /// none or one in French.
    fn takes_one(self, n: u64) -> bool {
        match self {
            Self::Fr => n < 2,
            Self::En | Self::De => n == 1,
        }
    }

    /// A number as this language writes it: with a decimal comma in French
    /// and in German.
    pub fn number(self, value: f64, decimals: usize) -> String {
        let text = format!("{value:.decimals$}");
        match self {
            Self::En => text,
            Self::Fr | Self::De => text.replace('.', ","),
        }
    }

    /// A whole number as this language writes it, its thousands apart:
    /// `12 845` in French (a no-break space), `12,845` in English,
    /// `12.845` in German.
    pub fn whole(self, value: f64) -> String {
        let n = value.round() as i64;
        let digits = n.unsigned_abs().to_string();
        let apart = match self {
            Self::Fr => '\u{a0}',
            Self::En => ',',
            Self::De => '.',
        };
        let mut text = String::with_capacity(digits.len() + digits.len() / 3 + 1);
        if n < 0 {
            text.push('-');
        }
        for (k, digit) in digits.chars().enumerate() {
            if k > 0 && (digits.len() - k).is_multiple_of(3) {
                text.push(apart);
            }
            text.push(digit);
        }
        text
    }
}

/// A value to put in a text: its name there, and what to write.
pub type Value<'a> = (&'a str, &'a dyn Display);

/// One text of a catalogue, as [`Catalogue::entries`] gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry<'a> {
    Plain(&'a str),
    /// A text that depends on a number.
    Forms {
        one: &'a str,
        other: &'a str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Text {
    Plain(String),
    Forms { one: String, other: String },
}

impl Text {
    fn entry(&self) -> Entry<'_> {
        match self {
            Self::Plain(text) => Entry::Plain(text),
            Self::Forms { one, other } => Entry::Forms { one, other },
        }
    }

    /// The names of the values its forms take.
    fn values(&self) -> BTreeSet<&str> {
        match self {
            Self::Plain(text) => values_of(text).collect(),
            Self::Forms { one, other } => values_of(one).chain(values_of(other)).collect(),
        }
    }
}

/// The names between braces in a text.
fn values_of(text: &str) -> impl Iterator<Item = &str> {
    text.split('{').skip(1).filter_map(|rest| {
        let name = rest.split('}').next()?;
        let named = !name.is_empty()
            && rest.len() > name.len()
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        named.then_some(name)
    })
}

/// Puts the values in a text. A name the text has and the values lack is
/// left as written: it shows, and a test finds it.
fn fill(text: &str, values: &[Value<'_>]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let known = after.find('}').and_then(|close| {
            let name = &after[..close];
            values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (close, value))
        });
        match known {
            Some((close, value)) => {
                out.push_str(&value.to_string());
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Every text, by key, in each language.
#[derive(Debug, Default)]
pub struct Catalogue {
    texts: [BTreeMap<String, Text>; 3],
}

impl Catalogue {
    /// Reads the catalogues, one TOML document per language.
    pub fn parse(sources: &[(Lang, &str)]) -> Result<Self, String> {
        let mut catalogue = Self::default();
        for (lang, source) in sources {
            let table: toml::Table = toml::from_str(source)
                .map_err(|e| format!("the {} catalogue: {e}", lang.code()))?;
            flatten("", &table, &mut catalogue.texts[lang.index()])
                .map_err(|e| format!("the {} catalogue: {e}", lang.code()))?;
        }
        Ok(catalogue)
    }

    fn find(&self, lang: Lang, key: &str) -> Option<&Text> {
        // A text a language lacks is read in another rather than not at
        // all; `problems` is what keeps that from happening.
        [lang, Lang::En, Lang::Fr, Lang::De]
            .into_iter()
            .find_map(|l| self.texts[l.index()].get(key))
    }

    /// A text that takes no value, or `None` when no language has the key.
    pub fn get(&self, lang: Lang, key: &str) -> Option<&str> {
        self.find(lang, key).map(|text| match text {
            Text::Plain(text) => text.as_str(),
            Text::Forms { other, .. } => other.as_str(),
        })
    }

    /// A text with its values. A key nobody has is shown between marks,
    /// so that it is seen.
    pub fn format(&self, lang: Lang, key: &str, values: &[Value<'_>]) -> String {
        match self.get(lang, key) {
            Some(text) => fill(text, values),
            None => format!("⟦{key}⟧"),
        }
    }

    /// A text about `n` things, in the form this language gives that
    /// number; `{n}` is the number itself.
    pub fn count(&self, lang: Lang, key: &str, n: u64, values: &[Value<'_>]) -> String {
        let Some(text) = self.find(lang, key) else {
            return format!("⟦{key}⟧");
        };
        let form = match text {
            Text::Plain(text) => text,
            Text::Forms { one, .. } if lang.takes_one(n) => one,
            Text::Forms { other, .. } => other,
        };
        let mut all: Vec<Value<'_>> = values.to_vec();
        all.push(("n", &n));
        fill(form, &all)
    }

    /// Whether any language has this key.
    pub fn has(&self, key: &str) -> bool {
        self.texts.iter().any(|texts| texts.contains_key(key))
    }

    /// The texts of a language whose key starts with `prefix`, with the
    /// rest of their key: what a page's script is handed.
    pub fn entries<'a>(
        &'a self,
        lang: Lang,
        prefix: &'a str,
    ) -> impl Iterator<Item = (&'a str, Entry<'a>)> {
        self.texts[lang.index()]
            .iter()
            .filter_map(move |(key, text)| Some((key.strip_prefix(prefix)?, text.entry())))
    }

    /// What is wrong between the languages: a key one of them lacks, a
    /// text whose values differ from the French one's, a number's forms
    /// in one language only. Empty when the catalogues agree.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let keys: BTreeSet<&str> = self
            .texts
            .iter()
            .flat_map(|texts| texts.keys().map(String::as_str))
            .collect();
        for key in keys {
            let found: Vec<(Lang, &Text)> = Lang::ALL
                .into_iter()
                .filter_map(|lang| Some((lang, self.texts[lang.index()].get(key)?)))
                .collect();
            for lang in Lang::ALL {
                if !found.iter().any(|(l, _)| *l == lang) {
                    problems.push(format!("{key}: missing in {}", lang.code()));
                }
            }
            let Some((first, reference)) = found.first() else {
                continue;
            };
            for (lang, text) in &found[1..] {
                // `{n}` may be left out of a form that spells the number.
                let named = |t: &Text| -> BTreeSet<String> {
                    t.values()
                        .into_iter()
                        .filter(|v| *v != "n")
                        .map(str::to_string)
                        .collect()
                };
                if named(text) != named(reference) {
                    problems.push(format!(
                        "{key}: the values differ between {} and {}",
                        first.code(),
                        lang.code()
                    ));
                }
                if matches!(text, Text::Forms { .. }) != matches!(reference, Text::Forms { .. }) {
                    problems.push(format!(
                        "{key}: forms for a number in {} or {} only",
                        first.code(),
                        lang.code()
                    ));
                }
            }
        }
        problems
    }
}

/// Turns nested tables into dotted keys.
fn flatten(
    prefix: &str,
    table: &toml::Table,
    into: &mut BTreeMap<String, Text>,
) -> Result<(), String> {
    for (name, value) in table {
        let key = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };
        match value {
            toml::Value::String(text) => {
                into.insert(key, Text::Plain(text.clone()));
            }
            toml::Value::Table(inner) => {
                let form = |which: &str| match inner.get(which) {
                    Some(toml::Value::String(text)) => Some(text.clone()),
                    _ => None,
                };
                let only_forms = inner.keys().all(|k| k == "one" || k == "other");
                match (only_forms, form("one"), form("other")) {
                    (true, Some(one), Some(other)) => {
                        into.insert(key, Text::Forms { one, other });
                    }
                    (true, _, _) if !inner.is_empty() => {
                        return Err(format!("{key}: a number's forms are `one` and `other`"));
                    }
                    _ => flatten(&key, inner, into)?,
                }
            }
            _ => return Err(format!("{key}: a text is a string")),
        }
    }
    Ok(())
}

/// The string literals that follow `marker` in a source file: with
/// `t("`, the keys a file asks for. For the tests that check that every
/// key used exists.
pub fn literals_after<'a>(source: &'a str, marker: &'a str) -> impl Iterator<Item = &'a str> {
    source.match_indices(marker).filter_map(move |(at, _)| {
        // Where the marker starts a word: `t("` is not the end of `get("`.
        let inside_a_word = source[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        if inside_a_word {
            return None;
        }
        source[at + marker.len()..].split('"').next()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FR: &str = r#"
        hello = "Salut {name} !"
        [menu]
        ride = "Rouler"
        requests = { one = "{n} demande", other = "{n} demandes" }
        [menu.deep]
        note = "Tout au fond"
    "#;
    const EN: &str = r#"
        hello = "Hi {name}!"
        [menu]
        ride = "Ride"
        requests = { one = "one request", other = "{n} requests" }
        [menu.deep]
        note = "Deep down"
    "#;

    fn catalogue() -> Catalogue {
        Catalogue::parse(&[(Lang::Fr, FR), (Lang::En, EN)]).unwrap()
    }

    #[test]
    fn tags_and_locales_name_a_language() {
        assert_eq!(Lang::from_tag("fr"), Some(Lang::Fr));
        assert_eq!(Lang::from_tag("fr-FR"), Some(Lang::Fr));
        assert_eq!(Lang::from_tag("de_DE.UTF-8"), Some(Lang::De));
        assert_eq!(Lang::from_tag(" EN "), Some(Lang::En));
        assert_eq!(Lang::from_tag("es-ES"), None);
        assert_eq!(Lang::from_tag("french"), None);
        assert_eq!(Lang::from_tag(""), None);
        assert_eq!(Lang::default(), Lang::En);
        for lang in Lang::ALL {
            assert_eq!(Lang::from_tag(lang.code()), Some(lang));
        }
    }

    #[test]
    fn a_browser_gets_the_language_it_prefers() {
        assert_eq!(Lang::accepted("fr-FR,fr;q=0.9,en;q=0.8"), Some(Lang::Fr));
        assert_eq!(
            Lang::accepted("es-ES,es;q=0.9,de;q=0.8,en;q=0.7"),
            Some(Lang::De)
        );
        assert_eq!(Lang::accepted("en;q=0.5, de"), Some(Lang::De));
        // Refused outright, or none of ours.
        assert_eq!(Lang::accepted("fr;q=0, en;q=0.1"), Some(Lang::En));
        assert_eq!(Lang::accepted("es, it;q=0.8, *;q=0.1"), None);
        assert_eq!(Lang::accepted(""), None);
        assert_eq!(Lang::accepted("de;q=nonsense, fr"), Some(Lang::Fr));
    }

    #[test]
    fn texts_take_their_values() {
        let c = catalogue();
        assert_eq!(c.get(Lang::Fr, "menu.ride"), Some("Rouler"));
        assert_eq!(c.get(Lang::En, "menu.deep.note"), Some("Deep down"));
        assert_eq!(
            c.format(Lang::Fr, "hello", &[("name", &"Léa")]),
            "Salut Léa !"
        );
        assert_eq!(c.format(Lang::En, "hello", &[("name", &"Léa")]), "Hi Léa!");
        // A value the text does not take is not missed; one it lacks shows.
        assert_eq!(c.format(Lang::En, "menu.ride", &[("name", &1)]), "Ride");
        assert_eq!(c.format(Lang::En, "hello", &[]), "Hi {name}!");
        // Braces that are not a value are text.
        assert_eq!(fill("a {b c} {} {d", &[("d", &1)]), "a {b c} {} {d");
        assert_eq!(fill("{a}{a}-{b}", &[("a", &1), ("b", &"x")]), "11-x");
    }

    #[test]
    fn numbers_choose_their_form() {
        let c = catalogue();
        let said = |lang, n| c.count(lang, "menu.requests", n, &[]);
        // None is singular in French, plural in English.
        assert_eq!(said(Lang::Fr, 0), "0 demande");
        assert_eq!(said(Lang::Fr, 1), "1 demande");
        assert_eq!(said(Lang::Fr, 2), "2 demandes");
        assert_eq!(said(Lang::En, 0), "0 requests");
        assert_eq!(said(Lang::En, 1), "one request");
        assert_eq!(said(Lang::En, 7), "7 requests");
        // A plain text can be counted too: it has one form.
        assert_eq!(c.count(Lang::En, "menu.ride", 3, &[]), "Ride");
    }

    #[test]
    fn a_missing_text_is_read_elsewhere_or_shown_as_missing() {
        let c = catalogue();
        // German has nothing here: English answers.
        assert_eq!(c.get(Lang::De, "menu.ride"), Some("Ride"));
        assert_eq!(c.get(Lang::De, "nowhere"), None);
        assert_eq!(c.format(Lang::De, "nowhere", &[]), "⟦nowhere⟧");
        assert_eq!(c.count(Lang::Fr, "nowhere", 2, &[]), "⟦nowhere⟧");
        assert!(c.has("menu.ride") && !c.has("menu"));
    }

    #[test]
    fn numbers_are_written_as_the_language_does() {
        assert_eq!(Lang::Fr.number(17.64, 1), "17,6");
        assert_eq!(Lang::Fr.whole(12_845_300.4), "12\u{a0}845\u{a0}300");
        assert_eq!(Lang::En.whole(98_740.0), "98,740");
        assert_eq!(Lang::De.whole(459.0), "459");
        assert_eq!(Lang::De.whole(-1234.0), "-1.234");
        assert_eq!(Lang::De.number(0.5, 2), "0,50");
        assert_eq!(Lang::En.number(17.64, 1), "17.6");
        assert_eq!(Lang::Fr.number(250.0, 0), "250");
    }

    #[test]
    fn disagreements_between_languages_are_found() {
        // Three languages that say the same things: nothing to report.
        let de = r#"
            hello = "Hallo {name}!"
            [menu]
            ride = "Fahren"
            requests = { one = "eine Anfrage", other = "{n} Anfragen" }
            [menu.deep]
            note = "Ganz unten"
        "#;
        let whole = Catalogue::parse(&[(Lang::Fr, FR), (Lang::En, EN), (Lang::De, de)]).unwrap();
        assert_eq!(whole.problems(), Vec::<String>::new());
        let broken = Catalogue::parse(&[
            (Lang::Fr, FR),
            (
                Lang::En,
                r#"
                hello = "Hi {who}!"
                [menu]
                requests = "{n} requests"
                [menu.deep]
                note = "Deep down"
                extra = "Only here"
                "#,
            ),
        ])
        .unwrap();
        let problems = broken.problems().join("\n");
        assert!(
            problems.contains("hello: the values differ between fr and en"),
            "{problems}"
        );
        assert!(problems.contains("menu.ride: missing in en"), "{problems}");
        assert!(
            problems.contains("menu.deep.extra: missing in fr"),
            "{problems}"
        );
        assert!(
            problems.contains("menu.requests: forms for a number in fr or en only"),
            "{problems}"
        );
        // German is absent from both: every key lacks it.
        assert!(problems.contains("hello: missing in de"), "{problems}");
    }

    #[test]
    fn what_is_not_a_text_is_refused() {
        let error = |source| Catalogue::parse(&[(Lang::Fr, source)]).unwrap_err();
        assert!(error("a = 3").contains("a: a text is a string"));
        assert!(error("a = { one = \"x\" }").contains("`one` and `other`"));
        assert!(error("a = ").contains("the fr catalogue"));
    }

    #[test]
    fn a_script_gets_its_part_of_the_catalogue() {
        let c = catalogue();
        let menu: Vec<_> = c.entries(Lang::En, "menu.").collect();
        assert_eq!(
            menu,
            vec![
                ("deep.note", Entry::Plain("Deep down")),
                (
                    "requests",
                    Entry::Forms {
                        one: "one request",
                        other: "{n} requests"
                    }
                ),
                ("ride", Entry::Plain("Ride")),
            ]
        );
    }

    #[test]
    fn keys_are_found_in_sources() {
        let source = r#"ui.button(t("menu.ride")); let x = tr!("hello", name = n); t(key)"#;
        let found = |source, marker| literals_after(source, marker).collect::<Vec<_>>();
        assert_eq!(found(source, "t(\""), ["menu.ride"]);
        assert_eq!(found(source, "tr!(\""), ["hello"]);
        // The end of another name is not the marker.
        let other = r#"map.get("a.b"); expect("c"); (t("d.e"))"#;
        assert_eq!(found(other, "t(\""), ["d.e"]);
    }
}
