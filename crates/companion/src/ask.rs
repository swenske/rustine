//! What the app asks of this library: a request in JSON, its answer in
//! JSON ([`answer`]), which is all Kotlin and Rust say to each other.
//! `{"ask": "sign_in", "username": …}` in; out, `{"ok": …}` with what was
//! asked for, or `{"error": {"kind": …, "message": …}}`, its message
//! worded for the player in the language in use. A call blocks until the
//! server answered: Kotlin makes it off the thread that draws.
//!
//! Signing in is the game's own (`rustine_game`): the server asked to
//! prove who it is and judged against the directory's signed list and the
//! key remembered of it, the password stretched here and proven, never
//! sent, the second factor, the phone trusted to skip it. Nothing of the
//! player goes to a server that did not prove who it should be before
//! they said to go on.

use rustine_game::api::{ApiError, Client, normalize_server};
// The game's own texts, where the app says what the game says (a
// server's standing, a sign-in that came too late): by another name than
// the app's, which a test looks for in these sources.
use rustine_game::i18n::t as game;
use rustine_game::menus::identity;
use rustine_game::menus::{DEFAULT_SERVER, DIRECTORY, mfa, newer_game_needed};
use rustine_game::{folders, i18n, proven, secrets, trust};
use rustine_net::api::{ErrorCode, LoginRequest, Session};
use rustine_net::identity::{Standing, judge};
use rustine_net::mfa::{Code, SignIn, SignedIn, ToBrowser, Wait};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use tracing::{info, warn};

use crate::session::{self, Second};
use crate::texts::{self, t, tr};
use crate::{places, push, remote, update, views};

/// What the app asks.
#[derive(Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Ask {
    /// Its texts, in the language in use.
    Texts,
    /// Where it opens: the server and the account remembered, whether a
    /// session is kept.
    Start,
    /// The directory's instances, to choose a server from.
    Directory,
    /// A server typed or picked: who it is, whether to go on with it.
    Reach {
        server: String,
    },
    /// The player goes on with a server that did not prove who it should
    /// be.
    TrustAnyway,
    /// The password, on the server reached.
    SignIn {
        username: String,
        password: String,
    },
    /// The second factor's code, for the sign-in that waits for one.
    Code {
        code: String,
        #[serde(default)]
        remember: bool,
    },
    /// A security key instead, in a browser: the page to open, and the
    /// code it asks for.
    Browser {
        #[serde(default)]
        remember: bool,
    },
    /// Whether that browser approved the sign-in yet.
    Wait,
    /// Gives the second factor up: back to the password.
    Leave,
    SignOut,
    /// Who is signed in, as the server says now, and what that server
    /// offers.
    Me,
    /// The rider's own rides, the latest first; `before`, those started
    /// before that time.
    Rides {
        #[serde(default)]
        before: Option<i64>,
    },
    /// Who gave one of the rider's rides a bravo.
    RideBravos {
        id: i64,
    },
    /// The latest rides of those the rider follows.
    Feed,
    /// Gives a ride a bravo (`on`), or takes it back.
    Bravo {
        id: i64,
        on: bool,
    },
    /// Who the rider follows and who follows them, and what waits.
    Circle,
    /// The riders of the server whose name holds what was typed.
    Search {
        q: String,
    },
    /// Asks to follow a rider (`on`), or follows them no more.
    Follow {
        username: String,
        on: bool,
    },
    /// Lets a rider who asked follow (`on`), following them back at once
    /// (`back`); or lets them follow no more.
    LetFollow {
        username: String,
        on: bool,
        #[serde(default)]
        back: bool,
    },
    /// What the rider is told of, the latest first.
    Notices,
    /// They saw it all.
    NoticesSeen,
    /// Who of those followed rides now, and where.
    Riding,
    /// A rider's card, and what they achieved that they show.
    Rider {
        username: String,
    },
    /// A rider's picture, as a file of the app's cache: none where they
    /// have none. `stamp`: when it last changed, where the app knows.
    Avatar {
        username: String,
        #[serde(default)]
        stamp: Option<i64>,
    },
    /// What there is to achieve, as the rider stands.
    Achievements,
    /// The remote is shown: its line to the server opens (`remote.rs`).
    RemoteOpen,
    /// What the remote shows, once the line said something or `wait_ms`
    /// went by.
    RemoteNext {
        #[serde(default)]
        wait_ms: u64,
    },
    /// Asks the rider's game for something.
    RemoteSend {
        command: rustine_net::remote::Command,
    },
    /// The remote is shown no more.
    RemoteClose,
    /// Whether this phone subscribed to the account's notifications, and
    /// the server's key where it pushes any (`push.rs`).
    PushState,
    /// The rider said yes: what Android's push service is to be asked
    /// with.
    PushBegin,
    /// The address Android's push service gave the phone: the server is
    /// told.
    PushSubscribe {
        endpoint: String,
    },
    /// The rider says no.
    PushUnsubscribe,
    /// What a notification says, opened: `body`, what the push service
    /// handed over, in base64.
    PushOpen {
        body: String,
    },
    /// Of what the rider's phones are told, a kind at a time.
    PushSettings,
    PushSet {
        #[serde(flatten)]
        change: rustine_net::push::PushChange,
    },
    /// The rides with friends the rider hosts or is asked along to
    /// (`rustine_net::meetups`).
    Meetups,
    /// The roads one may be on.
    MeetupRoads,
    /// The rider hosts one.
    MeetupNew {
        #[serde(flatten)]
        new: rustine_net::meetups::NewMeetup,
    },
    /// They say whether they come to one.
    MeetupAnswer {
        id: i64,
        yes: bool,
    },
    /// They call one of their own off.
    MeetupCallOff {
        id: i64,
    },
    /// Whether a newer app is out (`update.rs`).
    UpdateCheck,
    /// Downloads it: where it is, for Android to install.
    UpdateFetch,
    /// How much of it has come.
    UpdateProgress,
}

