//! Web Push, as a server sends it and a phone opens it (`rustine_push`):
//! a message encrypted for one subscription (RFC 8291, in the
//! `aes128gcm` coding of RFC 8188), which the push service that carries
//! it cannot read, and the server's word that it is the one the
//! subscription was made for (VAPID, RFC 8292). No I/O: whoever sends
//! does the sending.
//!
//! A subscription is the phone's: a key pair (P-256) and a secret of 16
//! bytes ([`Keys`]), which never leave it but for the public key and the
//! secret, given to the server once. The server keeps a key pair of its
//! own ([`Vapid`]), whose public key the phone subscribes with: a push
//! service takes messages for that subscription only from who signs with
//! it.

use aws_lc_rs::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::agreement::{self, ECDH_P256, PrivateKey, UnparsedPublicKey};
use aws_lc_rs::encoding::{AsBigEndian, EcPrivateKeyBin};
use aws_lc_rs::hkdf::{self, HKDF_SHA256, KeyType, Salt};
use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use zeroize::Zeroizing;

/// A P-256 public key as subscriptions carry it: its point, uncompressed.
pub const PUBLIC_KEY_LEN: usize = 65;
/// A P-256 private key.
pub const PRIVATE_KEY_LEN: usize = 32;
/// A subscription's secret.
pub const AUTH_LEN: usize = 16;
const SALT_LEN: usize = 16;
const TAG_LEN: usize = 16;
/// What comes before the ciphertext: the salt, the record's size, the
/// length of the sender's key, that key.
const HEADER_LEN: usize = SALT_LEN + 4 + 1 + PUBLIC_KEY_LEN;
/// The record's size every message says: the whole of what a push service
/// takes, 4096 bytes.
const RECORD_SIZE: u32 = 4096;
/// The longest message: with its header, its padding mark and its tag,
/// what a push service takes (RFC 8030: 4096 bytes at least).
pub const MAX_MESSAGE: usize = RECORD_SIZE as usize - HEADER_LEN - TAG_LEN - 1;
/// The mark that ends the last record's text (RFC 8188).
const LAST_RECORD: u8 = 2;

/// Why nothing came of it: never what was being read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// A key that is none, or of the wrong length.
    Key,
    /// A message too long to send, or one that does not open: not for
    /// these keys, cut, or changed on its way.
    Message,
    /// The system's cryptography gave up.
    Internal,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Key => "not a key of a subscription",
            Self::Message => "not a message for this subscription",
            Self::Internal => "the cryptography failed",
        })
    }
}

impl std::error::Error for Error {}

/// As subscriptions and VAPID write bytes: base64url, without padding.
pub fn encoded(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Bytes written so; padding at the end is let go.
pub fn decoded(text: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(text.trim().trim_end_matches('='))
        .ok()
}

/// How many bytes HKDF is asked for.
struct Len(usize);

impl KeyType for Len {
    fn len(&self) -> usize {
        self.0
    }
}

fn expand(prk: &hkdf::Prk, info: &[u8], out: &mut [u8]) -> Result<(), Error> {
    prk.expand(&[info], Len(out.len()))
        .and_then(|okm| okm.fill(out))
        .map_err(|_| Error::Internal)
}

/// The key and the nonce of a message (RFC 8291, 3.4), from what the two
/// key pairs agree on (`shared`), the subscription's secret, both public
/// keys and the message's salt.
fn content_keys(
    shared: &[u8],
    auth: &[u8],
    ua_public: &[u8],
    as_public: &[u8],
    salt: &[u8],
) -> Result<(Zeroizing<[u8; 16]>, [u8; 12]), Error> {
    let mut info = Vec::with_capacity(14 + 2 * PUBLIC_KEY_LEN);
    info.extend_from_slice(b"WebPush: info\0");
    info.extend_from_slice(ua_public);
    info.extend_from_slice(as_public);
    let mut ikm = Zeroizing::new([0u8; 32]);
    expand(
        &Salt::new(HKDF_SHA256, auth).extract(shared),
        &info,
        &mut *ikm,
    )?;
    let prk = Salt::new(HKDF_SHA256, salt).extract(&*ikm);
    let mut key = Zeroizing::new([0u8; 16]);
    let mut nonce = [0u8; 12];
    expand(&prk, b"Content-Encoding: aes128gcm\0", &mut *key)?;
    expand(&prk, b"Content-Encoding: nonce\0", &mut nonce)?;
    Ok((key, nonce))
}

fn agreed(private: &PrivateKey, public: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
    if public.len() != PUBLIC_KEY_LEN {
        return Err(Error::Key);
    }
    let peer = UnparsedPublicKey::new(&ECDH_P256, public);
    agreement::agree(private, peer, Error::Key, |shared| {
        Ok(Zeroizing::new(shared.to_vec()))
    })
}

fn public_of(private: &PrivateKey) -> Result<[u8; PUBLIC_KEY_LEN], Error> {
    let public = private.compute_public_key().map_err(|_| Error::Internal)?;
    public.as_ref().try_into().map_err(|_| Error::Internal)
}

/// A subscription's keys, the phone's: what messages are encrypted for.
pub struct Keys {
    private: PrivateKey,
    public: [u8; PUBLIC_KEY_LEN],
    auth: [u8; AUTH_LEN],
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Keys(…)")
    }
}

