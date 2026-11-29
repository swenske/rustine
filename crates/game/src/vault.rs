//! The player's vault on their server (`rustine_net::vault`), as the game
//! keeps it: its data key drawn here, wrapped by the key the password
//! gives (`crate::proven`) and by a recovery key shown once; kept on this
//! computer with the other secrets (`crate::secrets`), so that a session
//! remembered opens it without the password; forgotten when the player
//! logs out. What it holds: the weight, which this computer keeps too (for
//! when it is offline), the vault's word winning when both have one.
//!
//! Rides are sealed in it too (`rustine_net::activity::ride_context`): the
//! game sends a ride's samples as they are, which the server reads once,
//! and sealed, which is all it keeps ([`seal_ride`]); it opens them again
//! to show a ride ([`open_ride`]), and seals those the server kept before
//! ([`reseal_old`]).
//!
//! Everything here talks to the server: it runs on the menus' threads.

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use rustine_net::activity::{Resealed, Samples, ride_context};
use rustine_net::vault::{
    Item, NewRecovery, NewVault, ProfileItem, PutItem, Rewrapped, Vault, item_context, kinds,
};
use rustine_vault::password::{Dek, RecoveryKey};
use rustine_vault::{KEY_LEN, Key, NONCE_LEN};
use tracing::{info, warn};
use zeroize::Zeroizing;

use crate::api::{ApiError, Client};
use crate::secrets;

/// The vault, open: its data key, and the revision of its profile.
#[derive(Clone)]
pub struct Open {
    pub dek: Arc<Dek>,
    pub username: String,
    pub profile_revision: i64,
}

impl std::fmt::Debug for Open {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Open")
            .field("username", &self.username)
            .field("profile_revision", &self.profile_revision)
            .finish_non_exhaustive()
    }
}

/// What opening the vault came to.
pub enum Outcome {
    /// Open; the weight it holds, if it holds one.
    Opened(Open, Option<f32>),
    /// Made just now: its recovery key, to be shown once.
    Created(Open, Zeroizing<String>),
    /// The password does not open it any more (it was reset): its recovery
    /// key is asked for.
    Locked,
    /// Nothing here opens it, or makes it: the password is to be given
    /// again.
    NeedsPassword,
    /// The server keeps no vault for this account.
    Nothing,
}

impl std::fmt::Debug for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Opened(..) => "Opened",
            Self::Created(..) => "Created",
            Self::Locked => "Locked",
            Self::NeedsPassword => "NeedsPassword",
            Self::Nothing => "Nothing",
        })
    }
}

/// Where this computer keeps the data key of `username`'s vault on
/// `server`.
pub fn key_of(server: &str, username: &str) -> String {
    format!("vault {} {}", server.trim_end_matches('/'), username)
}

fn random<const N: usize>() -> Result<[u8; N], ApiError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| ApiError::Network(e.to_string()))?;
    Ok(bytes)
}

fn wrap(dek: &Dek, kek: &Key, username: &str) -> Result<String, ApiError> {
    Ok(URL_SAFE_NO_PAD.encode(dek.wrap(kek, username, random::<NONCE_LEN>()?)))
}

fn unwrap(kek: &Key, username: &str, wrapped: &str) -> Option<Dek> {
    let bytes = URL_SAFE_NO_PAD.decode(wrapped).ok()?;
    Dek::unwrap(kek, username, &bytes).ok()
}

/// The data key kept on this computer, if one is.
fn held(server: &str, username: &str) -> Option<Dek> {
    let text = Zeroizing::new(secrets::get(&key_of(server, username))?);
    let bytes = Zeroizing::new(URL_SAFE_NO_PAD.decode(text.as_bytes()).ok()?);
    let bytes: [u8; KEY_LEN] = bytes.as_slice().try_into().ok()?;
    Some(Dek::from_bytes(bytes))
}

fn hold(server: &str, username: &str, dek: &Dek) {
    let text = Zeroizing::new(URL_SAFE_NO_PAD.encode(dek.key().expose()));
    secrets::set(&key_of(server, username), &text);
}

/// Forgets the data key this computer keeps: the player logged out.
pub fn forget(server: &str, username: &str) {
    secrets::delete(&key_of(server, username));
}

