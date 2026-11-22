//! Two-step verification: a second factor after the password (the codes
//! of an authenticator app, a recovery code), the computers and browsers
//! trusted to skip it, and what a server asks of the accounts without one
//! ([`Policy`]).
//!
//! Signing in from the game, when the server says [`ServerInfo::sign_in`]
//! (`crate::api::ServerInfo`); older games use `/login`, which refuses an
//! account with a second factor ([`ErrorCode::UpdateRequired`]):
//!
//! | Method | Path               | Body          | Answer       |
//! |--------|--------------------|---------------|--------------|
//! | POST   | `/sign-in`         | [`SignIn`]    | [`SignedIn`] |
//! | POST   | `/sign-in/code`    | [`Code`]      | [`SignedIn`] |
//! | POST   | `/sign-in/kdf`     | `crate::proof::KdfAsk` | `crate::proof::Kdf` |
//! | POST   | `/sign-in/browser` | [`ToBrowser`] | [`BrowserApproval`] |
//! | POST   | `/sign-in/wait`    | [`Wait`]      | [`SignedIn`] |
//!
//! The website does the same through `/web/login` and `/web/login/code`,
//! its session and its trust in cookies. An account's own:
//!
//! | Method | Path                    | Body            | Answer             |
//! |--------|-------------------------|-----------------|--------------------|
//! | GET    | `/me/mfa`               | –               | [`Status`]         |
//! | POST   | `/me/mfa/totp`          | –               | [`TotpSetup`]      |
//! | GET    | `/me/mfa/totp/qr.svg`   | –               | the setup's QR code |
//! | POST   | `/me/mfa/totp/confirm`  | [`Confirm`]     | [`RecoveryCodes`]  |
//! | POST   | `/me/mfa/totp/remove`   | [`Proof`]       | 204                |
//! | POST   | `/me/mfa/recovery`      | [`Proof`]       | [`RecoveryCodes`]  |
//! | POST   | `/me/mfa/reset/cancel`  | –               | 204                |
//! | GET    | `/me/devices`           | –               | `[`[`Device`]`]`   |
//! | DELETE | `/me/devices/{id}`      | –               | 204                |
//! | POST   | `/mfa/reset/cancel`     | `TokenRequest`  | 204 (from a mail)  |
//!
//! [`ServerInfo::sign_in`]: crate::api::ServerInfo::sign_in
//! [`ErrorCode::UpdateRequired`]: crate::api::ErrorCode::UpdateRequired

use serde::{Deserialize, Serialize};

use crate::api::Session;

/// The version of signing in this build speaks: 1, a second factor; 2,
/// passwords proven, never sent (`crate::proof`).
pub const SIGN_IN: u32 = 2;

/// Digits of an authenticator app's codes.
pub const TOTP_DIGITS: usize = 6;
/// Recovery codes given at once.
pub const RECOVERY_CODES: usize = 10;
/// How long a computer, a browser, is trusted, in days.
pub const GAME_TRUST_DAYS: i64 = 90;
pub const BROWSER_TRUST_DAYS: i64 = 30;
/// Characters of a device's name, at most.
pub const DEVICE_NAME_CHARS: usize = 80;

/// What a server asks of the accounts without a second factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Policy {
    /// Offered, never asked for.
    Optional,
    /// Asked for at sign-in, which can be put off.
    #[default]
    Recommended,
    /// Asked for until a date; after it, an account without one can only
    /// add one.
    Required,
    #[serde(other)]
    Unknown,
}

/// What a server says of two-step verification (`ServerInfo::mfa`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MfaInfo {
    pub policy: Policy,
    /// With `Required`, the Unix time from which an account needs one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<i64>,
    /// Whether security keys and passkeys can be used here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub passkeys: bool,
}

/// What a server asks of an account without a second factor, told with
/// its session and with `/me`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Enrol {
    pub policy: Policy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<i64>,
    /// The deadline passed: the session can only add a second factor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restricted: bool,
}

/// Signing in, first step.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignIn {
    pub username: String,
    /// Empty when `proof` says it (`crate::proof`).
    #[serde(default)]
    pub password: String,
    /// The password's proof, for an account that takes proofs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
    /// With the password, one last time: the account takes proofs from
    /// now on, these.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migrate: Option<crate::proof::NewPassword>,
    /// The computer this is, as its owner would know it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// What this computer was given when it was trusted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trusted: Option<String>,
    /// The game's version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
}

impl std::fmt::Debug for SignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignIn")
            .field("username", &self.username)
            .field("device", &self.device)
            .field("client", &self.client)
            .finish_non_exhaustive()
    }
}

/// Where signing in stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum SignedIn {
    /// Done.
    Session(Box<Session>),
    /// The password was right; a second factor is wanted.
    SecondFactor(Challenge),
    /// A browser is to approve it: not yet (`/sign-in/wait`).
    Waiting,
}

/// A sign-in waiting for its second factor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Challenge {
    /// What names it, for the next step; good for a few minutes.
    pub challenge: String,
    pub methods: Vec<Method>,
    pub expires_at: i64,
}

/// A kind of second factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// The codes of an authenticator app.
    Totp,
    /// One of the codes given once, each good once.
    Recovery,
    /// A security key or a passkey, in a browser.
    Passkey,
    #[serde(other)]
    Unknown,
}

/// The second step: an app's code, or a recovery code.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Code {
    pub challenge: String,
    pub code: String,
    /// Trust this computer, or this browser, from now on.
    #[serde(default)]
    pub remember: bool,
}

