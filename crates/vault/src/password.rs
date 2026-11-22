//! Keys made from a password, so that the server never sees it: the game
//! (or a page) stretches it with Argon2id and a salt of the account's,
//! then draws two keys from that apart (HKDF): what proves the password to
//! the server (`auth`), which the server hashes again and keeps, and what
//! wraps the account's data key (`kek`), which never leaves the computer.
//! Whoever holds one learns nothing of the other.
//!
//! The data key (DEK) is drawn at random once and seals the player's data;
//! the server keeps it wrapped twice: by the password's key, and by the
//! recovery key shown once (128 bits, in groups of base32). A new password
//! wraps the same DEK anew: nothing else is sealed again.

use std::fmt;

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use unicode_normalization::UnicodeNormalization;
use zeroize::{Zeroize, Zeroizing};

use crate::{KEY_LEN, Key, NONCE_LEN, Unsealed};

/// Bytes of an account's salt.
pub const SALT_LEN: usize = 16;

/// How a password is stretched: Argon2id's cost. The version says which
/// keys are drawn from what it gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    pub version: u32,
    /// Memory, in KiB.
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl KdfParams {
    /// What accounts are made with: 64 MiB, three passes, one lane (a
    /// browser has one).
    pub const V1: Self = Self {
        version: 1,
        memory_kib: 64 * 1024,
        iterations: 3,
        parallelism: 1,
    };

    /// Whether a server asks at least what the game takes: a server that
    /// asks less would make the password easier to guess from what it
    /// keeps.
    pub fn strong_enough(&self) -> bool {
        self.version == 1
            && self.memory_kib >= Self::V1.memory_kib
            && self.iterations >= Self::V1.iterations
            && self.parallelism >= 1
            && self.memory_kib <= 1024 * 1024
            && self.iterations <= 64
            && self.parallelism <= 16
    }
}

/// Why a password made no key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KdfError {
    /// Costs Argon2 refuses, or another version.
    Params,
    /// Not a salt of 16 bytes.
    Salt,
}

impl fmt::Display for KdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Params => "not costs a password is stretched with",
            Self::Salt => "not a salt of 16 bytes",
        })
    }
}

impl std::error::Error for KdfError {}

/// What a password and its account's salt make: never kept, never sent.
pub struct MasterKey(Key);

impl MasterKey {
    /// Stretches `password` (its Unicode normalized, so that it is the same
    /// typed anywhere) with `salt`.
    pub fn derive(password: &str, salt: &[u8], params: KdfParams) -> Result<Self, KdfError> {
        if params.version != 1 {
            return Err(KdfError::Params);
        }
        if salt.len() != SALT_LEN {
            return Err(KdfError::Salt);
        }
        let argon = Argon2::new(
            Algorithm::Argon2id,
            Version::V0x13,
            Params::new(
                params.memory_kib,
                params.iterations,
                params.parallelism,
                Some(KEY_LEN),
            )
            .map_err(|_| KdfError::Params)?,
        );
        let normalized = Zeroizing::new(password.nfc().collect::<String>());
        let mut out = Zeroizing::new([0u8; KEY_LEN]);
        argon
            .hash_password_into(normalized.as_bytes(), salt, out.as_mut_slice())
            .map_err(|_| KdfError::Params)?;
        Ok(Self(Key::from_bytes(*out)))
    }

    /// What proves the password to the server: base64url, to send. The
    /// server hashes it again before it keeps it.
    pub fn auth_proof(&self) -> String {
        let key = self.0.derive("rustine/v1/auth");
        URL_SAFE_NO_PAD.encode(key.expose())
    }

    /// What wraps the account's data key: never sent.
    pub fn kek(&self) -> Key {
        self.0.derive("rustine/v1/kek")
    }
}

impl fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MasterKey(…)")
    }
}

/// The account's data key, which seals its data.
pub struct Dek(Key);

