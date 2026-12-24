//! HTTP API, version 1: JSON bodies under [`PREFIX`].
//!
//! | Method | Path                 | Body                 | Answer                 |
//! |--------|----------------------|----------------------|------------------------|
//! | GET    | `/server`            | –                    | [`ServerInfo`]         |
//! | POST   | `/setup`             | [`SetupRequest`]     | 201 [`Session`]        |
//! | POST   | `/login`             | [`LoginRequest`]     | [`Session`]            |
//! | GET    | `/me`                | –                    | [`UserInfo`] (session) |
//! | POST   | `/logout`            | –                    | 204 (session)          |
//! | POST   | `/register`          | [`RegisterRequest`]  | 201 [`AccountStatus`]  |
//! | POST   | `/email/verify`      | [`TokenRequest`]     | [`AccountStatus`]      |
//! | POST   | `/email/resend`      | [`ResendRequest`]    | 204                    |
//! | POST   | `/password/forgot`   | [`ForgotRequest`]    | 204, always            |
//! | POST   | `/password/reset`    | [`ResetRequest`]     | 204                    |
//! | POST   | `/me/password`       | [`PasswordChange`]   | 204 (session)          |
//! | POST   | `/me/email`          | [`EmailChange`]      | 204 (session)          |
//! | POST   | `/me/delete`         | [`DeleteAccount`]    | 204 (session)          |
//! | PUT    | `/me/profile`        | [`Profile`]          | [`UserInfo`] (session) |
//! | POST   | `/web/login`         | [`LoginRequest`]     | [`UserInfo`] + cookie  |
//! | POST   | `/web/logout`        | –                    | 204                    |
//! | GET    | `/admin/users`       | `?state=`            | `[`[`AdminUser`]`]`    |
//! | POST   | `/admin/users/{id}/{approve,reject,disable,enable}` | – | [`AdminUser`] |
//! | DELETE | `/admin/users/{id}`  | –                    | 204                    |
//! | DELETE | `/admin/users/{id}/strava` | –              | 204                    |
//! | POST   | `/admin/users/{id}/ban` | [`BanRequest`]    | [`AdminUser`]          |
//! | GET    | `/admin/bans`        | –                    | `[`[`Ban`]`]`          |
//! | DELETE | `/admin/bans/{id}`   | –                    | 204                    |
//! | GET    | `/admin/strava`      | –                    | [`StravaCapacity`]     |
//!
//! A player's rides are in [`crate::activity`] (`/activities…`), what
//! they say of their fitness in [`crate::fitness`] (`/me/fitness…`), where
//! they go on to in [`crate::connections`] (`/connections…`), riding
//! together in [`crate::ride`] (`/ride/ws`), who follows whom and the
//! bravos in [`crate::social`] (`/social…`).
//!
//! Errors carry an [`ErrorBody`]. The game authenticates with
//! `Authorization: Bearer <token>`; the website with the cookie that
//! `/web/login` sets. `/admin/…` needs an administrator.
//!
//! A new account goes through three states ([`AccountState`]): its e-mail
//! address is verified through a link sent to it, then an administrator
//! approves it, and only then can it log in.
//!
//! The API only grows: new fields are optional and new [`ErrorCode`]s read
//! as [`ErrorCode::Unknown`] by older builds, because a client meets a
//! newer server before it updates itself.

use serde::{Deserialize, Serialize};

use crate::appearance::Appearance;
use crate::mfa::{DeviceGrant, Enrol, MfaInfo};
use crate::proof::NewPassword;

pub const PREFIX: &str = "/api/v1";

