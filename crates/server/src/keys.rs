//! The server's own secret key (`data/keys/secrets.key`), which seals what
//! the database must keep but not hand to whoever reads it: the secrets of
//! authenticator apps, the recovery codes' tags. Made at the first start,
//! readable by the server's user alone; never in the database, so never in
//! its daily copies: whoever backs up a server keeps it too, apart.
//!
//! Lost, what it sealed cannot be read again: the server refuses to start
//! without it while the database holds anything it sealed, rather than
//! make another that opens nothing.
//!
//! Beside it, `instance.key`: the server's identity
//! (`rustine_net::identity`), the Ed25519 key it proves who it is with,
//! and that a directory lists it with. Lost, the server is another one to
//! the games that met it, which say so: back it up too. `rustine-server
//! identity rotate` replaces it, the old key signing the new. A directory
//! signs its list with a key of its own (`--directory-key`).
//!
//! And `push.key`: the key pair the riders' phones subscribe to their
//! notifications with (`rustine_push::Vapid`, `crate::push`). Lost, the
//! phones subscribed are told nothing more until their app subscribes
//! them again, which it does by itself when it sees the server's key
//! changed: nothing to restore, unlike the two others.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rustine_net::identity::{Rotation, Signer};
use rustine_push::Vapid;
use rustine_vault::{KEY_LEN, Key};

use crate::auth;

pub struct Keys {
    root: Key,
    /// Who this server is.
    instance: Signer,
    /// What its directory signs with, when it keeps one and was given it.
    directory: Option<Signer>,
    /// What the riders' phones subscribe to their notifications with.
    push: Vapid,
}

impl Keys {
    /// Where the key of a server keeping its data in `data` is.
    pub fn path(data: &Path) -> PathBuf {
        data.join("keys").join("secrets.key")
    }

    /// Where its identity is.
    pub fn instance_path(data: &Path) -> PathBuf {
        data.join("keys").join("instance.key")
    }