impl Dek {
    /// A new one, from 32 random bytes.
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(Key::from_bytes(bytes))
    }

    pub fn key(&self) -> &Key {
        &self.0
    }

    /// Wrapped by `kek`, for the account `account` (its user name: a DEK
    /// wrapped for one account does not open for another).
    pub fn wrap(&self, kek: &Key, account: &str, nonce: [u8; NONCE_LEN]) -> Vec<u8> {
        kek.seal(nonce, &context(account), self.0.expose())
    }

    /// The DEK `wrapped` holds, if `kek` wrapped it for `account`.
    pub fn unwrap(kek: &Key, account: &str, wrapped: &[u8]) -> Result<Self, Unsealed> {
        let bytes = kek.open(&context(account), wrapped)?;
        Key::from_slice(&bytes)
            .map(Self)
            .ok_or(Unsealed::NotAnEnvelope)
    }
}

impl fmt::Debug for Dek {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Dek(…)")
    }
}

fn context(account: &str) -> Vec<u8> {
    format!("rustine/v1/dek|{account}").into_bytes()
}

/// Crockford's base32: no I, L, O, U, nothing to mistake.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The recovery key, shown once: 128 random bits, written in 26 symbols of
/// base32, by groups of four.
pub struct RecoveryKey([u8; 16]);

impl RecoveryKey {
    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// As shown: `XXXX-XXXX-…`.
    pub fn display(&self) -> Zeroizing<String> {
        let mut bits: u128 = u128::from_be_bytes(self.0);
        let mut symbols = [0u8; 26];
        // 26 symbols of 5 bits hold 130: the first takes the top 3.
        for symbol in symbols.iter_mut().rev() {
            *symbol = ALPHABET[(bits & 31) as usize];
            bits >>= 5;
        }
        let text: String = symbols
            .chunks(4)
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .collect::<Vec<_>>()
            .join("-");
        symbols.zeroize();
        Zeroizing::new(text)
    }

    /// The key typed: case, dashes and spaces aside, `O` for `0`, `I` and
    /// `L` for `1`.
    pub fn parse(typed: &str) -> Option<Self> {
        let mut bits: u128 = 0;
        let mut count = 0;
        for c in typed.chars().filter(|c| !matches!(c, '-' | ' ')) {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            let value = ALPHABET.iter().position(|&a| char::from(a) == c)? as u128;
            if count == 0 && value > 7 {
                return None;
            }
            bits = (bits << 5) | value;
            count += 1;
        }
        (count == 26).then(|| Self(bits.to_be_bytes()))
    }

    /// What wraps the data key with it.
    pub fn kek(&self) -> Key {
        let mut padded = [0u8; KEY_LEN];
        padded[..16].copy_from_slice(&self.0);
        let key = Key::from_bytes(padded).derive("rustine/v1/recovery-kek");
        padded.zeroize();
        key
    }
}

