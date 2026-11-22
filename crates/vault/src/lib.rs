//! Rustine's sealed secrets, for the server and the game alike: what is
//! sealed with a key can only be read with it, and is known to be what was
//! sealed, for what it was sealed (its context, never stored with it).
//!
//! An envelope is versioned: `[1][1][nonce: 24 bytes][ciphertext and its
//! tag]`, the first byte its format, the second its cipher
//! (XChaCha20-Poly1305). Keys are made from keys with HKDF-SHA256, each
//! for one purpose; tags are HMAC-SHA256. Everything secret is wiped from
//! memory once dropped, and never printed.
//!
//! No I/O, no platform code: the randomness (nonces, keys) comes from
//! whoever calls, so that the same code runs in a browser.

use std::fmt;

pub mod password;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, Zeroizing};

/// Bytes of a key.
pub const KEY_LEN: usize = 32;
/// Bytes of a nonce: random ones never meet twice.
pub const NONCE_LEN: usize = 24;
/// Bytes a tag takes, and what an envelope adds to what it holds.
pub const TAG_LEN: usize = 16;
pub const OVERHEAD: usize = 2 + NONCE_LEN + TAG_LEN;

/// The envelope's format, and its cipher.
const FORMAT: u8 = 1;
const XCHACHA20_POLY1305: u8 = 1;

/// A secret key of 32 bytes.
#[derive(Clone)]
pub struct Key(Zeroizing<[u8; KEY_LEN]>);

impl Key {
    pub fn from_bytes(mut bytes: [u8; KEY_LEN]) -> Self {
        let key = Self(Zeroizing::new(bytes));
        bytes.zeroize();
        key
    }

    pub fn from_slice(bytes: &[u8]) -> Option<Self> {
        let bytes: [u8; KEY_LEN] = bytes.try_into().ok()?;
        Some(Self::from_bytes(bytes))
    }

    /// Its bytes, to keep it where it belongs.
    pub fn expose(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// The key made from this one for `purpose` (HKDF-SHA256): keys for two
    /// purposes say nothing of each other, nor of this one.
    pub fn derive(&self, purpose: &str) -> Key {
        let hkdf = Hkdf::<Sha256>::new(None, self.0.as_slice());
        let mut out = Zeroizing::new([0u8; KEY_LEN]);
        // 32 bytes are always within what HKDF-SHA256 gives.
        if hkdf.expand(purpose.as_bytes(), out.as_mut_slice()).is_err() {
            unreachable!("HKDF-SHA256 gives 32 bytes");
        }
        Key(out)
    }

    /// The HMAC-SHA256 of `message` under this key.
    pub fn tag(&self, message: &[u8]) -> [u8; 32] {
        let mut mac = match <Hmac<Sha256> as KeyInit>::new_from_slice(self.0.as_slice()) {
            Ok(mac) => mac,
            Err(_) => unreachable!("HMAC takes keys of any length"),
        };
        mac.update(message);
        mac.finalize().into_bytes().into()
    }

    /// Whether `tag` is `message`'s under this key, compared in constant
    /// time.
    pub fn verify_tag(&self, message: &[u8], tag: &[u8]) -> bool {
        bool::from(self.tag(message).as_slice().ct_eq(tag))
    }

    /// Seals `plain` for `context` (what it is, whose: never stored with
    /// it, given again to open it), with a nonce drawn at random.
    pub fn seal(&self, nonce: [u8; NONCE_LEN], context: &[u8], plain: &[u8]) -> Vec<u8> {
        let cipher = self.cipher();
        let sealed = match cipher.encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: plain,
                aad: context,
            },
        ) {
            Ok(sealed) => sealed,
            Err(_) => unreachable!("XChaCha20-Poly1305 seals anything that fits in memory"),
        };
        let mut envelope = Vec::with_capacity(OVERHEAD + plain.len());
        envelope.extend_from_slice(&[FORMAT, XCHACHA20_POLY1305]);
        envelope.extend_from_slice(&nonce);
        envelope.extend_from_slice(&sealed);
        envelope
    }

    /// What `envelope` holds, if it was sealed with this key for this
    /// `context`, and nobody changed a bit of it.
    pub fn open(&self, context: &[u8], envelope: &[u8]) -> Result<Zeroizing<Vec<u8>>, Unsealed> {
        let (head, rest) = envelope
            .split_first_chunk::<2>()
            .ok_or(Unsealed::NotAnEnvelope)?;
        if *head != [FORMAT, XCHACHA20_POLY1305] {
            return Err(Unsealed::UnknownFormat);
        }
        let (nonce, sealed) = rest
            .split_first_chunk::<NONCE_LEN>()
            .ok_or(Unsealed::NotAnEnvelope)?;
        if sealed.len() < TAG_LEN {
            return Err(Unsealed::NotAnEnvelope);
        }
        self.cipher()
            .decrypt(
                &XNonce::from(*nonce),
                Payload {
                    msg: sealed,
                    aad: context,
                },
            )
            .map(Zeroizing::new)
            .map_err(|_| Unsealed::Refused)
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        match <XChaCha20Poly1305 as KeyInit>::new_from_slice(self.0.as_slice()) {
            Ok(cipher) => cipher,
            Err(_) => unreachable!("the key has the cipher's length"),
        }
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(…)")
    }
}

