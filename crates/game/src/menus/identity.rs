//! Who a server is (`rustine_net::identity`): when the game reaches one, it
//! asks it to sign a challenge it drew, and judges it against the
//! directory's signed list (where the game carries the directory's keys,
//! `RUSTINE_DIRECTORY_KEYS`) and against the key remembered of it
//! (`crate::trust`). An official server, one that is not in the directory
//! (said so, usable), an older one that proves nothing go on; one that is
//! not who the directory says, or whose key changed, stops on a warning
//! (`Screen::Identity`), the player's to decide: nothing of theirs is sent
//! to it before.

use rustine_net::api::ServerInfo;
use rustine_net::directory::Instance;
use rustine_net::identity::{CHALLENGE_LEN, DirectoryList, InstanceProof, Standing, judge};
use tracing::warn;

use super::{Menus, Screen};
use crate::api::{ApiError, Client, normalize_server};
use crate::config::Config;
use crate::i18n::t;
use crate::{tr, trust};

/// The keys the directory signs with, as the game was built (spaces
/// between them): one in use, one put aside to replace it.
pub const DIRECTORY_KEYS: Option<&str> = option_env!("RUSTINE_DIRECTORY_KEYS");

fn directory_keys() -> Vec<&'static str> {
    DIRECTORY_KEYS
        .map(|keys| keys.split_whitespace().collect())
        .unwrap_or_default()
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

/// A server reached: what it says of itself, and its proof of who it is
/// for the challenge drawn (none from a server older than identities).
#[derive(Debug, Clone)]
pub struct Reached {
    pub info: ServerInfo,
    pub challenge: Vec<u8>,
    pub proof: Option<InstanceProof>,
    /// The session this computer keeps for the player on it, if any.
    pub session: Option<crate::secrets::Remembered>,
    /// The directory's list, read with it where the game had none yet:
    /// what it is judged against (else a server the game starts with,
    /// whose choice never showed, was judged without it: unofficial).
    pub listed: Option<(Vec<Instance>, Option<DirectoryList>)>,
}

/// Asks `server` what it is, and to prove who.
pub fn reach(server: &str) -> Result<Reached, ApiError> {
    let client = Client::new(server);
    let info = client.server_info()?;
    let mut challenge = vec![0u8; CHALLENGE_LEN];
    getrandom::fill(&mut challenge).map_err(|e| ApiError::Network(e.to_string()))?;
    let proof = if info.identity {
        client
            .identity(&challenge)
            .map_err(|e| warn!("identity: {}", e.message()))
            .ok()
    } else {
        None
    };
    Ok(Reached {
        info,
        challenge,
        proof,
        session: None,
        listed: None,
    })
}

/// The instance of the directory chosen for the player at first (its
/// place in the list): the server they went to last, or the one the game
/// was built for (`server`), else the directory's own (`own`), else the
/// first listed.
pub fn chosen(directory: &[Instance], server: &str, own: Option<&str>) -> Option<usize> {
    let at = |address: &str| {
        let address = normalize_server(address).to_lowercase();
        directory
            .iter()
            .position(|i| normalize_server(&i.url).to_lowercase() == address)
    };
    Some(server)
        .filter(|s| !s.trim().is_empty())
        .and_then(at)
        .or_else(|| own.and_then(at))
        .or_else(|| (!directory.is_empty()).then_some(0))
}

/// The directory's instances: its signed list, where the game carries
/// its keys and the directory signs; else its list as it always was.
pub fn read_directory(directory: &str) -> Result<(Vec<Instance>, Option<DirectoryList>), ApiError> {
    let client = Client::new(directory);
    let keys = directory_keys();
    if !keys.is_empty() {
        match client.signed_directory() {
            Ok(signed) => match signed.open(&keys, now()) {
                Some(list) => {
                    let instances = list
                        .entries
                        .iter()
                        .map(|signed| Instance {
                            handle: signed.entry.handle.clone(),
                            name: signed.entry.name.clone(),
                            url: signed.entry.url.clone(),
                            description: signed.entry.description.clone(),
                            key: signed.entry.key.clone(),
                            listing: None,
                        })
                        .collect();
                    return Ok((instances, Some(list)));
                }
                None => warn!("directory: its list is not signed with a key this game knows"),
            },
            Err(e) => warn!("directory: no signed list ({})", e.message()),
        }
    }
    Ok((client.directory()?, None))
}

