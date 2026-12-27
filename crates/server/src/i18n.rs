//! The server's words: its website and its mails, in French, English and
//! German (`locales/`, one catalogue per language).
//!
//! The pages of `web/` are templates. `{{register.title}}` is the text
//! `web.register.title` in the reader's language, put in as HTML;
//! `{{lang}}`, `{{base}}` and `{{path}}` are the page's language, the
//! start of this site's addresses in it and the page's own address;
//! `{{>nav}}` and `{{>footer}}` are the parts every page shares;
//! `{{languages}}` are the links to the page in the other languages and
//! `{{alternates}}` the same for search engines; `{{admin_hidden}}` hides
//! what only an administrator logged in sees, `{{member_hidden}}` what
//! only a member logged in does and `{{guest_hidden}}` what they no
//! longer need; `{{together}}` is what all
//! the members rode, on the home page (`web.rs`), `{{shot_opening}}` and
//! `{{shot_closing}}` its pictures (`home.rs`). The scripts of the pages
//! get the `js` texts from `/texts-<lang>.js`.

use std::sync::LazyLock;

pub use rustine_i18n::Lang;
use rustine_i18n::{Catalogue, Entry, Value};

static CATALOGUE: LazyLock<Catalogue> = LazyLock::new(|| {
    Catalogue::parse(&[
        (Lang::Fr, include_str!("../locales/fr.toml")),
        (Lang::En, include_str!("../locales/en.toml")),
        (Lang::De, include_str!("../locales/de.toml")),
    ])
    .expect("the server's catalogues, which its tests read")
});

/// The language of whoever named none. Tests read French: what they
/// expect is written in it.
pub fn fallback() -> Lang {
    if cfg!(test) {
        Lang::Fr
    } else {
        Lang::default()
    }
}