impl Ask {
    /// Its name, for the log: never what it carries.
    fn name(&self) -> &'static str {
        match self {
            Self::Texts => "texts",
            Self::Start => "start",
            Self::Directory => "directory",
            Self::Reach { .. } => "reach",
            Self::TrustAnyway => "trust_anyway",
            Self::SignIn { .. } => "sign_in",
            Self::Code { .. } => "code",
            Self::Browser { .. } => "browser",
            Self::Wait => "wait",
            Self::Leave => "leave",
            Self::SignOut => "sign_out",
            Self::Me => "me",
            Self::Rides { .. } => "rides",
            Self::RideBravos { .. } => "ride_bravos",
            Self::Feed => "feed",
            Self::Bravo { .. } => "bravo",
            Self::Circle => "circle",
            Self::Search { .. } => "search",
            Self::Follow { .. } => "follow",
            Self::LetFollow { .. } => "let_follow",
            Self::Notices => "notices",
            Self::NoticesSeen => "notices_seen",
            Self::Riding => "riding",
            Self::Rider { .. } => "rider",
            Self::Avatar { .. } => "avatar",
            Self::Achievements => "achievements",
            Self::RemoteOpen => "remote_open",
            Self::RemoteNext { .. } => "remote_next",
            Self::RemoteSend { .. } => "remote_send",
            Self::RemoteClose => "remote_close",
            Self::PushState => "push_state",
            Self::PushBegin => "push_begin",
            Self::PushSubscribe { .. } => "push_subscribe",
            Self::PushUnsubscribe => "push_unsubscribe",
            Self::PushOpen { .. } => "push_open",
            Self::PushSettings => "push_settings",
            Self::PushSet { .. } => "push_set",
            Self::Meetups => "meetups",
            Self::MeetupRoads => "meetup_roads",
            Self::MeetupNew { .. } => "meetup_new",
            Self::MeetupAnswer { .. } => "meetup_answer",
            Self::MeetupCallOff { .. } => "meetup_call_off",
            Self::UpdateCheck => "update_check",
            Self::UpdateFetch => "update_fetch",
            Self::UpdateProgress => "update_progress",
        }
    }
}

/// Why nothing came of a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The server could not be reached.
    Network,
    /// Something answered, but not as a Rustine server does.
    NotRustine,
    /// The app did not send what it was asked for.
    Withheld,
    /// The server said no.
    Refused,
    /// There is no session, or the server knows it no more: the app goes
    /// back to signing in.
    Session,
    /// A sign-in's second step came too late: the password again.
    Expired,
    /// A request this library does not understand: a fault of the app's.
    Bad,
}

