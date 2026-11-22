//! The server's own secret key (`data/keys/secrets.key`), which seals what
//! the database must keep but not hand to whoever reads it: the secrets of
//! authenticator apps, the recovery codes' tags. Made at the first start,
//! readable by the server's user alone; never in the database, so never in
//! its daily copies: whoever backs up a server keeps it too, apart.
//!
//! Lost, what it sealed cannot be read again: the server refuses to start
//! without it while the database holds anything it sealed, rather than
//! make another that opens nothing.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rustine_vault::{KEY_LEN, Key};

use crate::auth;

pub struct Keys {
    root: Key,
}

impl Keys {
    /// Where the key of a server keeping its data in `data` is.
    pub fn path(data: &Path) -> PathBuf {
        data.join("keys").join("secrets.key")
    }

    /// The key of `data`, made if there is none yet and nothing needs it.
    pub fn load(data: &Path, needed: bool) -> Result<Self> {
        let path = Self::path(data);
        match std::fs::read(&path) {
            Ok(bytes) => {
                let root = Key::from_slice(&bytes)
                    .with_context(|| format!("{} is not a key of 32 bytes", path.display()))?;
                Ok(Self { root })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if needed {
                    bail!(
                        "{} is missing, yet the database holds secrets sealed with it: \
                         restore it from where the server's data was backed up",
                        path.display()
                    );
                }
                let keys = Self::random()?;
                write_new(&path, keys.root.expose())?;
                tracing::info!(path = %path.display(), "secret key made");
                Ok(keys)
            }
            Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    /// A key that lives in memory only: for tests.
    pub fn random() -> Result<Self> {
        Ok(Self {
            root: Key::from_bytes(auth::random_bytes::<KEY_LEN>()?),
        })
    }

    /// What seals the secrets of authenticator apps.
    pub fn totp(&self) -> Key {
        self.root.derive("rustine/server/totp/v1")
    }

    /// What tags recovery codes.
    pub fn recovery(&self) -> Key {
        self.root.derive("rustine/server/recovery/v1")
    }

    /// What makes an account's WebAuthn handle (`passkeys.rs`), the same
    /// every time, saying nothing of the account to whoever sees it.
    pub fn webauthn(&self) -> Key {
        self.root.derive("rustine/server/webauthn-user/v1")
    }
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
        std::fs::remove_dir_all(data).unwrap();
    }
}
