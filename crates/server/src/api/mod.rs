//! HTTP API handlers (see `rustine_net::api` for the contract), mounted
//! under `rustine_net::api::PREFIX`.

mod server;
mod session;

use axum::Router;
use axum::routing::{get, post};

use crate::error::ApiError;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/server", get(server::info))
        .route("/setup", post(session::setup))
        .route("/login", post(session::login))
        .route("/me", get(session::me))
        .route("/logout", post(session::logout))
        .fallback(not_found)
}

/// An unknown API path answers in JSON, not with the website's page.
async fn not_found() -> ApiError {
    ApiError::not_found()
}
