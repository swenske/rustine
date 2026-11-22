//! Two-step verification on the server's side (`rustine_net::mfa`): an
//! authenticator app's codes (RFC 6238: SHA-1, six digits, 30 seconds,
//! one step either side), its secret sealed with the server's key and
//! never shown again once added; recovery codes, kept as tags under that
//! key, each good once; what is asked of an account without a second
//! factor (`Settings`).

use anyhow::{Context, Result, anyhow};
use rusqlite::Connection;
use rustine_net::mfa::{Enrol, Method, Policy, RECOVERY_CODES, TotpSetup, is_totp_code};
use totp_rs::{Builder, Secret, Totp};
use zeroize::Zeroizing;

use crate::auth;
use crate::db;
use crate::keys::Keys;

/// Bytes of an app's secret: 160 bits, as RFC 4226 advises.
const SECRET_BYTES: usize = 20;
/// Symbols of a recovery code (`XXXX-XXXX-XXXX`, about 54 bits).
const RECOVERY_LEN: usize = 12;
/// How long a recommendation put off waits before it is made again.
const PUT_OFF_S: i64 = 30 * 24 * 3600;
/// How long after whoever runs the server asks for them to go an
/// account's second factors go, its owner told at once.
pub const RESET_DELAY_S: i64 = 3 * 24 * 3600;

/// What a server asks of the accounts without a second factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settings {
    pub policy: Policy,
    /// With `Required`: from when an account needs one (Unix time).
    pub deadline: Option<i64>,
}

impl Settings {
    /// Whether, at `now`, an account without a second factor may only add
    /// one.
    pub fn restricting(&self, now: i64) -> bool {
        self.policy == Policy::Required && self.deadline.is_some_and(|deadline| now >= deadline)
    }

    /// What is asked at `now` of an account, according to whether it has a
    /// second factor: nothing of one that has.
    pub fn enrol(&self, has_factor: bool, now: i64) -> Option<Enrol> {
        if has_factor || matches!(self.policy, Policy::Optional | Policy::Unknown) {
            return None;
        }
        Some(Enrol {
            policy: self.policy,
            deadline: self.deadline.filter(|_| self.policy == Policy::Required),
            restricted: self.restricting(now),
        })
    }

    /// The same, at sign-in, for an account last asked at `prompted`: a
    /// recommendation put off is not made again for a month.
    pub fn prompt(&self, has_factor: bool, prompted: Option<i64>, now: i64) -> Option<Enrol> {
        let enrol = self.enrol(has_factor, now)?;
        let put_off = prompted.is_some_and(|at| now - at < PUT_OFF_S);
        (enrol.policy == Policy::Required || !put_off).then_some(enrol)
    }
}

/// What an app's secret is sealed for: its account.
fn context(user_id: i64) -> Vec<u8> {
    format!("rustine/totp/v1|{user_id}").into_bytes()
}

/// A new secret for an app of `user_id`: sealed, to keep, and as the
/// player adds it to their app.
pub fn new_app(
    keys: &Keys,
    user_id: i64,
    issuer: &str,
    account: &str,
) -> Result<(Vec<u8>, TotpSetup)> {
    let secret = Zeroizing::new(auth::random_bytes::<SECRET_BYTES>()?);
    let sealed = keys
        .totp()
        .seal(auth::random_bytes()?, &context(user_id), secret.as_slice());
    Ok((sealed, setup(secret.as_slice(), issuer, account)))
}

/// The setup of an app whose secret was sealed for `user_id`, to show
/// again until its first code comes.
pub fn setup_of(
    keys: &Keys,
    user_id: i64,
    sealed: &[u8],
    issuer: &str,
    account: &str,
) -> Result<TotpSetup> {
    let secret = keys
        .totp()
        .open(&context(user_id), sealed)
        .context("an app's secret does not open with the server's key")?;
    Ok(setup(&secret, issuer, account))
}

fn setup(secret: &[u8], issuer: &str, account: &str) -> TotpSetup {
    let secret = Secret::from(secret.to_vec()).to_base32();
    let uri = format!(
        "otpauth://totp/{}:{}?secret={secret}&issuer={}&algorithm=SHA1&digits=6&period=30",
        escape(issuer),
        escape(account),
        escape(issuer),
    );
    TotpSetup { secret, uri }
}