impl Drop for RecoveryKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for RecoveryKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecoveryKey(…)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cheap costs, for tests: the real ones take a second.
    const LIGHT: KdfParams = KdfParams {
        version: 1,
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
    };

    #[test]
    fn a_password_makes_two_keys_that_say_nothing_of_each_other() {
        let salt = [1u8; SALT_LEN];
        let master = MasterKey::derive("un long mot de passe", &salt, LIGHT).unwrap();
        let again = MasterKey::derive("un long mot de passe", &salt, LIGHT).unwrap();
        assert_eq!(master.auth_proof(), again.auth_proof());
        assert_eq!(master.kek().expose(), again.kek().expose());
        assert_ne!(
            master.auth_proof().as_bytes(),
            URL_SAFE_NO_PAD.encode(master.kek().expose()).as_bytes()
        );
        // Another password, another salt: other keys.
        let other = MasterKey::derive("un autre mot de passe", &salt, LIGHT).unwrap();
        assert_ne!(master.auth_proof(), other.auth_proof());
        let salted = MasterKey::derive("un long mot de passe", &[2u8; SALT_LEN], LIGHT).unwrap();
        assert_ne!(master.auth_proof(), salted.auth_proof());
        assert_eq!(
            MasterKey::derive("x", &[0u8; 15], LIGHT).map(|_| ()),
            Err(KdfError::Salt)
        );
    }

    #[test]
    fn a_password_is_the_same_however_its_letters_were_typed() {
        let salt = [3u8; SALT_LEN];
        // "é" as one letter, or as "e" and its accent.
        let composed = MasterKey::derive("caf\u{e9} au lait", &salt, LIGHT).unwrap();
        let decomposed = MasterKey::derive("cafe\u{301} au lait", &salt, LIGHT).unwrap();
        assert_eq!(composed.auth_proof(), decomposed.auth_proof());
    }

    /// What every implementation must give for the same password: the
    /// website's, in a browser, too.
    #[test]
    fn known_answers() {
        let master = MasterKey::derive("correct horse battery", &[7u8; SALT_LEN], LIGHT).unwrap();
        assert_eq!(
            master.auth_proof(),
            "8EgRY-dKvChXGDEUMD_HgvwBTLnPz71RhBEQSjsI9XE"
        );
    }

    #[test]
    fn the_data_key_opens_for_its_account_with_its_wrapper_only() {
        let master = MasterKey::derive("un long mot de passe", &[1u8; SALT_LEN], LIGHT).unwrap();
        let dek = Dek::from_bytes([9u8; KEY_LEN]);
        let wrapped = dek.wrap(&master.kek(), "lea", [4u8; NONCE_LEN]);
        let opened = Dek::unwrap(&master.kek(), "lea", &wrapped).unwrap();
        assert_eq!(opened.key().expose(), dek.key().expose());
        assert!(Dek::unwrap(&master.kek(), "tom", &wrapped).is_err());
        let other = MasterKey::derive("un autre mot de passe", &[1u8; SALT_LEN], LIGHT).unwrap();
        assert!(Dek::unwrap(&other.kek(), "lea", &wrapped).is_err());
        // A new password wraps the same data key.
        let rewrapped = opened.wrap(&other.kek(), "lea", [5u8; NONCE_LEN]);
        assert_eq!(
            Dek::unwrap(&other.kek(), "lea", &rewrapped)
                .unwrap()
                .key()
                .expose(),
            dek.key().expose()
        );
    }

    #[test]
    fn a_recovery_key_is_written_and_read_back() {
        let key = RecoveryKey::from_bytes([0xa5; 16]);
        let shown = key.display();
        assert_eq!(shown.len(), 26 + 6);
        assert_eq!(shown.matches('-').count(), 6);
        let typed = shown.to_lowercase().replace('-', " ");
        let read = RecoveryKey::parse(&typed).unwrap();
        assert_eq!(read.kek().expose(), key.kek().expose());
        // Mistakes people make are taken: O for 0, I and L for 1.
        let all_ones = RecoveryKey::from_bytes([0xff; 16]);
        assert_eq!(
            all_ones.display().as_str(),
            "7ZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZ"
        );
        let zeros = RecoveryKey::from_bytes([0; 16]);
        assert!(RecoveryKey::parse(&zeros.display().replace('0', "O")).is_some());
        // Too short, too long, a letter that is none: no.
        assert!(RecoveryKey::parse("7ZZZ-ZZZZ").is_none());
        assert!(RecoveryKey::parse(&format!("{}Z", all_ones.display().as_str())).is_none());
        assert!(RecoveryKey::parse("8ZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZ").is_none());
        assert!(RecoveryKey::parse("UZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZ").is_none());
        // A data key wrapped by it opens with it.
        let dek = Dek::from_bytes([3u8; KEY_LEN]);
        let wrapped = dek.wrap(&key.kek(), "lea", [6u8; NONCE_LEN]);
        assert!(Dek::unwrap(&read.kek(), "lea", &wrapped).is_ok());
    }

    #[test]
    fn a_server_asking_less_is_refused() {
        assert!(KdfParams::V1.strong_enough());
        assert!(!LIGHT.strong_enough());
        let more = KdfParams {
            memory_kib: 128 * 1024,
            ..KdfParams::V1
        };
        assert!(more.strong_enough());
        let absurd = KdfParams {
            memory_kib: u32::MAX,
            ..KdfParams::V1
        };
        assert!(!absurd.strong_enough());
    }

    #[test]
    fn nothing_secret_is_printed() {
        let master = MasterKey::derive("secret", &[1u8; SALT_LEN], LIGHT).unwrap();
        assert_eq!(format!("{master:?}"), "MasterKey(…)");
        assert_eq!(format!("{:?}", Dek::from_bytes([1; 32])), "Dek(…)");
        assert_eq!(
            format!("{:?}", RecoveryKey::from_bytes([1; 16])),
            "RecoveryKey(…)"
        );
    }
}