/// What the vault's profile says, and its revision (0: none yet). An item
/// that does not open with this key is no proof of anything here: read as
/// none.
fn profile(dek: &Dek, username: &str, items: &[Item]) -> (Option<ProfileItem>, i64, bool) {
    let Some(item) = items.iter().find(|item| item.kind == kinds::PROFILE) else {
        return (None, 0, true);
    };
    let opened = URL_SAFE_NO_PAD
        .decode(&item.envelope)
        .ok()
        .and_then(|sealed| {
            dek.key()
                .open(&item_context(username, kinds::PROFILE), &sealed)
                .ok()
        })
        .and_then(|plain| serde_json::from_slice::<ProfileItem>(&plain).ok());
    let opens = opened.is_some();
    (opened, item.revision, opens)
}

/// Seals the profile, to be put in place of `revision`.
fn sealed_profile(dek: &Dek, username: &str, weight_kg: Option<f32>) -> Result<String, ApiError> {
    let plain = Zeroizing::new(
        serde_json::to_vec(&ProfileItem { weight_kg })
            .map_err(|e| ApiError::Network(e.to_string()))?,
    );
    let sealed = dek.key().seal(
        random::<NONCE_LEN>()?,
        &item_context(username, kinds::PROFILE),
        &plain,
    );
    Ok(URL_SAFE_NO_PAD.encode(sealed))
}

/// Puts the weight in the vault, over what it held: the revision it is at
/// now. A revision another computer put meanwhile is read again first: the
/// latest change wins.
pub fn put_weight(
    client: &Client,
    token: &str,
    open: &Open,
    weight_kg: Option<f32>,
) -> Result<i64, ApiError> {
    let mut revision = open.profile_revision;
    for _ in 0..3 {
        let envelope = sealed_profile(&open.dek, &open.username, weight_kg)?;
        match client.put_item(token, kinds::PROFILE, &PutItem { revision, envelope }) {
            Ok(item) => return Ok(item.revision),
            Err(ApiError::Refused { status: 409, .. }) => {
                let items = client.vault_items(token)?;
                revision = profile(&open.dek, &open.username, &items).1;
            }
            Err(e) => return Err(e),
        }
    }
    Err(ApiError::Network(
        "the vault's profile keeps changing".into(),
    ))
}

/// What the vault holds, once open: its weight (none: the computer's goes
/// in), and its profile's revision.
fn read(
    client: &Client,
    token: &str,
    dek: Dek,
    username: &str,
    local_kg: Option<f32>,
) -> Result<(Open, Option<f32>), ApiError> {
    let items = client.vault_items(token)?;
    let (kept, revision, _) = profile(&dek, username, &items);
    let mut open = Open {
        dek: Arc::new(dek),
        username: username.to_string(),
        profile_revision: revision,
    };
    let weight = kept.and_then(|profile| profile.weight_kg);
    if weight.is_none() && local_kg.is_some() {
        // The weight this computer kept goes into the vault.
        open.profile_revision = put_weight(client, token, &open, local_kg)?;
    }
    Ok((open, weight))
}

/// Makes the vault: a data key drawn here, a recovery key to be shown.
fn create(
    client: &Client,
    token: &str,
    server: &str,
    username: &str,
    kek: &Key,
    local_kg: Option<f32>,
) -> Result<Outcome, ApiError> {
    let dek = Dek::from_bytes(random::<KEY_LEN>()?);
    let recovery = RecoveryKey::from_bytes(random::<16>()?);
    let req = NewVault {
        by_password: wrap(&dek, kek, username)?,
        by_recovery: wrap(&dek, &recovery.kek(), username)?,
    };
    match client.create_vault(token, &req) {
        Ok(_) => {}
        // An account that still takes its password has none yet.
        Err(ApiError::Refused {
            status: 409,
            code: Some(rustine_net::api::ErrorCode::UpdateRequired),
            ..
        }) => {
            return Ok(Outcome::Nothing);
        }
        Err(e) => return Err(e),
    }
    info!("vault: made");
    hold(server, username, &dek);
    let (open, _) = read(client, token, dek, username, local_kg)?;
    Ok(Outcome::Created(open, recovery.display()))
}

