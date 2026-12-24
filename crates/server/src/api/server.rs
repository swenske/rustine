//! What the server says about itself.

use axum::Json;
use axum::extract::{Query, State};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rustine_net::api::ErrorCode;
use rustine_net::api::{ServerInfo, ServerStats};
use rustine_net::identity::{CHALLENGE_LEN, InstanceProof};

use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::extract::{Auth, ClientIp};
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
        riding_now: true,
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
        identity: settings.public_url.is_some(),
        vault: true,
        achievements: true,
        ghosts: true,
        route_reports: true,
        training: true,
        follow_back: true,
        virtual_riders: true,
        admin_waiting: true,
        remote: true,
        push: settings
            .push_contact
            .as_ref()
            .map(|_| state.keys().push().public()),
        meetups: true,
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

#[derive(serde::Deserialize)]
pub struct Asked {
    challenge: String,
}

/// Who this server is: its key, proven by signing the challenge a game
/// drew, with the keys it had before. Only for a server that says where
/// it is reached.
pub async fn identity(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Query(asked): Query<Asked>,
) -> ApiResult<Json<InstanceProof>> {
    state.limit("identity", &ip.to_string(), 120, 600)?;
    let site = state
        .settings()
        .public_url
        .clone()
        .ok_or_else(ApiError::not_found)?;
    let challenge = URL_SAFE_NO_PAD
        .decode(asked.challenge.trim())
        .ok()
        .filter(|c| c.len() == CHALLENGE_LEN)
        .ok_or_else(|| {
            ApiError::bad_request(
                ErrorCode::InvalidToken,
                "a challenge is 32 bytes, base64url",
            )
        })?;
    let mut proof = state.keys().instance().prove(
        &site.to_ascii_lowercase(),
        state.settings().handle.as_deref(),
        &challenge,
        db::now(),
    );
    proof.rotations = db::rotations(&state.db())?;
    Ok(Json(proof))
}