/// Nothing came of a request: why, and what to tell the player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Failure {
    pub kind: Kind,
    pub message: String,
    /// The server's own word for it, where it gave one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<ErrorCode>,
}

impl Failure {
    fn of(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            code: None,
        }
    }

    fn session() -> Self {
        Self::of(Kind::Session, t("session.over"))
    }
}

impl From<ApiError> for Failure {
    fn from(error: ApiError) -> Self {
        let message = error.message();
        let (kind, code) = match error {
            ApiError::Network(_) => (Kind::Network, None),
            ApiError::NotRustine => (Kind::NotRustine, None),
            ApiError::Withheld(_) => (Kind::Withheld, None),
            ApiError::Refused { code, .. } => (Kind::Refused, code),
        };
        Self {
            kind,
            message,
            code,
        }
    }
}

type Answer = Result<Value, Failure>;

/// Answers a request of the app's.
pub fn answer(request: &str) -> String {
    let said = match serde_json::from_str::<Ask>(request) {
        Ok(ask) => {
            let name = ask.name();
            let said = ask.answer();
            if let Err(failure) = &said {
                info!(ask = name, kind = ?failure.kind, code = ?failure.code, "asked in vain");
            }
            said
        }
        Err(e) => {
            // Where it stopped reading, never what it read: a request may
            // carry a password.
            warn!(
                line = e.line(),
                column = e.column(),
                "a request not understood"
            );
            Err(Failure::of(Kind::Bad, t("error.bad_request")))
        }
    };
    match said {
        Ok(value) => json!({ "ok": value }),
        Err(failure) => json!({ "error": failure }),
    }
    .to_string()
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

/// As many rides as a page asks for at once.
const PAGE: usize = 30;

/// A type of `rustine_net` as a server says it.
fn said<T: Serialize>(what: T) -> Answer {
    serde_json::to_value(what).map_err(|_| Failure::of(Kind::Bad, t("error.bad_request")))
}

/// A call for who is signed in. A server that knows the session no more
/// ends it here too.
fn signed<T>(call: impl FnOnce(&Client, &str) -> Result<T, ApiError>) -> Result<T, Failure> {
    let (server, token) = session::signed_in().ok_or_else(Failure::session)?;
    match call(&Client::new(&server), &token) {
        Ok(what) => Ok(what),
        Err(e) if e.is_unauthorized() => {
            info!("the server knows the session no more");
            session::closed();
            Err(Failure::session())
        }
        Err(e) => Err(e.into()),
    }
}

/// A user name as a server takes them, before it goes into an address or
/// a file's name.
fn named(username: &str) -> Result<String, ApiError> {
    let username = username.trim().to_lowercase();
    match rustine_net::rules::validate_username(&username) {
        Ok(()) => Ok(username),
        Err(_) => Err(ApiError::Refused {
            status: 404,
            code: None,
            message: String::new(),
        }),
    }
}

impl Ask {
    fn answer(self) -> Answer {
        match self {
            Self::Texts => Ok(texts::all()),
            Self::Start => Ok(start()),
            Self::Directory => directory(),
            Self::Reach { server } => reach(&server),
            Self::TrustAnyway => Ok(trust_anyway()),
            Self::SignIn { username, password } => sign_in(&username, &password),
            Self::Code { code, remember } => code_given(&code, remember),
            Self::Browser { remember } => browser(remember),
            Self::Wait => wait(),
            Self::Leave => {
                session::change(|session| session.second = None);
                Ok(Value::Null)
            }
            Self::SignOut => Ok(sign_out()),
            Self::Me => me(),
            Self::Rides { before } => {
                let rides = signed(|client, token| client.activities_before(token, PAGE, before))?;
                Ok(json!(rides.iter().map(views::ride).collect::<Vec<Value>>()))
            }
            Self::RideBravos { id } => {
                signed(|client, token| client.bravos(token, id)).map(|b| views::bravos(&b))
            }
            Self::Feed => {
                let feed = signed(|client, token| client.feed(token, PAGE))?;
                Ok(json!(
                    feed.iter().map(views::feed_ride).collect::<Vec<Value>>()
                ))
            }
            Self::Bravo { id, on } => {
                signed(|client, token| client.bravo(token, id, on)).map(|b| views::bravos(&b))
            }
            Self::Circle => signed(|client, token| client.circle(token)).map(|c| views::circle(&c)),
            Self::Search { q } => {
                let found = signed(|client, token| client.search_riders(token, q.trim()))?;
                Ok(json!(
                    found.iter().map(views::found).collect::<Vec<Value>>()
                ))
            }
            Self::Follow { username, on } => {
                signed(|client, token| client.follow(token, &named(&username)?, on))
                    .map(|c| views::circle(&c))
            }
            Self::LetFollow { username, on, back } => {
                signed(|client, token| client.let_follow(token, &named(&username)?, on, back))
                    .map(|c| views::circle(&c))
            }
            Self::Notices => {
                signed(|client, token| client.notices(token)).map(|n| views::notices(&n))
            }
            Self::NoticesSeen => {
                signed(|client, token| client.notices_seen(token)).map(|n| views::notices(&n))
            }
            Self::Riding => riding(),
            Self::Rider { username } => rider(&username),
            Self::Avatar { username, stamp } => avatar(&username, stamp),
            Self::Achievements => signed(|client, token| client.achievements(token))
                .map(|mine| views::achievements(&mine)),
            Self::RemoteOpen => Ok(remote::open()),
            Self::RemoteNext { wait_ms } => Ok(remote::next(Duration::from_millis(wait_ms))),
            Self::RemoteSend { command } => {
                remote::send(command);
                Ok(Value::Null)
            }
            Self::RemoteClose => {
                remote::close();
                Ok(Value::Null)
            }
            Self::PushState => Ok(push::state()),
            Self::PushBegin => Ok(push::begin()?),
            Self::PushSubscribe { endpoint } => {
                signed(|client, token| push::subscribe(client, token, &endpoint))
            }
            Self::PushUnsubscribe => {
                let signed_in = session::signed_in();
                let client = signed_in
                    .as_ref()
                    .map(|(server, token)| (Client::new(server), token.as_str()));
                Ok(push::unsubscribe(
                    client.as_ref().map(|(client, token)| (client, *token)),
                ))
            }
            Self::PushOpen { body } => Ok(push::open(&body)),
            Self::PushSettings => {
                signed(|client, token| client.push_settings(token)).and_then(said)
            }
            Self::PushSet { change } => {
                signed(|client, token| client.set_push_settings(token, &change)).and_then(said)
            }
            Self::Meetups => {
                let meetups = signed(|client, token| client.meetups(token))?;
                let now = now();
                Ok(json!(
                    meetups
                        .iter()
                        .map(|meetup| views::meetup(meetup, now))
                        .collect::<Vec<Value>>()
                ))
            }
            Self::MeetupRoads => {
                signed(|client, token| Ok(views::roads(&places::of(client, token))))
            }
            Self::MeetupNew { new } => signed(|client, token| client.new_meetup(token, &new))
                .map(|meetup| views::meetup(&meetup, now())),
            Self::MeetupAnswer { id, yes } => {
                signed(|client, token| client.answer_meetup(token, id, yes))
                    .map(|meetup| views::meetup(&meetup, now()))
            }
            Self::MeetupCallOff { id } => {
                signed(|client, token| client.call_off_meetup(token, id)).map(|()| Value::Null)
            }
            Self::UpdateCheck => Ok(update::check()),
            Self::UpdateFetch => update::fetch().map_err(|why| {
                // Why, in the log; to the rider, that it did not come.
                warn!("update: not downloaded: {why}");
                Failure::of(Kind::Network, t("update.failed"))
            }),
            Self::UpdateProgress => Ok(update::received()),
        }
    }
}

fn start() -> Value {
    session::with(|session| {
        json!({
            "server": session.kept.server.clone().or_else(|| DEFAULT_SERVER.map(normalize_server)),
            "username": session.kept.username,
            "signed_in": session.token.is_some(),
            "lang": i18n::language().code(),
            // Whether there is a directory to choose a server from.
            "directory": DIRECTORY.is_some(),
            "version": env!("CARGO_PKG_VERSION"),
            // Where the source of exactly this version is, as the
            // licence asks.
            "source": concat!(
                env!("CARGO_PKG_REPOSITORY"),
                "/-/tree/v",
                env!("CARGO_PKG_VERSION")
            ),
        })
    })
}

fn directory() -> Answer {
    let Some(directory) = DIRECTORY else {
        return Ok(json!([]));
    };
    let (instances, signed) = identity::read_directory(directory)?;
    if let Some(signed) = signed {
        session::change(|session| session.signed = Some(signed));
    }
    let listed: Vec<Value> = instances
        .iter()
        .map(|instance| {
            json!({
                "handle": instance.handle,
                "name": instance.name,
                "url": instance.url,
                "description": instance.description,
            })
        })
        .collect();
    Ok(json!(listed))
}

/// What the screens say of a server's standing, in the game's words.
fn standing_said(standing: &Standing) -> Value {
    let official = !rustine_game::menus::identity::DIRECTORY_KEYS
        .unwrap_or_default()
        .trim()
        .is_empty();
    let (name, line) = match standing {
        Standing::Official { handle } => (
            "official",
            Some(rustine_game::tr!("identity.official", handle = handle)),
        ),
        Standing::Listed { handle } => (
            "listed",
            Some(rustine_game::tr!("identity.official", handle = handle)),
        ),
        Standing::Unofficial { .. } => (
            "unofficial",
            official.then(|| game("identity.unofficial").to_string()),
        ),
        Standing::Unverified => (
            "unverified",
            official.then(|| game("identity.unverified").to_string()),
        ),
        Standing::KeyChanged => ("key_changed", None),
        Standing::Impostor => ("impostor", None),
    };
    // A server that did not prove who it should be: the player's to
    // decide, told what it means.
    let warning = match standing {
        Standing::KeyChanged => Some(json!({
            "title": game("identity.changed_title"),
            "text": game("identity.changed_text"),
            "go_on": game("identity.trust_new"),
            "leave": game("identity.leave"),
        })),
        Standing::Impostor => Some(json!({
            "title": game("identity.impostor_title"),
            "text": game("identity.impostor_text"),
            "go_on": game("identity.go_on"),
            "leave": game("identity.leave"),
        })),
        _ => None,
    };
    json!({ "standing": name, "line": line, "warning": warning })
}

fn reach(server: &str) -> Answer {
    let url = normalize_server(server);
    let reached = identity::reach(&url)?;
    // The directory's signed list, where the app has none yet: the server
    // is judged against it.
    if let Some(directory) = DIRECTORY.filter(|_| session::with(|s| s.signed.is_none())) {
        match identity::read_directory(directory) {
            Ok((_, Some(signed))) => session::change(|s| s.signed = Some(signed)),
            Ok((_, None)) => {}
            Err(e) => warn!("directory: {}", e.message()),
        }
    }
    let remembered = trust::key_of(&url);
    let standing = session::with(|session| {
        judge(
            &url,
            reached.proof.as_ref(),
            &reached.challenge,
            session.signed.as_ref(),
            remembered.as_deref(),
            now(),
        )
    });
    let key = reached.proof.as_ref().map(|proof| proof.key.clone());
    if let (Standing::Official { .. } | Standing::Unofficial { .. }, Some(key)) = (&standing, &key)
    {
        trust::remember(&url, key, now());
    }
    if matches!(standing, Standing::Impostor | Standing::KeyChanged) {
        warn!(server = %url, ?standing, "a server that does not prove who it should be");
    }
    // Another server than the one a session is kept for: that session is
    // not this one's.
    if session::with(|session| session.kept.server.as_deref() != Some(url.as_str())) {
        session::closed();
    }
    let too_old = newer_game_needed(&reached.info, env!("CARGO_PKG_VERSION"))
        .map(|needed| tr("reach.too_old", &[("needed", &needed)]));
    let mut said = standing_said(&standing);
    said["url"] = json!(url);
    said["name"] = json!(reached.info.name);
    said["handle"] = json!(reached.info.handle);
    said["version"] = json!(reached.info.version);
    said["registration"] = json!(reached.info.registration);
    said["social"] = json!(reached.info.social);
    // Whether what is sent there, the password's proof included, travels
    // in clear.
    said["unencrypted"] = json!(rustine_game::api::is_unencrypted(&url));
    said["too_old"] = json!(too_old);
    session::change(|session| {
        session.kept.server = Some(url);
        session.info = Some(reached.info);
        session.standing = Some(standing);
        session.held_key = key;
        session.second = None;
    });
    Ok(said)
}

fn trust_anyway() -> Value {
    let changed = session::change(|session| {
        let changed = matches!(session.standing, Some(Standing::KeyChanged));
        if changed {
            session.standing = Some(Standing::Unofficial { first: false });
        }
        changed
            .then(|| session.kept.server.clone().zip(session.held_key.clone()))
            .flatten()
    });
    // A key that changed is the one trusted from now on.
    if let Some((server, key)) = changed {
        trust::remember(&server, &key, now());
    }
    Value::Null
}

/// What a sign-in came to, as the app is told.
fn signed_in(server: &str, username: &str, came: Result<SignedIn, ApiError>) -> Answer {
    match came {
        Ok(SignedIn::Session(session)) => Ok(opened(server, username, *session)),
        Ok(SignedIn::SecondFactor(challenge)) => {
            info!(methods = ?challenge.methods, "sign-in: a second factor asked");
            session::change(|session| {
                session.second = Some(Second {
                    challenge: challenge.challenge,
                    username: username.to_string(),
                    browser: false,
                });
            });
            Ok(json!({ "step": "code", "methods": challenge.methods }))
        }
        Ok(SignedIn::Waiting) => Ok(json!({ "step": "waiting" })),
        // Too old, or tried too often: the password again.
        Err(ApiError::Refused {
            code: Some(ErrorCode::InvalidToken),
            ..
        }) if session::with(|session| session.second.is_some()) => {
            session::change(|session| session.second = None);
            Err(Failure::of(Kind::Expired, game("second.expired")))
        }
        Err(e) => Err(e.into()),
    }
}

/// Signed in: the session kept, the phone's trust with it where it was
/// just given.
fn opened(server: &str, username: &str, session: Session) -> Value {
    info!(%username, enrol = session.enrol.is_some(), "sign-in: signed in");
    let proves = session::with(|s| s.info.as_ref().is_some_and(|info| info.sign_in >= 2));
    // Signed in by a proof, or by the password one last time with its
    // keys: never the password again to this server.
    if proves {
        trust::proven(server, username);
    }
    if let Some(grant) = &session.trusted {
        secrets::set(&secrets::device_key(server, username), &grant.token);
    }
    session::opened(server, &session.user, &session.token);
    json!({
        "step": "in",
        "user": session.user,
        "lang": i18n::language().code(),
        "server": server_said(),
        "enrol": session.enrol,
    })
}

fn reached_server() -> Result<(String, u32), Failure> {
    session::with(|session| {
        let server = session.kept.server.clone()?;
        let sign_in = session.info.as_ref()?.sign_in;
        // Nothing of the player goes to a server that did not prove who
        // it should be, before they said to go on.
        let fine = !matches!(
            session.standing,
            Some(Standing::Impostor | Standing::KeyChanged) | None
        );
        fine.then_some((server, sign_in))
    })
    .ok_or_else(|| Failure::of(Kind::Bad, t("error.bad_request")))
}

fn sign_in(username: &str, password: &str) -> Answer {
    let (server, speaks) = reached_server()?;
    let username = username.trim().to_lowercase();
    let client = Client::new(&server);
    info!(%server, %username, sign_in = speaks, "sign-in: asked");
    if speaks == 0 {
        // A server older than two-step verification.
        let session = client.login(&LoginRequest {
            username: username.clone(),
            password: password.to_string(),
            proof: None,
        })?;
        return Ok(opened(&server, &username, session));
    }
    let trusted = secrets::get(&secrets::device_key(&server, &username));
    // Where the server takes proofs, the password is stretched here.
    let proven = if speaks >= 2 {
        proven::prove(&client, &server, &username, password)?
    } else {
        proven::Proven::default()
    };
    let request = SignIn {
        username: username.clone(),
        password: if proven.proof.is_some() {
            String::new()
        } else {
            password.to_string()
        },
        proof: proven.proof,
        migrate: proven.migrate,
        device: mfa::computer_name(),
        trusted,
        client: Some(env!("CARGO_PKG_VERSION").to_string()),
    };
    signed_in(&server, &username, client.sign_in(&request))
}

fn second() -> Result<(String, Second), Failure> {
    session::with(|session| session.kept.server.clone().zip(session.second.clone()))
        .ok_or_else(|| Failure::of(Kind::Expired, game("second.expired")))
}

fn code_given(code: &str, remember: bool) -> Answer {
    let (server, step) = second()?;
    let request = Code {
        challenge: step.challenge,
        code: code.trim().to_string(),
        remember,
    };
    let came = Client::new(&server).sign_in_code(&request);
    signed_in(&server, &step.username, came)
}

fn browser(remember: bool) -> Answer {
    let (server, step) = second()?;
    let approval = Client::new(&server).sign_in_browser(&ToBrowser {
        challenge: step.challenge,
        remember,
    })?;
    // Opened only if it is the server's own.
    if !approval.url.starts_with(&format!("{server}/")) {
        return Err(Failure::of(Kind::Withheld, game("second.odd_page")));
    }
    session::change(|session| {
        if let Some(step) = session.second.as_mut() {
            step.browser = true;
        }
    });
    Ok(json!({ "url": approval.url, "code": approval.code, "expires_at": approval.expires_at }))
}

fn wait() -> Answer {
    let (server, step) = second()?;
    let came = Client::new(&server).sign_in_wait(&Wait {
        challenge: step.challenge,
    });
    // A look that did not come through: the next one may.
    if matches!(came, Err(ApiError::Network(_))) {
        return Ok(json!({ "step": "waiting" }));
    }
    signed_in(&server, &step.username, came)
}

fn sign_out() -> Value {
    if let Some((server, token)) = session::signed_in() {
        let client = Client::new(&server);
        // Nothing more is pushed to this phone for the account it leaves.
        push::unsubscribe(Some((&client, &token)));
        if let Err(e) = client.logout(&token) {
            // Forgotten here all the same: the server lets it end by itself.
            warn!("sign-out: {}", e.message());
        }
    }
    session::closed();
    Value::Null
}

/// What the server signed in to offers, for the pages to show what it
/// has.
fn server_said() -> Value {
    session::with(|session| {
        let info = session.info.as_ref();
        json!({
            "url": session.kept.server,
            "name": info.map(|info| info.name.clone()),
            "handle": info.and_then(|info| info.handle.clone()),
            "social": info.is_some_and(|info| info.social),
            "riding_now": info.is_some_and(|info| info.riding_now),
            "follow_back": info.is_some_and(|info| info.follow_back),
            "achievements": info.is_some_and(|info| info.achievements),
            "remote": info.is_some_and(|info| info.remote),
            "meetups": info.is_some_and(|info| info.meetups),
        })
    })
}

fn me() -> Answer {
    let me = signed(|client, token| client.me(token))?;
    // What the server offers, asked again each time the app opens: a
    // server is updated between two of them.
    if let Some((server, _)) = session::signed_in() {
        match Client::new(&server).server_info() {
            Ok(info) => session::change(|session| session.info = Some(info)),
            Err(e) => warn!("server: {}", e.message()),
        }
    }
    session::speak(me.lang.as_deref());
    Ok(json!({ "user": me, "lang": i18n::language().code(), "server": server_said() }))
}

fn riding() -> Answer {
    if !session::with(|s| s.info.as_ref().is_some_and(|info| info.riding_now)) {
        return Ok(json!([]));
    }
    signed(|client, token| {
        let now = client.riding(token)?;
        if now.is_empty() {
            return Ok(json!([]));
        }
        let places = places::of(client, token);
        Ok(json!(
            now.iter()
                .map(|riding| views::riding(riding, &places))
                .collect::<Vec<Value>>()
        ))
    })
}

fn rider(username: &str) -> Answer {
    signed(|client, token| {
        let username = named(username)?;
        let mut said = views::card(&client.rider_card(token, &username)?);
        // What they achieved that they show on their card.
        let shown = client
            .rider_achievements(token, &username)
            .map(|shown| shown.showcase)
            .unwrap_or_default();
        said["achieved"] = views::showcase(&shown);
        Ok(said)
    })
}

/// A rider's picture, kept in the app's cache under the server's name,
/// theirs and when it last changed: fetched once, then read from there.
fn avatar(username: &str, stamp: Option<i64>) -> Answer {
    signed(|client, token| {
        let username = named(username)?;
        let server = session::with(|session| session.kept.server.clone()).unwrap_or_default();
        let host: String = rustine_game::menus::host(&server)
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let Some(dir) = folders::cache().map(|cache| cache.join("avatars").join(host)) else {
            return Ok(Value::Null);
        };
        let path = dir.join(format!("{username}-{}.png", stamp.unwrap_or(0)));
        if stamp.is_some() && path.is_file() {
            return Ok(json!(path));
        }
        let Some(png) = client.avatar(token, &username)? else {
            return Ok(Value::Null);
        };
        let kept = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, png));
        match kept {
            Ok(()) => Ok(json!(path)),
            Err(e) => {
                warn!("avatar: not kept ({e})");
                Ok(Value::Null)
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::tests::fresh;

    fn asked(request: Value) -> Value {
        serde_json::from_str(&answer(&request.to_string())).unwrap()
    }

    #[test]
    fn a_first_start_has_nobody_signed_in() {
        let _alone = fresh();
        let said = asked(json!({ "ask": "start" }));
        assert_eq!(said["ok"]["signed_in"], false);
        assert_eq!(said["ok"]["username"], Value::Null);
        // Tests read French.
        assert_eq!(said["ok"]["lang"], "fr");
        assert_eq!(said["ok"]["version"], env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn what_needs_a_session_says_there_is_none() {
        let _alone = fresh();
        let said = asked(json!({ "ask": "me" }));
        assert_eq!(said["error"]["kind"], "session");
        assert_eq!(said["error"]["message"], t("session.over"));
    }

    #[test]
    fn a_request_not_understood_is_a_fault_and_says_nothing_of_itself() {
        let _alone = fresh();
        for request in [
            "{\"ask\":\"sign_in\",\"username\":\"lea\"}",
            "{\"ask\":\"no_such\"}",
            "not json",
        ] {
            let said: Value = serde_json::from_str(&answer(request)).unwrap();
            assert_eq!(said["error"]["kind"], "bad", "{request}");
        }
    }

    #[test]
    fn no_password_goes_to_a_server_not_reached() {
        let _alone = fresh();
        let said = asked(json!({ "ask": "sign_in", "username": "lea", "password": "secret" }));
        assert_eq!(said["error"]["kind"], "bad");
        // Nor to one that did not prove who it should be.
        session::change(|session| {
            session.kept.server = Some("https://rustine.example.org".into());
            session.info = Some(
                serde_json::from_value(json!({
                    "name": "Essai", "version": "0.99.0", "initialized": true, "sign_in": 2
                }))
                .unwrap(),
            );
            session.standing = Some(Standing::Impostor);
        });
        let said = asked(json!({ "ask": "sign_in", "username": "lea", "password": "secret" }));
        assert_eq!(said["error"]["kind"], "bad");
    }

    #[test]
    fn a_code_without_a_sign_in_that_waits_is_too_late() {
        let _alone = fresh();
        let said = asked(json!({ "ask": "code", "code": "123456" }));
        assert_eq!(said["error"]["kind"], "expired");
    }

    #[test]
    fn a_standing_is_said_in_the_games_words() {
        let said = standing_said(&Standing::Impostor);
        assert_eq!(said["standing"], "impostor");
        assert_eq!(
            said["warning"]["title"],
            "Ce serveur n'est pas celui qu'il dit"
        );
        let said = standing_said(&Standing::KeyChanged);
        assert_eq!(
            said["warning"]["go_on"],
            "Je sais qu'elle a changé : continuer"
        );
        let said = standing_said(&Standing::Official {
            handle: "rustine".into(),
        });
        assert_eq!(said["standing"], "official");
        assert_eq!(said["warning"], Value::Null);
        assert_eq!(said["line"], "✓ Serveur officiel de l'annuaire : @rustine");
    }

    #[test]
    fn a_key_that_changed_is_trusted_once_the_player_says_so() {
        let _alone = fresh();
        session::change(|session| {
            session.kept.server = Some("https://changed.example.org".into());
            session.standing = Some(Standing::KeyChanged);
            session.held_key = Some("k2".into());
        });
        asked(json!({ "ask": "trust_anyway" }));
        assert_eq!(
            trust::key_of("https://changed.example.org").as_deref(),
            Some("k2")
        );
        session::with(|session| {
            assert_eq!(
                session.standing,
                Some(Standing::Unofficial { first: false })
            );
        });
    }
}
