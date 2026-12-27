//! The website and the download area.
//!
//! Pages are built into the binary from `crates/server/web/`. A directory
//! on disk (`--web-dir`) can replace or add files: that is where an
//! instance keeps what must not be in the public repository, such as its
//! legal notice.

use std::path::Path;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::middleware;
use axum::response::{IntoResponse, Redirect, Response};
use include_dir::{Dir, include_dir};
use tower_http::services::ServeDir;

use rustine_net::api::ServerStats;

use crate::extract::{asked_language, cookie};
use crate::i18n::{self, Lang, Page};
use crate::state::AppState;

static SITE: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/web");

const NOT_FOUND_PAGE: &str = "404.html";

/// What the home page measures all the members' rides by: the length of a
/// Tour de France and the height of Everest.
const TOUR_KM: f64 = 3_400.0;
const EVEREST_M: f64 = 8_849.0;
/// And the work they did by a butter croissant (55 g, some 420 kcal for
/// 100 g).
const CROISSANT_KCAL: f64 = 230.0;

/// Serves the page or file a path names; the fallback of the whole service.
///
/// A page comes in the reader's language: the one its address starts with
/// (`/de/telecharger`), else the one their browser prefers, else the
/// server's own.
pub async fn site(
    State(state): State<AppState>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let (named, path) = split_language(uri.path());
    // A language asked for in passing (`?lang=de`, as the game does: a
    // server from before the languages ignores it) has its own address.
    if let Some(lang) = uri.query().and_then(asked_in_query) {
        return Redirect::to(&format!("/{}{path}", lang.code())).into_response();
    }
    let lang = named
        .or_else(|| asked_language(&headers))
        .unwrap_or_else(i18n::fallback);
    // What search engines may list, for a site that knows its address.
    if named.is_none()
        && path == SITEMAP_PATH
        && let Some(site) = state.settings().public_url.as_deref()
    {
        let pages = public_pages(&state).await;
        return file(
            StatusCode::OK,
            "sitemap.xml",
            sitemap(site, &pages).into_bytes(),
        );
    }
    // A picture an administrator gave the home page.
    if named.is_none()
        && let Some(name) = path.strip_prefix(crate::home::PATH)
    {
        return crate::home::picture(&state, name).await;
    }
    // The companion's web app is for a phone: its address, for one to
    // scan from a computer. This server's own, never what was asked for.
    if path == APP_QR_PATH
        && let Some(site) = state.settings().public_url.as_deref()
        && let Ok(code) = crate::mfa::qr_svg(&format!("{}/app/", site.trim_end_matches('/')))
    {
        return file(StatusCode::OK, "qr.svg", code.into_bytes());
    }
    if let Some(lang) = texts_file(path) {
        return file(
            StatusCode::OK,
            "texts.js",
            i18n::texts_script(lang).into_bytes(),
        );
    }
    // Who reads it, when they are logged in on this site: a member finds
    // their profile in the way around it, an administrator their page.
    let session = cookie(&headers, state.session_cookie());
    let reader = session.and_then(|token| {
        crate::db::session_user(&state.db(), &crate::auth::token_hash(token))
            .ok()
            .flatten()
    });
    let member = reader.is_some();
    let admin = reader.is_some_and(|user| user.is_admin);
    let name = site_file(path);
    // The home page says what all the members rode.
    let home = name.as_deref() == Some("index.html");
    let together = if home {
        crate::db::stats(&state.db())
            .map(|stats| together(lang, &stats))
            .unwrap_or_default()
    } else {
        String::new()
    };
    // And shows its pictures: the game's own, or an administrator's.
    let shots = if home {
        crate::home::pictures(&state, lang)
    } else {
        Default::default()
    };
    let view = View {
        lang,
        named,
        site: state.settings().public_url.clone(),
        web_dir: state.settings().web_dir.clone(),
        member,
        admin,
        personal: session.is_some(),
        together,
        shots,
    };
    if let Some(name) = name
        && let Some(body) = read(view.web_dir.as_deref(), &name, lang).await
    {
        let body = if name == "robots.txt" {
            robots(body, view.site.as_deref())
        } else {
            body
        };
        return view.answer(StatusCode::OK, &name, body).await;
    }
    let body = read(view.web_dir.as_deref(), NOT_FOUND_PAGE, lang)
        .await
        .unwrap_or_default();
    view.answer(StatusCode::NOT_FOUND, NOT_FOUND_PAGE, body)
        .await
}

/// The language a path starts with, and the rest of it: `/de/compte` is
/// German and `/compte`, `/de` is German and `/`.
fn split_language(path: &str) -> (Option<Lang>, &str) {
    let Some(rest) = path.strip_prefix('/') else {
        return (None, path);
    };
    let (first, after) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    match Lang::ALL.into_iter().find(|lang| lang.code() == first) {
        Some(lang) => (Some(lang), after),
        None => (None, path),
    }
}

