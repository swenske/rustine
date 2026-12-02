//! The mail that tells members what is new, once a week at most: what
//! each version this server ran brought (`release-notes/mail/`, in the
//! game's three languages, written with the version), every version a
//! rider was not told of yet in one mail, on the Monday morning after it
//! came; and the routes shared new since (`db::route_news`), each with
//! its poster, small, in the reader's language where it has one. A rider
//! who joined after a version or a route is not told of it; one who does
//! not want it says so in the game (`MailSettings::news`).
//!
//! What a version changes for whoever runs the server (a line that starts
//! with 🛠️, `rustine_net::version::FOR_ADMINISTRATORS`) is not the
//! players': it goes to the administrators alone, in a mail of their own
//! the same Monday morning, which one turns off on the website's
//! administration page (`AdminMails`, `db::admin_news_readers`).

use std::collections::{BTreeMap, HashMap};

use anyhow::Result;
use rustine_net::version::news_for;

use crate::db;
use crate::i18n::{self, Lang};
use crate::mail::RouteNews;
use crate::state::AppState;

/// How wide a poster is in the mail, pixels (twice what it is shown at).
const POSTER_PX: u32 = 280;

/// A poster made small for a mail: a JPEG `POSTER_PX` wide, from the
/// WebP an administrator gave; none where it does not read.
pub fn small_poster(webp: &[u8]) -> Option<Vec<u8>> {
    let picture = image::load_from_memory_with_format(webp, image::ImageFormat::WebP).ok()?;
    let small = picture
        .resize(POSTER_PX, u32::MAX, image::imageops::FilterType::Triangle)
        .to_rgb8();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 82)
        .encode_image(&small)
        .ok()?;
    Some(jpeg)
}

/// A route's poster, small, in `lang`, else French, English or German:
/// as found in the routes' directory (`routes/<id>.poster.<lang>.webp`).
fn poster(
    state: &AppState,
    route: i64,
    lang: Lang,
    made: &mut HashMap<(i64, Lang), Option<Vec<u8>>>,
) -> Option<Vec<u8>> {
    let dir = state.settings().routes_dir.clone()?;
    let mut langs = vec![lang];
    langs.extend(Lang::ALL.into_iter().filter(|l| *l != lang));
    langs.into_iter().find_map(|lang| {
        made.entry((route, lang))
            .or_insert_with(|| {
                let path = dir.join(format!("{route}.poster.{}.webp", lang.code()));
                std::fs::read(path)
                    .ok()
                    .and_then(|webp| small_poster(&webp))
            })
            .clone()
    })
}

/// What this version brought, by language.
const NOTES: [(Lang, &str); 3] = [
    (Lang::Fr, include_str!("../../../release-notes/mail/fr.txt")),
    (Lang::En, include_str!("../../../release-notes/mail/en.txt")),
    (Lang::De, include_str!("../../../release-notes/mail/de.txt")),
];

/// The mail goes on Mondays, from this hour (UTC).
const HOUR_UTC: i64 = 7;
const DAY_S: i64 = 86_400;
const WEEK_S: i64 = 7 * DAY_S;

/// This server runs its version: from now on, unless it ran it before.
pub fn keep_this_release(state: &AppState, now: i64) -> Result<()> {
    let notes: BTreeMap<&str, &str> = NOTES
        .iter()
        .map(|(lang, text)| (lang.code(), text.trim()))
        .collect();
    db::keep_release(
        &state.db(),
        env!("CARGO_PKG_VERSION"),
        &serde_json::to_string(&notes)?,
        now,
    )
}

/// The latest Monday morning at or before `now`, when the mail goes.
pub fn last_monday(now: i64) -> i64 {
    // 1970-01-01 was a Thursday: three days after a Monday.
    let days = now.div_euclid(DAY_S);
    let monday = (days - (days + 3).rem_euclid(7)) * DAY_S + HOUR_UTC * 3600;
    if monday > now {
        monday - WEEK_S
    } else {
        monday
    }
}