/// What a server says about itself, before any login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
    /// False until the administrator account exists: the client then offers
    /// the setup screen, which needs the code printed in the server's log.
    pub initialized: bool,
    /// Oldest client version this server accepts (`MAJOR.MINOR.PATCH`), if
    /// it has a limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_client: Option<String>,
    /// Whether one can ask for an account here.
    #[serde(default)]
    pub registration: Registration,
    /// The short name this instance gives itself, as in `lea@rustine`.
    /// For display only: what a directory says of an instance is what
    /// counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    /// Whether this server also keeps a directory of instances
    /// (`rustine_net::directory`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub directory: bool,
    /// Whether this server keeps its players' rides
    /// (`rustine_net::activity`): a game does not record for one that
    /// does not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub activities: bool,
    /// Whether this server's players can link their Strava account
    /// (`rustine_net::connections`): it takes an application of the
    /// server's own at Strava.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strava: bool,
    /// Whether this server shares routes with its members
    /// (`rustine_net::routes`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub routes: bool,
    /// Whether its riders can follow each other and give bravos
    /// (`rustine_net::social`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub social: bool,
    /// Whether riders meet on routes too, not only on the track
    /// (`rustine_net::ride`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub riding_routes: bool,
    /// Whether a rider is told who of those they follow rides now
    /// (`rustine_net::social::RidingNow`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub riding_now: bool,
    /// Whether its players can tell its administrators of a problem, or
    /// send them a comment (`rustine_net::feedback`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub feedback: bool,
    /// Whether it keeps the best times on routes and their riders' stars
    /// (`rustine_net::routes::Board`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub boards: bool,
    /// Whether its members may propose tracks for routes
    /// (`rustine_net::routes::NewProposal`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub proposals: bool,
    /// Whether its players may let their game tell how it is played
    /// (`rustine_net::telemetry`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub telemetry: bool,
    /// Whether it says what all its members rode ([`ServerStats`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stats: bool,
    /// Whether it keeps riders' profiles: names, picture, region, page at
    /// Strava, their card ([`UserInfo`], `crate::social::RiderCard`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub profiles: bool,
    /// Whether it keeps riders' FTP and highest heart rate, and says what
    /// their rides say of them (`crate::fitness`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fitness: bool,
    /// The version of signing in it speaks (`crate::mfa`): 0, only
    /// `/login`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sign_in: u32,
    /// What it asks of two-step verification, when it offers it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mfa: Option<MfaInfo>,
    /// Whether it proves who it is (`/identity`, `crate::identity`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub identity: bool,
    /// Whether it keeps players' vaults (`/me/vault`, `crate::vault`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vault: bool,
    /// Whether it works out what riders achieve (`crate::achievements`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub achievements: bool,
    /// Whether it gives the laps of its boards as ghosts to ride against
    /// (`crate::routes::Ghost`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ghosts: bool,
    /// Whether its players may report something wrong they saw on a
    /// route, with its picture and its place (`crate::feedback::Place`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub route_reports: bool,
    /// Whether it judges the sessions rides follow again
    /// (`crate::activity::SessionResult`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub training: bool,
    /// Whether a rider who says yes to someone asking to follow them may
    /// follow them back at once, without that one's yes
    /// (`crate::social::Accepting`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_back: bool,
    /// Whether it adds virtual riders to the rooms where somebody rides,
    /// for the games that ask, and says how many ride each
    /// (`crate::ride::RoomCount`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub virtual_riders: bool,
    /// Whether it tells its administrators what waits for them
    /// (`/admin/waiting`, [`AdminWaiting`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub admin_waiting: bool,
    /// Whether it relays between a rider's game and their phone, a remote
    /// for the ride on (`crate::remote`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub remote: bool,
    /// Where it pushes notifications to its riders' phones
    /// (`crate::push`): its key, which a phone subscribes with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<String>,
    /// Whether its riders agree on rides with friends beforehand
    /// (`crate::meetups`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub meetups: bool,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// What all the members of a server rode, added up.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ServerStats {
    /// Its active members.
    pub members: u32,
    pub rides: u32,
    pub distance_m: f64,
    pub climb_m: f64,
    /// The time they spent moving, seconds.
    pub moving_s: u64,
    /// The work they did at the pedals, kilojoules: about as many
    /// kilocalories burned (a quarter of what a body burns reaches the
    /// pedals, and a kilocalorie is 4.184 kJ). Nothing from a server
    /// before 0.81.
    #[serde(default)]
    pub energy_kj: u64,
    /// The turns of the pedals: counted from the cadence of each second
    /// of a ride; for a ride kept before the server counted them and
    /// whose seconds it can read no more (sealed), its mean cadence over
    /// the time it moved, a little over.
    #[serde(default)]
    pub pedal_turns: u64,
}

