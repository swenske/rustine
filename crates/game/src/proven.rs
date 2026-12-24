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
use rustine_vault::Key;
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
    /// The key the password gives, which never leaves this computer: it
    /// opens the vault (`crate::vault`).
    pub kek: Option<Key>,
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
    new_keys(password).map(|(new, _)| new)
}

/// The same, with the key it gives for the vault.
pub fn new_keys(password: &str) -> Result<(NewPassword, Key), ApiError> {
    let mut salt = [0u8; SALT_LEN];
    getrandom::fill(&mut salt).map_err(|e| ApiError::Network(e.to_string()))?;
    let master = MasterKey::derive(password, &salt, params(Costs::V1))
        .map_err(|_| ApiError::Withheld("error.weak_kdf"))?;
    let new = NewPassword {
        costs: Costs::V1,
        salt: URL_SAFE_NO_PAD.encode(salt),
        proof: master.auth_proof(),
    };
    Ok((new, master.kek()))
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
    tracing::info!(
        legacy = kdf.legacy,
        memory_kib = kdf.costs.memory_kib,
        iterations = kdf.costs.iterations,
        parallelism = kdf.costs.parallelism,
        "sign-in: how the password is stretched"
    );
    if kdf.legacy {
        if trust::proves(server, username) {
            tracing::warn!("sign-in: an account that proved its password asks for it again");
            return Err(ApiError::Withheld("error.downgrade"));
        }
        let (new, kek) = new_keys(password)?;
        return Ok(Proven {
            proof: None,
            migrate: Some(new),
            kek: Some(kek),
        });
    }
    // Weaker than the game makes them, the server could guess the
    // password from what it keeps.
    if !kdf.costs.strong_enough() {
        tracing::warn!("sign-in: costs too low to send a proof");
        return Err(ApiError::Withheld("error.weak_kdf"));
    }
    let salt = URL_SAFE_NO_PAD
        .decode(&kdf.salt)
        .ok()
        .filter(|salt| salt.len() == SALT_LEN)
        .ok_or_else(|| {
            tracing::warn!("sign-in: a salt that is none");
            ApiError::NotRustine
        })?;
    let started = std::time::Instant::now();
    let master = MasterKey::derive(password, &salt, params(kdf.costs)).map_err(|e| {
        tracing::warn!("sign-in: the password not stretched ({e:?})");
        ApiError::Withheld("error.weak_kdf")
    })?;
    tracing::info!(
        ms = started.elapsed().as_millis() as u64,
        "sign-in: the password stretched"
    );
    Ok(Proven {
        proof: Some(master.auth_proof()),
        migrate: None,
        kek: Some(master.kek()),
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
        use crate::menus::{Menus, Who};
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
        // Until the vault, opened on the side, is.
        let vault_open = |m: &mut Menus, config: &mut Config| {
            for _ in 0..600 {
                m.receive(config, &Recorder::default(), &mut Updater::default());
                if m.sealed.open.is_some() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            panic!("the vault did not open");
        };
        m.start(&mut config, Some(&server), Who::Asked);
        wait(&mut m, &mut config);
        assert!(m.proves(), "the server takes proofs");
        // `E2E_VAULT=made`: the vault was made before (by this test), its
        // password changed since (on the website): it opens all the same,
        // its weight over this computer's.
        let made_before = std::env::var("E2E_VAULT").is_ok_and(|v| v == "made");
        config.weight_kg = Some(if made_before { 50.0 } else { 71.5 });
        for round in 0..2 {
            config.token = None;
            m.username = user.clone();
            m.password = password.clone();
            m.login();
            wait(&mut m, &mut config);
            assert_eq!(m.error, None);
            assert!(config.token.is_some(), "signed in");
            assert!(trust::proves(&server, &user));
            vault_open(&mut m, &mut config);
            // The server asks for a second factor first: later.
            if m.screen == crate::menus::Screen::Enrol {
                m.enrol_later(&config);
                m.receive(&mut config, &Recorder::default(), &mut Updater::default());
            }
            if round == 0 && !made_before {
                // Made: its recovery key shown once, the weight in it.
                assert_eq!(m.screen, crate::menus::Screen::RecoveryKey);
                assert!(m.sealed.recovery.is_some());
                m.recovery_noted();
                config.weight_kg = Some(60.0);
            } else {
                // Opened: the vault's weight wins over this computer's.
                assert_eq!(m.screen, crate::menus::Screen::Menu);
                assert_eq!(config.weight_kg, Some(71.5));
            }
        }

        // A ride sent sealed comes back sealed, and opens here.
        use rustine_net::activity::{NewActivity, Samples, Source};
        let open = m.sealed.open.clone().unwrap();
        let token = config.token.clone().unwrap();
        let client = crate::api::Client::new(&server);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let ride = |n: u64, sealed: bool| {
            let samples = Samples {
                distance_dm: (1..=600).map(|k| k * 90).collect(),
                speed_cms: vec![900; 600],
                power_w: vec![210; 600],
                cadence_rpm: vec![88; 600],
                ..Samples::default()
            };
            let id = format!("{n:032x}");
            NewActivity {
                together: false,
                workout: None,
                souvenirs: Vec::new(),
                climbs: Vec::new(),
                sealed: sealed.then(|| crate::vault::seal_ride(&open, &id, &samples).unwrap()),
                id,
                started_at: now - 3600 + (n % 600) as i64,
                utc_offset_s: None,
                title: "e2e".into(),
                route: None,
                country: None,
                source: Source::Trainer,
                route_length_m: None,
                route_from_m: None,
                samples,
            }
        };
        let sealed = ride(now as u64, true);
        let kept = client.keep_activity(&token, &sealed).unwrap();
        assert!(kept.sealed);
        let back = client.activity(&token, kept.id).unwrap();
        let opened = crate::vault::open_ride(
            &open,
            back.client_id.as_deref().unwrap(),
            back.seal.as_deref().unwrap(),
        )
        .unwrap();
        assert_eq!(opened, sealed.samples);
        // One kept as it came is sealed again.
        let clear = client
            .keep_activity(&token, &ride(now as u64 + 1, false))
            .unwrap();
        assert!(!clear.sealed);
        assert!(crate::vault::reseal_old(&client, &token, &open).unwrap() >= 1);
        let again = client.activity(&token, clear.id).unwrap();
        assert!(again.summary.sealed && again.seal.is_some());

        // A game started again finds its session where it was kept, not in
        // its configuration's file.
        let saved = serde_json::to_string(&config).unwrap();
        assert!(!saved.contains(&token));
        let (mut config, _) = Config::read(&saved);
        assert_eq!(config.token, None);
        let mut m = Menus::default();
        // As the game that takes another's place: who rides is known.
        m.start(&mut config, None, Who::Same);
        wait(&mut m, &mut config);
        wait(&mut m, &mut config);
        assert_eq!(config.token.as_deref(), Some(token.as_str()));
        assert_eq!(m.screen, crate::menus::Screen::Menu);
    }
}
