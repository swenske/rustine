//! The website and the download area.
//!
//! Pages are built into the binary from `crates/server/web/`. A directory
//! on disk (`--web-dir`) can replace or add files: that is where an
//! instance keeps what must not be in the public repository, such as its
//! legal notice.

use std::path::Path;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderValue, Method, StatusCode, Uri, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use include_dir::{Dir, include_dir};
use tower_http::services::ServeDir;

use crate::state::AppState;

static SITE: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/web");

const NOT_FOUND_PAGE: &str = "404.html";

/// Serves the page or file a path names; the fallback of the whole service.
pub async fn site(State(state): State<AppState>, method: Method, uri: Uri) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let web_dir = state.settings().web_dir.as_deref();
    if let Some(file) = site_file(uri.path()) {
        if let Some(body) = read(web_dir, &file).await {
            return page(StatusCode::OK, &file, body);
        }
    }
    let body = read(web_dir, NOT_FOUND_PAGE).await.unwrap_or_default();
    page(StatusCode::NOT_FOUND, NOT_FOUND_PAGE, body)
}

/// The file a request path names: `/` is `index.html`, `/a/b.css` is
/// `a/b.css` and `/a/b` is `a/b.html`. Anything that is not made of plain
/// names (dot files, `..`, encoded characters) names nothing.
fn site_file(path: &str) -> Option<String> {
    let path = path.strip_prefix('/')?;
    if path.is_empty() {
        return Some("index.html".to_string());
    }
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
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

async fn read(web_dir: Option<&Path>, file: &str) -> Option<Vec<u8>> {
    if let Some(dir) = web_dir {
        if let Ok(body) = tokio::fs::read(dir.join(file)).await {
            return Some(body);
        }
    }
    SITE.get_file(file).map(|f| f.contents().to_vec())
}

fn page(status: StatusCode, file: &str, body: Vec<u8>) -> Response {
    // Pages change with each release; the rest may be kept a few minutes.
    let cache = if file.ends_with(".html") {
        "no-cache"
    } else {
        "public, max-age=300"
    };
    (
        status,
        [
            (header::CONTENT_TYPE, content_type(file)),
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
        "txt" => "text/plain; charset=utf-8",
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
        for bad in [
            "/../secret",
            "/a/../b",
            "/.env",
            "/a//b",
            "/a/",
            "/%2e%2e/x",
            "/a\\b",
            "/a b",
        ] {
            assert_eq!(site_file(bad), None, "{bad}");
        }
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
    async fn every_built_in_page_is_served_and_obeys_the_policy() {
        let server = TestServer::new();
        let mut pages = 0;
        for file in SITE.files() {
            let name = file.path().to_str().unwrap();
            let Some(page) = name.strip_suffix(".html") else {
                continue;
            };
            pages += 1;
            let html = file.contents_utf8().unwrap();
            // The content security policy allows neither inline scripts
            // nor inline styles: they would silently not apply.
            assert!(!html.contains("<script>"), "{name}: inline script");
            assert!(!html.contains("<style"), "{name}: inline style sheet");
            assert!(!html.contains("style=\""), "{name}: inline style");
            assert!(!html.contains(" onclick="), "{name}: inline handler");
            if page != "404" && page != "index" {
                let answer = server.get(&format!("/{page}")).await;
                assert_eq!(answer.status, StatusCode::OK, "{name}");
                assert_eq!(answer.body, file.contents(), "{name}");
            }
            // What a page loads from this site exists.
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
                assert_eq!(answer.status, StatusCode::OK, "{name} links to {target}");
            }
        }
        assert!(pages >= 3);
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