/// How a server takes new players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Registration {
    /// It does not: accounts exist, none can be asked for.
    #[default]
    Closed,
    /// Anyone may ask; an administrator approves each account.
    Approval,
    #[serde(other)]
    Unknown,
}

/// Where an account stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountState {
    /// Asked for; its e-mail address is not verified yet.
    Unverified,
    /// Address verified; waiting for an administrator.
    Pending,
    Active,
    /// An administrator said no.
    Rejected,
    /// Switched off by an administrator.
    Disabled,
    #[serde(other)]
    Unknown,
}

/// Asks for an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterRequest {
    pub username: String,
    /// Empty with `new_password`.
    #[serde(default)]
    pub password: String,
    /// The password as its keys (`crate::proof`), where the server says
    /// `sign_in` 2: the server never sees it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_password: Option<NewPassword>,
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// The person's first and last names, which only they and the
    /// administrators read; the name others see is made of them unless
    /// one is given ([`short_name`]). None from games before 0.50.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    /// A few words for the administrator who will approve the account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// What the player lets their game tell from the start
    /// ([`crate::telemetry`]); nothing when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry: Option<crate::telemetry::Consent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountStatus {
    pub state: AccountState,
}

/// A token received by e-mail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenRequest {
    pub token: String,
}

/// Asks for the verification mail again, possibly to a corrected address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResendRequest {
    pub username: String,
    #[serde(default)]
    pub password: String,
    /// Its proof instead (`crate::proof`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgotRequest {
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResetRequest {
    pub token: String,
    #[serde(default)]
    pub password: String,
    /// The new password as its keys (`crate::proof`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_password: Option<NewPassword>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasswordChange {
    #[serde(default)]
    pub current: String,
    #[serde(default)]
    pub new: String,
    /// The current password's proof, and the new one as its keys
    /// (`crate::proof`), for an account that takes proofs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_proof: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_password: Option<NewPassword>,
    /// The vault's data key wrapped by the new password's key
    /// (`crate::vault`), for an account that has one: kept with the new
    /// password, or the vault is locked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_password: Option<String>,
}

/// A new address for the account; it takes effect once verified.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailChange {
    #[serde(default)]
    pub password: String,
    pub email: String,
    /// The password's proof instead (`crate::proof`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteAccount {
    #[serde(default)]
    pub password: String,
    /// The password's proof instead (`crate::proof`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
}

/// An account, as its administrators see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminUser {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    pub state: AccountState,
    pub is_admin: bool,
    /// Unix time.
    pub created_at: i64,
    /// What the person wrote when asking for the account.
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    /// When their picture was last changed, if they have one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<i64>,
    /// Whether the account has a second factor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mfa: bool,
    /// When the account was last used, by its game or on the website
    /// (Unix time, to a few minutes): none for one not used since a server
    /// keeps that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_at: Option<i64>,
    /// The version of the game that last used it (`0.81.0`), once a game
    /// that says its version did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
    /// Whether it is linked with Strava.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strava: bool,
    /// Its address banned by an administrator, and why: the account is
    /// switched off until the ban is lifted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ban: Option<Ban>,
}

/// An address an administrator banned: no account has it again on this
/// server (none is made with it, none takes it) until the ban is lifted.
/// It outlives the account it was the address of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ban {
    pub id: i64,
    pub email: String,
    /// The account's user name when it was banned.
    pub username: String,
    /// What the administrator gave as the reason.
    pub reason: String,
    /// The administrator who banned it.
    pub by: String,
    /// Unix time.
    pub at: i64,
    /// The account, while it is still there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<i64>,
}

/// An administrator bans an account's address: its user name typed again,
/// as a check that it is the one meant, and the reason
/// ([`crate::rules::MESSAGE_MAX_CHARS`] at most).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanRequest {
    pub username: String,
    pub reason: String,
}

/// How many accounts are linked with this server's application at
/// Strava, and how many it takes where the server was told
/// (`GET /admin/strava`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StravaCapacity {
    pub linked: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub athletes: Option<u32>,
}