/// Opens `username`'s vault on `server` for the session `token`: with the
/// key the password just gave (`kek`), or the data key this computer
/// kept; makes it if there is none and the password was given.
pub fn open(
    client: &Client,
    token: &str,
    server: &str,
    username: &str,
    kek: Option<&Key>,
    local_kg: Option<f32>,
) -> Result<Outcome, ApiError> {
    let held = held(server, username);
    let Some(vault) = client.vault(token)? else {
        if held.is_some() {
            // Given up from elsewhere: what this computer kept opens
            // nothing any more.
            forget(server, username);
        }
        return match kek {
            Some(kek) => create(client, token, server, username, kek, local_kg),
            None => Ok(Outcome::NeedsPassword),
        };
    };
    let by_password = (!vault.locked)
        .then(|| kek.and_then(|kek| unwrap(kek, username, &vault.by_password)))
        .flatten();
    let dek = match (by_password, held, vault.locked) {
        (Some(dek), _, _) => dek,
        (None, Some(dek), false) => dek,
        // A reset locked it: a computer that still holds its key, and the
        // new password's, opens it again.
        (None, Some(dek), true) => match kek {
            Some(kek) if opens(client, token, &dek, username)? => {
                let req = Rewrapped {
                    by_password: wrap(&dek, kek, username)?,
                };
                client.recover_vault(token, &req)?;
                info!("vault: opened again by the key this computer kept");
                dek
            }
            _ => return Ok(Outcome::Locked),
        },
        (None, None, true) => return Ok(Outcome::Locked),
        (None, None, false) => {
            return Ok(if kek.is_some() {
                // The password given does not open it: it was changed
                // where the vault was not told.
                warn!("vault: the password's key does not open it");
                Outcome::Locked
            } else {
                Outcome::NeedsPassword
            });
        }
    };
    hold(server, username, &dek);
    let (open, weight) = read(client, token, dek, username, local_kg)?;
    Ok(Outcome::Opened(open, weight))
}

/// Whether `dek` is this vault's: it opens what the vault holds (a vault
/// that holds nothing yet takes it).
fn opens(client: &Client, token: &str, dek: &Dek, username: &str) -> Result<bool, ApiError> {
    let items = client.vault_items(token)?;
    Ok(profile(dek, username, &items).2)
}

/// Why the recovery key typed did not open the vault.
#[derive(Debug)]
pub enum Unlock {
    /// Not a recovery key, or not this vault's.
    WrongKey,
    Failed(ApiError),
}

impl From<ApiError> for Unlock {
    fn from(e: ApiError) -> Self {
        Self::Failed(e)
    }
}

/// Opens a locked vault with its recovery key, typed, and wraps its data
/// key again with the key of the password just given.
pub fn unlock(
    client: &Client,
    token: &str,
    server: &str,
    username: &str,
    typed: &str,
    kek: &Key,
    local_kg: Option<f32>,
) -> Result<(Open, Option<f32>), Unlock> {
    let recovery = RecoveryKey::parse(typed).ok_or(Unlock::WrongKey)?;
    let vault: Vault = client.vault(token)?.ok_or(Unlock::WrongKey)?;
    let dek = unwrap(&recovery.kek(), username, &vault.by_recovery).ok_or(Unlock::WrongKey)?;
    let req = Rewrapped {
        by_password: wrap(&dek, kek, username)?,
    };
    client.recover_vault(token, &req)?;
    info!("vault: opened again by its recovery key");
    hold(server, username, &dek);
    Ok(read(client, token, dek, username, local_kg)?)
}

/// Gives the vault up (its keys lost) and makes a new one: what it held
/// is gone; the weight this computer kept goes into the new one.
pub fn start_again(
    client: &Client,
    token: &str,
    server: &str,
    username: &str,
    kek: &Key,
    local_kg: Option<f32>,
) -> Result<Outcome, ApiError> {
    client.delete_vault(token)?;
    forget(server, username);
    create(client, token, server, username, kek, local_kg)
}

/// A new recovery key for an open vault: the old one opens nothing any
/// more.
pub fn renew_recovery(
    client: &Client,
    token: &str,
    open: &Open,
) -> Result<Zeroizing<String>, ApiError> {
    let recovery = RecoveryKey::from_bytes(random::<16>()?);
    let req = NewRecovery {
        by_recovery: wrap(&open.dek, &recovery.kek(), &open.username)?,
    };
    client.renew_recovery(token, &req)?;
    Ok(recovery.display())
}

/// The largest a ride's samples are, opened: no ride is larger.
const MAX_OPENED: u64 = 64 << 20;