/// Percent-encodes all but the unreserved characters of RFC 3986.
fn escape(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn totp(secret: &[u8]) -> Result<Totp> {
    Builder::new()
        .with_secret(secret.to_vec())
        .with_skew(1)
        .build()
        .map_err(|e| anyhow!("an app's secret: {e}"))
}

/// The step at which `code` is the app's, around `now`, if it is.
pub fn step_of(
    keys: &Keys,
    user_id: i64,
    sealed: &[u8],
    code: &str,
    now: i64,
) -> Result<Option<i64>> {
    let secret = keys
        .totp()
        .open(&context(user_id), sealed)
        .context("an app's secret does not open with the server's key")?;
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let now = u64::try_from(now).unwrap_or_default();
    Ok(totp(&secret)?
        .check(&code, now)
        .and_then(|step| i64::try_from(step).ok()))
}

/// Uses `code` as a second factor of `user_id`: the code of its app (added
/// and confirmed), which serves once, else one of its recovery codes.
/// What it was, if it served.
pub fn use_code(
    conn: &Connection,
    keys: &Keys,
    user_id: i64,
    code: &str,
    now: i64,
) -> Result<Option<Method>> {
    if is_totp_code(code) {
        let Some(app) = db::totp(conn, user_id)?.filter(|app| app.confirmed) else {
            return Ok(None);
        };
        let Some(step) = step_of(keys, user_id, &app.secret, code, now)? else {
            return Ok(None);
        };
        return Ok(db::serve_totp_step(conn, user_id, step, now)?.then_some(Method::Totp));
    }
    let tag = recovery_tag(keys, user_id, code);
    Ok(db::use_recovery_code(conn, user_id, &tag, now)?.then_some(Method::Recovery))
}

/// A recovery code's tag, as kept: of its account, its case and dashes
/// aside.
fn recovery_tag(keys: &Keys, user_id: i64, code: &str) -> [u8; 32] {
    let message = format!("{user_id}|{}", auth::normalized_code(code));
    keys.recovery().tag(message.as_bytes())
}

/// New recovery codes for `user_id`: as shown, once, and as kept.
pub fn new_recovery_codes(keys: &Keys, user_id: i64) -> Result<(Vec<String>, Vec<[u8; 32]>)> {
    let mut shown = Vec::with_capacity(RECOVERY_CODES);
    let mut tags = Vec::with_capacity(RECOVERY_CODES);
    while shown.len() < RECOVERY_CODES {
        let code = auth::random_code(RECOVERY_LEN)?;
        let tag = recovery_tag(keys, user_id, &code);
        if !tags.contains(&tag) {
            shown.push(auth::grouped_code(&code));
            tags.push(tag);
        }
    }
    Ok((shown, tags))
}

/// The QR code an app reads `uri` from, as an SVG picture.
pub fn qr_svg(uri: &str) -> Result<String> {
    let code = qrcode::QrCode::new(uri.as_bytes()).map_err(|e| anyhow!("no QR code: {e}"))?;
    Ok(code
        .render::<qrcode::render::svg::Color<'_>>()
        .min_dimensions(232, 232)
        .dark_color(qrcode::render::svg::Color("#2b2d42"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .build())
}

/// What a browser is, from its `User-Agent`, as its owner would know it:
/// "Firefox, Windows"; nothing when it does not say.
pub fn browser_name(user_agent: &str) -> String {
    let browser = [
        ("Edg/", "Edge"),
        ("OPR/", "Opera"),
        ("Firefox/", "Firefox"),
        ("Chrome/", "Chrome"),
        ("Safari/", "Safari"),
    ]
    .iter()
    .find(|(mark, _)| user_agent.contains(mark))
    .map(|(_, name)| *name);
    let system = [
        ("Android", "Android"),
        ("iPhone", "iOS"),
        ("iPad", "iPadOS"),
        ("Windows", "Windows"),
        ("Mac OS X", "macOS"),
        ("CrOS", "ChromeOS"),
        ("Linux", "Linux"),
    ]
    .iter()
    .find(|(mark, _)| user_agent.contains(mark))
    .map(|(_, name)| *name);
    // Nothing known: the page words it.
    [browser, system]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_apps_codes_are_the_rfcs_and_serve_once() {
        let keys = Keys::random().unwrap();
        let conn = db::open_in_memory().unwrap();
        let lea = crate::testutil::user(&conn, "lea");
        let (sealed, setup) = new_app(&keys, lea, "Rustine (essai)", "lea").unwrap();
        assert_eq!(setup.secret.len(), 32);
        assert!(
            setup
                .uri
                .starts_with("otpauth://totp/Rustine%20%28essai%29:lea?secret=")
        );
        assert!(
            setup
                .uri
                .ends_with("&issuer=Rustine%20%28essai%29&algorithm=SHA1&digits=6&period=30")
        );
        // Sealed for its account only.
        assert!(setup_of(&keys, lea + 1, &sealed, "R", "lea").is_err());
        assert_eq!(
            setup_of(&keys, lea, &sealed, "Rustine (essai)", "lea")
                .unwrap()
                .secret,
            setup.secret
        );

        let secret = Secret::try_from_base32(&setup.secret).unwrap();
        let app = totp(&secret).unwrap();
        let now = 1_800_000_000;
        let code = app.generate(now as u64).to_string();
        assert_eq!(
            step_of(&keys, lea, &sealed, &code, now).unwrap(),
            Some(now / 30)
        );
        // One step late or early still works; two, no.
        assert!(
            step_of(&keys, lea, &sealed, &code, now + 30)
                .unwrap()
                .is_some()
        );
        assert!(
            step_of(&keys, lea, &sealed, &code, now + 61)
                .unwrap()
                .is_none()
        );
        assert!(
            step_of(&keys, lea, &sealed, "000000", now)
                .unwrap()
                .is_none()
                || code == "000000"
        );

        // Not confirmed: no code serves to sign in.
        db::put_pending_totp(&conn, lea, &sealed, now).unwrap();
        assert_eq!(use_code(&conn, &keys, lea, &code, now).unwrap(), None);
        // Its first code confirms it; the same code never serves again.
        assert!(db::serve_totp_step(&conn, lea, now / 30, now).unwrap());
        assert!(db::has_second_factor(&conn, lea).unwrap());
        assert_eq!(use_code(&conn, &keys, lea, &code, now).unwrap(), None);
        let next = app.generate(now as u64 + 30).to_string();
        assert_eq!(
            use_code(&conn, &keys, lea, &next, now + 30).unwrap(),
            Some(Method::Totp)
        );
        assert_eq!(use_code(&conn, &keys, lea, &next, now + 31).unwrap(), None);
    }

    #[test]
    fn recovery_codes_serve_once_each() {
        let keys = Keys::random().unwrap();
        let conn = db::open_in_memory().unwrap();
        let lea = crate::testutil::user(&conn, "lea");
        let tom = crate::testutil::user(&conn, "tom");
        let (codes, tags) = new_recovery_codes(&keys, lea).unwrap();
        assert_eq!(codes.len(), RECOVERY_CODES);
        assert!(
            codes
                .iter()
                .all(|code| code.len() == 14 && code.matches('-').count() == 2)
        );
        db::set_recovery_codes(&conn, lea, &tags).unwrap();
        assert_eq!(db::recovery_codes_left(&conn, lea).unwrap(), 10);
        // Typed as people type them.
        let typed = codes[3].to_lowercase().replace('-', " ");
        assert_eq!(use_code(&conn, &keys, tom, &typed, 1).unwrap(), None);
        assert_eq!(
            use_code(&conn, &keys, lea, &typed, 1).unwrap(),
            Some(Method::Recovery)
        );
        assert_eq!(use_code(&conn, &keys, lea, &codes[3], 2).unwrap(), None);
        assert_eq!(db::recovery_codes_left(&conn, lea).unwrap(), 9);
        // Other keys: nothing.
        let other = Keys::random().unwrap();
        assert_eq!(use_code(&conn, &other, lea, &codes[4], 3).unwrap(), None);
    }

    #[test]
    fn what_is_asked_follows_the_policy() {
        let at = |policy, deadline| Settings { policy, deadline };
        let now = 1000;
        assert_eq!(at(Policy::Optional, None).enrol(false, now), None);
        assert_eq!(at(Policy::Recommended, None).enrol(true, now), None);
        let asked = at(Policy::Recommended, None).enrol(false, now).unwrap();
        assert!(!asked.restricted && asked.deadline.is_none());
        let before = at(Policy::Required, Some(2000)).enrol(false, now).unwrap();
        assert_eq!((before.deadline, before.restricted), (Some(2000), false));
        let after = at(Policy::Required, Some(500)).enrol(false, now).unwrap();
        assert!(after.restricted);
        assert!(at(Policy::Required, Some(500)).restricting(now));
        assert!(!at(Policy::Recommended, Some(500)).restricting(now));
        // Put off: not asked again for a month, unless it is required.
        let recommended = at(Policy::Recommended, None);
        assert!(recommended.prompt(false, Some(now - 10), now).is_none());
        assert!(
            recommended
                .prompt(false, Some(now - PUT_OFF_S), now)
                .is_some()
        );
        assert!(
            at(Policy::Required, Some(2000))
                .prompt(false, Some(now - 10), now)
                .is_some()
        );
    }

    #[test]
    fn browsers_are_named_as_their_owners_know_them() {
        let firefox =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:128.0) Gecko/20100101 Firefox/128.0";
        assert_eq!(browser_name(firefox), "Firefox, Windows");
        let edge = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36 Edg/130.0";
        assert_eq!(browser_name(edge), "Edge, Windows");
        let phone =
            "Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 Chrome/130.0 Mobile Safari/537.36";
        assert_eq!(browser_name(phone), "Chrome, Android");
        assert_eq!(browser_name("curl/8.0"), "");
    }

    #[test]
    fn a_qr_code_is_drawn() {
        let svg = qr_svg("otpauth://totp/R:lea?secret=ABC").unwrap();
        assert!(svg.starts_with("<?xml") && svg.contains("<svg"));
    }
}
