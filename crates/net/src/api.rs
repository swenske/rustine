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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: String,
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
}
