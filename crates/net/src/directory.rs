//! The directory of servers: where a game learns which instances exist.
//!
//! A directory is a Rustine server started to keep one. It lists the
//! instances its administrators accepted, each under a short handle:
//! riders are `name@handle`. Served under [`PREFIX`], next to the API.
//!
//! | Method | Path                               | Body           | Answer              |
//! |--------|------------------------------------|----------------|---------------------|
//! | GET    | `/instances`                       | –              | `[`[`Instance`]`]`  |
//! | GET    | `/signed`                          | –              | `crate::identity::SignedDirectory` |
//! | POST   | `/instances`                       | [`Instance`]   | 201 [`Listing`] (session) |
//! | GET    | `/admin/instances`                 | –              | `[`[`Listing`]`]` (administrator) |
//! | POST   | `/admin/instances/{id}/{accept,reject,suspend}` | – | [`Listing`] (administrator) |
//! | DELETE | `/admin/instances/{id}`            | –              | 204 (administrator) |

use serde::{Deserialize, Serialize};

use crate::identity::ListingProof;

pub const PREFIX: &str = "/directory/v1";

pub const NAME_MAX_CHARS: usize = 64;
pub const DESCRIPTION_MAX_CHARS: usize = 300;
pub const URL_MAX_BYTES: usize = 200;

/// An instance, as the directory shows it, and as one is proposed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Instance {
    /// Its short name, unique in the directory: `rustine` in `lea@rustine`.
    /// Same rules as a user name.
    pub handle: String,
    /// Its name for people.
    pub name: String,
    /// Where it is reached, `https://…`.
    pub url: String,
    #[serde(default)]
    pub description: String,
    /// Its key (`crate::identity`), once its listing proved it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// In a proposal: what the instance gives to be listed with its key
    /// (`rustine-server identity`), signed by that key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listing: Option<ListingProof>,
}

/// Where a proposed instance stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListingState {
    /// Proposed; an administrator of the directory has not decided yet.
    Pending,
    /// In the directory.
    Listed,
    Rejected,
    /// Taken out of the directory by an administrator.
    Suspended,
    #[serde(other)]
    Unknown,
}

/// An entry of the directory, as its administrators see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    pub id: i64,
    #[serde(flatten)]
    pub instance: Instance,
    pub state: ListingState,
    /// The user name of whoever proposed it, on the directory's server.
    pub proposed_by: Option<String>,
    /// Unix time.
    pub created_at: i64,
}

/// Why an instance's address is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadUrl;

/// Checks the address of an instance: `https://host` or
/// `https://host:port`, nothing more. No path, no credentials, no
/// plain HTTP: this is where games will send passwords.
pub fn validate_url(url: &str) -> Result<(), BadUrl> {
    let host = url.strip_prefix("https://").ok_or(BadUrl)?;
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (host, None),
    };
    let label = |label: &str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    let name_ok = name.contains('.') && name.split('.').all(label);
    let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok_and(|p| p > 0));
    if url.len() <= URL_MAX_BYTES && name_ok && port_ok {
        Ok(())
    } else {
        Err(BadUrl)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        for good in [
            "https://rustine.example.org",
            "https://velo.example.co.uk:8443",
        ] {
            assert_eq!(validate_url(good), Ok(()), "{good}");
        }
        for bad in [
            "http://rustine.example.org",
            "rustine.example.org",
            "https://rustine.example.org/",
            "https://rustine.example.org/path",
            "https://user:secret@rustine.example.org",
            "https://localhost",
            "https://rustine.example.org:0",
            "https://rustine.example.org:port",
            "https://rustine..example.org",
            "https://rustine.example.org?x=1",
            "https://[::1]",
            "",
        ] {
            assert_eq!(validate_url(bad), Err(BadUrl), "{bad}");
        }
        let long = format!("https://{}.example.org", "a".repeat(200));
        assert_eq!(validate_url(&long), Err(BadUrl));
    }

    #[test]
    fn listings_on_the_wire() {
        let listing = Listing {
            id: 7,
            instance: Instance {
                handle: "rustine".into(),
                name: "Rustine".into(),
                url: "https://rustine.example.org".into(),
                ..Instance::default()
            },
            state: ListingState::Listed,
            proposed_by: None,
            created_at: 100,
        };
        let json = serde_json::to_string(&listing).unwrap();
        assert_eq!(
            json,
            r#"{"id":7,"handle":"rustine","name":"Rustine","url":"https://rustine.example.org","description":"","state":"listed","proposed_by":null,"created_at":100}"#
        );
        assert_eq!(serde_json::from_str::<Listing>(&json).unwrap(), listing);
        // What the public list holds reads without a description too.
        let instance: Instance =
            serde_json::from_str(r#"{"handle":"a-b","name":"A","url":"https://a.example.org"}"#)
                .unwrap();
        assert_eq!(instance.description, "");
    }
}
