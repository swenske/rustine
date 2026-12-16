//! Who a server is: each has an Ed25519 key of its own (its instance key,
//! which federation will sign with too), proves it holds it by signing a
//! challenge a game draws (`GET /api/v1/identity?challenge=`), and may
//! rotate it, the old key signing the new. A directory of instances signs
//! each entry it lists (handle, address, key, until when) and the list
//! itself, which says the keys it revoked; games carry the directory's
//! public keys (`RUSTINE_DIRECTORY_KEYS`), as they carry those of updates
//! (other keys: a key signs one thing).
//!
//! What a game makes of all that is [`judge`]: an official server, one
//! that is not in the directory (usable, said so), one whose key changed
//! since the last time, one that is not who the directory says. Each
//! signature says what it is for: its message starts with its context
//! (`rustine/<purpose>/v1`), then each field with its length.
//!
//! No I/O: keys and randomness come from whoever calls.

use aws_lc_rs::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};

/// Bytes of a challenge.
pub const CHALLENGE_LEN: usize = 32;
/// How long a directory's list holds, and each of its entries.
pub const LIST_DAYS: i64 = 7;
pub const ENTRY_DAYS: i64 = 90;
/// How old a proof may be: the challenge makes it fresh, the time is said.
pub const PROOF_SKEW_S: i64 = 10 * 60;

const PROOF: &str = "rustine/instance-proof/v1";
const ROTATION: &str = "rustine/key-rotation/v1";
const LISTING: &str = "rustine/directory-listing/v1";
const ENTRY: &str = "rustine/directory-entry/v1";
const LIST: &str = "rustine/directory/v1";

/// A server's proof that it holds its key, for a game's challenge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceProof {
    /// Where it says it is reached, without a trailing slash.
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    /// Its key, base64url.
    pub key: String,
    pub at: i64,
    pub signature: String,
    /// Its earlier keys, each signing the next, the oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rotations: Vec<Rotation>,
}

/// A key giving way to another, signed by the one that goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rotation {
    pub from: String,
    pub to: String,
    pub at: i64,
    pub signature: String,
}

/// What an instance gives a directory to be listed with its key: its
/// address and handle, signed by that key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListingProof {
    pub url: String,
    pub handle: String,
    pub key: String,
    pub at: i64,
    pub signature: String,
}

/// An instance, as a directory vouches for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub handle: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub description: String,
    /// Its key; none for one listed before keys, vouched for by its
    /// address alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub not_after: i64,
}

/// An entry and the directory's signature of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedEntry {
    pub entry: Entry,
    pub signature: String,
}

/// What a directory lists, and the keys it revoked.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DirectoryList {
    pub issued_at: i64,
    pub expires_at: i64,
    pub entries: Vec<SignedEntry>,
    #[serde(default)]
    pub revoked: Vec<String>,
}

/// A directory's list as served (`GET /directory/v1/signed`): its JSON
/// text as signed, which key signed it, the signature. The text is
/// checked before it is read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedDirectory {
    pub list: String,
    pub key: String,
    pub signature: String,
}

