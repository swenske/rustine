//! Security keys and passkeys (WebAuthn, `webauthn-rs`): added on the
//! website's account page, used as a second factor there, and, for a
//! game, on a page of the website the game opens (`/valider`), as games
//! cannot ask a key themselves.
//!
//! A browser only lets a page use them over HTTPS (or on `localhost`), for
//! the site the page is on: they are offered where the server's public
//! URL allows it, for its host. What a ceremony started is kept in memory
//! a few minutes, until its answer comes.

use std::collections::HashMap;
use std::sync::Mutex;

use anyhow::{Context, Result, anyhow};
use webauthn_rs::prelude::{
    CreationChallengeResponse, Passkey, PasskeyAuthentication, PasskeyRegistration,
    PublicKeyCredential, RegisterPublicKeyCredential, RequestChallengeResponse, Url, Uuid,
    Webauthn, WebauthnBuilder,
};

use crate::keys::Keys;

/// How long a ceremony waits for its answer.
const CEREMONY_S: i64 = 5 * 60;
/// Ceremonies waiting at once, at most: more push the oldest out.
const CEREMONIES: usize = 1000;

enum Ceremony {
    Registration(Box<PasskeyRegistration>),
    Authentication(Box<PasskeyAuthentication>),
}

pub struct Passkeys {
    webauthn: Webauthn,
    /// What each ceremony started, by its key, with when it ends.
    ceremonies: Mutex<HashMap<String, (Ceremony, i64)>>,
}

impl Passkeys {
    /// Passkeys for a server reached at `public_url`, named `name`; none
    /// where browsers would not let its pages use them.
    pub fn new(public_url: Option<&str>, name: &str) -> Option<Self> {
        let origin = Url::parse(public_url?).ok()?;
        let host = origin.host_str()?.to_string();
        let secure = origin.scheme() == "https" || host == "localhost";
        // An address is no site a key can be for.
        if !secure || host.parse::<std::net::IpAddr>().is_ok() {
            return None;
        }
        let webauthn = WebauthnBuilder::new(&host, &origin)
            .ok()?
            .rp_name(name)
            .build()
            .ok()?;
        Some(Self {
            webauthn,
            ceremonies: Mutex::new(HashMap::new()),
        })
    }

    fn keep(&self, key: String, ceremony: Ceremony, now: i64) {
        let mut all = self.ceremonies.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|_, (_, until)| *until > now);
        if all.len() >= CEREMONIES
            && let Some(oldest) = all
                .iter()
                .min_by_key(|(_, (_, until))| *until)
                .map(|(k, _)| k.clone())
        {
            all.remove(&oldest);
        }
        all.insert(key, (ceremony, now + CEREMONY_S));
    }

    fn take(&self, key: &str, now: i64) -> Option<Ceremony> {
        let mut all = self.ceremonies.lock().unwrap_or_else(|e| e.into_inner());
        all.remove(key)
            .filter(|(_, until)| *until > now)
            .map(|(ceremony, _)| ceremony)
    }

    /// What a browser asks a key to make a new credential with, for
    /// `user_id`'s account, the keys it already has left out.
    pub fn start_registration(
        &self,
        keys: &Keys,
        user_id: i64,
        username: &str,
        display_name: &str,
        existing: &[Passkey],
        now: i64,
    ) -> Result<CreationChallengeResponse> {
        let exclude: Vec<_> = existing.iter().map(|key| key.cred_id().clone()).collect();
        let (options, state) = self
            .webauthn
            .start_passkey_registration(
                handle(keys, user_id),
                username,
                display_name,
                Some(exclude).filter(|exclude| !exclude.is_empty()),
            )
            .map_err(|e| anyhow!("no passkey registration: {e}"))?;
        self.keep(
            format!("register {user_id}"),
            Ceremony::Registration(Box::new(state)),
            now,
        );
        Ok(options)
    }

    /// The new credential, if it answers what was asked of `user_id`'s.
    pub fn finish_registration(
        &self,
        user_id: i64,
        answer: &RegisterPublicKeyCredential,
        now: i64,
    ) -> Option<Passkey> {
        match self.take(&format!("register {user_id}"), now)? {
            Ceremony::Registration(state) => self
                .webauthn
                .finish_passkey_registration(answer, &state)
                .map_err(|e| tracing::warn!(user_id, "passkey not added: {e}"))
                .ok(),
            Ceremony::Authentication(_) => None,
        }
    }

    /// What a browser asks one of `passkeys` to sign, for the sign-in of
    /// `sign_in` (its hash).
    pub fn start_authentication(
        &self,
        sign_in: &str,
        passkeys: &[Passkey],
        now: i64,
    ) -> Result<RequestChallengeResponse> {
        let (options, state) = self
            .webauthn
            .start_passkey_authentication(passkeys)
            .map_err(|e| anyhow!("no passkey authentication: {e}"))?;
        self.keep(
            format!("sign-in {sign_in}"),
            Ceremony::Authentication(Box::new(state)),
            now,
        );
        Ok(options)
    }

    /// Which of `passkeys` signed for the sign-in of `sign_in`, with its
    /// counter brought up to date; none if none did.
    pub fn finish_authentication(
        &self,
        sign_in: &str,
        answer: &PublicKeyCredential,
        passkeys: &mut [(i64, Passkey)],
        now: i64,
    ) -> Option<(i64, Passkey)> {
        let Ceremony::Authentication(state) = self.take(&format!("sign-in {sign_in}"), now)? else {
            return None;
        };
        let result = self
            .webauthn
            .finish_passkey_authentication(answer, &state)
            .map_err(|e| tracing::warn!("passkey refused: {e}"))
            .ok()?;
        let (id, passkey) = passkeys
            .iter_mut()
            .find(|(_, key)| key.cred_id() == result.cred_id())?;
        passkey.update_credential(&result);
        Some((*id, passkey.clone()))
    }
}

/// An account's handle for WebAuthn: the same every time, saying nothing
/// of the account.
fn handle(keys: &Keys, user_id: i64) -> Uuid {
    let tag = keys.webauthn().tag(user_id.to_string().as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&tag[..16]);
    Uuid::from_bytes(bytes)
}

/// A credential as kept, read back.
pub fn read(credential: &str) -> Result<Passkey> {
    serde_json::from_str(credential).context("a passkey as kept does not read")
}

/// A credential, to keep.
pub fn write(passkey: &Passkey) -> Result<String> {
    serde_json::to_string(passkey).context("a passkey does not write")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_where_browsers_allow_them() {
        assert!(Passkeys::new(Some("https://rustine.example.org"), "R").is_some());
        assert!(Passkeys::new(Some("http://localhost:7425"), "R").is_some());
        for url in [
            "http://rustine.example.org",
            "https://192.0.2.7",
            "http://127.0.0.1:7425",
            "not a url",
        ] {
            assert!(Passkeys::new(Some(url), "R").is_none(), "{url}");
        }
        assert!(Passkeys::new(None, "R").is_none());
    }

    #[test]
    fn a_handle_is_the_accounts_own() {
        let keys = Keys::random().unwrap();
        assert_eq!(handle(&keys, 7), handle(&keys, 7));
        assert_ne!(handle(&keys, 7), handle(&keys, 8));
        assert_ne!(handle(&keys, 7), handle(&Keys::random().unwrap(), 7));
    }
}
