//! HTTP API, version 1: JSON bodies under [`PREFIX`].
//!
//! | Method | Path      | Body             | Answer                     |
//! |--------|-----------|------------------|----------------------------|
//! | GET    | `/server` | –                | [`ServerInfo`]             |
//! | POST   | `/setup`  | [`SetupRequest`] | 201 [`Session`]            |
//! | POST   | `/login`  | [`LoginRequest`] | [`Session`]                |
//! | GET    | `/me`     | –                | [`UserInfo`] (bearer)      |
//! | POST   | `/logout` | –                | 204 (bearer)               |
//!
//! Errors carry an [`ErrorBody`]. Authenticated calls send
//! `Authorization: Bearer <token>`.
//!
//! The API only grows: new fields are optional and new [`ErrorCode`]s read
//! as [`ErrorCode::Unknown`] by older builds, because a client meets a
//! newer server before it updates itself.

use serde::{Deserialize, Serialize};

pub const PREFIX: &str = "/api/v1";

/// What a server says about itself, before any login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
    /// False until the administrator account exists: the client then offers
    /// the setup screen, which needs the code printed in the server's log.
    pub initialized: bool,
    /// Oldest client version this server accepts (`MAJOR.MINOR.PATCH`), if
    /// it has a limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_client: Option<String>,
}

/// Creates the administrator account on a fresh server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupRequest {
    /// One-time code from the server's log (`XXXX-XXXX-XXXX`).
    pub code: String,
    pub username: String,
    pub password: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserInfo {
    pub username: String,
    pub display_name: String,
    pub is_admin: bool,
}

/// Answer to a successful setup or login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub token: String,
    /// Unix time the token stops working.
    pub expires_at: i64,
    pub user: UserInfo,
}

/// Why a call was refused, for the client to word in the player's language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidUsername,
    InvalidPassword,
    WrongCredentials,
    NotLoggedIn,
    WrongSetupCode,
    AlreadySetUp,
    NotFound,
    Internal,
    /// A code this build does not know: the server is newer.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    /// In English, for logs and for clients that do not know the code.
    pub error: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<ErrorCode>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_request_without_display_name() {
        let json = r#"{"code":"ABCD-EFGH-JKMN","username":"seb","password":"0123456789"}"#;
        let req: SetupRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.display_name, None);
        assert_eq!(serde_json::to_string(&req).unwrap(), json);
    }

    #[test]
    fn answers_of_an_older_server_still_read() {
        let info: ServerInfo =
            serde_json::from_str(r#"{"name":"Old","version":"0.1.0","initialized":true}"#).unwrap();
        assert_eq!(info.min_client, None);
        let body: ErrorBody = serde_json::from_str(r#"{"error":"wrong setup code"}"#).unwrap();
        assert_eq!(body.code, None);
    }

    #[test]
    fn error_codes_on_the_wire() {
        let body = ErrorBody {
            error: "wrong user name or password".into(),
            code: Some(ErrorCode::WrongCredentials),
        };
        assert_eq!(
            serde_json::to_string(&body).unwrap(),
            r#"{"error":"wrong user name or password","code":"wrong_credentials"}"#
        );
        let newer: ErrorBody =
            serde_json::from_str(r#"{"error":"…","code":"something_new"}"#).unwrap();
        assert_eq!(newer.code, Some(ErrorCode::Unknown));
    }
}