impl Keys {
    /// New keys, drawn here.
    pub fn generate() -> Result<Self, Error> {
        let private = PrivateKey::generate(&ECDH_P256).map_err(|_| Error::Internal)?;
        let mut auth = [0u8; AUTH_LEN];
        SystemRandom::new()
            .fill(&mut auth)
            .map_err(|_| Error::Internal)?;
        let public = public_of(&private)?;
        Ok(Self {
            private,
            public,
            auth,
        })
    }

    /// Keys kept before: the private key and the secret, as [`Keys::kept`]
    /// wrote them.
    pub fn from_kept(kept: &str) -> Result<Self, Error> {
        let (private, auth) = kept.split_once('.').ok_or(Error::Key)?;
        let private = Zeroizing::new(decoded(private).ok_or(Error::Key)?);
        let auth: [u8; AUTH_LEN] = decoded(auth)
            .and_then(|auth| auth.try_into().ok())
            .ok_or(Error::Key)?;
        Self::from_bytes(&private, &auth)
    }

    /// The same, from their bytes.
    pub fn from_bytes(private: &[u8], auth: &[u8; AUTH_LEN]) -> Result<Self, Error> {
        let private = PrivateKey::from_private_key(&ECDH_P256, private).map_err(|_| Error::Key)?;
        let public = public_of(&private)?;
        Ok(Self {
            private,
            public,
            auth: *auth,
        })
    }

    /// What the phone keeps of them, with its secrets: the private key
    /// and the secret, in a line.
    pub fn kept(&self) -> Result<Zeroizing<String>, Error> {
        let private: EcPrivateKeyBin<'_> =
            self.private.as_be_bytes().map_err(|_| Error::Internal)?;
        Ok(Zeroizing::new(format!(
            "{}.{}",
            encoded(private.as_ref()),
            encoded(&self.auth)
        )))
    }

    /// The public key a server encrypts for.
    pub fn public(&self) -> &[u8; PUBLIC_KEY_LEN] {
        &self.public
    }

    /// The secret given to the server with it.
    pub fn auth(&self) -> &[u8; AUTH_LEN] {
        &self.auth
    }

    /// Opens a message as a push service handed it on: the whole body the
    /// server sent.
    pub fn open(&self, body: &[u8]) -> Result<Vec<u8>, Error> {
        if body.len() < HEADER_LEN + TAG_LEN + 1 {
            return Err(Error::Message);
        }
        let (salt, rest) = body.split_at(SALT_LEN);
        let (size, rest) = rest.split_at(4);
        let (key_len, rest) = rest.split_at(1);
        let size = u32::from_be_bytes(size.try_into().map_err(|_| Error::Message)?) as usize;
        if usize::from(key_len[0]) != PUBLIC_KEY_LEN || rest.len() <= PUBLIC_KEY_LEN {
            return Err(Error::Message);
        }
        let (as_public, sealed) = rest.split_at(PUBLIC_KEY_LEN);
        // One record: a message is no longer than what a service takes.
        if sealed.len() > size || sealed.len() < TAG_LEN + 1 {
            return Err(Error::Message);
        }
        let shared = agreed(&self.private, as_public).map_err(|_| Error::Message)?;
        let (key, nonce) = content_keys(&shared, &self.auth, &self.public, as_public, salt)?;
        let key = UnboundKey::new(&AES_128_GCM, &*key).map_err(|_| Error::Internal)?;
        let mut text = sealed.to_vec();
        let opened = LessSafeKey::new(key)
            .open_in_place(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut text)
            .map_err(|_| Error::Message)?;
        // The text ends on the last record's mark, then zeros at most.
        let end = opened
            .iter()
            .rposition(|byte| *byte != 0)
            .filter(|at| opened[*at] == LAST_RECORD)
            .ok_or(Error::Message)?;
        Ok(opened[..end].to_vec())
    }
}