/// A text with its values.
pub fn format(lang: Lang, key: &str, values: &[Value<'_>]) -> String {
    CATALOGUE.format(lang, key, values)
}

/// A text about `n` things, in the form the language gives that number
/// (`{n}` in it is the number), with its values.
pub fn count(lang: Lang, key: &str, n: u64, values: &[Value<'_>]) -> String {
    CATALOGUE.count(lang, key, n, values)
}

/// What there is to achieve, for the guide: each achievement by its
/// name with what it takes, in the words the profile's page has
/// (`js.achievement.*`): its first tier in words, the next ones as
/// numbers after an arrow where the same words say them (and the col's
/// gold, its own way up, after); the `souvenirs` apart, and the secret
/// one stays so.
fn achievements(lang: Lang, souvenirs: bool) -> String {
    use rustine_net::achievements::{EVEREST_M, listed};
    let words = |key: &str, at: f64| {
        // Everest's counts the times its height.
        let times = if key == "everest_takes" {
            at / EVEREST_M
        } else {
            at
        };
        let key = format!("js.achievement.{key}");
        let (whole, n) = (lang.whole(at), times.round().max(0.0) as u64);
        // A text about a number chooses its form by it; the others say
        // it as people read it.
        let about_a_number = CATALOGUE
            .entries(lang, &key)
            .any(|(rest, entry)| rest.is_empty() && matches!(entry, Entry::Forms { .. }));
        if about_a_number {
            CATALOGUE.count(lang, &key, n, &[("km", &whole), ("m", &whole)])
        } else {
            CATALOGUE.format(lang, &key, &[("n", &whole), ("km", &whole), ("m", &whole)])
        }
    };
    let item = |def: &rustine_net::achievements::Listed| {
        let key = serde_json::to_value(def.key)
            .ok()
            .and_then(|key| key.as_str().map(str::to_string))
            .unwrap_or_default();
        let name = CATALOGUE.format(lang, &format!("js.achievement.{key}"), &[]);
        // The words of each tier, as the profile's page chooses them.
        let worded = |k: usize, at: f64| match key.as_str() {
            "explorer" if k >= 1 => "explorer_all".to_string(),
            "listenbourg" if at >= 5.0 => "listenbourg_all".to_string(),
            _ => format!("{key}_takes"),
        };
        let mut said: Vec<String> = Vec::new();
        let mut k = 0;
        while k < def.tiers.len() {
            let by = worded(k, def.tiers[k]);
            let mut takes = words(&by, def.tiers[k]);
            k += 1;
            while k < def.tiers.len() && worded(k, def.tiers[k]) == by {
                takes.push_str(&format!(" → {}", lang.whole(def.tiers[k])));
                k += 1;
            }
            said.push(takes);
        }
        if key == "lurenberg" {
            said.push(words("lurenberg_hour", 0.0));
        }
        format!(
            "<li><strong>{}</strong> <span>{}</span></li>",
            escaped(&name),
            escaped(&said.join(" "))
        )
    };
    let list: String = listed()
        .iter()
        .filter(|def| !def.secret && def.souvenir == souvenirs)
        .map(item)
        .collect();
    format!("<ul class=\"achieved\">{list}</ul>")
}

/// A text, safe between two tags.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// What a page is rendered for.
pub struct Page<'a> {
    pub lang: Lang,
    /// The start of this site's addresses in that language: `/de`, or
    /// nothing when the language is the browser's own choice.
    pub base: &'a str,
    /// The page's own address, without the language: `/telecharger`, `/`.
    /// Ours, never what the request said: it goes into links.
    pub path: &'a str,
    /// Where the site is, when the server was told.
    pub site: Option<&'a str>,
    pub nav: &'a str,
    pub footer: &'a str,
    /// Its reader is a member, logged in: the way around the site shows
    /// them their profile (`{{member_hidden}}`, nothing then, else
    /// ` hidden`) and no longer how to ask for an account
    /// (`{{guest_hidden}}`, the other way round).
    pub member: bool,
    /// Its reader is an administrator, logged in: the way around the site
    /// shows them theirs (`{{admin_hidden}}`, nothing then, else ` hidden`).
    pub admin: bool,
    /// What all the members rode, as the home page shows it: written by
    /// `web.rs`, nothing on the other pages.
    pub together: &'a str,
    /// The home page's pictures, at its opening and at its close: written
    /// by `home.rs`, nothing on the other pages.
    pub shots: [&'a str; 2],
}

/// A page from its template.
pub fn render(template: &str, page: &Page<'_>) -> String {
    expand(template, page, true)
}

fn expand(template: &str, page: &Page<'_>, parts: bool) -> String {
    let mut out = String::with_capacity(template.len() * 2);
    let mut rest = template;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else {
            out.push_str("{{");
            rest = after;
            continue;
        };
        let name = after[..close].trim();
        match name {
            "lang" => out.push_str(page.lang.code()),
            "base" => out.push_str(page.base),
            "path" => out.push_str(page.path),
            "languages" => out.push_str(&languages(page)),
            "alternates" => out.push_str(&alternates(page)),
            "admin_hidden" if !page.admin => out.push_str(" hidden"),
            "member_hidden" if !page.member => out.push_str(" hidden"),
            "guest_hidden" if page.member => out.push_str(" hidden"),
            "admin_hidden" | "member_hidden" | "guest_hidden" => {}
            "together" => out.push_str(page.together),
            "achievements" => out.push_str(&achievements(page.lang, false)),
            "souvenirs" => out.push_str(&achievements(page.lang, true)),
            "shot_opening" => out.push_str(page.shots[0]),
            "shot_closing" => out.push_str(page.shots[1]),
            ">nav" if parts => out.push_str(&expand(page.nav, page, false)),
            ">footer" if parts => out.push_str(&expand(page.footer, page, false)),
            key => {
                let key = format!("web.{key}");
                if CATALOGUE.has(&key) {
                    out.push_str(&CATALOGUE.format(page.lang, &key, &[("base", &page.base)]));
                } else {
                    // Not ours: left as written.
                    out.push_str("{{");
                    out.push_str(&after[..close]);
                    out.push_str("}}");
                }
            }
        }
        rest = &after[close + 2..];
    }
    out.push_str(rest);
    out
}

/// The page in each language: the reader's in bold, the others as links.
fn languages(page: &Page<'_>) -> String {
    Lang::ALL
        .map(|lang| {
            let (code, shown) = (lang.code(), lang.code().to_uppercase());
            if lang == page.lang {
                format!("<strong>{shown}</strong>")
            } else {
                format!(
                    r#"<a href="/{code}{}" hreflang="{code}" lang="{code}" title="{}">{shown}</a>"#,
                    page.path,
                    lang.name()
                )
            }
        })
        .join(" ")
}

/// The same for search engines, when the site knows its own address.
fn alternates(page: &Page<'_>) -> String {
    let Some(site) = page.site else {
        return String::new();
    };
    let mut links: Vec<String> = Lang::ALL
        .iter()
        .map(|lang| {
            let code = lang.code();
            format!(
                r#"<link rel="alternate" hreflang="{code}" href="{site}/{code}{}">"#,
                page.path
            )
        })
        .collect();
    links.push(format!(
        r#"<link rel="alternate" hreflang="x-default" href="{site}{}">"#,
        page.path
    ));
    links.join("\n  ")
}

/// The texts the scripts of the pages put in: `/texts-<lang>.js`.
pub fn texts_script(lang: Lang) -> String {
    let texts: serde_json::Map<String, serde_json::Value> = CATALOGUE
        .entries(lang, "js.")
        .map(|(key, entry)| {
            let value = match entry {
                Entry::Plain(text) => serde_json::Value::from(text),
                Entry::Forms { one, other } => serde_json::json!({ "one": one, "other": other }),
            };
            (key.to_string(), value)
        })
        .collect();
    format!(
        "window.RUSTINE_TEXTS = {};\n",
        serde_json::Value::Object(texts)
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use rustine_i18n::literals_after;

    use super::*;

    /// The files of `web/` with this extension, its folders' too (the
    /// companion's web app, `web/app/`), as one text.
    fn web(extension: &str) -> String {
        fn read(dir: &Path, extension: &str, all: &mut String) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    read(&path, extension, all);
                } else if path.extension().is_some_and(|e| e == extension) {
                    all.push_str(&std::fs::read_to_string(&path).unwrap());
                }
            }
        }
        let mut all = String::new();
        read(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("web"),
            extension,
            &mut all,
        );
        all
    }

    fn page<'a>(lang: Lang, base: &'a str, path: &'a str) -> Page<'a> {
        Page {
            lang,
            base,
            path,
            site: Some("https://rustine.example.org"),
            nav: r#"<nav><a href="{{base}}/compte">{{nav.account}}</a> {{languages}}</nav>"#,
            footer: "<footer>{{footer.privacy}}</footer>",
            member: false,
            admin: false,
            together: "",
            shots: ["", ""],
        }
    }

    #[test]
    fn the_three_languages_say_the_same_things() {
        assert_eq!(CATALOGUE.problems(), Vec::<String>::new());
    }

    #[test]
    fn pages_and_scripts_ask_for_texts_that_exist_and_none_is_left_over() {
        let (pages, scripts) = (web("html"), web("js"));
        let special = [
            "lang",
            "base",
            "path",
            "languages",
            "alternates",
            "admin_hidden",
            "member_hidden",
            "guest_hidden",
            "together",
            "achievements",
            "souvenirs",
            "shot_opening",
            "shot_closing",
            ">nav",
            ">footer",
        ];
        let mut asked = 0;
        for key in pages
            .split("{{")
            .skip(1)
            .filter_map(|rest| rest.split("}}").next())
        {
            if !special.contains(&key) {
                assert!(
                    CATALOGUE.has(&format!("web.{key}")),
                    "no text for {{{{{key}}}}}"
                );
                asked += 1;
            }
        }
        for key in literals_after(&scripts, "t(\"") {
            assert!(
                CATALOGUE.has(&format!("js.{key}")),
                "no text for t(\"{key}\")"
            );
            asked += 1;
        }
        assert!(asked > 150, "only {asked} keys found");
        // Texts chosen by a code or a state the server sends are asked for
        // by their start.
        let by_start = [
            "js.refusal.",
            "js.admin.listing.",
            "js.admin.report.",
            "js.admin.status.",
            "js.admin.weather.",
            "js.admin.season.",
            "js.admin.proposal.",
            "js.account.proposal.",
            "js.account.report.",
            "js.account.status.",
            "js.account.event.",
            "js.account.by.",
            "js.account.device.",
            "js.admin.device.",
            "js.admin.scope.",
            "js.achievement.",
            "js.profile.source.",
            "js.app.notice.",
            "js.app.push.",
            "js.app.remote_done.",
            "js.app.camera.",
        ];
        for (key, _) in CATALOGUE.entries(Lang::Fr, "") {
            let used = if let Some(page_key) = key.strip_prefix("web.") {
                pages.contains(&format!("{{{{{page_key}}}}}"))
            } else if let Some(script_key) = key.strip_prefix("js.") {
                by_start.iter().any(|start| key.starts_with(start))
                    || scripts.contains(&format!("\"{script_key}\""))
            } else {
                // The mails: `mail.rs` writes each of them in its tests;
                // what Strava is given, `strava.rs`; a key's name when it
                // was given none, `api/passkeys.rs`; what all the members
                // rode, `web.rs`.
                key.starts_with("mail.")
                    || key.starts_with("strava.")
                    || key.starts_with("passkey.")
                    || key.starts_with("together.")
            };
            // What the home page's pictures show: `home.rs` writes them.
            let used = used || key.starts_with("web.home.shot_");
            assert!(used, "{key} is not used");
        }
    }

    /// The profile's page words what riders achieve itself, in the game's
    /// own words (`crates/game/locales`, `[achievements]`): a new one has
    /// its name, what it takes, and its badge there.
    #[test]
    fn every_achievement_has_its_words_and_its_badge_on_the_website() {
        let page = include_str!("../web/profil.js");
        for def in rustine_net::achievements::CATALOGUE {
            let key = def.key.as_str();
            for words in [
                format!("js.achievement.{key}"),
                format!("js.achievement.{key}_takes"),
            ] {
                assert!(CATALOGUE.has(&words), "no text {words}");
            }
            assert!(
                page.contains(&format!(" {key}: \"")),
                "no badge for {key} in profil.js"
            );
        }
        // What a tier words otherwise, and a secret one before it is
        // reached.
        for k in 1..=rustine_net::achievements::Key::Peak
            .def()
            .unwrap()
            .tiers
            .len()
        {
            assert!(
                CATALOGUE.has(&format!("js.achievement.peak_{k}")),
                "peak_{k}"
            );
        }
        for other in [
            "lurenberg_hour",
            "explorer_all",
            "listenbourg_all",
            "secret",
            "secret_takes",
        ] {
            assert!(CATALOGUE.has(&format!("js.achievement.{other}")), "{other}");
        }
        // Nothing there that is no achievement's.
        let known = |key: &str| {
            let word = key.trim_start_matches("js.achievement.");
            let of = |suffix: &str| {
                let name = word.strip_suffix(suffix).unwrap_or(word);
                rustine_net::achievements::Key::from_text(name)
                    != rustine_net::achievements::Key::Unknown
            };
            // The peak of power's tiers have their own names.
            let tier_named = word
                .strip_prefix("peak_")
                .is_some_and(|n| n.parse::<u8>().is_ok());
            of("")
                || of("_takes")
                || of("_hour")
                || of("_all")
                || word.starts_with("secret")
                || tier_named
        };
        for (key, _) in CATALOGUE.entries(Lang::Fr, "js.achievement.") {
            assert!(known(key), "{key} is no achievement's");
        }
    }

    #[test]
    fn the_guide_lists_what_there_is_to_achieve_in_the_profile_s_words() {
        let list = achievements(Lang::Fr, false);
        // A first tier in words, the next ones as numbers.
        assert!(
            list.contains(
                "<strong>Kilomètres</strong> <span>250 km en tout. → 1\u{a0}000 → 3\u{a0}400 → \
                 10\u{a0}000 → 40\u{a0}075</span>"
            ),
            "{list}"
        );
        // One done again, its times; Everest's, the times its height; the
        // col's gold after its stars.
        assert!(
            list.contains("<span>Une sortie de 100 km. → 5 → 20</span>"),
            "{list}"
        );
        assert!(
            list.contains("<span>La hauteur de l'Everest, 8\u{a0}849 m, en tout. → 26\u{a0}547 →")
        );
        assert!(list.contains(
            "<span>Arriver au sommet du Col du Lurenberg. → 10 → 25 En or dès que tu le montes"
        ));
        // One thing is said as one.
        assert!(list.contains("<span>Une route du Listenbourg d'un bout à l'autre"));
        assert!(!list.contains(" 1 routes") && !list.contains(" 1 séances"));
        // The secret one stays so, and the souvenirs are listed apart.
        assert!(!list.contains("Secret") && !list.contains("Arc-en-ciel"));
        let souvenirs = achievements(Lang::Fr, true);
        assert!(souvenirs.contains("Arc-en-ciel") && !souvenirs.contains("Kilomètres"));
        // Every achievement has its words, in every language.
        for lang in Lang::ALL {
            for apart in [false, true] {
                let list = achievements(lang, apart);
                assert!(!list.contains('⟦'), "{list}");
                assert!(list.matches("<li>").count() >= 5);
            }
        }
    }

    #[test]
    fn texts_are_safe_where_they_go() {
        for lang in Lang::ALL {
            // A page's text may be put in an attribute: only those that
            // are HTML on purpose hold a quote or a tag.
            for (key, entry) in CATALOGUE.entries(lang, "web.") {
                let Entry::Plain(text) = entry else {
                    panic!("{key}: pages have no texts about numbers");
                };
                if !text.contains("<a href=") {
                    assert!(
                        !text.contains(['"', '<', '>', '&']),
                        "{key} in {}",
                        lang.code()
                    );
                }
            }
            // The scripts put theirs in as text; a mail is plain text.
            for (key, entry) in CATALOGUE.entries(lang, "js.") {
                if let Entry::Plain(text) = entry {
                    assert!(!text.contains('<'), "{key} in {}", lang.code());
                }
            }
        }
    }

    #[test]
    fn a_page_is_rendered_in_its_language() {
        let template = "<html lang=\"{{lang}}\" data-base=\"{{base}}\">{{alternates}}{{>nav}}<p>{{register.privacy}}</p>{{>footer}}{{nothing.here}}{{";
        let german = render(template, &page(Lang::De, "/de", "/inscription"));
        assert!(
            german.starts_with("<html lang=\"de\" data-base=\"/de\">"),
            "{german}"
        );
        // Links stay in the language; the page's other languages are offered.
        assert!(
            german.contains(r#"<a href="/de/compte">Mein Konto</a>"#),
            "{german}"
        );
        assert!(
            german.contains(r#"<a href="/de/confidentialite">Datenschutz</a>"#),
            "{german}"
        );
        assert!(german.contains("<strong>DE</strong>"), "{german}");
        assert!(
            german.contains(
                r#"<a href="/fr/inscription" hreflang="fr" lang="fr" title="Français">FR</a>"#
            ),
            "{german}"
        );
        assert!(
            german.contains(r#"<link rel="alternate" hreflang="en" href="https://rustine.example.org/en/inscription">"#),
            "{german}"
        );
        assert!(
            german.contains(
                r#"hreflang="x-default" href="https://rustine.example.org/inscription">"#
            ),
            "{german}"
        );
        assert!(german.contains("<footer>Datenschutz</footer>"), "{german}");
        // What is not ours is left as written.
        assert!(german.ends_with("{{nothing.here}}{{"), "{german}");

        // The browser's own language: addresses without a prefix.
        let french = render(template, &page(Lang::Fr, "", "/"));
        assert!(
            french.contains(r#"<a href="/compte">Mon compte</a>"#),
            "{french}"
        );
        assert!(
            french.contains(r#"<a href="/en/" hreflang="en""#),
            "{french}"
        );
        // A part does not bring parts in.
        let looping = Page {
            nav: "{{>nav}}{{>footer}}",
            ..page(Lang::Fr, "", "/")
        };
        assert_eq!(render("{{>nav}}", &looping), "{{>nav}}{{>footer}}");
    }

    #[test]
    fn scripts_get_their_texts() {
        let script = texts_script(Lang::De);
        let json = script
            .strip_prefix("window.RUSTINE_TEXTS = ")
            .and_then(|s| s.strip_suffix(";\n"))
            .unwrap();
        let texts: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(texts["refusal.forbidden"], "Das darfst du nicht.");
        assert_eq!(
            texts["download.button"],
            "Rustine {version} herunterladen ({size})"
        );
        assert!(texts.get("nav.download").is_none());
    }
}