/// Of what an administrator is told by mail as one (`GET` and `PUT
/// /admin/mails`): what each version changes for whoever runs the server
/// (the lines of `release-notes/mail/` that start with
/// [`crate::version::FOR_ADMINISTRATORS`]), the Monday morning after it.
/// A change says only what changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AdminMails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub news: Option<bool>,
}

/// What waits for the administrators, counted: no more, for a game that
/// tells them while it waits in the notification area. The newest of
/// each tells a new one from the same count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AdminWaiting {
    /// The accounts asked for whose address is verified, for an
    /// administrator to approve or refuse.
    pub accounts: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newest_account: Option<i64>,
    /// The players' reports nobody has said anything of yet
    /// (`crate::feedback::ReportStatus::Received`).
    pub reports: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newest_report: Option<i64>,
}

/// Creates the administrator account on a fresh server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupRequest {
    /// One-time code from the server's log (`XXXX-XXXX-XXXX`).
    pub code: String,
    pub username: String,
    #[serde(default)]
    pub password: String,
    /// The password as its keys (`crate::proof`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_password: Option<NewPassword>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Where to tell the administrator about accounts asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    #[serde(default)]
    pub password: String,
    /// Its proof instead (`crate::proof`): the website's, for an account
    /// that takes proofs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserInfo {
    pub username: String,
    pub display_name: String,
    pub is_admin: bool,
    /// The account's verified address; only ever told to its owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// The rider's colours, once chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<Appearance>,
    /// The country the rider says they are from, as its code
    /// ([`crate::countries`]), once they said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// Their first and last names, once said (for them and the
    /// administrators only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    /// Where they ride, in their own words; members see it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// Their page at Strava ([`strava_athlete`]); members see it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strava_url: Option<String>,
    /// When their picture was last changed, if they have one: what a
    /// game asks for it by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<i64>,
    /// Their language: their mails are written in it, and their games
    /// speak it, on every device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// When they may choose another display name, if not now (once in
    /// [`RENAME_DAYS`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rename_from: Option<i64>,
    /// The year they were born and their sex ([`SEXES`]), once said: what
    /// their highest heart rate and their VO2max are reckoned against.
    /// For them alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birth_year: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sex: Option<String>,
    /// What the server asks of the account, which has no second factor
    /// yet: told to its owner only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enrol: Option<Enrol>,
}

/// A rider may choose another display name once in so many days.
pub const RENAME_DAYS: i64 = 30;
/// A rider's picture: a PNG this many pixels square, no larger than this.
pub const AVATAR_PX: u32 = 256;
pub const MAX_AVATAR_BYTES: usize = 512 << 10;
/// The longest a name, a region, may be, in characters.
pub const MAX_NAME_CHARS: usize = 64;
/// What a rider may say their sex is.
pub const SEXES: [&str; 2] = ["female", "male"];
/// A rider is this many years old at least, and at most, by the year they
/// say they were born.
pub const AGES: std::ops::RangeInclusive<i32> = 10..=100;

/// The name others see, made of a person's names: `Léa M.`.
pub fn short_name(first: &str, last: &str) -> String {
    let first = first.trim();
    match last.trim().chars().next() {
        Some(initial) => format!("{first} {}.", initial.to_uppercase()),
        None => first.to_string(),
    }
}

/// A rider's page at Strava as it is to be kept and shown,
/// `https://www.strava.com/athletes/<number>`, from what they pasted
/// (with or without the scheme, `www.`, a slash at the end, a query);
/// none when it is not one.
pub fn strava_athlete(pasted: &str) -> Option<String> {
    let rest = pasted.trim();
    let rest = rest
        .strip_prefix("https://")
        .or_else(|| rest.strip_prefix("http://"))
        .unwrap_or(rest);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    let rest = rest.strip_prefix("strava.com/athletes/")?;
    let number = rest
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .trim_end_matches('/');
    (!number.is_empty() && number.len() <= 20 && number.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("https://www.strava.com/athletes/{number}"))
}

/// What a player changes of how others see them; what is absent stays as
/// it is.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<Appearance>,
    /// A code of [`crate::countries::CODES`]; empty, the rider no longer
    /// says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    /// Empty: they no longer say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// Empty: they no longer say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strava_url: Option<String>,
    /// Their language (`fr`, `en`, `de`): their mails', and their games'.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// The year they were born; 0, they no longer say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birth_year: Option<u16>,
    /// One of [`SEXES`]; empty, they no longer say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sex: Option<String>,
}

