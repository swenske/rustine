//! Passwords the server never sees (`rustine_net::proof`): where a server
//! says `sign_in` 2, the game asks how the account's password is
//! stretched, stretches it here (`rustine_vault::password`, a second or so
//! on the menus' thread) and sends what proves it. An account made before
//! gets its keys at the next sign-in, the password sent one last time with
//! them. A game that saw an account take proofs never sends its password
//! to that server again (`crate::trust`): a server that asks for it as
//! older ones did is refused.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rustine_net::proof::{Costs, KdfAsk, NewPassword, SALT_LEN};
use rustine_vault::password::{KdfParams, MasterKey};

use crate::api::{ApiError, Client};
use crate::trust;

/// What a sign-in sends for its password.
#[derive(Default)]
pub struct Proven {
    /// For an account that takes proofs.
    pub proof: Option<String>,
    /// For one that still takes its password: its keys from now on.
    pub migrate: Option<NewPassword>,
}

fn params(costs: Costs) -> KdfParams {
    KdfParams {
        version: costs.version,
        memory_kib: costs.memory_kib,
        iterations: costs.iterations,
        parallelism: costs.parallelism,
    }
}

/// A password's keys, with a salt drawn here.
pub fn new_password(password: &str) -> Result<NewPassword, ApiError> {
    let mut salt = [0u8; SALT_LEN];
    getrandom::fill(&mut salt).map_err(|e| ApiError::Network(e.to_string()))?;
    let master = MasterKey::derive(password, &salt, params(Costs::V1))
        .map_err(|_| ApiError::Withheld("error.weak_kdf"))?;
    Ok(NewPassword {
        costs: Costs::V1,
        salt: URL_SAFE_NO_PAD.encode(salt),
        proof: master.auth_proof(),
    })
}

/// What to send for `password` of `username` on `server`.
pub fn prove(
    client: &Client,
    server: &str,
    username: &str,
    password: &str,
) -> Result<Proven, ApiError> {
    let kdf = client.kdf(&KdfAsk {
        username: username.to_string(),
    })?;
    if kdf.legacy {
        if trust::proves(server, username) {
            return Err(ApiError::Withheld("error.downgrade"));
        }
        return Ok(Proven {
            proof: None,
            migrate: Some(new_password(password)?),
        });
    }
    // Weaker than the game makes them, the server could guess the
    // password from what it keeps.
    if !kdf.costs.strong_enough() {
        return Err(ApiError::Withheld("error.weak_kdf"));
    }
    let salt = URL_SAFE_NO_PAD
        .decode(&kdf.salt)
        .ok()
        .filter(|salt| salt.len() == SALT_LEN)
        .ok_or(ApiError::NotRustine)?;
    let master = MasterKey::derive(password, &salt, params(kdf.costs))
        .map_err(|_| ApiError::Withheld("error.weak_kdf"))?;
    Ok(Proven {
        proof: Some(master.auth_proof()),
        migrate: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_password_is_proven_as_the_page_proves_it() {
        let new = new_password("correct horse battery").unwrap();
        assert!(new.well_formed());
        let salt = URL_SAFE_NO_PAD.decode(&new.salt).unwrap();
        let again = MasterKey::derive("correct horse battery", &salt, params(Costs::V1)).unwrap();
        assert_eq!(again.auth_proof(), new.proof);
        // Drawn anew each time.
        assert_ne!(
            new_password("correct horse battery").unwrap().salt,
            new.salt
        );
    }

    /// The menus signing in to a server that runs, as a player would: an
    /// account made before proofs gets its keys, then signs in by its
    /// proof. `E2E_SERVER`, and its account `E2E_USER` with `E2E_PASSWORD`,
    /// which has no second factor.
    #[test]
    #[ignore = "needs a server that runs: E2E_SERVER, E2E_USER, E2E_PASSWORD"]
    fn the_menus_sign_in_to_a_server_that_runs() {
        use crate::config::Config;
        use crate::menus::Menus;
        use crate::recorder::Recorder;
        use crate::update::Updater;

        let var = |name| std::env::var(name).unwrap();
        let (server, user, password) = (var("E2E_SERVER"), var("E2E_USER"), var("E2E_PASSWORD"));
        let (mut m, mut config) = (Menus::default(), Config::default());
        let wait = |m: &mut Menus, config: &mut Config| {
            for _ in 0..1200 {
                m.receive(config, &Recorder::default(), &mut Updater::default());
                if !m.busy() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            panic!("no answer");
        };
        m.start(&mut config, Some(&server));
        wait(&mut m, &mut config);
        assert!(m.proves(), "the server takes proofs");
        assert!(!trust::proves(&server, &user));
        for _ in 0..2 {
            config.token = None;
            m.username = user.clone();
            m.password = password.clone();
            m.login();
            wait(&mut m, &mut config);
            assert_eq!(m.error, None);
            assert!(config.token.is_some(), "signed in");
            assert!(trust::proves(&server, &user));
        }
    }
}
