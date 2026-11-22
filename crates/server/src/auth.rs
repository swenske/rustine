//! Passwords, session tokens, the one-time setup code and the rules for
//! user names.

use anyhow::{Result, anyhow};
use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// Argon2id PHC string (`$argon2id$v=19$…`) with a random salt.
pub fn hash_password(password: &str) -> Result<String> {
    Ok(Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|e| anyhow!("cannot hash password: {e}"))?
        .to_string())
}

pub fn verify_password(password: &str, phc: &str) -> bool {
    PasswordHash::new(phc).is_ok_and(|hash| {
        Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok()
    })
}

/// A new session token: 32 random bytes, URL-safe base64.
pub fn new_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow!("no randomness: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// What the database keeps of a token: its SHA-256, so a leaked database
/// does not hand out sessions.
pub fn token_hash(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Letters and digits that cannot be mistaken for one another when read
/// from a log (no 0/O, 1/I/L, 2/Z, 5/S, 8/B, U/V).
const CODE_ALPHABET: &[u8] = b"34679ACDEFGHJKMNPQRTWXY";
const CODE_LEN: usize = 12;

/// `len` symbols of [`CODE_ALPHABET`], drawn at random, each as likely.
pub fn random_code(len: usize) -> Result<String> {
    let mut code = String::with_capacity(len);
    while code.len() < len {
        let mut byte = [0u8; 1];
        getrandom::fill(&mut byte).map_err(|e| anyhow!("no randomness: {e}"))?;
        // Rejection sampling keeps every symbol equally likely.
        let limit = 256 - 256 % CODE_ALPHABET.len();
        if usize::from(byte[0]) < limit {
            code.push(char::from(
                CODE_ALPHABET[usize::from(byte[0]) % CODE_ALPHABET.len()],
            ));
        }
    }
    Ok(code)
}

/// A code as typed, made comparable: upper case, without its dashes and
/// spaces.
pub fn normalized_code(input: &str) -> String {
    input
        .chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// `XXXX-XXXX-XXXX`, as printed or shown.
pub fn grouped_code(code: &str) -> String {
    code.as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// The one-time code that turns the first account into the administrator.
/// It only lives in memory and in the server's log.
pub struct SetupCode(String);

impl SetupCode {
    pub fn generate() -> Result<Self> {
        Ok(Self(random_code(CODE_LEN)?))
    }

    /// `XXXX-XXXX-XXXX`, as printed in the log.
    pub fn display(&self) -> String {
        grouped_code(&self.0)
    }

    /// Compares in constant time, ignoring case, dashes and spaces.
    pub fn matches(&self, input: &str) -> bool {
        let normalized = normalized_code(input);
        normalized.len() == self.0.len()
            && bool::from(normalized.as_bytes().ct_eq(self.0.as_bytes()))
    }
}

/// `N` random bytes.
pub fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| anyhow!("no randomness: {e}"))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_round_trip() {
        let phc = hash_password("correct horse battery").unwrap();
        assert!(phc.starts_with("$argon2id$"));
        assert!(verify_password("correct horse battery", &phc));
        assert!(!verify_password("wrong horse battery", &phc));
        assert!(!verify_password("anything", "not a phc string"));
    }

    #[test]
    fn tokens_are_random_and_hashed() {
        let (a, b) = (new_token().unwrap(), new_token().unwrap());
        assert_ne!(a, b);
        assert_eq!(a.len(), 43);
        assert_eq!(token_hash(&a).len(), 64);
        assert_eq!(token_hash(&a), token_hash(&a));
    }

    #[test]
    fn setup_code_is_forgiving_but_exact() {
        let code = SetupCode::generate().unwrap();
        let shown = code.display();
        assert_eq!(shown.len(), 14);
        assert!(code.matches(&shown));
        assert!(code.matches(&shown.to_lowercase().replace('-', " ")));
        assert!(!code.matches(&shown[..13]));
        assert!(!code.matches("AAAA-AAAA-AAAA") || shown == "AAAA-AAAA-AAAA");
        assert!(
            shown
                .bytes()
                .all(|b| b == b'-' || CODE_ALPHABET.contains(&b))
        );
    }
}
