//! Talking to a Rustine server (blocking calls, run off the game thread).

use std::time::Duration;

use rustine_net::DEFAULT_PORT;
use rustine_net::api::{
    ErrorBody, LoginRequest, PREFIX, ServerInfo, Session, SetupRequest, UserInfo,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Why a call failed, worded for the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// The server could not be reached.
    Network(String),
    /// The server answered with an error.
    Refused { status: u16, message: String },
}

impl ApiError {
    pub fn is_unauthorized(&self) -> bool {
        matches!(self, Self::Refused { status: 401, .. })
    }

    pub fn message(&self) -> String {
        match self {
            Self::Network(e) => format!("Impossible de joindre le serveur ({e})."),
            Self::Refused { status, message } => match status {
                401 => "Nom d'utilisateur ou mot de passe incorrect.".to_string(),
                403 => "Code d'installation incorrect.".to_string(),
                409 => "Ce serveur a déjà son administrateur.".to_string(),
                _ => format!("Le serveur a refusé : {message}"),
            },
        }
    }
}

/// `rustine.example.org` becomes `http://rustine.example.org:7425`;
/// an address with a scheme is kept as given.
pub fn normalize_server(input: &str) -> String {
    let input = input.trim().trim_end_matches('/');
    if input.contains("://") {
        return input.to_string();
    }
    let host_has_port = input
        .rsplit_once(':')
        .is_some_and(|(_, port)| port.parse::<u16>().is_ok());
    if host_has_port {
        format!("http://{input}")
    } else {
        format!("http://{input}:{DEFAULT_PORT}")
    }
}

pub struct Client {
    base: String,
    agent: ureq::Agent,
}

impl Client {
    pub fn new(server: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        Self {
            base: normalize_server(server),
            agent,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{PREFIX}{path}", self.base)
    }

    fn answer<T: DeserializeOwned>(
        mut resp: ureq::http::Response<ureq::Body>,
    ) -> Result<T, ApiError> {
        let status = resp.status().as_u16();
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if (200..300).contains(&status) {
            serde_json::from_str(&text).map_err(|e| ApiError::Network(format!("bad answer: {e}")))
        } else {
            let message = serde_json::from_str::<ErrorBody>(&text)
                .map(|b| b.error)
                .unwrap_or(text);
            Err(ApiError::Refused { status, message })
        }
    }

    fn get<T: DeserializeOwned>(&self, path: &str, token: Option<&str>) -> Result<T, ApiError> {
        let mut req = self.agent.get(&self.url(path));
        if let Some(token) = token {
            req = req.header("Authorization", &format!("Bearer {token}"));
        }
        Self::answer(req.call().map_err(|e| ApiError::Network(e.to_string()))?)
    }

    fn post<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, ApiError> {
        let json = serde_json::to_string(body).map_err(|e| ApiError::Network(e.to_string()))?;
        let resp = self
            .agent
            .post(&self.url(path))
            .header("Content-Type", "application/json")
            .send(json)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Self::answer(resp)
    }

    pub fn server_info(&self) -> Result<ServerInfo, ApiError> {
        self.get("/server", None)
    }

    pub fn setup(&self, req: &SetupRequest) -> Result<Session, ApiError> {
        self.post("/setup", req)
    }

    pub fn login(&self, req: &LoginRequest) -> Result<Session, ApiError> {
        self.post("/login", req)
    }

    pub fn me(&self, token: &str) -> Result<UserInfo, ApiError> {
        self.get("/me", Some(token))
    }

    pub fn logout(&self, token: &str) -> Result<(), ApiError> {
        let resp = self
            .agent
            .post(&self.url("/logout"))
            .header("Authorization", &format!("Bearer {token}"))
            .send_empty()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        match resp.status().as_u16() {
            200..300 | 401 => Ok(()),
            status => Err(ApiError::Refused {
                status,
                message: String::new(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_addresses() {
        assert_eq!(
            normalize_server("rustine.example.org"),
            "http://rustine.example.org:7425"
        );
        assert_eq!(
            normalize_server(" 192.0.2.10:8000/ "),
            "http://192.0.2.10:8000"
        );
        assert_eq!(
            normalize_server("https://rustine.example.org"),
            "https://rustine.example.org"
        );
    }

    #[test]
    fn errors_read_well() {
        let e = ApiError::Refused {
            status: 403,
            message: "wrong setup code".into(),
        };
        assert_eq!(e.message(), "Code d'installation incorrect.");
        assert!(
            ApiError::Refused {
                status: 401,
                message: String::new()
            }
            .is_unauthorized()
        );
    }
}