/// A ride's samples sealed in the vault: [`Samples::canonical`],
/// compressed, sealed under the ride's own context; opened again here
/// before it goes, so that nothing goes that would not open.
pub fn seal_ride(open: &Open, client_id: &str, samples: &Samples) -> Result<String, ApiError> {
    use std::io::Write;
    let fail = |e: &dyn std::fmt::Display| ApiError::Network(format!("ride not sealed: {e}"));
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&samples.canonical())
        .map_err(|e| fail(&e))?;
    let plain = Zeroizing::new(encoder.finish().map_err(|e| fail(&e))?);
    let context = ride_context(&open.username, client_id);
    let sealed = open
        .dek
        .key()
        .seal(random::<NONCE_LEN>()?, &context, &plain);
    let back = open_sealed(open, client_id, &sealed).map_err(|e| fail(&e))?;
    if back.digest() != samples.digest() {
        return Err(fail(&"it does not open as it was"));
    }
    Ok(URL_SAFE_NO_PAD.encode(sealed))
}

fn open_sealed(open: &Open, client_id: &str, sealed: &[u8]) -> Result<Samples, String> {
    use std::io::Read;
    let context = ride_context(&open.username, client_id);
    let plain = open
        .dek
        .key()
        .open(&context, sealed)
        .map_err(|e| e.to_string())?;
    let mut json = Zeroizing::new(Vec::new());
    ZlibDecoder::new(plain.as_slice())
        .take(MAX_OPENED)
        .read_to_end(&mut json)
        .map_err(|e| e.to_string())?;
    serde_json::from_slice(&json).map_err(|e| e.to_string())
}

/// A sealed ride's samples, opened.
pub fn open_ride(open: &Open, client_id: &str, sealed: &str) -> Result<Samples, ApiError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(sealed)
        .map_err(|_| ApiError::Withheld("vault.ride_unopened"))?;
    open_sealed(open, client_id, &bytes).map_err(|e| {
        warn!("vault: a ride does not open ({e})");
        ApiError::Withheld("vault.ride_unopened")
    })
}

/// How many rides kept before are sealed again in a session, at most.
const RESEALED_AT_ONCE: usize = 100;

/// Seals the rides the server kept as they came, once it needs them no
/// more: how many. The latest first; a ride it still needs is left for
/// another time.
pub fn reseal_old(client: &Client, token: &str, open: &Open) -> Result<usize, ApiError> {
    let mut resealed = 0;
    let mut tried = 0;
    let mut before = None;
    loop {
        let page = client.activities_before(token, 100, before)?;
        let Some(last) = page.last() else {
            return Ok(resealed);
        };
        before = Some(last.started_at);
        for ride in page.iter().filter(|ride| !ride.sealed) {
            if tried >= RESEALED_AT_ONCE {
                return Ok(resealed);
            }
            tried += 1;
            let detail = client.activity(token, ride.id)?;
            let Some(client_id) = detail.client_id.as_deref() else {
                // A server too old to name it.
                return Ok(resealed);
            };
            let req = Resealed {
                sealed: seal_ride(open, client_id, &detail.samples)?,
                digest: URL_SAFE_NO_PAD.encode(detail.samples.digest()),
            };
            match client.reseal(token, ride.id, &req) {
                Ok(()) => resealed += 1,
                // Still needed as it came, or gone meanwhile.
                Err(ApiError::Refused {
                    status: 404 | 409, ..
                }) => {}
                Err(e) => return Err(e),
            }
        }
    }
}

/// How many best laps of sealed rides are traced in a session, at most.
const TRACED_AT_ONCE: usize = 100;