impl Menus {
    /// What the game makes of the server it reached at `server`: whether
    /// it may go on with it.
    pub(super) fn judge_server(&mut self, server: &str, reached: &Reached) -> bool {
        let url = normalize_server(server);
        let remembered = trust::key_of(&url);
        let standing = judge(
            &url,
            reached.proof.as_ref(),
            &reached.challenge,
            self.signed.as_ref(),
            remembered.as_deref(),
            now(),
        );
        let key = reached.proof.as_ref().map(|proof| proof.key.clone());
        if let (Standing::Official { .. } | Standing::Unofficial { .. }, Some(key)) =
            (&standing, &key)
        {
            trust::remember(&url, key, now());
        }
        let goes_on = !matches!(standing, Standing::Impostor | Standing::KeyChanged);
        if !goes_on {
            warn!(server = %url, ?standing, "a server that does not prove who it should be");
        }
        self.held_key = key;
        self.standing = Some(standing);
        goes_on
    }

    /// The player goes on with a server that did not prove who it should
    /// be: a key that changed is trusted from now on.
    pub fn trust_anyway(&mut self, config: &mut Config) {
        let url = normalize_server(&self.server);
        if let (Some(Standing::KeyChanged), Some(key)) = (&self.standing, &self.held_key) {
            trust::remember(&url, key, now());
            self.standing = Some(Standing::Unofficial { first: false });
        }
        self.proceed(config);
    }

    /// What the screens say of the server, when there is something to
    /// say: official, not in the directory (where the game knows one), an
    /// older one that proves nothing.
    pub fn standing_line(&self) -> Option<String> {
        match self.standing.as_ref()? {
            Standing::Official { handle } | Standing::Listed { handle } => {
                Some(tr!("identity.official", handle = handle))
            }
            Standing::Unofficial { .. } if !directory_keys().is_empty() => {
                Some(t("identity.unofficial").to_string())
            }
            Standing::Unverified if !directory_keys().is_empty() => {
                Some(t("identity.unverified").to_string())
            }
            _ => None,
        }
    }

    /// Whether the screen up is the warning of a server that did not prove
    /// who it should be.
    pub fn warned(&self) -> bool {
        self.screen == Screen::Identity
    }
}

#[cfg(test)]
mod tests {
    use rustine_net::identity::{Entry, Signer};

    use super::*;
    use crate::menus::{Reply, Who};
    use crate::recorder::Recorder;
    use crate::update::Updater;

    fn reached(url: &str, signer: &Signer) -> Reached {
        let challenge = vec![5u8; CHALLENGE_LEN];
        let info: ServerInfo = serde_json::from_str(
            r#"{"name":"R","version":"0.58.0","initialized":true,"identity":true}"#,
        )
        .unwrap();
        Reached {
            proof: Some(signer.prove(url, Some("ident"), &challenge, now())),
            info,
            challenge,
            session: None,
            listed: None,
        }
    }

    fn answered(m: &mut Menus, config: &mut Config, url: &str, reached: Reached) {
        m.server = url.into();
        let reply = Reply::Server(url.into(), Ok(Box::new(reached)));
        m.answer(reply, config, &Recorder::default(), &mut Updater::default());
    }

    #[test]
    fn a_server_met_again_with_another_key_stops_on_a_warning() {
        let (mut m, mut config) = (Menus::default(), Config::default());
        const URL: &str = "https://met-again.example.org";
        let first = Signer::from_seed(&[1; 32]).unwrap();
        answered(&mut m, &mut config, URL, reached(URL, &first));
        assert_eq!(m.standing, Some(Standing::Unofficial { first: true }));
        assert_eq!(m.screen, Screen::Login);
        answered(&mut m, &mut config, URL, reached(URL, &first));
        assert_eq!(m.standing, Some(Standing::Unofficial { first: false }));

        // Another key: a warning; nothing goes on without the player.
        let other = Signer::from_seed(&[2; 32]).unwrap();
        config.token = Some("a session".into());
        config.server = Some(URL.into());
        answered(&mut m, &mut config, URL, reached(URL, &other));
        assert_eq!(m.standing, Some(Standing::KeyChanged));
        assert!(m.warned());
        assert!(!m.busy(), "the session was not shown to it");
        // Trusted from now on, once the player said so.
        m.trust_anyway(&mut config);
        assert!(m.busy());
        assert_eq!(trust::key_of(URL), Some(other.key()));
    }