/// The language a query names with `lang=`, among ours.
fn asked_in_query(query: &str) -> Option<Lang> {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("lang="))
        .and_then(|code| Lang::ALL.into_iter().find(|lang| lang.code() == code))
}

/// The language of a `/texts-<lang>.js` path.
fn texts_file(path: &str) -> Option<Lang> {
    let code = path.strip_prefix("/texts-")?.strip_suffix(".js")?;
    Lang::ALL.into_iter().find(|lang| lang.code() == code)
}

/// The file a request path names: `/` is `index.html`, `/a/b.css` is
/// `a/b.css`, `/a/b` is `a/b.html` and `/a/` is `a/index.html` (the
/// companion's web app, `/app/`, whose address is where it is confined
/// to). Anything that is not made of plain names (dot files, `..`,
/// encoded characters) names nothing, nor do the parts of pages
/// (`_nav.html`).
fn site_file(path: &str) -> Option<String> {
    let path = path.strip_prefix('/')?;
    if path.is_empty() {
        return Some("index.html".to_string());
    }
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with(['.', '_'])
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    // A folder's own page.
    if let Some(folder) = path.strip_suffix('/') {
        return (folder.split('/').all(plain) && !folder.contains('.'))
            .then(|| format!("{folder}/index.html"));
    }
    if !path.split('/').all(plain) {
        return None;
    }
    let has_extension = path.rsplit('/').next().is_some_and(|n| n.contains('.'));
    Some(if has_extension {
        path.to_string()
    } else {
        format!("{path}.html")
    })
}

/// A file of the site. The web directory comes first, and for a page its
/// version in the reader's language (`mentions-legales.de.html`) before
/// the one for everybody.
async fn read(web_dir: Option<&Path>, name: &str, lang: Lang) -> Option<Vec<u8>> {
    if let Some(dir) = web_dir {
        if let Some(stem) = name.strip_suffix(".html") {
            let own = dir.join(format!("{stem}.{}.html", lang.code()));
            if let Ok(body) = tokio::fs::read(own).await {
                return Some(body);
            }
        }
        if let Ok(body) = tokio::fs::read(dir.join(name)).await {
            return Some(body);
        }
    }
    SITE.get_file(name).map(|f| f.contents().to_vec())
}

/// Who a page is rendered for.
struct View {
    lang: Lang,
    /// The language the address named, if it did.
    named: Option<Lang>,
    site: Option<String>,
    web_dir: Option<std::path::PathBuf>,
    /// Its reader is a member, logged in.
    member: bool,
    /// Its reader is an administrator.
    admin: bool,
    /// The page is rendered for whoever holds a session: no cache shares it.
    personal: bool,
    /// What all the members rode, on the home page (`together`).
    together: String,
    /// The home page's pictures, at its opening and at its close
    /// (`crate::home::pictures`).
    shots: [String; 2],
}

impl View {
    /// A file as it is, a page rendered from its template.
    async fn answer(&self, status: StatusCode, name: &str, body: Vec<u8>) -> Response {
        let Some(stem) = name.strip_suffix(".html") else {
            return file(status, name, body);
        };
        let part = |name: &'static str| async move {
            let bytes = read(self.web_dir.as_deref(), name, self.lang).await;
            String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned()
        };
        let (nav, footer) = (part("_nav.html").await, part("_footer.html").await);
        let base = self
            .named
            .map(|lang| format!("/{}", lang.code()))
            .unwrap_or_default();
        // The page's own address, from its file: what the request said
        // never goes into a link. A missing page offers the home page.
        let path = match stem {
            _ if status != StatusCode::OK => "/".to_string(),
            "index" => "/".to_string(),
            stem => format!("/{stem}"),
        };
        let html = i18n::render(
            &String::from_utf8_lossy(&body),
            &Page {
                lang: self.lang,
                base: &base,
                path: &path,
                site: self.site.as_deref(),
                nav: &nav,
                footer: &footer,
                member: self.member,
                admin: self.admin,
                together: if status == StatusCode::OK {
                    &self.together
                } else {
                    ""
                },
                shots: [&self.shots[0], &self.shots[1]],
            },
        );
        let mut response = file(status, name, html.into_bytes());
        let headers = response.headers_mut();
        if self.personal {
            headers.insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, no-cache"),
            );
        }
        headers.insert(
            header::CONTENT_LANGUAGE,
            HeaderValue::from_static(self.lang.code()),
        );
        if self.named.is_none() {
            // The same address, another page for another reader.
            headers.insert(header::VARY, HeaderValue::from_static("Accept-Language"));
        }
        response
    }
}