/// A message to sign: its context, then each field with its length.
fn message(context: &str, fields: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(64 + fields.iter().map(|f| f.len() + 4).sum::<usize>());
    out.extend_from_slice(context.as_bytes());
    out.push(0);
    for field in fields {
        let len = u32::try_from(field.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(field);
    }
    out
}

fn proof_message(url: &str, handle: Option<&str>, key: &str, challenge: &[u8], at: i64) -> Vec<u8> {
    message(
        PROOF,
        &[
            url.as_bytes(),
            handle.unwrap_or_default().as_bytes(),
            key.as_bytes(),
            challenge,
            &at.to_be_bytes(),
        ],
    )
}

fn rotation_message(from: &str, to: &str, at: i64) -> Vec<u8> {
    message(
        ROTATION,
        &[from.as_bytes(), to.as_bytes(), &at.to_be_bytes()],
    )
}

fn listing_message(url: &str, handle: &str, key: &str, at: i64) -> Vec<u8> {
    message(
        LISTING,
        &[
            url.as_bytes(),
            handle.as_bytes(),
            key.as_bytes(),
            &at.to_be_bytes(),
        ],
    )
}

fn entry_message(entry: &Entry) -> Vec<u8> {
    message(
        ENTRY,
        &[
            entry.handle.as_bytes(),
            entry.name.as_bytes(),
            entry.url.as_bytes(),
            entry.description.as_bytes(),
            entry.key.as_deref().unwrap_or_default().as_bytes(),
            &entry.not_after.to_be_bytes(),
        ],
    )
}

fn list_message(list: &str) -> Vec<u8> {
    message(LIST, &[list.as_bytes()])
}

/// A secret Ed25519 key: its seed of 32 bytes.
pub struct Signer(Ed25519KeyPair);

impl Signer {
    pub fn from_seed(seed: &[u8; 32]) -> Option<Self> {
        Ed25519KeyPair::from_seed_unchecked(seed).ok().map(Self)
    }

    /// Its public key, base64url.
    pub fn key(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.0.public_key().as_ref())
    }

    fn sign(&self, message: &[u8]) -> String {
        URL_SAFE_NO_PAD.encode(self.0.sign(message).as_ref())
    }

    /// Its proof, as the server at `url` (`handle`), for `challenge`.
    pub fn prove(
        &self,
        url: &str,
        handle: Option<&str>,
        challenge: &[u8],
        at: i64,
    ) -> InstanceProof {
        let key = self.key();
        InstanceProof {
            signature: self.sign(&proof_message(url, handle, &key, challenge, at)),
            url: url.to_string(),
            handle: handle.map(str::to_string),
            key,
            at,
            rotations: Vec::new(),
        }
    }

    /// This key, giving way to `next`.
    pub fn rotate_to(&self, next: &str, at: i64) -> Rotation {
        let from = self.key();
        Rotation {
            signature: self.sign(&rotation_message(&from, next, at)),
            from,
            to: next.to_string(),
            at,
        }
    }

    /// What its instance gives a directory to be listed.
    pub fn listing(&self, url: &str, handle: &str, at: i64) -> ListingProof {
        let key = self.key();
        ListingProof {
            signature: self.sign(&listing_message(url, handle, &key, at)),
            url: url.to_string(),
            handle: handle.to_string(),
            key,
            at,
        }
    }

    /// As a directory: vouches for `entry`.
    pub fn vouch(&self, entry: Entry) -> SignedEntry {
        SignedEntry {
            signature: self.sign(&entry_message(&entry)),
            entry,
        }
    }

    /// As a directory: its list, signed.
    pub fn sign_list(&self, list: &DirectoryList) -> SignedDirectory {
        let text = serde_json::to_string(list).unwrap_or_default();
        SignedDirectory {
            signature: self.sign(&list_message(&text)),
            key: self.key(),
            list: text,
        }
    }
}

/// Whether `signature` is `key`'s over `message`.
fn verify(key: &str, message: &[u8], signature: &str) -> bool {
    let (Ok(key), Ok(signature)) = (
        URL_SAFE_NO_PAD.decode(key),
        URL_SAFE_NO_PAD.decode(signature),
    ) else {
        return false;
    };
    key.len() == 32
        && UnparsedPublicKey::new(&ED25519, key)
            .verify(message, &signature)
            .is_ok()
}

impl InstanceProof {
    /// Whether it proves its key for `challenge`, at about `now`.
    pub fn holds(&self, challenge: &[u8], now: i64) -> bool {
        (now - self.at).abs() <= PROOF_SKEW_S
            && verify(
                &self.key,
                &proof_message(
                    &self.url,
                    self.handle.as_deref(),
                    &self.key,
                    challenge,
                    self.at,
                ),
                &self.signature,
            )
    }