/// What each of `releases` brought, in `lang` (else in the server's own
/// language): the lines for the administrators, or the others; the
/// versions with none of them left out.
fn said_in(releases: &[db::Release], lang: Lang, administrators: bool) -> Vec<(String, String)> {
    releases
        .iter()
        .filter_map(|release| {
            let notes: BTreeMap<String, String> =
                serde_json::from_str(&release.notes).unwrap_or_default();
            let said = notes
                .get(lang.code())
                .or_else(|| notes.get(i18n::fallback().code()))?;
            let lines = news_for(said, administrators);
            (!lines.is_empty()).then(|| (release.version.clone(), lines))
        })
        .collect()
}

/// Mails each rider who wants it what came since they were last told,
/// up to the latest Monday morning, and each administrator who wants it
/// what the versions change for whoever runs the server. How many mails
/// went (the mailer's budget may hold some back: they go at a later
/// hour).
pub fn run(state: &AppState, now: i64) -> Result<usize> {
    let until = last_monday(now);
    // The administrators' first: the first time, theirs starts where the
    // players' mail, which said it all before, left them.
    let mut sent = administrators(state, now, until)?;
    let readers = db::news_readers(&state.db())?;
    // Each poster made small once a run, in each language asked.
    let mut made = HashMap::new();
    for (user, after) in readers {
        let releases = db::releases(&state.db(), after, until)?;
        let routes = db::route_news(&state.db(), after, until)?;
        let Some(latest) = releases
            .iter()
            .map(|release| release.at)
            .chain(routes.iter().map(|route| route.at))
            .max()
        else {
            continue;
        };
        let Some(address) = user.email.as_deref() else {
            continue;
        };
        let texts = state.texts().speaking(user.lang);
        let said = said_in(&releases, texts.lang, false);
        let versions: Vec<(&str, &str)> = said
            .iter()
            .map(|(version, lines)| (version.as_str(), lines.as_str()))
            .collect();
        let routes: Vec<RouteNews<'_>> = routes
            .iter()
            .map(|route| RouteNews {
                name: &route.name,
                length_m: route.length_m,
                climb_m: route.climb_m,
                author: route.author.as_deref(),
                poster: poster(state, route.id, texts.lang, &mut made),
            })
            .collect();
        if versions.is_empty() && routes.is_empty() {
            db::told_news(&state.db(), user.id, latest)?;
            continue;
        }
        let mail = texts.news(address, &user.display_name, &versions, &routes);
        if state.mailer().notify(mail, now) {
            db::told_news(&state.db(), user.id, latest)?;
            sent += 1;
        }
    }
    Ok(sent)
}