/// A message encrypted for the subscription whose public key is
/// `ua_public` and whose secret is `auth`: the body to send its push
/// service, `Content-Encoding: aes128gcm`.
pub fn seal(text: &[u8], ua_public: &[u8], auth: &[u8]) -> Result<Vec<u8>, Error> {
    let sender = PrivateKey::generate(&ECDH_P256).map_err(|_| Error::Internal)?;
    let mut salt = [0u8; SALT_LEN];
    SystemRandom::new()
        .fill(&mut salt)
        .map_err(|_| Error::Internal)?;
    seal_with(text, ua_public, auth, &sender, &salt)
}

/// The same, with the sender's key for this message and its salt: each
/// drawn anew for every message.
fn seal_with(
    text: &[u8],
    ua_public: &[u8],
    auth: &[u8],
    sender: &PrivateKey,
    salt: &[u8; SALT_LEN],
) -> Result<Vec<u8>, Error> {
    if text.len() > MAX_MESSAGE {
        return Err(Error::Message);
    }
    if auth.len() != AUTH_LEN {
        return Err(Error::Key);
    }
    let as_public = public_of(sender)?;
    let shared = agreed(sender, ua_public)?;
    let (key, nonce) = content_keys(&shared, auth, ua_public, &as_public, salt)?;
    let key = UnboundKey::new(&AES_128_GCM, &*key).map_err(|_| Error::Internal)?;
    let mut sealed = Vec::with_capacity(text.len() + 1 + TAG_LEN);
    sealed.extend_from_slice(text);
    sealed.push(LAST_RECORD);
    LessSafeKey::new(key)
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::empty(),
            &mut sealed,
        )
        .map_err(|_| Error::Internal)?;
    let mut body = Vec::with_capacity(HEADER_LEN + sealed.len());
    body.extend_from_slice(salt);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(PUBLIC_KEY_LEN as u8);
    body.extend_from_slice(&as_public);
    body.extend_from_slice(&sealed);
    Ok(body)
}

/// A server's own key pair (VAPID): phones subscribe with its public key,
/// and a push service takes messages for them only from who signs with
/// it.
pub struct Vapid {
    pair: EcdsaKeyPair,
}

impl std::fmt::Debug for Vapid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Vapid(…)")
    }
}

impl Vapid {
    /// A new key pair, as it is to be kept (PKCS #8): a secret.
    pub fn generate() -> Result<Zeroizing<Vec<u8>>, Error> {
        EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
            .map(|document| Zeroizing::new(document.as_ref().to_vec()))
            .map_err(|_| Error::Internal)
    }

    /// The key pair kept so.
    pub fn from_kept(pkcs8: &[u8]) -> Result<Self, Error> {
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8)
            .map(|pair| Self { pair })
            .map_err(|_| Error::Key)
    }

    /// Its public key, as phones are given it and as its header says it.
    pub fn public(&self) -> String {
        encoded(self.pair.public_key().as_ref())
    }

    /// The `Authorization` header of a message to the push service at
    /// `audience` (its origin, `https://fcm.googleapis.com`), good until
    /// `expires` (Unix time, a day ahead at most), from the server whose
    /// contact is `subject` (a `mailto:` or an `https:` address).
    pub fn authorization(
        &self,
        audience: &str,
        subject: &str,
        expires: i64,
    ) -> Result<String, Error> {
        let json = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
        let header = encoded(br#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = encoded(
            format!(
                r#"{{"aud":"{}","exp":{expires},"sub":"{}"}}"#,
                json(audience),
                json(subject)
            )
            .as_bytes(),
        );
        let signed = format!("{header}.{claims}");
        let signature = self
            .pair
            .sign(&SystemRandom::new(), signed.as_bytes())
            .map_err(|_| Error::Internal)?;
        Ok(format!(
            "vapid t={signed}.{}, k={}",
            encoded(signature.as_ref()),
            self.public()
        ))
    }
}