    /// Whether its rotations lead from `earlier` to its key, each signed
    /// by the key that went.
    pub fn descends_from(&self, earlier: &str) -> bool {
        let mut key = earlier;
        if key == self.key {
            return true;
        }
        for rotation in &self.rotations {
            if rotation.from == key
                && verify(
                    &rotation.from,
                    &rotation_message(&rotation.from, &rotation.to, rotation.at),
                    &rotation.signature,
                )
            {
                key = &rotation.to;
                if key == self.key {
                    return true;
                }
            }
        }
        false
    }
}

impl ListingProof {
    /// Whether its key signed it.
    pub fn holds(&self) -> bool {
        verify(
            &self.key,
            &listing_message(&self.url, &self.handle, &self.key, self.at),
            &self.signature,
        )
    }
}

impl SignedDirectory {
    /// The list, if one of `trusted` signed it, it is not over at `now`,
    /// and only with the entries it vouched for that hold.
    pub fn open(&self, trusted: &[&str], now: i64) -> Option<DirectoryList> {
        if !trusted.contains(&self.key.as_str())
            || !verify(&self.key, &list_message(&self.list), &self.signature)
        {
            return None;
        }
        let mut list: DirectoryList = serde_json::from_str(&self.list).ok()?;
        if list.expires_at < now {
            return None;
        }
        let key = &self.key;
        list.entries.retain(|signed| {
            signed.entry.not_after >= now
                && verify(key, &entry_message(&signed.entry), &signed.signature)
        });
        Some(list)
    }
}

/// What a game makes of a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// In the directory, with the key it holds: `handle`.
    Official { handle: String },
    /// In the directory, listed before keys: vouched for by its address.
    Listed { handle: String },
    /// Not in the directory (typed, on the local network): usable, said
    /// so. `first`: never met before; its key is now remembered.
    Unofficial { first: bool },
    /// Not in the directory, and its key is not the one remembered, nor
    /// one it rotated to.
    KeyChanged,
    /// Not who the directory says, or a key the directory revoked.
    Impostor,
    /// A server that proves nothing (older than identities).
    Unverified,
}