/// What all the members rode, added up, for everyone (`{{together}}`):
/// the kilometres, the metres climbed and the hours in the saddle in a
/// row of three, then, in a row of two, the kilocalories burned (as many
/// as the kilojoules of work at the pedals, as cyclists reckon: a quarter
/// of what a body burns reaches them) and the turns of the pedals, both
/// on a trainer only; each with what it amounts to. A figure still at
/// nothing is left out, and so is everything before a first ride. How
/// many members they are waits until they are more.
fn together(lang: Lang, stats: &ServerStats) -> String {
    if stats.rides == 0 {
        return String::new();
    }
    let hours = stats.moving_s as f64 / 3600.0;
    let days = stats.moving_s / 86_400;
    let kcal = stats.energy_kj as f64;
    let croissants = (kcal / CROISSANT_KCAL).round() as u64;
    let figure = |(value, label, like): (f64, &str, String)| {
        let n = value.round().max(0.0) as u64;
        if n == 0 {
            // Flat rides only: no "0 metres of climbing".
            return String::new();
        }
        let like = if like.is_empty() {
            like
        } else {
            format!(" <em>{like}</em>")
        };
        format!(
            "<li><strong>{}</strong> <span>{}</span>{like}</li>",
            lang.whole(value.max(0.0)),
            i18n::count(lang, label, n, &[])
        )
    };
    let row = |figures: String| {
        if figures.is_empty() {
            figures
        } else {
            format!("<ul class=\"figures\">{figures}</ul>")
        }
    };
    let road = [
        (
            stats.distance_m / 1000.0,
            "together.km",
            measured(lang, stats.distance_m / 1000.0, TOUR_KM, "tour"),
        ),
        (
            stats.climb_m,
            "together.climb",
            measured(lang, stats.climb_m, EVEREST_M, "everest"),
        ),
        (
            hours,
            "together.hours",
            if days > 0 {
                i18n::count(lang, "together.days", days, &[])
            } else {
                String::new()
            },
        ),
    ]
    .map(figure);
    let legs = [
        (
            kcal,
            "together.kcal",
            if croissants > 0 {
                let n = lang.whole(croissants as f64);
                i18n::count(lang, "together.croissants", croissants, &[("count", &n)])
            } else {
                String::new()
            },
        ),
        (stats.pedal_turns as f64, "together.turns", String::new()),
    ]
    .map(figure);
    format!(
        "<section class=\"together\" aria-labelledby=\"together\">\
         <h2 id=\"together\">{}</h2><p>{}</p>{}{}</section>",
        i18n::format(lang, "together.heading", &[]),
        i18n::format(lang, "together.text", &[]),
        row(road.concat()),
        row(legs.concat()),
    )
}

/// How many times `value` makes `unit`, in words (`together.<what>`, its
/// `_share` below once): nothing under a hundredth of it.
fn measured(lang: Lang, value: f64, unit: f64, what: &str) -> String {
    let times = value / unit;
    if times >= 1.0 {
        let n = if times >= 10.0 {
            lang.whole(times)
        } else {
            lang.number(times, 1)
        };
        i18n::format(lang, &format!("together.{what}"), &[("n", &n)])
    } else if times >= 0.01 {
        let n = lang.whole(times * 100.0);
        i18n::format(lang, &format!("together.{what}_share"), &[("n", &n)])
    } else {
        String::new()
    }
}

/// Where the companion's web app says its own address, as a QR code.
const APP_QR_PATH: &str = "/app/qr.svg";

/// Where the sitemap is served.
const SITEMAP_PATH: &str = "/sitemap.xml";

/// The pages search engines may list, as this server serves them: every
/// built-in page but those that say `noindex` (the account's, the
/// administrators', those a mail's link opens), the missing page's, and
/// the directory's where this server keeps none. The home page first.
async fn public_pages(state: &AppState) -> Vec<String> {
    let settings = state.settings();
    let mut pages = Vec::new();
    for file in SITE.files() {
        let Some(name) = file.path().to_str() else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".html") else {
            continue;
        };
        if stem.starts_with('_')
            || name == NOT_FOUND_PAGE
            || (stem == "annuaire" && !settings.directory)
        {
            continue;
        }
        let body = read(settings.web_dir.as_deref(), name, i18n::fallback()).await;
        let listed = body.is_some_and(|body| {
            let page = String::from_utf8_lossy(&body);
            !(page.contains("name=\"robots\"") && page.contains("noindex"))
        });
        if listed {
            pages.push(if stem == "index" {
                "/".to_string()
            } else {
                format!("/{stem}")
            });
        }
    }
    pages.sort();
    pages
}

/// The sitemap of a site at `site`: each page at its address for
/// everybody and in each language, every one of them with all the others
/// as its alternates, as each page says them itself (`{{alternates}}`).
fn sitemap(site: &str, pages: &[String]) -> String {
    let site = site
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" \
         xmlns:xhtml=\"http://www.w3.org/1999/xhtml\">\n",
    );
    for page in pages {
        let addresses: Vec<(&str, String)> =
            std::iter::once(("x-default", format!("{site}{page}")))
                .chain(
                    Lang::ALL
                        .iter()
                        .map(|lang| (lang.code(), format!("{site}/{}{page}", lang.code()))),
                )
                .collect();
        for (_, address) in &addresses {
            xml.push_str(&format!("  <url>\n    <loc>{address}</loc>\n"));
            for (lang, other) in &addresses {
                xml.push_str(&format!(
                    "    <xhtml:link rel=\"alternate\" hreflang=\"{lang}\" href=\"{other}\"/>\n"
                ));
            }
            xml.push_str("  </url>\n");
        }
    }
    xml.push_str("</urlset>\n");
    xml
}