#[cfg(test)]
mod tests {
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey as Verifier};

    use super::*;

    fn bytes(text: &str) -> Vec<u8> {
        decoded(text).unwrap()
    }

    /// The example of RFC 8291, appendix A.
    const TEXT: &str = "When I grow up, I want to be a watermelon";
    const AS_PRIVATE: &str = "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw";
    const UA_PRIVATE: &str = "q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94";
    const UA_PUBLIC: &str =
        "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
    const SALT: &str = "DGv6ra1nlYgDCS1FRnbzlw";
    const AUTH: &str = "BTBZMqHH6r4Tts7J_aSIgg";
    const BODY: &str = "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN";

    fn ua() -> Keys {
        let auth: [u8; AUTH_LEN] = bytes(AUTH).try_into().unwrap();
        Keys::from_bytes(&bytes(UA_PRIVATE), &auth).unwrap()
    }

    #[test]
    fn a_message_is_sealed_as_the_rfc_seals_it() {
        let sender = PrivateKey::from_private_key(&ECDH_P256, &bytes(AS_PRIVATE)).unwrap();
        let salt: [u8; SALT_LEN] = bytes(SALT).try_into().unwrap();
        let ua = ua();
        assert_eq!(encoded(ua.public()), UA_PUBLIC);
        let body = seal_with(TEXT.as_bytes(), ua.public(), ua.auth(), &sender, &salt).unwrap();
        assert_eq!(encoded(&body), BODY);
    }

    #[test]
    fn the_phone_opens_what_the_rfc_sealed() {
        assert_eq!(ua().open(&bytes(BODY)).unwrap(), TEXT.as_bytes());
    }

    #[test]
    fn a_message_goes_round_and_only_its_subscription_opens_it() {
        let keys = Keys::generate().unwrap();
        let text = "Léa a donné un bravo à « Sortie du soir »".as_bytes();
        let body = seal(text, keys.public(), keys.auth()).unwrap();
        assert_eq!(keys.open(&body).unwrap(), text);
        // Sealed anew each time: another key, another salt.
        assert_ne!(seal(text, keys.public(), keys.auth()).unwrap(), body);
        // Another phone's keys, the right keys with another secret, a
        // body cut or changed on its way: nothing opens.
        assert_eq!(Keys::generate().unwrap().open(&body), Err(Error::Message));
        let other = Keys {
            private: PrivateKey::from_private_key(
                &ECDH_P256,
                &bytes(keys.kept().unwrap().split('.').next().unwrap()),
            )
            .unwrap(),
            public: *keys.public(),
            auth: [7; AUTH_LEN],
        };
        assert_eq!(other.open(&body), Err(Error::Message));
        assert_eq!(keys.open(&body[..body.len() - 1]), Err(Error::Message));
        let mut changed = body.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(keys.open(&changed), Err(Error::Message));
        assert_eq!(keys.open(b"short"), Err(Error::Message));
        // The keys are kept and found again.
        let again = Keys::from_kept(&keys.kept().unwrap()).unwrap();
        assert_eq!(again.public(), keys.public());
        assert_eq!(again.open(&body).unwrap(), text);
        assert!(Keys::from_kept("nonsense").is_err());
    }

    #[test]
    fn a_message_is_as_long_as_a_service_takes_and_no_longer() {
        let keys = Keys::generate().unwrap();
        let longest = vec![b'x'; MAX_MESSAGE];
        let body = seal(&longest, keys.public(), keys.auth()).unwrap();
        assert_eq!(body.len(), RECORD_SIZE as usize);
        assert_eq!(keys.open(&body).unwrap(), longest);
        let too_long = vec![b'x'; MAX_MESSAGE + 1];
        assert_eq!(
            seal(&too_long, keys.public(), keys.auth()),
            Err(Error::Message)
        );
        // Keys that are none.
        assert_eq!(seal(b"x", &[4; 64], keys.auth()), Err(Error::Key));
        assert_eq!(seal(b"x", &[0; 65], keys.auth()), Err(Error::Key));
        assert_eq!(seal(b"x", keys.public(), &[1; 8]), Err(Error::Key));
    }

    #[test]
    fn the_server_signs_that_it_is_the_one_subscribed_to() {
        let kept = Vapid::generate().unwrap();
        let vapid = Vapid::from_kept(&kept).unwrap();
        let public = bytes(&vapid.public());
        assert_eq!((public.len(), public[0]), (PUBLIC_KEY_LEN, 4));
        let header = vapid
            .authorization(
                "https://fcm.googleapis.com",
                "https://rustine.example.org",
                1_800_000_000,
            )
            .unwrap();
        let (token, key) = header
            .strip_prefix("vapid t=")
            .and_then(|rest| rest.split_once(", k="))
            .unwrap();
        assert_eq!(key, vapid.public());
        let parts: Vec<&str> = token.split('.').collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(bytes(parts[0]), br#"{"typ":"JWT","alg":"ES256"}"#);
        assert_eq!(
            String::from_utf8(bytes(parts[1])).unwrap(),
            r#"{"aud":"https://fcm.googleapis.com","exp":1800000000,"sub":"https://rustine.example.org"}"#
        );
        // Signed by the key it names: what a push service checks.
        let signed = format!("{}.{}", parts[0], parts[1]);
        Verifier::new(&ECDSA_P256_SHA256_FIXED, &public)
            .verify(signed.as_bytes(), &bytes(parts[2]))
            .unwrap();
        // The same key pair once kept.
        assert_eq!(Vapid::from_kept(&kept).unwrap().public(), vapid.public());
        assert!(Vapid::from_kept(b"nonsense").is_err());
    }
}
