//! The whole HTTP service: API, health check, downloads and website.

use std::time::Instant;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rustine_net::api::PREFIX;

use crate::api;
use crate::directory;
use crate::extract::ClientIp;
use crate::state::AppState;
use crate::web;

/// Requests carry small JSON bodies only.
const MAX_BODY_BYTES: usize = 64 * 1024;

/// Path answering 200 when the server can serve, for load balancers and
/// `rustine-server healthcheck`.
pub const HEALTH_PATH: &str = "/healthz";

/// The website loads nothing from elsewhere and runs no inline script;
/// its own WebAssembly (`vault.wasm`) only, which no browser runs without
/// `'wasm-unsafe-eval'`, its own workers (`vault-worker.js`, and the
/// companion's, which shows what the server pushes), and its own
/// manifest (the companion's web app, `/app/`).
const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; \
     script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self'; \
     img-src 'self'; font-src 'self'; connect-src 'self'; manifest-src 'self'; base-uri 'none'; \
     frame-ancestors 'none'; form-action 'self'";

pub fn app(state: AppState) -> Router {
    let mut router = Router::new()
        .nest(PREFIX, api::router())
        .route(HEALTH_PATH, get(health));
    if let Some(dir) = &state.settings().download_dir {
        router = router.nest("/download", web::downloads(dir));
    }
    if state.settings().directory {
        router = router.nest(rustine_net::directory::PREFIX, directory::router());
    }
    router
        .fallback(web::site)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn(security_headers))
        .layer(middleware::from_fn_with_state(state.clone(), access_log))
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> Response {
    let answer = state
        .db()
        .query_row("SELECT 1", [], |row| row.get::<_, i64>(0));
    match answer {
        Ok(_) => (StatusCode::OK, "ok\n").into_response(),
        Err(e) => {
            tracing::error!("health check: the database does not answer: {e}");
            (StatusCode::SERVICE_UNAVAILABLE, "database unavailable\n").into_response()
        }
    }
}

async fn security_headers(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
    resp
}

/// How much of what a client says it is the log keeps: a game's name and
/// version, a browser's.
const AGENT_CHARS: usize = 120;

/// One line per request, without the query string: who asks (the game's
/// version, or the browser), and why it was refused, with the code the
/// client words (what tells why a player cannot sign in). Health checks
/// come every few seconds and are left out.
async fn access_log(ClientIp(ip): ClientIp, req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let agent: Option<String> = req
        .headers()
        .get(header::USER_AGENT)
        .and_then(|agent| agent.to_str().ok())
        .map(|agent| agent.chars().take(AGENT_CHARS).collect());
    let start = Instant::now();
    let resp = next.run(req).await;
    if path != HEALTH_PATH {
        let code = resp
            .extensions()
            .get::<rustine_net::api::ErrorCode>()
            .map(|code| format!("{code:?}"));
        tracing::info!(
            %ip,
            %method,
            path,
            status = resp.status().as_u16(),
            refused = code.as_deref(),
            agent = ?agent.as_deref().unwrap_or(""),
            ms = start.elapsed().as_millis() as u64,
            "request"
        );
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TestServer;

    #[tokio::test]
    async fn health_check_answers() {
        let server = TestServer::new();
        let page = server.get(HEALTH_PATH).await;
        assert_eq!(page.status, StatusCode::OK);
        assert_eq!(page.body, b"ok\n");
    }

    #[tokio::test]
    async fn every_answer_carries_the_security_headers() {
        let server = TestServer::new();
        for path in ["/", "/api/v1/server", "/no-such-page", HEALTH_PATH] {
            let page = server.get(path).await;
            assert_eq!(page.header("x-content-type-options"), "nosniff", "{path}");
            assert_eq!(page.header("x-frame-options"), "DENY", "{path}");
            assert!(
                page.header("content-security-policy")
                    .contains("script-src 'self' 'wasm-unsafe-eval';"),
                "{path}"
            );
        }
        // The vault, as a browser compiles it while it streams in.
        let vault = server.get("/vault.wasm").await;
        assert_eq!(vault.status, StatusCode::OK);
        assert_eq!(vault.header("content-type"), "application/wasm");
        assert!(vault.body.starts_with(b"\0asm"));
    }

    #[tokio::test]
    async fn large_bodies_are_refused() {
        let server = TestServer::new();
        let body = serde_json::json!({ "username": "seb", "password": "x".repeat(MAX_BODY_BYTES) });
        let (status, _) = server.call("POST", "/login", None, Some(body)).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    }
}
