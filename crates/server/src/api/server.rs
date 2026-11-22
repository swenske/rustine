//! What the server says about itself.

use axum::Json;
use axum::extract::State;
use rustine_net::api::{ServerInfo, ServerStats};

use crate::db;
use crate::error::ApiResult;
use crate::extract::Auth;
use crate::state::AppState;

/// What all the members rode, added up, for a member.
pub async fn stats(State(state): State<AppState>, _auth: Auth) -> ApiResult<Json<ServerStats>> {
    Ok(Json(db::stats(&state.db())?))
}

pub async fn info(State(state): State<AppState>) -> ApiResult<Json<ServerInfo>> {
    let initialized = db::has_admin(&state.db())?;
    let settings = state.settings();
    Ok(Json(ServerInfo {
        name: settings.name.clone(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        initialized,
        min_client: settings.min_client.map(|v| v.to_string()),
        registration: settings.registration,
        handle: settings.handle.clone(),
        directory: settings.directory,
        activities: true,
        strava: settings.strava.is_some(),
        routes: settings.routes_dir.is_some(),
        social: true,
        riding_routes: true,
        feedback: true,
        boards: true,
        proposals: settings.routes_dir.is_some(),
        telemetry: true,
        stats: true,
        profiles: true,
        fitness: true,
        sign_in: rustine_net::mfa::SIGN_IN,
        mfa: Some(rustine_net::mfa::MfaInfo {
            policy: settings.mfa.policy,
            deadline: settings.mfa.deadline,
            passkeys: state.passkeys().is_some(),
        }),
    }))
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;
    use rustine_net::api::{ErrorBody, ErrorCode};
    use rustine_net::version::Version;

    use super::*;
    use crate::state::Settings;
    use crate::testutil::{TestServer, parse};

    #[tokio::test]
    async fn says_which_clients_it_accepts() {
        let server = TestServer::new();
        let (_, info) = server.call("GET", "/server", None, None).await;
        assert_eq!(parse::<ServerInfo>(info).min_client, None);

        let server = TestServer::with(Settings {
            name: "Picky".into(),
            min_client: Some(Version::new(0, 3, 0)),
            ..Settings::default()
        });
        let (_, info) = server.call("GET", "/server", None, None).await;
        let info: ServerInfo = parse(info);
        assert_eq!(info.name, "Picky");
        assert_eq!(info.min_client.as_deref(), Some("0.3.0"));
    }

    #[tokio::test]
    async fn unknown_api_paths_answer_in_json() {
        let server = TestServer::new();
        let (status, err) = server.call("GET", "/nothing/here", None, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(parse::<ErrorBody>(err).code, Some(ErrorCode::NotFound));
    }
}