/// `robots.txt` with where the sitemap is, for a site that knows its
/// address (and whose own file does not say already).
fn robots(body: Vec<u8>, site: Option<&str>) -> Vec<u8> {
    let Some(site) = site else {
        return body;
    };
    let mut text = String::from_utf8_lossy(&body).into_owned();
    if text.to_ascii_lowercase().contains("sitemap:") {
        return body;
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("\nSitemap: {site}{SITEMAP_PATH}\n"));
    text.into_bytes()
}

fn file(status: StatusCode, name: &str, body: Vec<u8>) -> Response {
    // Pages change with each release; the rest may be kept a few minutes.
    let cache = if name.ends_with(".html") {
        "no-cache"
    } else {
        "public, max-age=300"
    };
    (
        status,
        [
            (header::CONTENT_TYPE, content_type(name)),
            (header::CACHE_CONTROL, cache),
        ],
        body,
    )
        .into_response()
}

fn content_type(file: &str) -> &'static str {
    match file.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        // Compiled as it streams in only when said so.
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "webmanifest" => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

/// The download area: the files of `dir`, as attachments.
pub fn downloads(dir: &Path) -> Router<AppState> {
    let files = ServeDir::new(dir).append_index_html_on_directories(false);
    Router::new()
        .fallback_service(files)
        .layer(middleware::map_response(as_attachment))
}