    #[test]
    fn the_server_the_game_starts_with_is_used_until_another_is_asked_for() {
        let (mut m, mut config) = (Menus::default(), Config::default());
        const URL: &str = "https://starting.example.org";
        config.server = Some(URL.into());
        m.start(&mut config, None, Who::Asked);
        assert!(m.starting && m.busy());
        // It does not answer: tried again, the choice of a server still
        // waiting for the player.
        m.answer(
            Reply::Server(URL.into(), Err(ApiError::Network("timed out".into()))),
            &mut config,
            &Recorder::default(),
            &mut Updater::default(),
        );
        assert!(m.starting && m.error.is_some());
        assert_eq!(m.screen, Screen::Connect);
        // It answers: on to logging in there.
        let signer = Signer::from_seed(&[4; 32]).unwrap();
        answered(&mut m, &mut config, URL, reached(URL, &signer));
        assert!(!m.starting);
        assert_eq!(m.screen, Screen::Login);
        // Or the player asks for another, at any time.
        m.starting = true;
        m.choose_server();
        assert!(!m.starting && m.error.is_none());
    }

    #[test]
    fn the_server_gone_to_last_is_chosen_else_the_directory_s_own() {
        let instance = |handle: &str, url: &str| Instance {
            handle: handle.into(),
            name: handle.into(),
            url: url.into(),
            description: String::new(),
            key: None,
            listing: None,
        };
        let listed = [
            instance("club", "https://club.example.org"),
            instance("rustine", "https://rustine.example.org"),
            instance("copains", "https://copains.example.org"),
        ];
        const OWN: Option<&str> = Some("https://rustine.example.org");
        // A first start: the server the game was built for, as it says it.
        assert_eq!(chosen(&listed, "rustine.example.org", OWN), Some(1));
        // The one gone to last.
        assert_eq!(
            chosen(&listed, "https://Copains.example.org/", OWN),
            Some(2)
        );
        // Another one, or none: the directory's own, else the first.
        assert_eq!(
            chosen(&listed, "https://elsewhere.example.org", OWN),
            Some(1)
        );
        assert_eq!(chosen(&listed, "", OWN), Some(1));
        assert_eq!(chosen(&listed, "", None), Some(0));
        assert_eq!(chosen(&[], "", OWN), None);
    }

    #[test]
    fn the_directory_says_who_is_official() {
        let (mut m, mut config) = (Menus::default(), Config::default());
        const URL: &str = "https://official.example.org";
        let real = Signer::from_seed(&[3; 32]).unwrap();
        let directory = Signer::from_seed(&[9; 32]).unwrap();
        let entry = Entry {
            handle: "ident".into(),
            name: "Ident".into(),
            url: URL.into(),
            description: String::new(),
            key: Some(real.key()),
            not_after: now() + 3600,
        };
        m.signed = Some(DirectoryList {
            issued_at: now(),
            expires_at: now() + 3600,
            entries: vec![directory.vouch(entry)],
            revoked: vec![],
        });
        answered(&mut m, &mut config, URL, reached(URL, &real));
        assert_eq!(
            m.standing,
            Some(Standing::Official {
                handle: "ident".into()
            })
        );
        assert_eq!(
            m.standing_line(),
            Some(tr!("identity.official", handle = "ident"))
        );
        let impostor = Signer::from_seed(&[4; 32]).unwrap();
        answered(&mut m, &mut config, URL, reached(URL, &impostor));
        assert_eq!(m.standing, Some(Standing::Impostor));
        assert!(m.warned());
    }

    /// The server the game starts with, its choice never shown: judged
    /// against the directory's list read with it, as one picked from it.
    #[test]
    fn the_server_reached_first_is_judged_against_the_list_read_with_it() {
        let (mut m, mut config) = (Menus::default(), Config::default());
        const URL: &str = "https://first.example.org";
        let real = Signer::from_seed(&[5; 32]).unwrap();
        let directory = Signer::from_seed(&[9; 32]).unwrap();
        let entry = Entry {
            handle: "rustine".into(),
            name: "Rustine".into(),
            url: URL.into(),
            description: String::new(),
            key: Some(real.key()),
            not_after: now() + 3600,
        };
        let list = DirectoryList {
            issued_at: now(),
            expires_at: now() + 3600,
            entries: vec![directory.vouch(entry)],
            revoked: vec![],
        };
        let listed = Instance {
            handle: "rustine".into(),
            name: "Rustine".into(),
            url: URL.into(),
            description: String::new(),
            key: Some(real.key()),
            listing: None,
        };
        let mut first = reached(URL, &real);
        first.listed = Some((vec![listed], Some(list)));
        assert!(m.signed.is_none());
        answered(&mut m, &mut config, URL, first);
        assert_eq!(
            m.standing,
            Some(Standing::Official {
                handle: "rustine".into()
            })
        );
        assert!(m.signed.is_some() && m.directory_asked);
        assert_eq!(m.directory.len(), 1);
        assert_eq!(config.handle.as_deref(), Some("rustine"));
    }
}