/// Answer to a successful setup or login.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub token: String,
    /// Unix time the token stops working.
    pub expires_at: i64,
    pub user: UserInfo,
    /// What this computer keeps, when it was just trusted to skip the
    /// second factor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trusted: Option<DeviceGrant>,
    /// What the server asks of an account without a second factor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enrol: Option<Enrol>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("expires_at", &self.expires_at)
            .field("user", &self.user.username)
            .field("enrol", &self.enrol)
            .finish_non_exhaustive()
    }
}

/// Why a call was refused, for the client to word in the player's language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidUsername,
    InvalidPassword,
    WrongCredentials,
    NotLoggedIn,
    WrongSetupCode,
    AlreadySetUp,
    NotFound,
    Internal,
    InvalidEmail,
    UsernameTaken,
    /// This server takes no new accounts.
    RegistrationClosed,
    /// The server has no administrator yet.
    NotSetUp,
    /// Right password, but the account cannot log in yet, or any more.
    EmailUnverified,
    PendingApproval,
    Rejected,
    Disabled,
    /// A link that was already used, or is too old.
    InvalidToken,
    /// Too many attempts: wait before trying again.
    RateLimited,
    /// Logged in, but not allowed to do this.
    Forbidden,
    /// The server must keep an administrator.
    LastAdmin,
    /// The account is not in a state this applies to.
    WrongState,
    /// Not an address an instance can be reached at.
    InvalidUrl,
    /// This handle, or this address, is already in the directory.
    HandleTaken,
    /// Not a ride: columns that do not match, numbers no bike gives, or
    /// too short to keep.
    InvalidActivity,
    /// This account keeps as many rides as a server lets it.
    TooManyActivities,
    /// This server has no application at Strava: nothing to link with.
    StravaUnavailable,
    /// This server's application at Strava takes no more athletes: as
    /// many accounts are linked as Strava lets it have.
    StravaFull,
    /// Strava would not link: a code it does not know, or its own trouble.
    StravaRefused,
    /// The member did not let the application add rides: nothing to link
    /// for.
    MissingPermission,
    /// The account is not linked with the site, or no longer.
    NotLinked,
    /// Not a route file this server can share: not one at all, or one of
    /// a format the game does not read.
    InvalidRoute,
    /// Not a poster this server can share: not a WebP picture standing
    /// upright, as wide as `routes::POSTER_WIDTH` says, or not in one of
    /// the game's languages.
    InvalidPoster,
    /// Not a country of [`crate::countries::CODES`].
    InvalidCountry,
    /// This account follows as many riders as a server lets it.
    TooManyFollowed,
    /// Not a report a server keeps: nothing said, or a kind it does not
    /// know ([`crate::feedback`]).
    InvalidReport,
    /// Not stars a route can have: 1 to 5, for a route named as a game
    /// names it.
    InvalidRating,
    /// Not a track a route can be made of: not a GPX file, no points, a
    /// name that is not one ([`crate::routes::NewProposal`]).
    InvalidTrack,
    /// This member has as many proposals waiting as a server lets them.
    TooManyProposals,
    /// A proposal already decided.
    AlreadyDecided,
    /// A name, a region or a Strava page that is not one.
    InvalidProfile,
    /// The display name was chosen less than [`RENAME_DAYS`] ago.
    TooSoon,
    /// Not a picture a rider may have: a PNG of [`AVATAR_PX`] square at
    /// most.
    InvalidAvatar,
    /// Not an FTP, a heart rate, a year of birth or a sex a rider may
    /// have ([`crate::fitness`]).
    InvalidFitness,
    /// What is asked needs a newer game: one that knows two-step
    /// verification, say.
    UpdateRequired,
    /// Not the code of the account's app, nor one of its recovery codes,
    /// or one already used.
    WrongCode,
    /// The server asks for a second factor, and its deadline passed: the
    /// session can only add one.
    MfaRequired,
    /// Not what a vault takes (`crate::vault`): too long, or not base64url.
    InvalidVault,
    /// The account has a vault already.
    VaultExists,
    /// An item of the vault changed since it was read: read it again.
    StaleRevision,
    /// Not an API key that can be made: a name, and what it may do
    /// (`crate::keys`).
    InvalidKey,
    /// Not a plan to follow: one of the server's, on days of the week,
    /// at an hour of the day (`crate::training`).
    InvalidPlan,
    /// Not a picture the home page can show: a WebP or a JPEG of the
    /// size it shows them at, for one of its places, no more than it
    /// holds (`crate::home`).
    InvalidPicture,
    /// Not a ban an administrator can make: the account's user name not
    /// typed as it is, or no reason given ([`BanRequest`]).
    InvalidBan,
    /// The account's address is banned: the ban is to be lifted first.
    AddressBanned,
    /// A code this build does not know: the server is newer.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    /// In English, for logs and for clients that do not know the code.
    pub error: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<ErrorCode>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_name_and_a_strava_page() {
        assert_eq!(short_name(" Léa ", "martin"), "Léa M.");
        assert_eq!(short_name("Éric", "élan"), "Éric É.");
        assert_eq!(short_name("Tom", ""), "Tom");
        let page = Some("https://www.strava.com/athletes/12345".to_string());
        for pasted in [
            "https://www.strava.com/athletes/12345",
            "strava.com/athletes/12345/",
            "http://strava.com/athletes/12345?ref=x",
            " www.strava.com/athletes/12345 ",
        ] {
            assert_eq!(strava_athlete(pasted), page, "{pasted}");
        }
        for wrong in [
            "",
            "https://www.strava.com/athletes/",
            "https://www.strava.com/clubs/12",
            "https://evil.example/strava.com/athletes/1",
            "https://www.strava.com/athletes/12a",
            "javascript:alert(1)",
        ] {
            assert_eq!(strava_athlete(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn setup_request_without_display_name() {
        let json = r#"{"code":"ABCD-EFGH-JKMN","username":"seb","password":"0123456789"}"#;
        let req: SetupRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.display_name, None);
        assert_eq!(serde_json::to_string(&req).unwrap(), json);
    }

    #[test]
    fn answers_of_an_older_server_still_read() {
        let info: ServerInfo =
            serde_json::from_str(r#"{"name":"Old","version":"0.1.0","initialized":true}"#).unwrap();
        assert_eq!(info.min_client, None);
        assert_eq!(info.registration, Registration::Closed);
        assert!(!info.activities);
        assert!(!info.strava);
        let user: UserInfo =
            serde_json::from_str(r#"{"username":"seb","display_name":"Seb","is_admin":true}"#)
                .unwrap();
        assert_eq!(user.email, None);
        assert_eq!(user.appearance, None);
        assert_eq!(user.country, None);
        let body: ErrorBody = serde_json::from_str(r#"{"error":"wrong setup code"}"#).unwrap();
        assert_eq!(body.code, None);
    }

    #[test]
    fn error_codes_on_the_wire() {
        let body = ErrorBody {
            error: "wrong user name or password".into(),
            code: Some(ErrorCode::WrongCredentials),
        };
        assert_eq!(
            serde_json::to_string(&body).unwrap(),
            r#"{"error":"wrong user name or password","code":"wrong_credentials"}"#
        );
        let newer: ErrorBody =
            serde_json::from_str(r#"{"error":"…","code":"something_new"}"#).unwrap();
        assert_eq!(newer.code, Some(ErrorCode::Unknown));
    }

    #[test]
    fn account_states_on_the_wire() {
        let status = AccountStatus {
            state: AccountState::Pending,
        };
        assert_eq!(
            serde_json::to_string(&status).unwrap(),
            r#"{"state":"pending"}"#
        );
        let newer: AccountStatus = serde_json::from_str(r#"{"state":"on_holiday"}"#).unwrap();
        assert_eq!(newer.state, AccountState::Unknown);
        let info: ServerInfo = serde_json::from_str(
            r#"{"name":"N","version":"9.0.0","initialized":true,"registration":"by_invitation"}"#,
        )
        .unwrap();
        assert_eq!(info.registration, Registration::Unknown);
    }
}