/// Says how the best lap of each ride the server keeps sealed went
/// (`rustine_net::routes::Ghost`), which the server cannot read: how many.
pub fn trace_old(client: &Client, token: &str, open: &Open) -> Result<usize, ApiError> {
    let mut traced = 0;
    for ride in client.untraced(token)?.into_iter().take(TRACED_AT_ONCE) {
        let detail = client.activity(token, ride.id)?;
        let (Some(client_id), Some(seal)) = (detail.client_id.as_deref(), detail.seal.as_deref())
        else {
            continue;
        };
        // One that does not open is left: the others may.
        let Ok(samples) = open_ride(open, client_id, seal) else {
            continue;
        };
        let Some(trace_dm) = samples.best_lap_trace(ride.length_m) else {
            continue;
        };
        match client.put_lap(token, ride.id, &rustine_net::routes::LapTrace { trace_dm }) {
            Ok(()) => traced += 1,
            // Not the lap the server knows, or gone meanwhile.
            Err(ApiError::Refused {
                status: 400 | 404, ..
            }) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(traced)
}

/// Gives the server back, once, the seconds of the player's rides on the
/// velodrome it keeps sealed and on no board (kept before its track had
/// one), for it to time their laps: how many found their place. A server
/// before 0.90 has none to ask for.
pub fn place_old_track(client: &Client, token: &str, open: &Open) -> Result<usize, ApiError> {
    let rides = match client.unplaced(token) {
        Ok(rides) => rides,
        Err(ApiError::Refused { status: 404, .. }) => return Ok(0),
        Err(e) => return Err(e),
    };
    let mut placed = 0;
    for id in rides {
        let detail = client.activity(token, id)?;
        let (Some(client_id), Some(seal)) = (detail.client_id.as_deref(), detail.seal.as_deref())
        else {
            continue;
        };
        // One that does not open is left: the others may.
        let Ok(samples) = open_ride(open, client_id, seal) else {
            continue;
        };
        match client.put_placed(token, id, &rustine_net::activity::ForExport { samples }) {
            Ok(()) => placed += 1,
            // Not the seconds sealed, or placed or gone meanwhile.
            Err(ApiError::Refused {
                status: 400 | 404, ..
            }) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(placed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ride_is_sealed_for_its_rider_and_itself() {
        let open = Open {
            dek: Arc::new(Dek::from_bytes([6u8; KEY_LEN])),
            username: "lea".into(),
            profile_revision: 0,
        };
        let samples = Samples {
            distance_dm: (1..=600).map(|k| k * 90).collect(),
            speed_cms: vec![900; 600],
            power_w: vec![200; 600],
            cadence_rpm: vec![90; 600],
            ..Samples::default()
        };
        let id = "0123456789abcdef0123456789abcdef";
        let sealed = seal_ride(&open, id, &samples).unwrap();
        assert_eq!(open_ride(&open, id, &sealed).unwrap(), samples);
        // Not another ride's, nor another rider's.
        assert!(open_ride(&open, "fedcba9876543210fedcba9876543210", &sealed).is_err());
        let tom = Open {
            username: "tom".into(),
            ..open.clone()
        };
        assert!(open_ride(&tom, id, &sealed).is_err());
        // Compressed: smaller than the samples' JSON.
        assert!(sealed.len() < samples.canonical().len());
    }

    #[test]
    fn the_profile_is_sealed_for_its_account_and_kind() {
        let dek = Dek::from_bytes([3u8; KEY_LEN]);
        let envelope = sealed_profile(&dek, "lea", Some(68.5)).unwrap();
        let item = |envelope: &str| Item {
            kind: kinds::PROFILE.into(),
            revision: 4,
            envelope: envelope.into(),
            updated_at: 0,
        };
        let (profile_kept, revision, opens) = profile(&dek, "lea", &[item(&envelope)]);
        assert_eq!(profile_kept.unwrap().weight_kg, Some(68.5));
        assert_eq!((revision, opens), (4, true));
        // Another's, or another key: nothing read, and said so.
        let (kept, _, opens) = profile(&dek, "tom", &[item(&envelope)]);
        assert!(kept.is_none() && !opens);
        let other = Dek::from_bytes([4u8; KEY_LEN]);
        assert!(!profile(&other, "lea", &[item(&envelope)]).2);
        // None at all: revision 0, and any key takes it.
        assert_eq!(profile(&other, "lea", &[]).1, 0);
        assert!(profile(&other, "lea", &[]).2);
    }

    #[test]
    fn the_data_key_is_kept_and_forgotten() {
        let dek = Dek::from_bytes([5u8; KEY_LEN]);
        hold("https://vault.example.org/", "lea", &dek);
        let back = held("https://vault.example.org", "lea").unwrap();
        assert_eq!(back.key().expose(), dek.key().expose());
        assert!(held("https://vault.example.org", "tom").is_none());
        forget("https://vault.example.org", "lea");
        assert!(held("https://vault.example.org", "lea").is_none());
    }
}