/// Downloads are saved, never shown: a browser must not render a file from
/// here as a page of this site.
async fn as_attachment(mut resp: Response) -> Response {
    if resp.status().is_success() {
        resp.headers_mut().insert(
            header::CONTENT_DISPOSITION,
            HeaderValue::from_static("attachment"),
        );
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Settings;
    use crate::testutil::{TestServer, temp_dir};

    #[test]
    fn paths_to_files() {
        assert_eq!(site_file("/").as_deref(), Some("index.html"));
        assert_eq!(site_file("/theme.css").as_deref(), Some("theme.css"));
        assert_eq!(
            site_file("/telecharger").as_deref(),
            Some("telecharger.html")
        );
        assert_eq!(
            site_file("/img/shot-1.png").as_deref(),
            Some("img/shot-1.png")
        );
        // A folder's own page: the companion's web app.
        assert_eq!(site_file("/app/").as_deref(), Some("app/index.html"));
        assert_eq!(site_file("/app/app.js").as_deref(), Some("app/app.js"));
        for bad in [
            "/../secret",
            "/a/../b",
            "/.env",
            "/a//b",
            "/a//",
            "/a.css/",
            "/_parts/",
            "/%2e%2e/x",
            "/a\\b",
            "/a b",
        ] {
            assert_eq!(site_file(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_all_the_members_rode() {
        let none = ServerStats {
            members: 2,
            ..ServerStats::default()
        };
        assert_eq!(together(Lang::Fr, &none), "", "nothing before a ride");
        let some = ServerStats {
            members: 3,
            rides: 41,
            distance_m: 12_480_000.0,
            climb_m: 98_300.0,
            moving_s: 412 * 3600 + 600,
            energy_kj: 296_700,
            pedal_turns: 2_104_380,
        };
        let french = together(Lang::Fr, &some);
        for said in [
            "Ensemble, sur Rustine",
            "<strong>12\u{a0}480</strong> <span>kilomètres</span>",
            "3,7 fois la longueur du Tour de France",
            "<strong>98\u{a0}300</strong> <span>mètres de dénivelé</span>",
            "11 fois la hauteur de l'Everest",
            "<strong>412</strong> <span>heures en selle</span>",
            "plus de 17 jours entiers",
            // As many kilocalories as kilojoules at the pedals.
            "<strong>296\u{a0}700</strong> <span>kilocalories brûlées</span>",
            "de quoi s'offrir 1\u{a0}290 croissants",
            "<strong>2\u{a0}104\u{a0}380</strong> <span>coups de pédale</span></li>",
        ] {
            assert!(french.contains(said), "{said} in {french}");
        }
        // Two rows: three figures of the road, then two of the legs.
        let rows: Vec<&str> = french.split("<ul class=\"figures\">").collect();
        assert_eq!(rows.len(), 3, "{french}");
        assert_eq!(rows[1].matches("<li>").count(), 3, "{french}");
        assert_eq!(rows[2].matches("<li>").count(), 2, "{french}");
        assert!(rows[2].contains("kilocalories") && rows[2].contains("pédale"));
        // How many members they are is not said yet.
        assert!(!french.contains(">3<"), "{french}");
        let english = together(Lang::En, &some);
        assert!(english.contains("<strong>12,480</strong>"), "{english}");
        assert!(english.contains("3.7 times the length"), "{english}");
        assert!(
            english.contains("enough to earn 1,290 croissants")
                && english.contains("<span>pedal strokes</span>"),
            "{english}"
        );
        let german = together(Lang::De, &some);
        assert!(german.contains("<strong>12.480</strong>"), "{german}");
        assert!(german.contains("3,7-mal die Länge"), "{german}");
        assert!(
            german.contains("<span>verbrannte Kilokalorien</span>")
                && german.contains("<strong>2.104.380</strong> <span>Pedalumdrehungen</span>"),
            "{german}"
        );

        // A first short ride: a share of the Tour, no day yet.
        let first = ServerStats {
            members: 1,
            rides: 1,
            distance_m: 43_800.0,
            climb_m: 316.0,
            moving_s: 3_900,
            energy_kj: 0,
            pedal_turns: 0,
        };
        let french = together(Lang::Fr, &first);
        assert!(french.contains("<strong>44</strong>"), "{french}");
        assert!(
            french.contains("1 % de la longueur du Tour de France"),
            "{french}"
        );
        assert!(
            french.contains("4 % de la hauteur de l'Everest"),
            "{french}"
        );
        assert!(
            french.contains("<strong>1</strong> <span>heure en selle</span></li>"),
            "{french}"
        );
        assert!(!french.contains("jour"), "{french}");
        // Ridden with the keys: no work, no turn of the pedals, no row.
        assert_eq!(french.matches("<ul").count(), 1, "{french}");
        assert!(!french.contains("calorie") && !french.contains("pédale"));
        let flat = ServerStats {
            climb_m: 0.2,
            ..first
        };
        assert!(!together(Lang::Fr, &flat).contains("dénivelé"));
    }

    #[tokio::test]
    async fn home_page_and_its_style() {
        let server = TestServer::new();
        let home = server.get("/").await;
        assert_eq!(home.status, StatusCode::OK);
        assert_eq!(home.header("content-type"), "text/html; charset=utf-8");
        assert_eq!(home.header("cache-control"), "no-cache");
        let html = String::from_utf8(home.body).unwrap();
        assert!(html.contains("Rustine"));
        // The content security policy forbids both.
        assert!(!html.contains("<script>") && !html.contains("style=\""));

        let css = server.get("/theme.css").await;
        assert_eq!(css.status, StatusCode::OK);
        assert_eq!(css.header("content-type"), "text/css; charset=utf-8");
    }

    #[tokio::test]
    async fn every_built_in_page_is_served_in_every_language_and_obeys_the_policy() {
        let server = TestServer::new();
        let mut pages = 0;
        for file in SITE.files() {
            let name = file.path().to_str().unwrap();
            let Some(page) = name.strip_suffix(".html") else {
                continue;
            };
            // The parts every page shares are not pages.
            if page.starts_with('_') {
                let answer = server.get(&format!("/{name}")).await;
                assert_eq!(answer.status, StatusCode::NOT_FOUND, "{name}");
                continue;
            }
            pages += 1;
            for lang in Lang::ALL {
                let code = lang.code();
                let (path, expected) = match page {
                    "index" => (format!("/{code}/"), StatusCode::OK),
                    "404" => (format!("/{code}/no-such-page"), StatusCode::NOT_FOUND),
                    page => (format!("/{code}/{page}"), StatusCode::OK),
                };
                let answer = server.get(&path).await;
                assert_eq!(answer.status, expected, "{path}");
                assert_eq!(answer.header("content-language"), code, "{path}");
                let html = String::from_utf8(answer.body.clone()).unwrap();
                // Nothing of the template is left, and the page says its
                // language and where its addresses start.
                assert!(!html.contains("{{") && !html.contains('⟦'), "{path}");
                let opening = format!("<html lang=\"{code}\" data-base=\"/{code}\">");
                assert!(html.contains(&opening), "{path}");
                // The content security policy allows neither inline
                // scripts nor inline styles: they would silently not apply.
                assert!(!html.contains("<script>"), "{path}: inline script");
                assert!(!html.contains("<style"), "{path}: inline style sheet");
                assert!(!html.contains("style=\""), "{path}: inline style");
                assert!(!html.contains(" onclick="), "{path}: inline handler");
                // What a page loads from this site, or leads to, exists.
                for (attribute, _) in html
                    .match_indices("src=\"/")
                    .chain(html.match_indices("href=\"/"))
                {
                    let rest = &html[attribute..];
                    let start = rest.find('"').unwrap() + 1;
                    let end = start + rest[start..].find('"').unwrap();
                    let target = &rest[start..end];
                    if target.starts_with("/download/") {
                        continue;
                    }
                    let answer = server.get(target).await;
                    assert_eq!(answer.status, StatusCode::OK, "{path} links to {target}");
                }
            }
        }
        assert!(pages >= 10);
    }

    /// The companion's web app, which a phone installs on its home
    /// screen: a page of its own in its folder, with a manifest that
    /// confines the app to it, and nothing of the way around the site.
    #[tokio::test]
    async fn the_companions_web_app_is_confined_to_its_folder() {
        let server = TestServer::new();
        let french = [("accept-language", "fr")];
        let page = server.request("GET", "/app/", &french, None).await;
        assert_eq!(page.status, StatusCode::OK);
        assert_eq!(page.header("content-language"), "fr");
        assert!(
            page.header("content-security-policy")
                .contains("manifest-src 'self'")
        );
        let html = String::from_utf8(page.body.clone()).unwrap();
        assert!(html.contains("<title>Rustine Compagnon</title>"), "{html}");
        assert!(
            html.contains("href=\"/app/manifest-fr.webmanifest\""),
            "{html}"
        );
        assert!(!html.contains("<nav class=\"top\""), "{html}");
        assert!(!html.contains("{{"), "something left unrendered: {html}");
        // In German where the address says so.
        let page = server.request("GET", "/de/app/", &french, None).await;
        let html = String::from_utf8(page.body.clone()).unwrap();
        assert!(
            html.contains("href=\"/app/manifest-de.webmanifest\""),
            "{html}"
        );
        // From a computer, its address to scan: this server's own, and
        // none from one that was not told it.
        let none = server.request("GET", "/app/qr.svg", &[], None).await;
        assert_eq!(none.status, StatusCode::NOT_FOUND);
        let known = TestServer::with(Settings {
            public_url: Some("https://rustine.example.org".into()),
            ..Settings::default()
        });
        let code = known.request("GET", "/app/qr.svg", &[], None).await;
        assert_eq!(code.status, StatusCode::OK);
        assert_eq!(code.header("content-type"), "image/svg+xml");
        assert_eq!(
            String::from_utf8(code.body.clone()).unwrap(),
            crate::mfa::qr_svg("https://rustine.example.org/app/").unwrap()
        );
        // Without its last stroke it is no page: an app's address is its
        // folder's, which its manifest names.
        let page = server.request("GET", "/app", &french, None).await;
        assert_eq!(page.status, StatusCode::NOT_FOUND);
        for lang in ["fr", "en", "de"] {
            let manifest = server
                .request(
                    "GET",
                    &format!("/app/manifest-{lang}.webmanifest"),
                    &[],
                    None,
                )
                .await;
            assert_eq!(manifest.status, StatusCode::OK);
            assert_eq!(manifest.header("content-type"), "application/manifest+json");
            let said: serde_json::Value = serde_json::from_slice(&manifest.body).unwrap();
            assert_eq!(said["id"], "/app/");
            assert_eq!(said["scope"], "/app/");
            assert_eq!(said["start_url"], "/app/");
            assert_eq!(said["display"], "standalone");
            assert_eq!(said["lang"], lang);
            for icon in said["icons"].as_array().unwrap() {
                let picture = server
                    .request("GET", icon["src"].as_str().unwrap(), &[], None)
                    .await;
                assert_eq!(picture.status, StatusCode::OK, "{icon}");
                assert_eq!(picture.header("content-type"), "image/png");
            }
        }
        // What the page loads is there.
        for file in [
            "/app/app.js",
            "/app/app.css",
            "/app/sw.js",
            "/app/icon-180.png",
        ] {
            let got = server.request("GET", file, &[], None).await;
            assert_eq!(got.status, StatusCode::OK, "{file}");
        }
    }

    #[tokio::test]
    async fn pages_come_in_the_readers_language() {
        let server = TestServer::new();
        let text =
            |answer: &crate::testutil::Answer| String::from_utf8(answer.body.clone()).unwrap();
        // The browser's language, at the usual address: links stay there,
        // and a cache is told the page depends on who asks.
        let german = [("accept-language", "de-DE,de;q=0.9,en;q=0.8")];
        let page = server.request("GET", "/telecharger", &german, None).await;
        assert_eq!(page.status, StatusCode::OK);
        assert_eq!(page.header("content-language"), "de");
        assert_eq!(page.header("vary"), "Accept-Language");
        let html = text(&page);
        assert!(html.contains("<h1>Spiel herunterladen</h1>"), "{html}");
        assert!(html.contains("<html lang=\"de\" data-base=\"\">"), "{html}");
        assert!(
            html.contains("<a href=\"/compte\">Mein Konto</a>"),
            "{html}"
        );
        assert!(
            html.contains("<script src=\"/texts-de.js\" defer></script>"),
            "{html}"
        );
        // Nobody's language of ours: the server's own.
        let page = server
            .request("GET", "/telecharger", &[("accept-language", "es")], None)
            .await;
        assert_eq!(page.header("content-language"), i18n::fallback().code());

        // A language in the address wins, and links keep it.
        let page = server
            .request("GET", "/en/telecharger", &german, None)
            .await;
        assert_eq!(page.header("content-language"), "en");
        assert_eq!(page.header("vary"), "");
        let html = text(&page);
        assert!(html.contains("<h1>Download the game</h1>"), "{html}");
        assert!(
            html.contains("<a href=\"/en/compte\">My account</a>"),
            "{html}"
        );
        assert!(html.contains("<strong>EN</strong>"), "{html}");
        assert!(
            html.contains("<a href=\"/de/telecharger\" hreflang=\"de\""),
            "{html}"
        );
        for home in ["/de", "/de/"] {
            let page = server.get(home).await;
            assert_eq!(page.status, StatusCode::OK, "{home}");
            assert!(
                text(&page).contains("Rollentraining, nur schöner."),
                "{home}"
            );
        }

        // A language asked for in passing leads to its address.
        for (asked, leads_to) in [
            ("/admin?lang=de", "/de/admin"),
            ("/?lang=en", "/en/"),
            ("/fr/reset?lang=de", "/de/reset"),
            ("/verify?x=1&lang=fr", "/fr/verify"),
        ] {
            let answer = server.get(asked).await;
            assert_eq!(answer.status, StatusCode::SEE_OTHER, "{asked}");
            assert_eq!(answer.header("location"), leads_to, "{asked}");
        }
        // One of ours only: anything else is not a language.
        assert_eq!(server.get("/admin?lang=xx").await.status, StatusCode::OK);
        assert_eq!(server.get("/xx/admin").await.status, StatusCode::NOT_FOUND);

        // The words of the scripts.
        let script = server.get("/texts-de.js").await;
        assert_eq!(script.status, StatusCode::OK);
        assert_eq!(
            script.header("content-type"),
            "text/javascript; charset=utf-8"
        );
        assert!(text(&script).starts_with("window.RUSTINE_TEXTS = {"));
        assert!(text(&script).contains("Benutzername oder Passwort falsch."));
        assert_eq!(
            server.get("/texts-xx.js").await.status,
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn the_web_directory_may_hold_a_page_per_language() {
        let dir = temp_dir("web-languages");
        std::fs::write(
            dir.join("mentions-legales.html"),
            "<p>Mentions</p>{{>footer}}",
        )
        .unwrap();
        std::fs::write(dir.join("mentions-legales.de.html"), "<p>Impressum</p>").unwrap();
        let server = TestServer::with(Settings {
            web_dir: Some(dir.clone()),
            ..Settings::default()
        });
        let text = |answer: crate::testutil::Answer| String::from_utf8(answer.body).unwrap();
        assert_eq!(
            text(server.get("/de/mentions-legales").await),
            "<p>Impressum</p>"
        );
        // The others get the one for everybody, with this site's words in
        // their language.
        let english = text(server.get("/en/mentions-legales").await);
        assert!(english.starts_with("<p>Mentions</p>"), "{english}");
        assert!(
            english.contains("<a href=\"/en/confidentialite\">Privacy</a>"),
            "{english}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn unknown_pages_get_the_not_found_page() {
        let server = TestServer::new();
        for path in ["/no-such-page", "/../Cargo.toml", "/.git/config"] {
            let page = server.get(path).await;
            assert_eq!(page.status, StatusCode::NOT_FOUND, "{path}");
            assert_eq!(page.header("content-type"), "text/html; charset=utf-8");
        }
        let (status, _) = server.request("POST", "/", &[], None).await.into_parts();
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    }

    #[tokio::test]
    async fn the_web_directory_overrides_and_adds_pages() {
        let dir = temp_dir("web");
        std::fs::write(dir.join("mentions-legales.html"), "<p>Legal</p>").unwrap();
        std::fs::write(dir.join("index.html"), "<p>Ours</p>").unwrap();
        let server = TestServer::with(Settings {
            web_dir: Some(dir.clone()),
            ..Settings::default()
        });
        assert_eq!(server.get("/mentions-legales").await.body, b"<p>Legal</p>");
        assert_eq!(server.get("/").await.body, b"<p>Ours</p>");
        assert_eq!(server.get("/theme.css").await.status, StatusCode::OK);
        std::fs::remove_dir_all(dir).unwrap();
    }

    const ADDRESS: &str = "https://rustine.example.org";

    fn text(answer: crate::testutil::Answer) -> String {
        String::from_utf8(answer.body).unwrap()
    }

    #[tokio::test]
    async fn search_engines_are_told_of_the_public_pages_only() {
        let server = TestServer::with(Settings {
            public_url: Some(ADDRESS.into()),
            ..Settings::default()
        });
        let map = server.get("/sitemap.xml").await;
        assert_eq!(map.status, StatusCode::OK);
        assert_eq!(map.header("content-type"), "application/xml; charset=utf-8");
        let map = text(map);
        assert!(map.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset "));
        // Each public page, for everybody and in each language, with all of
        // them as its alternates.
        let addresses: Vec<&str> = map
            .split("<loc>")
            .skip(1)
            .filter_map(|rest| rest.split("</loc>").next())
            .collect();
        for page in [
            "/",
            "/telecharger",
            "/guide",
            "/inscription",
            "/confidentialite",
        ] {
            for start in ["", "/fr", "/en", "/de"] {
                let address = format!("{ADDRESS}{start}{page}");
                assert!(addresses.contains(&address.as_str()), "{address}");
            }
        }
        assert_eq!(addresses.len(), 5 * 4, "{addresses:?}");
        assert_eq!(
            map.matches(&format!(
                "<xhtml:link rel=\"alternate\" hreflang=\"de\" href=\"{ADDRESS}/de/telecharger\"/>"
            ))
            .count(),
            4
        );
        assert_eq!(
            map.matches(&format!(
                "<xhtml:link rel=\"alternate\" hreflang=\"x-default\" href=\"{ADDRESS}/\"/>"
            ))
            .count(),
            4
        );
        // Every address of it is a page that answers and may be listed; the
        // account's, the administrators' and the pages a mail opens are not
        // in it, nor the API.
        for address in &addresses {
            let page = server.get(address.strip_prefix(ADDRESS).unwrap()).await;
            assert_eq!(page.status, StatusCode::OK, "{address}");
            assert!(!text(page).contains("noindex"), "{address}");
        }
        for private in [
            "compte", "admin", "reset", "verify", "valider", "securite", "strava", "404", "api",
            "annuaire", "mentions", "_nav", "sitemap", "profil",
        ] {
            assert!(
                !addresses.iter().any(|address| address.contains(private)),
                "{private}"
            );
        }
        // Only at its one address.
        assert_eq!(
            server.get("/de/sitemap.xml").await.status,
            StatusCode::NOT_FOUND
        );

        // `robots.txt` says where it is.
        let robots = server.get("/robots.txt").await;
        assert_eq!(robots.header("content-type"), "text/plain; charset=utf-8");
        let robots = text(robots);
        assert!(robots.starts_with("User-agent: *\nDisallow: /api/\n"));
        assert!(robots.ends_with(&format!("\nSitemap: {ADDRESS}/sitemap.xml\n")));

        // A server that keeps a directory lists its page too.
        let listing = TestServer::with(Settings {
            public_url: Some(ADDRESS.into()),
            directory: true,
            ..Settings::default()
        });
        let map = text(listing.get("/sitemap.xml").await);
        assert!(map.contains(&format!("<loc>{ADDRESS}/en/annuaire</loc>")));

        // One that does not know its own address has no sitemap to give.
        let nowhere = TestServer::new();
        assert_eq!(
            nowhere.get("/sitemap.xml").await.status,
            StatusCode::NOT_FOUND
        );
        let robots = text(nowhere.get("/robots.txt").await);
        assert_eq!(robots, "User-agent: *\nDisallow: /api/\n");
    }

    #[tokio::test]
    async fn a_site_s_own_robots_file_keeps_what_it_says() {
        let dir = temp_dir("robots");
        std::fs::write(
            dir.join("robots.txt"),
            "User-agent: *\nDisallow: /\nSitemap: https://elsewhere.example.net/map.xml\n",
        )
        .unwrap();
        let server = TestServer::with(Settings {
            public_url: Some(ADDRESS.into()),
            web_dir: Some(dir.clone()),
            ..Settings::default()
        });
        let robots = text(server.get("/robots.txt").await);
        assert!(robots.ends_with("Sitemap: https://elsewhere.example.net/map.xml\n"));
        assert_eq!(robots.matches("Sitemap:").count(), 1);
        // A page the site made its own and hid from search engines is left
        // out of the sitemap.
        std::fs::write(
            dir.join("telecharger.html"),
            "<meta name=\"robots\" content=\"noindex\"><p>Plus tard.</p>",
        )
        .unwrap();
        let map = text(server.get("/sitemap.xml").await);
        assert!(!map.contains("telecharger") && map.contains("/inscription</loc>"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn downloads_are_attachments_and_stay_in_their_directory() {
        let dir = temp_dir("download");
        std::fs::create_dir_all(dir.join("files/windows")).unwrap();
        std::fs::write(dir.join("files/windows/setup.exe"), b"MZ").unwrap();
        std::fs::write(dir.join("secret.txt"), b"no").unwrap();
        let server = TestServer::with(Settings {
            download_dir: Some(dir.join("files")),
            ..Settings::default()
        });
        let file = server.get("/download/windows/setup.exe").await;
        assert_eq!(file.status, StatusCode::OK);
        assert_eq!(file.body, b"MZ");
        assert_eq!(file.header("content-disposition"), "attachment");
        assert_eq!(file.header("x-content-type-options"), "nosniff");
        for path in [
            "/download/../secret.txt",
            "/download/%2e%2e/secret.txt",
            "/download/windows/",
            "/download/missing.exe",
        ] {
            let page = server.get(path).await;
            assert_eq!(page.status, StatusCode::NOT_FOUND, "{path}");
            assert_eq!(page.header("content-disposition"), "", "{path}");
        }
        std::fs::remove_dir_all(dir).unwrap();

        // Without a download directory there is no download area.
        let server = TestServer::new();
        let page = server.get("/download/windows/setup.exe").await;
        assert_eq!(page.status, StatusCode::NOT_FOUND);
    }
}