/// Mails each administrator who wants it what the versions that came
/// since they were last told change for whoever runs the server, up to
/// `until`. How many mails went.
fn administrators(state: &AppState, now: i64, until: i64) -> Result<usize> {
    let readers = db::admin_news_readers(&state.db())?;
    let mut sent = 0;
    for (user, after) in readers {
        let releases = db::releases(&state.db(), after, until)?;
        let Some(latest) = releases.iter().map(|release| release.at).max() else {
            continue;
        };
        let Some(address) = user.email.as_deref() else {
            continue;
        };
        let texts = state.texts().speaking(user.lang);
        let said = said_in(&releases, texts.lang, true);
        if said.is_empty() {
            db::told_admin_news(&state.db(), user.id, latest)?;
            continue;
        }
        let versions: Vec<(&str, &str)> = said
            .iter()
            .map(|(version, lines)| (version.as_str(), lines.as_str()))
            .collect();
        let mail = texts.admin_news(address, &user.display_name, &versions);
        if state.mailer().notify(mail, now) {
            db::told_admin_news(&state.db(), user.id, latest)?;
            sent += 1;
        }
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use rustine_net::api::AccountState;

    use super::*;
    use crate::db::NewUser;
    use crate::state::Settings;
    use crate::testutil::TestServer;

    /// 2026-11-16, a Monday, at 07:00 UTC.
    const MONDAY: i64 = 1_794_812_400;

    #[test]
    fn the_mail_goes_on_monday_mornings() {
        assert_eq!(last_monday(MONDAY), MONDAY);
        assert_eq!(last_monday(MONDAY - 1), MONDAY - WEEK_S);
        assert_eq!(last_monday(MONDAY + 3 * DAY_S), MONDAY);
        assert_eq!(last_monday(MONDAY + WEEK_S - 1), MONDAY);
        assert_eq!(last_monday(MONDAY + WEEK_S), MONDAY + WEEK_S);
    }

    #[test]
    fn a_rider_hears_of_each_version_once_on_the_monday_after() {
        let server = TestServer::with(Settings {
            name: "Test".into(),
            ..Settings::default()
        });
        let rider = |username: &str, lang| {
            let email = format!("{username}@example.org");
            db::create_user(
                &server.state.db(),
                &NewUser {
                    username,
                    display_name: &username.to_uppercase(),
                    password_hash: "phc",
                    is_admin: false,
                    email: Some(&email),
                    state: AccountState::Active,
                    message: None,
                    lang,
                },
            )
            .unwrap()
            .id
        };
        let lea = rider("lea", Some(Lang::De));
        let tom = rider("tom", None);
        // They joined long before; Tom wants no such mail.
        server
            .state
            .db()
            .execute("UPDATE users SET created_at = ?1", [MONDAY - 30 * DAY_S])
            .unwrap();
        db::set_mail_settings(
            &server.state.db(),
            tom,
            rustine_net::social::MailChange {
                news: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        let notes = r#"{"fr":"🏆 Des temps","de":"🏆 Bestzeiten"}"#;
        // Two versions in a week: one mail, the Monday after, with both.
        let tuesday = MONDAY + DAY_S;
        db::keep_release(&server.state.db(), "0.50.0", notes, tuesday).unwrap();
        db::keep_release(
            &server.state.db(),
            "0.50.1",
            r#"{"fr":"🔧 Corrigé"}"#,
            tuesday + 60,
        )
        .unwrap();
        assert_eq!(run(&server.state, tuesday + 3600).unwrap(), 0);
        assert_eq!(run(&server.state, MONDAY + WEEK_S).unwrap(), 1);
        let mails = server.new_mails();
        assert_eq!(mails.len(), 1);
        assert_eq!(mails[0].to, "lea@example.org");
        // In her language, else in the server's own.
        assert!(mails[0].body.contains("🏆 Bestzeiten"), "{}", mails[0].body);
        assert!(mails[0].body.contains("🔧 Corrigé"), "{}", mails[0].body);
        assert!(mails[0].body.contains("0.50.1"), "{}", mails[0].body);
        // Never twice.
        assert_eq!(run(&server.state, MONDAY + WEEK_S + 3600).unwrap(), 0);
        let _ = lea;
    }

    #[test]
    fn what_changes_for_whoever_runs_the_server_goes_to_its_administrators_alone() {
        let server = TestServer::with(Settings {
            name: "Test".into(),
            ..Settings::default()
        });
        let member = |username: &str, is_admin| {
            let email = format!("{username}@example.org");
            db::create_user(
                &server.state.db(),
                &NewUser {
                    username,
                    display_name: &username.to_uppercase(),
                    password_hash: "phc",
                    is_admin,
                    email: Some(&email),
                    state: AccountState::Active,
                    message: None,
                    lang: None,
                },
            )
            .unwrap()
            .id
        };
        let ana = member("ana", true);
        let _lea = member("lea", false);
        let bob = member("bob", true);
        server
            .state
            .db()
            .execute("UPDATE users SET created_at = ?1", [MONDAY - 30 * DAY_S])
            .unwrap();
        // Bob wants no letter of the administrators.
        db::set_admin_mails(&server.state.db(), bob, false).unwrap();
        let tuesday = MONDAY + DAY_S;
        db::keep_release(
            &server.state.db(),
            "0.60.0",
            r#"{"fr":"🚴 Des virages\n🛠️ Une variable de plus"}"#,
            tuesday,
        )
        .unwrap();
        // A version that changes nothing for the players.
        db::keep_release(
            &server.state.db(),
            "0.60.1",
            r#"{"fr":"🛠️ Les sauvegardes, ailleurs"}"#,
            tuesday + 60,
        )
        .unwrap();
        assert_eq!(run(&server.state, MONDAY + WEEK_S).unwrap(), 4);
        let mails = server.new_mails();
        let to = |address: &str| -> Vec<&crate::mail::Mail> {
            mails.iter().filter(|mail| mail.to == address).collect()
        };
        // The players' mail: what they ride, never what runs the server,
        // nor a version that brought them nothing.
        for address in ["ana@example.org", "lea@example.org", "bob@example.org"] {
            let theirs: Vec<_> = to(address)
                .into_iter()
                .filter(|mail| !mail.subject.contains("administrateurs"))
                .collect();
            assert_eq!(theirs.len(), 1, "{address}");
            let body = &theirs[0].body;
            assert!(body.contains("🚴 Des virages"), "{body}");
            assert!(!body.contains("🛠"), "{body}");
            assert!(!body.contains("0.60.1"), "{body}");
        }
        // The administrators': Ana's, with both versions' lines; none to
        // Léa, who is not one, nor to Bob, who turned it off.
        let letters: Vec<_> = mails
            .iter()
            .filter(|mail| mail.subject.contains("administrateurs"))
            .collect();
        assert_eq!(letters.len(), 1);
        assert_eq!(letters[0].to, "ana@example.org");
        let body = &letters[0].body;
        assert!(
            body.contains("Rustine 0.60.0\n🛠️ Une variable de plus"),
            "{body}"
        );
        assert!(
            body.contains("Rustine 0.60.1\n🛠\u{fe0f} Les sauvegardes"),
            "{body}"
        );
        assert!(!body.contains("🚴"), "{body}");
        // Never twice.
        assert_eq!(run(&server.state, MONDAY + WEEK_S + 3600).unwrap(), 0);
        // A version with nothing for them: Ana hears nothing of it, and is
        // told up to it all the same.
        db::keep_release(
            &server.state.db(),
            "0.61.0",
            r#"{"fr":"🚴 Encore des virages"}"#,
            MONDAY + WEEK_S + DAY_S,
        )
        .unwrap();
        assert_eq!(run(&server.state, MONDAY + 2 * WEEK_S).unwrap(), 3);
        assert!(
            server
                .new_mails()
                .iter()
                .all(|mail| !mail.subject.contains("administrateurs"))
        );
        let told: i64 = server
            .state
            .db()
            .query_row(
                "SELECT admin_news_until FROM users WHERE id = ?1",
                [ana],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(told, MONDAY + WEEK_S + DAY_S);
    }

    #[test]
    fn the_administrators_letter_starts_where_the_players_mail_left_them() {
        let server = TestServer::with(Settings {
            name: "Test".into(),
            ..Settings::default()
        });
        let ana = db::create_user(
            &server.state.db(),
            &NewUser {
                username: "ana",
                display_name: "Ana",
                password_hash: "phc",
                is_admin: true,
                email: Some("ana@example.org"),
                state: AccountState::Active,
                message: None,
                lang: None,
            },
        )
        .unwrap()
        .id;
        server
            .state
            .db()
            .execute("UPDATE users SET created_at = ?1", [MONDAY - 30 * DAY_S])
            .unwrap();
        // A version told in full by the players' mail, before the letter
        // was: not told again.
        db::keep_release(
            &server.state.db(),
            "0.59.0",
            r#"{"fr":"🛠️ Déjà dit"}"#,
            MONDAY - DAY_S,
        )
        .unwrap();
        db::told_news(&server.state.db(), ana, MONDAY - DAY_S).unwrap();
        db::keep_release(
            &server.state.db(),
            "0.60.0",
            r#"{"fr":"🛠️ Nouveau"}"#,
            MONDAY + DAY_S,
        )
        .unwrap();
        assert_eq!(run(&server.state, MONDAY + WEEK_S).unwrap(), 1);
        let mails = server.new_mails();
        assert_eq!(mails.len(), 1);
        assert!(mails[0].body.contains("🛠️ Nouveau"), "{}", mails[0].body);
        assert!(!mails[0].body.contains("Déjà dit"), "{}", mails[0].body);
    }
}