impl std::fmt::Debug for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Code")
            .field("remember", &self.remember)
            .finish_non_exhaustive()
    }
}

/// What a computer is given when it is trusted: it skips the second
/// factor with it, until it expires or its owner takes it back.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceGrant {
    pub token: String,
    pub expires_at: i64,
}

impl std::fmt::Debug for DeviceGrant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceGrant")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

/// A game's sign-in to approve with a security key, in a browser: the
/// game opens the page and shows the code the page asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToBrowser {
    pub challenge: String,
    /// Trust this computer from now on.
    #[serde(default)]
    pub remember: bool,
}

/// Where to approve it, and the code to type there.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserApproval {
    /// A page of the server's own website, its token in the fragment.
    pub url: String,
    /// Four digits, which the game shows and the page asks for.
    pub code: String,
    pub expires_at: i64,
}

impl std::fmt::Debug for BrowserApproval {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrowserApproval")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

/// Asking whether a browser approved a sign-in (`/sign-in/wait`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wait {
    pub challenge: String,
}

/// A security key or a passkey of an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasskeyInfo {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<i64>,
}

/// Where an account's two-step verification stands.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Status {
    /// An authenticator app gives its codes.
    pub totp: bool,
    /// Its security keys and passkeys.
    #[serde(default)]
    pub passkeys: Vec<PasskeyInfo>,
    /// Recovery codes not used yet.
    pub recovery_left: u32,
    /// What the server asks of an account without a second factor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enrol: Option<Enrol>,
    /// When the second factors will be taken away, as whoever runs the
    /// server asked, unless the owner keeps them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_at: Option<i64>,
}

/// An authenticator app to add: its secret, to type, and the address its
/// QR code says.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotpSetup {
    /// Base32, as apps take it.
    pub secret: String,
    /// `otpauth://totp/…`
    pub uri: String,
}

impl std::fmt::Debug for TotpSetup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TotpSetup(…)")
    }
}

/// The app's first code: it was added right.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirm {
    pub code: String,
}

/// The password and a second factor's code: what turning one off, or
/// asking for new recovery codes, takes.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof {
    #[serde(default)]
    pub password: String,
    pub code: String,
    /// The password's proof instead (`crate::proof`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
}

/// Recovery codes, shown once.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RecoveryCodes {
    /// None when the account already had some.
    pub codes: Vec<String>,
}

impl std::fmt::Debug for RecoveryCodes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RecoveryCodes({})", self.codes.len())
    }
}

/// A computer or a browser trusted to skip the second factor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: i64,
    pub kind: DeviceKind,
    pub name: String,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<i64>,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    Game,
    Browser,
    #[serde(other)]
    Unknown,
}

impl DeviceKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Browser => "browser",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "game" => Self::Game,
            "browser" => Self::Browser,
            _ => Self::Unknown,
        }
    }
}

/// Whether `code` looks like an authenticator app's: six digits, spaces
/// aside.
pub fn is_totp_code(code: &str) -> bool {
    let digits: Vec<char> = code.chars().filter(|c| !c.is_whitespace()).collect();
    digits.len() == TOTP_DIGITS && digits.iter().all(char::is_ascii_digit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::UserInfo;

    #[test]
    fn a_step_says_what_it_is() {
        let step = SignedIn::SecondFactor(Challenge {
            challenge: "c".into(),
            methods: vec![Method::Totp, Method::Recovery],
            expires_at: 9,
        });
        let json = serde_json::to_value(&step).unwrap();
        assert_eq!(json["step"], "second_factor");
        assert_eq!(json["methods"][0], "totp");
        assert_eq!(serde_json::from_value::<SignedIn>(json).unwrap(), step);
        let user: UserInfo =
            serde_json::from_str(r#"{"username":"lea","display_name":"Léa","is_admin":false}"#)
                .unwrap();
        let session = SignedIn::Session(Box::new(Session {
            token: "t".into(),
            expires_at: 1,
            user,
            trusted: None,
            enrol: None,
        }));
        let json = serde_json::to_value(&session).unwrap();
        assert_eq!(json["step"], "session");
        assert_eq!(json["token"], "t");
        // A newer server's methods are still read.
        let later: Challenge = serde_json::from_str(
            r#"{"challenge":"c","methods":["totp","hologram"],"expires_at":1}"#,
        )
        .unwrap();
        assert_eq!(later.methods, [Method::Totp, Method::Unknown]);
    }

    #[test]
    fn secrets_are_never_printed() {
        let sign_in = SignIn {
            username: "lea".into(),
            password: "hunter2hunter2".into(),
            proof: Some("proven".into()),
            migrate: None,
            device: None,
            trusted: Some("tok".into()),
            client: None,
        };
        let printed = format!("{sign_in:?}");
        assert!(!printed.contains("hunter2") && !printed.contains("tok"));
        assert!(!printed.contains("proven"));
        let code = Code {
            challenge: "ch".into(),
            code: "123456".into(),
            remember: true,
        };
        assert!(!format!("{code:?}").contains("123456"));
        let codes = RecoveryCodes {
            codes: vec!["ABCD".into()],
        };
        assert_eq!(format!("{codes:?}"), "RecoveryCodes(1)");
    }

    #[test]
    fn an_apps_code_is_six_digits() {
        assert!(is_totp_code("123456"));
        assert!(is_totp_code("123 456"));
        assert!(!is_totp_code("12345"));
        assert!(!is_totp_code("ABCD-EFGH-JKMN"));
    }
}