    /// The keys of `data`, made if there are none yet; the secret key only
    /// if nothing needs it.
    pub fn load(data: &Path, needed: bool) -> Result<Self> {
        let path = Self::path(data);
        let root = match std::fs::read(&path) {
            Ok(bytes) => Key::from_slice(&bytes)
                .with_context(|| format!("{} is not a key of 32 bytes", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if needed {
                    bail!(
                        "{} is missing, yet the database holds secrets sealed with it: \
                         restore it from where the server's data was backed up",
                        path.display()
                    );
                }
                let root = Key::from_bytes(auth::random_bytes::<KEY_LEN>()?);
                write_new(&path, root.expose())?;
                tracing::info!(path = %path.display(), "secret key made");
                root
            }
            Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
        };
        let instance = seed_of(&Self::instance_path(data), true)?;
        let push = vapid_of(&data.join("keys").join("push.key"))?;
        Ok(Self {
            root,
            instance,
            directory: None,
            push,
        })
    }

    /// Keys that live in memory only: for tests.
    #[cfg(test)]
    pub fn random() -> Result<Self> {
        Ok(Self {
            root: Key::from_bytes(auth::random_bytes::<KEY_LEN>()?),
            instance: random_signer()?,
            directory: None,
            push: Vapid::from_kept(&Vapid::generate().context("no push key")?)
                .context("no push key")?,
        })
    }

    /// With the directory's key, read from `path` (made there if missing).
    pub fn with_directory(self, path: &Path) -> Result<Self> {
        Ok(Self {
            directory: Some(seed_of(path, true)?),
            ..self
        })
    }

    /// With a directory's key that lives in memory only: for tests.
    #[cfg(test)]
    pub fn with_random_directory(self) -> Result<Self> {
        Ok(Self {
            directory: Some(random_signer()?),
            ..self
        })
    }

    /// Who this server is.
    pub fn instance(&self) -> &Signer {
        &self.instance
    }

    /// What its directory signs with.
    pub fn directory(&self) -> Option<&Signer> {
        self.directory.as_ref()
    }

    /// What the riders' phones subscribe to their notifications with.
    pub fn push(&self) -> &Vapid {
        &self.push
    }

    /// What seals the secrets of authenticator apps.
    pub fn totp(&self) -> Key {
        self.root.derive("rustine/server/totp/v1")
    }

    /// What seals Strava's tokens (`db::strava_link`).
    pub fn strava(&self) -> Key {
        self.root.derive("rustine/server/strava-tokens/v1")
    }

    /// What tags recovery codes.
    pub fn recovery(&self) -> Key {
        self.root.derive("rustine/server/recovery/v1")
    }

    /// What makes the salt `/sign-in/kdf` answers for a name that is no
    /// account: the same every time, like a real one's.
    pub fn fake_salt(&self) -> Key {
        self.root.derive("rustine/server/fake-salt/v1")
    }

    /// What makes an account's WebAuthn handle (`passkeys.rs`), the same
    /// every time, saying nothing of the account to whoever sees it.
    pub fn webauthn(&self) -> Key {
        self.root.derive("rustine/server/webauthn-user/v1")
    }
}

#[cfg(test)]
fn random_signer() -> Result<Signer> {
    Signer::from_seed(&auth::random_bytes::<32>()?).context("no Ed25519 key")
}

/// The key pair of the notifications at `path`, made there if it is
/// missing.
fn vapid_of(path: &Path) -> Result<Vapid> {
    match std::fs::read(path) {
        Ok(kept) => Vapid::from_kept(&kept)
            .with_context(|| format!("{} is not a key pair of notifications", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let kept = Vapid::generate().context("no push key")?;
            write_new(path, &kept)?;
            tracing::info!(path = %path.display(), "key made");
            Vapid::from_kept(&kept).context("no push key")
        }
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

/// The Ed25519 key whose seed is at `path`, made there if it is missing
/// and `make` says so.
pub fn seed_of(path: &Path, make: bool) -> Result<Signer> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let seed: [u8; 32] = bytes
                .as_slice()
                .try_into()
                .with_context(|| format!("{} is not a key of 32 bytes", path.display()))?;
            Signer::from_seed(&seed).with_context(|| format!("{} is not a key", path.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && make => {
            let seed = auth::random_bytes::<32>()?;
            write_new(path, &seed)?;
            tracing::info!(path = %path.display(), "key made");
            Signer::from_seed(&seed).context("no Ed25519 key")
        }
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

/// Replaces the identity of the server keeping its data in `data`: a new
/// key, which the old one signs; `record` keeps that rotation before the
/// new key takes the old one's place (the old one kept beside it, named
/// for when it went).
pub fn rotate_instance(
    data: &Path,
    now: i64,
    record: impl FnOnce(&Rotation) -> Result<()>,
) -> Result<Rotation> {
    let path = Keys::instance_path(data);
    let old = seed_of(&path, false)?;
    let seed = auth::random_bytes::<32>()?;
    let new = Signer::from_seed(&seed).context("no Ed25519 key")?;
    let rotation = old.rotate_to(&new.key(), now);
    record(&rotation)?;
    let next = path.with_extension("key.new");
    if next.exists() {
        std::fs::remove_file(&next)?;
    }
    write_new(&next, &seed)?;
    std::fs::rename(&path, path.with_extension(format!("key.{now}.old")))?;
    std::fs::rename(&next, &path)?;
    Ok(rotation)
}

/// Writes a new file only the server's user can read.
fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;

    let dir = path.parent().context("a key file has a directory")?;
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(0o600);
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .with_context(|| format!("cannot restrict {}", dir.display()))?;
    }
    let mut file = options
        .open(path)
        .with_context(|| format!("cannot create {}", path.display()))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::temp_dir;

    #[test]
    fn made_once_then_kept() {
        let data = temp_dir("keys");
        // Needed but missing: refused, nothing made.
        assert!(Keys::load(&data, true).is_err());
        assert!(!Keys::path(&data).exists());
        let first = Keys::load(&data, false).unwrap();
        let again = Keys::load(&data, true).unwrap();
        assert_eq!(first.totp().expose(), again.totp().expose());
        assert_ne!(first.totp().expose(), first.recovery().expose());
        // Its identity too, rotated: the old key signs the new.
        assert_eq!(first.instance().key(), again.instance().key());
        let rotation = rotate_instance(&data, 1000, |_| Ok(())).unwrap();
        let rotated = Keys::load(&data, true).unwrap();
        assert_eq!(rotation.from, first.instance().key());
        assert_eq!(rotation.to, rotated.instance().key());
        assert_ne!(rotation.from, rotation.to);
        assert!(
            Keys::instance_path(&data)
                .with_extension("key.1000.old")
                .exists()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(Keys::path(&data))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::write(Keys::path(&data), b"short").unwrap();
        assert!(Keys::load(&data, false).is_err());
        std::fs::write(Keys::path(&data), [7u8; 32]).unwrap();
        std::fs::write(Keys::instance_path(&data), b"short").unwrap();
        assert!(Keys::load(&data, false).is_err());
        std::fs::remove_dir_all(data).unwrap();
    }
}