/// Why an envelope did not open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsealed {
    /// Too short, or not one of ours.
    NotAnEnvelope,
    /// Of a format or a cipher this version does not know.
    UnknownFormat,
    /// Another key, another context, or changed since it was sealed.
    Refused,
}

impl fmt::Display for Unsealed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAnEnvelope => "not a sealed envelope",
            Self::UnknownFormat => "an envelope of an unknown format",
            Self::Refused => "the envelope does not open with this key and context",
        })
    }
}

impl std::error::Error for Unsealed {}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(byte: u8) -> Key {
        Key::from_bytes([byte; KEY_LEN])
    }

    #[test]
    fn what_is_sealed_opens_with_its_key_and_context_only() {
        let sealed = key(1).seal([7; NONCE_LEN], b"weight|42", b"72.5");
        assert_eq!(sealed.len(), OVERHEAD + 4);
        assert_eq!(&sealed[..2], &[1, 1]);
        assert_eq!(
            key(1).open(b"weight|42", &sealed).unwrap().as_slice(),
            b"72.5"
        );
        // Another key, another context: nothing.
        assert_eq!(key(2).open(b"weight|42", &sealed), Err(Unsealed::Refused));
        assert_eq!(key(1).open(b"weight|43", &sealed), Err(Unsealed::Refused));
        // A bit changed anywhere: nothing.
        for at in 2..sealed.len() {
            let mut changed = sealed.clone();
            changed[at] ^= 1;
            assert_eq!(key(1).open(b"weight|42", &changed), Err(Unsealed::Refused));
        }
        let mut later = sealed.clone();
        later[0] = 2;
        assert_eq!(
            key(1).open(b"weight|42", &later),
            Err(Unsealed::UnknownFormat)
        );
        assert_eq!(
            key(1).open(b"weight|42", &sealed[..OVERHEAD - 1]),
            Err(Unsealed::NotAnEnvelope)
        );
        assert_eq!(key(1).open(b"", &[]), Err(Unsealed::NotAnEnvelope));
    }

    #[test]
    fn nonces_make_each_envelope_its_own() {
        let a = key(1).seal([1; NONCE_LEN], b"c", b"same");
        let b = key(1).seal([2; NONCE_LEN], b"c", b"same");
        assert_ne!(a, b);
        assert_eq!(key(1).open(b"c", &b).unwrap().as_slice(), b"same");
    }

    #[test]
    fn keys_for_two_purposes_differ() {
        let root = key(9);
        let (a, b) = (root.derive("rustine/a/v1"), root.derive("rustine/b/v1"));
        assert_ne!(a.expose(), b.expose());
        assert_ne!(a.expose(), root.expose());
        assert_eq!(a.expose(), root.derive("rustine/a/v1").expose());
    }

    #[test]
    fn tags_are_checked_whole() {
        let tag = key(3).tag(b"ABCD-EFGH-JKMN");
        assert!(key(3).verify_tag(b"ABCD-EFGH-JKMN", &tag));
        assert!(!key(4).verify_tag(b"ABCD-EFGH-JKMN", &tag));
        assert!(!key(3).verify_tag(b"ABCD-EFGH-JKMM", &tag));
        assert!(!key(3).verify_tag(b"ABCD-EFGH-JKMN", &tag[..31]));
    }

    #[test]
    fn a_key_is_never_printed() {
        assert_eq!(format!("{:?}", key(5)), "Key(…)");
        assert!(Key::from_slice(&[1; 31]).is_none());
        assert!(Key::from_slice(&[1; 32]).is_some());
    }

    /// RFC 4231's first case: HMAC-SHA256 as everyone computes it.
    #[test]
    fn hmac_is_the_standard_one() {
        let key = Key::from_bytes({
            let mut bytes = [0u8; 32];
            bytes[..20].copy_from_slice(&[0x0b; 20]);
            bytes
        });
        // A key of 20 bytes padded with zeros is the same HMAC key.
        let expected = "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7";
        let hex: String = key
            .tag(b"Hi There")
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(hex, expected);
    }
}
