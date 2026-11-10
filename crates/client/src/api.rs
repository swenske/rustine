//! Talking to a Rustine server (blocking calls, run off the game thread).

use std::time::Duration;

use rustine_net::api::{
    ErrorBody, ErrorCode, LoginRequest, PREFIX, ServerInfo, Session, SetupRequest, UserInfo,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Why a call failed, worded for the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// The server could not be reached.
    Network(String),
    /// Something answered, but not the way a Rustine server does.
    NotRustine,
    /// The server answered with an error.
    Refused {
        status: u16,
        /// Absent from servers older than 0.2.
        code: Option<ErrorCode>,
        message: String,
    },
}

impl ApiError {
    pub fn is_unauthorized(&self) -> bool {
        matches!(self, Self::Refused { status: 401, .. })
    }

    pub fn message(&self) -> String {
        match self {
            Self::Network(e) => format!("Impossible de joindre le serveur ({e})."),
            Self::NotRustine => "Il n'y a pas de serveur Rustine à cette adresse.".to_string(),
            // Worded from the code; from the status for servers that send
            // none.
            Self::Refused {
                status,
                code,
                message,
            } => match (code, status) {
                (Some(ErrorCode::WrongCredentials), _) | (None, 401) => {
                    "Nom d'utilisateur ou mot de passe incorrect.".to_string()
                }
                (Some(ErrorCode::WrongSetupCode), _) | (None, 403) => {
                    "Code d'installation incorrect.".to_string()
                }
                (Some(ErrorCode::AlreadySetUp), _) | (None, 409) => {
                    "Ce serveur a déjà son administrateur.".to_string()
                }
                (Some(ErrorCode::NotLoggedIn), _) => {
                    "Ta session a expiré : reconnecte-toi.".to_string()
                }
                (Some(ErrorCode::InvalidUsername), _) => {
                    "Le serveur n'accepte pas ce nom d'utilisateur.".to_string()
                }
                (Some(ErrorCode::InvalidPassword), _) => {
                    "Le serveur n'accepte pas ce mot de passe.".to_string()
                }
                (Some(ErrorCode::Internal), _) => {
                    "Le serveur a eu un problème. Réessaie dans un instant.".to_string()
                }
                (Some(ErrorCode::NotFound), _) | (None, 404) => Self::NotRustine.message(),
                _ => format!("Le serveur a refusé : {message}"),
            },
        }
    }
}

/// The URL of a server from what the player typed. A name alone is a
/// public server, reached over HTTPS: `rustine.example.org` becomes
/// `https://rustine.example.org`. A name or address with a port is a server
/// on the local network, without encryption: `192.0.2.10:7425` becomes
/// `http://192.0.2.10:7425`. An address with a scheme is kept as given.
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
        format!("https://{input}")
    }
}

/// Whether what is sent to this server, passwords included, travels in
/// clear.
pub fn is_unencrypted(server: &str) -> bool {
    normalize_server(server).starts_with("http://")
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
            // A web site that is not a Rustine server answers with a page.
            serde_json::from_str(&text).map_err(|_| ApiError::NotRustine)
        } else {
            let (code, message) = match serde_json::from_str::<ErrorBody>(&text) {
                Ok(body) => (body.code, body.error),
                Err(_) => (None, String::new()),
            };
            Err(ApiError::Refused {
                status,
                code,
                message,
            })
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
                code: None,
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
            "https://rustine.example.org"
        );
        assert_eq!(
            normalize_server(" 192.0.2.10:8000/ "),
            "http://192.0.2.10:8000"
        );
        assert_eq!(
            normalize_server("box.example.net:7425"),
            "http://box.example.net:7425"
        );
        assert_eq!(
            normalize_server("https://rustine.example.org/"),
            "https://rustine.example.org"
        );
        assert_eq!(
            normalize_server("http://rustine.example.org"),
            "http://rustine.example.org"
        );
        assert!(is_unencrypted("192.0.2.10:7425"));
        assert!(!is_unencrypted("rustine.example.org"));
    }

    fn refused(status: u16, code: Option<ErrorCode>) -> ApiError {
        ApiError::Refused {
            status,
            code,
            message: "in English".into(),
        }
    }

    #[test]
    fn errors_read_well() {
        // From the code, whatever the status.
        assert_eq!(
            refused(403, Some(ErrorCode::WrongSetupCode)).message(),
            "Code d'installation incorrect."
        );
        assert_eq!(
            refused(401, Some(ErrorCode::NotLoggedIn)).message(),
            "Ta session a expiré : reconnecte-toi."
        );
        // From the status with a server that sends no code.
        assert_eq!(
            refused(403, None).message(),
            "Code d'installation incorrect."
        );
        assert_eq!(
            refused(401, None).message(),
            "Nom d'utilisateur ou mot de passe incorrect."
        );
        // A code this build does not know never borrows another's wording.
        assert_eq!(
            refused(403, Some(ErrorCode::Unknown)).message(),
            "Le serveur a refusé : in English"
        );
        assert_eq!(
            refused(404, None).message(),
            "Il n'y a pas de serveur Rustine à cette adresse."
        );
        assert!(refused(401, None).is_unauthorized());
        assert!(!refused(403, None).is_unauthorized());
    }
}