/// What a game makes of the server it reached at `url`: its proof for
/// `challenge` (none from a server older than identities), what the
/// directory vouches for, if one was read, the key remembered of it.
pub fn judge(
    url: &str,
    proof: Option<&InstanceProof>,
    challenge: &[u8],
    directory: Option<&DirectoryList>,
    remembered: Option<&str>,
    now: i64,
) -> Standing {
    let url = url.trim_end_matches('/').to_ascii_lowercase();
    let listed = directory.and_then(|list| {
        list.entries.iter().find(|signed| {
            signed
                .entry
                .url
                .trim_end_matches('/')
                .eq_ignore_ascii_case(&url)
        })
    });
    let revoked = |key: &str| directory.is_some_and(|list| list.revoked.iter().any(|k| k == key));
    let Some(proof) = proof else {
        // Listed with a key, yet proving nothing: not that server.
        return match listed {
            Some(signed) if signed.entry.key.is_some() => Standing::Impostor,
            Some(signed) => Standing::Listed {
                handle: signed.entry.handle.clone(),
            },
            None => Standing::Unverified,
        };
    };
    if !proof.holds(challenge, now) || revoked(&proof.key) {
        return Standing::Impostor;
    }
    if let Some(signed) = listed {
        // At an address the directory lists, the proof is for that
        // address. Elsewhere (by its address on a local network, say), the
        // key alone is remembered.
        if !proof.url.trim_end_matches('/').eq_ignore_ascii_case(&url) {
            return Standing::Impostor;
        }
        return match &signed.entry.key {
            Some(key) if proof.descends_from(key) => Standing::Official {
                handle: signed.entry.handle.clone(),
            },
            Some(_) => Standing::Impostor,
            None => Standing::Listed {
                handle: signed.entry.handle.clone(),
            },
        };
    }
    match remembered {
        None => Standing::Unofficial { first: true },
        Some(key) if proof.descends_from(key) => Standing::Unofficial { first: false },
        Some(_) => Standing::KeyChanged,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;
    const URL: &str = "https://velo.example.org";

    fn signer(byte: u8) -> Signer {
        Signer::from_seed(&[byte; 32]).unwrap()
    }

    fn directory(entry_key: Option<String>, revoked: Vec<String>) -> (SignedDirectory, Signer) {
        let directory = signer(9);
        let entry = Entry {
            handle: "velo".into(),
            name: "Vélo".into(),
            url: URL.into(),
            description: String::new(),
            key: entry_key,
            not_after: NOW + 3600,
        };
        let list = DirectoryList {
            issued_at: NOW,
            expires_at: NOW + 3600,
            entries: vec![directory.vouch(entry)],
            revoked,
        };
        (directory.sign_list(&list), directory)
    }

    #[test]
    fn a_proof_holds_for_its_challenge_only() {
        let server = signer(1);
        let proof = server.prove(URL, Some("velo"), b"challenge", NOW);
        assert!(proof.holds(b"challenge", NOW + 5));
        assert!(!proof.holds(b"another", NOW));
        assert!(!proof.holds(b"challenge", NOW + PROOF_SKEW_S + 1));
        let mut moved = proof.clone();
        moved.url = "https://elsewhere.example.org".into();
        assert!(!moved.holds(b"challenge", NOW));
        let mut renamed = proof.clone();
        renamed.handle = Some("other".into());
        assert!(!renamed.holds(b"challenge", NOW));
        let mut claimed = proof;
        claimed.key = signer(2).key();
        assert!(!claimed.holds(b"challenge", NOW));
    }

    #[test]
    fn a_directory_vouches_for_its_entries_and_its_list() {
        let (signed, directory) = directory(Some(signer(1).key()), vec![]);
        let trusted = directory.key();
        let list = signed.open(&[&trusted], NOW).unwrap();
        assert_eq!(list.entries.len(), 1);
        // Another key, an old list, a changed text: nothing.
        assert!(signed.open(&[&signer(8).key()], NOW).is_none());
        assert!(signed.open(&[&trusted], NOW + 3601).is_none());
        let mut changed = signed.clone();
        changed.list = changed.list.replace("Vélo", "Velo");
        assert!(changed.open(&[&trusted], NOW).is_none());
        // An entry it did not vouch for is left out.
        let mut forged: DirectoryList = serde_json::from_str(&signed.list).unwrap();
        forged.entries[0].entry.url = "https://evil.example.org".into();
        let resigned = directory.sign_list(&forged);
        assert!(resigned.open(&[&trusted], NOW).unwrap().entries.is_empty());
    }

    #[test]
    fn what_a_game_makes_of_a_server() {
        let server = signer(1);
        let challenge = b"c";
        let proof = server.prove(URL, Some("velo"), challenge, NOW);
        let (signed, directory_key) = directory(Some(server.key()), vec![]);
        let list = signed.open(&[&directory_key.key()], NOW).unwrap();
        // Listed with its key: official.
        assert_eq!(
            judge(URL, Some(&proof), challenge, Some(&list), None, NOW),
            Standing::Official {
                handle: "velo".into()
            }
        );
        // Someone else at that address: an impostor, proving or not.
        let other = signer(2).prove(URL, Some("velo"), challenge, NOW);
        assert_eq!(
            judge(URL, Some(&other), challenge, Some(&list), None, NOW),
            Standing::Impostor
        );
        assert_eq!(
            judge(URL, None, challenge, Some(&list), None, NOW),
            Standing::Impostor
        );
        // A proof for another challenge: no; at the listed address, a
        // proof for another one: no.
        assert_eq!(
            judge(URL, Some(&proof), b"d", Some(&list), None, NOW),
            Standing::Impostor
        );
        let elsewhere = server.prove("https://other.example.org", Some("velo"), challenge, NOW);
        assert_eq!(
            judge(URL, Some(&elsewhere), challenge, Some(&list), None, NOW),
            Standing::Impostor
        );
        // Reached at another address (its address on a local network):
        // not listed there, its key remembered.
        assert_eq!(
            judge(
                "http://192.168.1.20:7425",
                Some(&proof),
                challenge,
                Some(&list),
                None,
                NOW
            ),
            Standing::Unofficial { first: true }
        );
        // Not listed: unofficial, remembered; a key changed is said.
        assert_eq!(
            judge(URL, Some(&proof), challenge, None, None, NOW),
            Standing::Unofficial { first: true }
        );
        assert_eq!(
            judge(URL, Some(&proof), challenge, None, Some(&server.key()), NOW),
            Standing::Unofficial { first: false }
        );
        assert_eq!(
            judge(
                URL,
                Some(&proof),
                challenge,
                None,
                Some(&signer(3).key()),
                NOW
            ),
            Standing::KeyChanged
        );
        // An older server proves nothing.
        assert_eq!(
            judge(URL, None, challenge, None, None, NOW),
            Standing::Unverified
        );
        // Listed before keys: vouched for by its address.
        let (old, directory_key) = directory(None, vec![]);
        let old = old.open(&[&directory_key.key()], NOW).unwrap();
        assert_eq!(
            judge(URL, None, challenge, Some(&old), None, NOW),
            Standing::Listed {
                handle: "velo".into()
            }
        );
        // A key the directory revoked: never.
        let (revoked, directory_key) = directory(None, vec![server.key()]);
        let revoked = revoked.open(&[&directory_key.key()], NOW).unwrap();
        assert_eq!(
            judge(URL, Some(&proof), challenge, Some(&revoked), None, NOW),
            Standing::Impostor
        );
    }

    #[test]
    fn a_key_rotated_by_the_old_one_is_still_the_server() {
        let (old, new) = (signer(1), signer(2));
        let mut proof = new.prove(URL, None, b"c", NOW);
        proof.rotations.push(old.rotate_to(&new.key(), NOW - 10));
        assert!(proof.descends_from(&old.key()));
        assert_eq!(
            judge(URL, Some(&proof), b"c", None, Some(&old.key()), NOW),
            Standing::Unofficial { first: false }
        );
        // A rotation the old key did not sign leads nowhere.
        let mut forged = new.prove(URL, None, b"c", NOW);
        forged.rotations.push(new.rotate_to(&new.key(), NOW));
        forged.rotations[0].from = old.key();
        assert!(!forged.descends_from(&old.key()));
        assert_eq!(
            judge(URL, Some(&forged), b"c", None, Some(&old.key()), NOW),
            Standing::KeyChanged
        );
        // Listed under the old key, rotated since: still official.
        let (signed, directory_key) = directory(Some(old.key()), vec![]);
        let list = signed.open(&[&directory_key.key()], NOW).unwrap();
        assert_eq!(
            judge(URL, Some(&proof), b"c", Some(&list), None, NOW),
            Standing::Official {
                handle: "velo".into()
            }
        );
    }

    #[test]
    fn a_listing_is_signed_by_the_key_it_lists() {
        let server = signer(1);
        let listing = server.listing(URL, "velo", NOW);
        assert!(listing.holds());
        let mut other = listing.clone();
        other.key = signer(2).key();
        assert!(!other.holds());
        let mut moved = listing;
        moved.url = "https://evil.example.org".into();
        assert!(!moved.holds());
    }

    #[test]
    fn messages_say_their_purpose_and_their_fields_whole() {
        // "ab" + "c" is not "a" + "bc".
        assert_ne!(message("x", &[b"ab", b"c"]), message("x", &[b"a", b"bc"]));
        assert_ne!(message("x", &[b"a"]), message("y", &[b"a"]));
    }
}
