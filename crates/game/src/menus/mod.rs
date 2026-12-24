//! The menus, whatever draws them: which screen is up, what the player
//! typed, what the server answered, and what each answer leads to. A game
//! shell draws the screen [`Menus::screen`] names from this state, calls
//! the methods for what the player does, and [`Menus::receive`] every
//! frame. Calls to the server run on threads of their own: the one a
//! screen waits for ([`Menus::run`], one at a time), and those nothing
//! waits for ([`Menus::run_quietly`]), which go with the session.

pub mod account;
pub mod achievements;
pub mod away;
pub mod boards;
pub mod feedback;
pub mod fitness;
pub mod identity;
pub mod locker;
pub mod mfa;
pub mod people;
pub mod privacy;
pub mod profile;
pub mod proposals;
pub mod recap;
pub mod riders;
pub mod rides;
pub mod routes;
pub mod sealed;
pub mod settings;
pub mod tabs;
pub mod training;
pub mod update;
pub mod welcome;

use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use rustine_net::activity::{ActivityDetail, ActivitySummary};
use rustine_net::api::{
    AccountState, AccountStatus, ErrorCode, LoginRequest, Registration, ServerInfo, Session,
    SetupRequest, UserInfo,
};
use rustine_net::connections::{ConnectionSettings, Connections, Export, LinkStart};
use rustine_net::directory::{Instance, validate_url};
use rustine_net::identity::{DirectoryList, Standing};
use rustine_net::mfa::{BrowserApproval, Code, Enrol, Policy, SignIn, SignedIn};
use rustine_net::rules::{self, PasswordError, UsernameError};
use rustine_net::social::{self, Bravos, Circle, FeedRide};
use rustine_net::version::Version;
use tracing::{info, warn};

use crate::api::{ApiError, Client, normalize_server};
use crate::config::Config;
use crate::i18n::{self, t};
use crate::recorder::Recorder;
use crate::route::Found;
use crate::secrets;
use crate::tr;
use crate::update::Updater;
use crate::{proven, trust};

/// Shown as an example in the server field.
pub const EXAMPLE_SERVER: &str = "rustine.example.org";

/// The server a build proposes until the player chooses one: set when the
/// game is built for the players of an instance, absent otherwise.
pub const DEFAULT_SERVER: Option<&str> = option_env!("RUSTINE_DEFAULT_SERVER");

/// The server whose directory of instances the game offers to choose from,
/// e.g. `https://rustine.example.org`: set when the game is built, absent
/// otherwise (the address is then typed).
pub const DIRECTORY: Option<&str> = option_env!("RUSTINE_DIRECTORY_URL");

/// The screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Screen {
    #[default]
    Connect,
    Setup,
    Login,
    /// A server that did not prove who it should be (`identity.rs`).
    Identity,
    /// The second factor of a sign-in (`mfa.rs`).
    SecondFactor,
    /// What the server asks of an account without a second factor.
    Enrol,
    /// The vault's recovery key, shown once (`sealed.rs`).
    RecoveryKey,
    /// A vault a reset locked: its recovery key is asked for.
    VaultLocked,
    /// The password asked for again, for the vault.
    Shield,
    /// Asking for an account.
    Register,
    /// At a start, who rides (`riders.rs`): the account of the session
    /// this computer keeps, once the server knew it, to go on as.
    Riders,
    /// Where an account that cannot log in yet stands.
    Account,
    /// A first start's way round what matters (`welcome.rs`), before
    /// the home page.
    Welcome,
    /// The home page of an account.
    Menu,
    /// Where to ride: the velodrome, or one of this computer's routes,
    /// country by country.
    Routes,
    /// The sessions to ride (`training.rs`).
    Training,
    /// What a session ridden came to.
    SessionDone,
    /// What a ride kept came to (`recap.rs`): a session's is under its
    /// summary.
    RideDone,
    /// The rider's rides, the latest first.
    Rides,
    /// The riders of the server: who the player follows, who follows
    /// them, and the latest rides of those followed.
    People,
    /// The Vestiaire: the rider's colours.
    Locker,
    /// Who the rider is: their names, picture, country, weight
    /// (`profile.rs`).
    Profile,
    /// Their FTP and highest heart rate, their zones, how they went
    /// (`fitness.rs`), from the profile.
    Fitness,
    /// What the rider achieves (`achievements.rs`), from the profile.
    Achievements,
    /// One of the rider's rides, looked at closely.
    Activity,
    /// Where rides go on to: Strava, and what they say.
    Settings,
    /// A route on its way to the screen.
    Loading,
    Ride,
}

/// What the loading screen shows of a route on its way.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Loading {
    /// Its name, length (m) and climb (m), once it is read.
    pub route: Option<(String, f32, f32)>,
    pub step: Option<crate::prepare::Step>,
    /// How far, 0 to 1.
    pub share: f32,
    /// Its travel poster (`poster.rs`), when it has one.
    pub poster: Option<std::path::PathBuf>,
    /// What the menus knew of it, for the poster the game draws of a
    /// route that has none: its profile and its line.
    pub overview: Option<rustine_world::Overview>,
    /// What the screen tells of what it holds, once it is read.
    pub facts: Vec<String>,
}

/// Answers from background calls.
pub enum Reply {
    Server(String, Result<Box<identity::Reached>, ApiError>),
    Session(Result<Session, ApiError>),
    /// A step of signing in, for the account of this user name.
    SignedIn(String, Result<SignedIn, ApiError>),
    /// Where a browser is to approve a sign-in with a security key.
    ToBrowser(Result<BrowserApproval, ApiError>),
    /// Something done that says nothing back.
    Nothing,
    /// About the vault (`sealed.rs`).
    Sealed(sealed::Answer),
    Me(Result<UserInfo, ApiError>),
    LoggedOut,
    /// An account was asked for.
    Registered(Result<AccountStatus, ApiError>),
    /// The verification mail was asked for again.
    Resent(Result<(), ApiError>),
    /// How many accounts wait for this administrator.
    /// The instances the directory lists, and its list as it signed it.
    Directory(Result<(Vec<Instance>, Option<DirectoryList>), ApiError>),
    /// The rider's colours were saved with the account.
    Profile(Result<UserInfo, ApiError>),
    /// The language chosen in the game was kept with the account.
    Language(Result<UserInfo, ApiError>),
    /// The rider's latest rides.
    Rides(Result<Vec<ActivitySummary>, ApiError>),
    /// One of them, second by second.
    Ride(i64, Result<Box<ActivityDetail>, ApiError>),
    /// One of them was to be forgotten.
    RideDeleted(i64, Result<(), ApiError>),
    /// Where the player's rides go on to.
    Connections(Result<Connections, ApiError>),
    /// The way to Strava, to link an account there.
    LinkStarted(Result<LinkStart, ApiError>),
    Unlinked(Result<(), ApiError>),
    /// Who the player follows and who follows them.
    Circle(Result<Circle, ApiError>),
    /// The latest rides of those followed.
    Feed(Result<Vec<FeedRide>, ApiError>),
    Riding(Result<Vec<rustine_net::social::RidingNow>, ApiError>),
    /// The rides with friends to come, and one of them answered.
    Meetups(Result<Vec<rustine_net::meetups::Meetup>, ApiError>),
    Meetup(Result<rustine_net::meetups::Meetup, ApiError>),
    /// What waits for an administrator, counted (`away.rs`).
    Waiting(Result<rustine_net::api::AdminWaiting, ApiError>),
    /// The riders found for what was typed.
    Found(String, Result<Vec<social::Found>, ApiError>),
    /// A ride of the feed was given a bravo, or no longer.
    Bravo(i64, Result<Bravos, ApiError>),
    /// Who gave a bravo to one of the player's rides.
    Bravos(i64, Result<Bravos, ApiError>),
    /// What the player is told of, as answered to an ask of the tab
    /// (counted: see `People`).
    Notices(u64, Result<social::Notices, ApiError>),
    /// Of what they are told by mail.
    Mails(Result<social::MailSettings, ApiError>),
    /// What the player told the administrators went, or not.
    Reported(Result<(), ApiError>),
    /// What the player saw wrong on a route went, with its picture, or
    /// not.
    RouteReported(Result<(), ApiError>),
    /// A route's board, by its room.
    Board(String, Result<rustine_net::routes::Board, ApiError>),
    /// How many ride each road now.
    Rooms(Result<Vec<rustine_net::ride::RoomCount>, ApiError>),
    /// What all the members rode.
    Stats(Result<rustine_net::api::ServerStats, ApiError>),
    /// A rider's picture, by their user name: none when they have none.
    Avatar(String, Result<Option<Vec<u8>>, ApiError>),
    /// A rider's card, by their user name.
    Card(String, Result<rustine_net::social::RiderCard, ApiError>),
    /// What a route's riders think of it, once the player gave stars.
    Rated(String, Result<rustine_net::routes::Rating, ApiError>),
    /// A GPX file chosen to propose, read.
    TrackRead(proposals::TrackRead),
    /// The player's proposals.
    Proposals(Result<Vec<rustine_net::routes::Proposal>, ApiError>),
    /// A track proposed went, or not.
    Proposed(Result<rustine_net::routes::Proposal, ApiError>),
    /// What the player lets the game tell; `true` when asked as the
    /// session starts.
    Consent(Result<rustine_net::telemetry::Consent, ApiError>, bool),
    /// What the game told went, or not.
    Told(Result<(), ApiError>),
    /// The rider's fitness; `true` when a ride just reached the server,
    /// whose offers are shown.
    Fitness(Result<rustine_net::fitness::Fitness, ApiError>, bool),
    /// What the account says once a first start's rider step was kept:
    /// the account where the year or the sex changed, the fitness where
    /// the FTP or the heart did.
    WelcomeKept(
        Result<
            (
                Option<rustine_net::api::UserInfo>,
                Option<rustine_net::fitness::Fitness>,
            ),
            ApiError,
        >,
    ),
    /// The fitness page was kept: the account and the fitness, as they
    /// are now.
    FitnessSaved(Result<(UserInfo, rustine_net::fitness::Fitness), ApiError>),
    Achievements(Result<rustine_net::achievements::Mine, ApiError>),
    /// The training plan the rider follows (`training.rs`); `true` where
    /// the player changed it.
    Training(Result<rustine_net::training::Training, ApiError>, bool),
    RiderAchievements(String, Result<rustine_net::achievements::Shown, ApiError>),
    /// An offer said no to went, or not.
    Declined(Result<(), ApiError>),
    /// Where a ride stands at Strava: `asked` when the player sent it
    /// there, not when the game merely looked.
    Export {
        id: i64,
        asked: bool,
        answer: Result<Export, ApiError>,
    },
}

/// Who rides, as the game starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    /// Asked (« Qui roule ? »), where this computer remembers riders.
    Asked,
    /// Who rode last goes on: in a preview, or in a game that takes the
    /// place of one whose player was in (an update, another card).
    Same,
    /// Who rode last goes on, but for one who asks for their code: the
    /// game started with the computer, into the notification area, to
    /// tell them what happens (`crate::away`).
    SameUnlessCoded,
}

impl Who {
    /// Whether who rides is asked, who rode last asking for their code
    /// (`coded`) or not.
    pub fn asks(self, coded: bool) -> bool {
        match self {
            Self::Asked => true,
            Self::Same => false,
            Self::SameUnlessCoded => coded,
        }
    }
}

/// What the menus remember while the player types.
#[derive(Default)]
pub struct Menus {
    /// The player's vault (`sealed.rs`).
    pub sealed: sealed::Sealed,
    /// The game waits in the notification area: what the server says is
    /// looked at as it is there (`away.rs`), and nothing is shown.
    pub away: bool,
    /// When the game looks at the server again while away.
    away_looks: away::Looks,
    /// What waits for an administrator, as the server last said.
    pub admin_waiting: Option<rustine_net::api::AdminWaiting>,
    /// The answers that came, counted, of those looked at while away.
    pub came: away::Came,
    /// The screen that is up.
    pub screen: Screen,
    pub server: String,
    pub server_info: Option<ServerInfo>,
    pub code: String,
    pub username: String,
    pub display_name: String,
    pub password: String,
    pub password_again: String,
    /// The screen whose passwords are shown as typed, by the eye beside
    /// their field: on that one only, hidden again once another is up
    /// (`hide_passwords`, as the game shell sees one come).
    revealed: Option<Screen>,
    pub email: String,
    /// A word for the administrator, when asking for an account.
    pub message: String,
    pub error: Option<String>,
    /// Good news to show, such as a mail sent again.
    pub notice: Option<String>,
    pub user: Option<UserInfo>,
    /// The country the locker shows, as its code: the account's, until
    /// another is picked there and saved.
    pub country: Option<String>,
    /// The locker's page that is up.
    pub locker_group: locker::Group,
    /// Where the account stands, when it cannot log in yet.
    pub account_state: Option<AccountState>,
    /// What the game made of the server, once it answered.
    pub standing: Option<Standing>,
    /// The directory's list, as it signed it.
    pub signed: Option<DirectoryList>,
    /// The key the server proved, until the player decides about it.
    held_key: Option<String>,
    /// A sign-in waiting for its second factor.
    pub second: Option<mfa::SecondStep>,
    /// What the server asks of the account, without a second factor.
    pub enrol: Option<Enrol>,
    /// The instances to choose from, once the directory answered.
    pub directory: Vec<Instance>,
    pub directory_asked: bool,
    /// The player would rather type an address than choose from the list.
    pub other_server: bool,
    /// The handle of the instance picked in the list, until it answers.
    pub picked: Option<String>,
    /// The server the game starts with (the one gone to last, else the
    /// one it was built for: @rustine) is being reached, or could not be:
    /// it is the one used until the player asks for another, the choice
    /// of a server waiting for their word ([`Menus::choose_server`]).
    pub starting: bool,
    /// The riders this computer remembers (`crate::riders`), asked
    /// among at a start (`riders.rs`).
    pub riders: crate::riders::Riders,
    /// The rider whose forgetting is asked, to be said yes to.
    pub forgetting: Option<usize>,
    /// The rider chosen whose code is asked, and what is typed of it.
    pub unlocking: Option<riders::Unlocking>,
    /// Codes typed wrong in a row, and until when no other is tried.
    pub pin_misses: u32,
    pub pin_wait: Option<std::time::Instant>,
    /// The code the rider is giving themselves, on their profile.
    pub pin_form: Option<riders::PinForm>,
    /// The screen "try without an account" was asked on, to go back to
    /// from the choice of a road; none in demo mode, and none for who
    /// comes to that choice from the menu.
    pub tried_from: Option<Screen>,
    /// Where the ride being ridden was started from.
    pub ride_from: Screen,
    /// The route on its way to the screen, while it loads.
    pub loading: Loading,
    /// The country looked at on the choice of a road, and the road picked.
    pub choice: routes::Choice,
    /// The ride asks whether it is to end.
    pub ending: bool,
    /// What was ridden, as far as the server said.
    pub rides: rides::Rides,
    /// Where rides go on to, as far as the server said.
    pub settings: settings::Settings,
    /// A first start's way round what matters.
    pub welcome: welcome::Welcome,
    /// The riders of the server, as far as it said.
    pub people: people::People,
    /// What the player tells the administrators: a comment, a problem.
    pub feedback: feedback::Feedback,
    /// The routes' best times and stars, as far as the server said.
    pub boards: boards::Boards,
    /// How many ride each road now, as far as the server said.
    pub rooms: routes::Rooms,
    /// The tracks the player proposed, and the one on its way.
    pub proposals: proposals::Proposals,
    /// What the player lets the game tell.
    pub privacy: privacy::Privacy,
    /// What is typed on the profile page.
    pub profile: profile::Form,
    /// The riders' pictures, as far as the server said.
    pub avatars: profile::Avatars,
    /// Another rider's card, over the page.
    pub card: Option<profile::Card>,
    /// The rider's fitness, as far as the server said, and its page.
    pub fitness: fitness::Page,
    /// What the rider achieves, as far as the server said.
    pub achievements: achievements::Page,
    /// The Training tab, and what the last session came to.
    pub training: training::Training,
    /// What the last ride kept came to (`recap.rs`).
    pub recap: Option<recap::Recap>,
    /// What all the server's members rode, once asked for (`want_stats`).
    pub stats: Option<rustine_net::api::ServerStats>,
    stats_asked: bool,
    /// The screen up at the last frame, and the page of the settings:
    /// leaving one sees its news.
    last_screen: (Screen, Option<settings::Tab>),
    /// The call the screen waits for: one at a time.
    pending: Option<Mutex<mpsc::Receiver<Reply>>>,
    /// Calls nothing waits for: their answers change what a screen shows
    /// when they come. They belong to a session, and go with it.
    quiet: Vec<Mutex<mpsc::Receiver<Reply>>>,
}

impl Menus {
    /// Whether the screen waits for the server.
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Runs a call the screen waits for: one at a time, with a spinner.
    pub fn run(&mut self, job: impl FnOnce() -> Reply + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
        self.pending = Some(Mutex::new(rx));
        self.error = None;
        self.notice = None;
    }

    /// Runs a call nobody waits for: no spinner, and what the screen says
    /// stays.
    pub fn run_quietly(&mut self, job: impl FnOnce() -> Reply + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
        self.quiet.push(Mutex::new(rx));
    }

    /// Where the game opens: on who rides, where this computer remembers
    /// riders and `who` asks, else on what the remembered server allows
    /// (see [`Menus::answer`]), or on the choice of a server. `asked`:
    /// the command line's `--server`, which goes there.
    pub fn start(&mut self, config: &mut Config, asked: Option<&str>, who: Who) {
        if let Some(server) = asked
            && config.server.as_deref() != Some(server)
        {
            config.server = Some(server.to_string());
            config.token = None;
        }
        self.server = config
            .server
            .clone()
            .or_else(|| DEFAULT_SERVER.map(str::to_string))
            .unwrap_or_default();
        self.username = config.username.clone().unwrap_or_default();
        self.riders = crate::riders::Riders::load(config);
        self.riders_here(config);
        // A server the command line gave goes on as who rode last, but for
        // one who asks for their code.
        let coded = self.riders.pinned(&self.server, &self.username);
        let asked = asked.filter(|_| !coded);
        if who.asks(coded) && asked.is_none() && !self.riders.is_empty() {
            // Nothing of anyone opens before they are chosen.
            self.screen = Screen::Riders;
            return;
        }
        if !self.server.trim().is_empty() {
            self.starting = true;
            self.check_server();
        }
    }

    /// The player asks for the choice of a server, rather than the one
    /// the game starts with.
    pub fn choose_server(&mut self) {
        self.starting = false;
        self.error = None;
    }

    /// Asks the server typed or picked who it is.
    pub fn check_server(&mut self) {
        self.reach(true);
    }

    /// Asks the server who it is; with the session this computer keeps
    /// for the player there (`kept`), or for a sign-in with their password.
    fn reach(&mut self, kept: bool) {
        let server = self.server.clone();
        let username = if kept {
            self.username.trim().to_lowercase()
        } else {
            String::new()
        };
        self.standing = None;
        // The directory's signed list, where the game has none yet: the
        // server is judged against it.
        let directory = DIRECTORY.filter(|_| self.signed.is_none());
        self.run(move || {
            let reached = identity::reach(&server).map(|mut reached| {
                // The session kept for the player on this server.
                if !username.is_empty() {
                    let key = secrets::session_key(&normalize_server(&server), &username);
                    reached.session = secrets::get(&key).map(secrets::Remembered);
                }
                reached.listed = directory.and_then(|directory| {
                    identity::read_directory(directory)
                        .map_err(|e| warn!("directory: {}", e.message()))
                        .ok()
                });
                Box::new(reached)
            });
            Reply::Server(server, reached)
        });
    }

    /// Asks the directory for the instances to choose from, once: when
    /// they are to be chosen from, not while the game is on the server it
    /// starts with (whose error asking would clear).
    pub fn ask_directory(&mut self) {
        let wanted = !self.directory_asked && !self.busy() && !self.starting;
        if let Some(directory) = DIRECTORY.filter(|_| wanted) {
            self.directory_asked = true;
            self.run(move || Reply::Directory(identity::read_directory(directory)));
        }
    }

    /// The instance of the directory chosen for the player at first: the
    /// server they went to last (or the game's own), else the
    /// directory's, else the first.
    pub fn chosen_instance(&self) -> Option<usize> {
        identity::chosen(&self.directory, &self.server, DIRECTORY)
    }

    /// Picks an instance of the directory.
    pub fn pick(&mut self, instance: &Instance) {
        self.server = instance.url.clone();
        self.picked = Some(instance.handle.clone());
        self.check_server();
    }

    /// Logs in with what was typed: on a server that knows two-step
    /// verification, the password first, with the token this computer
    /// was trusted with, if any; else as games always did.
    pub fn login(&mut self) {
        let server = self.server.clone();
        let username = self.username.trim().to_lowercase();
        let password = self.password.clone();
        let signs_in = self
            .server_info
            .as_ref()
            .is_some_and(|info| info.sign_in >= 1);
        info!(
            server = %normalize_server(&server),
            %username,
            sign_in = self.server_info.as_ref().map(|info| info.sign_in),
            "sign-in: asked"
        );
        if !signs_in {
            let req = LoginRequest {
                username,
                password,
                proof: None,
            };
            self.run(move || Reply::Session(Client::new(&server).login(&req)));
            return;
        }
        let proves = self
            .server_info
            .as_ref()
            .is_some_and(|info| info.sign_in >= 2);
        let slot = Arc::clone(&self.sealed.slot);
        self.run(move || {
            let url = normalize_server(&server);
            let client = Client::new(&server);
            let trusted = secrets::get(&secrets::device_key(&url, &username));
            info!(
                proof = proves,
                trusted = trusted.is_some(),
                "sign-in: what goes with the password"
            );
            // Where the server takes proofs, the password is stretched here.
            let mut proven = if proves {
                match proven::prove(&client, &url, &username, &password) {
                    Ok(proven) => proven,
                    Err(e) => return Reply::SignedIn(username, Err(e)),
                }
            } else {
                proven::Proven::default()
            };
            // The key that opens the vault, for the session to come.
            if let (Some(kek), Ok(mut slot)) = (proven.kek.take(), slot.lock()) {
                *slot = Some(kek);
            }
            let req = SignIn {
                username: username.clone(),
                password: if proven.proof.is_some() {
                    String::new()
                } else {
                    password
                },
                proof: proven.proof,
                migrate: proven.migrate,
                device: mfa::computer_name(),
                trusted,
                client: Some(env!("CARGO_PKG_VERSION").to_string()),
            };
            Reply::SignedIn(username, client.sign_in(&req))
        });
    }

    /// Gives the code typed for the sign-in that waits for one.
    pub fn give_code(&mut self) {
        let Some(step) = self.second.as_ref() else {
            return;
        };
        let server = self.server.clone();
        let username = step.username.clone();
        let req = Code {
            challenge: step.challenge.clone(),
            code: step.code.trim().to_string(),
            remember: step.trust,
        };
        self.run(move || Reply::SignedIn(username, Client::new(&server).sign_in_code(&req)));
    }

    /// "Later": a recommendation is not made again for a month; what is
    /// required before a day is asked again at the next sign-in.
    pub fn enrol_later(&mut self, config: &Config) {
        let recommended = self
            .enrol
            .as_ref()
            .is_some_and(|enrol| enrol.policy == Policy::Recommended);
        if let (true, Some(token)) = (recommended, config.token.clone()) {
            let server = self.server.clone();
            self.run_quietly(move || {
                if let Err(e) = Client::new(&server).mfa_later(&token) {
                    warn!("mfa: not put off: {}", e.message());
                }
                Reply::Nothing
            });
        }
        self.enrol = None;
        self.screen = Screen::Menu;
    }

    /// Back from the website, where a second factor was perhaps added:
    /// what the account is now.
    pub fn enrol_check(&mut self, config: &Config) {
        if let Some(token) = config.token.clone() {
            let server = self.server.clone();
            self.run(move || Reply::Me(Client::new(&server).me(&token)));
        }
    }

    /// Makes the first account, the administrator's, with the setup code.
    pub fn setup(&mut self) {
        let server = self.server.clone();
        let address = self.email.trim().to_string();
        let mut req = SetupRequest {
            code: self.code.trim().to_string(),
            username: self.username.trim().to_string(),
            password: self.password.clone(),
            new_password: None,
            display_name: Some(self.display_name.trim().to_string()).filter(|d| !d.is_empty()),
            email: Some(address).filter(|a| !a.is_empty()),
        };
        let proves = self.proves();
        let slot = Arc::clone(&self.sealed.slot);
        self.run(move || {
            // Where the server takes proofs, it never sees the password.
            if proves {
                match proven::new_keys(&req.password) {
                    Ok((new, kek)) => {
                        req.new_password = Some(new);
                        req.password.clear();
                        if let Ok(mut slot) = slot.lock() {
                            *slot = Some(kek);
                        }
                    }
                    Err(e) => return Reply::Session(Err(e)),
                }
            }
            Reply::Session(Client::new(&server).setup(&req))
        });
    }

    /// Whether the server takes proofs of passwords (`crate::proven`).
    pub(crate) fn proves(&self) -> bool {
        self.server_info
            .as_ref()
            .is_some_and(|info| info.sign_in >= 2)
    }

    /// Whether what was typed on the setup screen can be sent, and what
    /// is not right in it (none while nothing is typed).
    pub fn setup_form(&self) -> (bool, Option<String>) {
        let problem = if self.code.trim().is_empty() {
            None
        } else if let Some(p) = username_problem(self.username.trim()) {
            (!self.username.is_empty()).then(|| p.to_string())
        } else if let Some(p) = password_problem(&self.password) {
            (!self.password.is_empty()).then_some(p)
        } else if self.password != self.password_again {
            (!self.password_again.is_empty()).then(|| t("error.passwords_differ").to_string())
        } else {
            None
        };
        let address = self.email.trim();
        let address_ok = address.is_empty() || rules::validate_email(address).is_ok();
        let ready = !self.code.trim().is_empty()
            && username_problem(self.username.trim()).is_none()
            && password_problem(&self.password).is_none()
            && self.password == self.password_again
            && address_ok;
        (ready, problem)
    }

    /// Whether the address typed can be asked who it is.
    pub fn server_ready(&self) -> bool {
        !self.server.trim().is_empty()
    }

    /// Whether what is typed can be sent to log in.
    pub fn login_ready(&self) -> bool {
        !self.username.trim().is_empty() && !self.password.is_empty()
    }

    /// Whether a recovery key is typed, to open a vault a reset locked.
    pub fn unlock_ready(&self) -> bool {
        !self.sealed.typed.trim().is_empty()
    }

    /// Whether the password is typed again, for the vault.
    pub fn shield_ready(&self) -> bool {
        !self.password.is_empty()
    }

    /// Whether the passwords of the screen up are shown as typed.
    pub fn password_shown(&self) -> bool {
        self.revealed == Some(self.screen)
    }

    /// Another screen is up: its passwords hidden, as they are at first.
    pub fn hide_passwords(&mut self) {
        self.revealed = None;
    }

    /// The eye beside a password: shown as typed, or hidden again.
    pub fn reveal_password(&mut self) {
        self.revealed = if self.password_shown() {
            None
        } else {
            Some(self.screen)
        };
    }

    /// What the forms make of what is typed: whether each one's button
    /// can be pressed, and the problem it says. The game shell builds a
    /// page again when this changes, and not at each key, the fields
    /// showing what is typed: a button built greyed while its fields
    /// were empty stayed so, and only Enter sent the form.
    pub fn forms_say(&self) -> String {
        format!(
            "{:?}",
            (
                self.server_ready(),
                self.setup_form(),
                self.login_ready(),
                self.second.as_ref().map(mfa::SecondStep::ready),
                self.register_ready(),
                self.register_problem(),
                self.resendable(),
                self.unlock_ready(),
                self.shield_ready(),
                self.password_shown(),
            )
        )
    }

    /// Logs out: the session ends here and on the server.
    pub fn logout(&mut self, token: Option<String>) {
        let server = self.server.clone();
        if let Some(token) = token {
            self.run(move || {
                let _ = Client::new(&server).logout(&token);
                Reply::LoggedOut
            });
        }
    }

    /// Whether this server shares routes, with a member logged in to get
    /// them.
    pub fn shares_routes(&self) -> bool {
        self.user.is_some() && self.server_info.as_ref().is_some_and(|info| info.routes)
    }

    /// Whether this server keeps its players' rides: an older one does
    /// not, and nothing is recorded for it.
    pub fn keeps_rides(&self) -> bool {
        self.server_info
            .as_ref()
            .is_some_and(|info| info.activities)
    }

    /// Whether this server takes requests for accounts.
    pub fn takes_accounts(&self) -> bool {
        self.server_info
            .as_ref()
            .is_some_and(|i| i.registration == Registration::Approval)
    }

    /// The server's name, or its address while it has not said.
    pub fn server_name(&self) -> String {
        self.server_info
            .as_ref()
            .map(|i| i.name.clone())
            .unwrap_or_else(|| self.server.clone())
    }

    /// Every frame: what all the members rode is asked for when the
    /// home page shows, once until a ride of the player's is kept.
    pub fn want_stats(&mut self, token: Option<&str>) {
        let takes = self.user.is_some() && self.server_info.as_ref().is_some_and(|i| i.stats);
        let Some(token) = token.filter(|_| takes && self.screen == Screen::Menu) else {
            return;
        };
        if self.stats_asked {
            return;
        }
        self.stats_asked = true;
        let (server, token) = (self.server.clone(), token.to_string());
        self.run_quietly(move || Reply::Stats(Client::new(&server).stats(&token)));
    }

    /// Asks for the rider's latest rides.
    pub fn fetch_rides(&mut self, token: String) {
        let server = self.server.clone();
        self.run_quietly(move || {
            Reply::Rides(Client::new(&server).activities(&token, rides::LISTED))
        });
    }

    /// Opens a ride of the list, and asks for its seconds.
    pub fn open_ride(&mut self, ride: ActivitySummary, token: Option<String>) {
        let (server, id, bravos) = (self.server.clone(), ride.id, ride.bravos);
        self.rides.shown = Some(rides::Shown::new(ride));
        if matches!(self.screen, Screen::Menu | Screen::Rides) {
            self.rides.back = Some(self.screen);
        }
        self.error = None;
        self.screen = Screen::Activity;
        if let Some(token) = token {
            if bravos > 0 {
                let (server, token) = (server.clone(), token.clone());
                self.run_quietly(move || {
                    Reply::Bravos(id, Client::new(&server).bravos(&token, id))
                });
            }
            // Sealed, it opens here with the vault's key.
            let open = self.sealed.open.clone();
            self.run_quietly(move || {
                let detail = Client::new(&server)
                    .activity(&token, id)
                    .and_then(|mut detail| {
                        if let Some(sealed) = detail.seal.take() {
                            let client_id = detail.client_id.clone().unwrap_or_default();
                            let open = open.ok_or(ApiError::Withheld("vault.ride_locked"))?;
                            detail.samples = crate::vault::open_ride(&open, &client_id, &sealed)?;
                        }
                        Ok(detail)
                    });
                Reply::Ride(id, detail.map(Box::new))
            });
        }
    }

    /// Asks where the player's rides go on to.
    pub fn fetch_connections(&mut self, token: String) {
        let server = self.server.clone();
        self.run_quietly(move || Reply::Connections(Client::new(&server).connections(&token)));
    }

    /// Changes it.
    pub fn set_connections(&mut self, token: String, change: ConnectionSettings) {
        let server = self.server.clone();
        self.run_quietly(move || {
            Reply::Connections(Client::new(&server).set_connections(&token, &change))
        });
    }

    /// Every frame: the screen left has its news seen (`news.rs`). Whether
    /// that changed the configuration, to be saved.
    pub fn look_after_news(&mut self, config: &mut Config) -> bool {
        let here = (
            self.screen,
            (self.screen == Screen::Settings).then(|| self.settings_tab()),
        );
        let left = std::mem::replace(&mut self.last_screen, here);
        left != here && crate::news::seen_on(config, left.0, left.1)
    }

    /// What the menus knew of a session is not the next one's.
    pub fn forget_session(&mut self) {
        self.quiet.clear();
        self.settings = settings::Settings::default();
        self.people = people::People::default();
        self.boards = boards::Boards::default();
        self.proposals = proposals::Proposals::default();
        (self.stats, self.stats_asked) = (None, false);
        self.avatars = profile::Avatars::default();
        self.card = None;
        self.fitness = fitness::Page::default();
        self.privacy = privacy::Privacy {
            asked: self.privacy.asked,
            ..Default::default()
        };
        self.rides = rides::Rides {
            sent_seen: self.rides.sent_seen,
            ..Default::default()
        };
    }

    /// The address of a page of the server's website.
    pub fn page(&self, path: &str) -> String {
        format!(
            "{}{path}?lang={}",
            normalize_server(&self.server),
            i18n::language().code()
        )
    }

    /// The home page's title: a word of welcome.
    pub fn greeting(&self) -> String {
        let display = self
            .user
            .as_ref()
            .map(|u| u.display_name.clone())
            .unwrap_or_default();
        tr!("menu.hello", name = display)
    }

    /// Who rides, as the others see them (the name they chose, their
    /// country): what their own row of who rides here says. Nobody
    /// without an account.
    pub fn me(&self) -> Option<crate::hud::Me> {
        self.user.as_ref().map(|user| crate::hud::Me {
            name: user.display_name.clone(),
            country: user.country.clone(),
        })
    }

    /// Who is logged in, as name@instance; nobody, nothing.
    pub fn who(&self, config: &Config) -> String {
        // Riders are name@instance: its handle when it has one.
        let home = config.handle.clone().unwrap_or_else(|| host(&self.server));
        self.user
            .as_ref()
            .map_or_else(String::new, |u| format!("{}@{home}", u.username))
    }

    /// The way into a ride without an account, from this screen: straight
    /// to the velodrome, or to the choice of a road on a computer that has
    /// routes; back to the same screen afterwards.
    pub fn try_without_account(&mut self, found: &[Found]) {
        self.tried_from = Some(self.screen);
        self.ride_from = self.screen;
        self.screen = if found.is_empty() {
            Screen::Ride
        } else {
            Screen::Routes
        };
    }

    /// Takes in what the server answered, every frame.
    pub fn receive(&mut self, config: &mut Config, recorder: &Recorder, updater: &mut Updater) {
        let mut replies = Vec::new();
        let waited = self
            .pending
            .as_ref()
            .and_then(|rx| rx.lock().ok().and_then(|rx| rx.try_recv().ok()));
        if let Some(reply) = waited {
            self.pending = None;
            replies.push(reply);
        }
        if !self.quiet.is_empty() {
            // An answer is taken, a call that died is forgotten, the
            // others are still on their way.
            self.quiet
                .retain(|rx| match rx.lock().ok().map(|rx| rx.try_recv()) {
                    Some(Ok(reply)) => {
                        replies.push(reply);
                        false
                    }
                    Some(Err(mpsc::TryRecvError::Empty)) => true,
                    _ => false,
                });
        }
        for reply in replies {
            self.answer(reply, config, recorder, updater);
        }
        self.keep_weight(config);
        self.vault_screen();
        self.welcome_screen(config);
        self.offer_devices(config);
        self.offer_problems();
        // A ride reached the server: the list on the menu is no longer
        // the latest.
        let sent = recorder.sent.load(Ordering::SeqCst);
        if sent != self.rides.sent_seen {
            self.rides.sent_seen = sent;
            // Nor the routes' best times, nor what all rode.
            self.boards.forget();
            self.stats_asked = false;
            // Nor what the rider achieves, and what the ride just over
            // achieved is asked for.
            self.achievements.asked = false;
            if let Some(recap) = &mut self.recap {
                recap.sent = true;
            }
            if let Some(token) = config.token.clone().filter(|_| self.user.is_some()) {
                self.fetch_rides(token.clone());
                // What the ride says of the rider, offered; and where
                // their plan stands.
                self.fetch_fitness(token.clone(), true);
                self.fetch_training(token);
            }
        }
    }

    /// A session starts: the rides this computer still holds for it go to
    /// the server, and the menu asks for the latest.
    fn rides_of_the_session(&mut self, config: &Config, recorder: &Recorder) {
        let (Some(server), Some(token), Some(username)) =
            (&config.server, &config.token, &config.username)
        else {
            return;
        };
        if self.keeps_rides() {
            self.fetch_rides(token.clone());
            self.fetch_connections(token.clone());
            recorder.send_waiting(server, token, username);
        }
        // Who asks to follow the player shows on the bar.
        if self.social() {
            self.fetch_circle(token.clone());
        }
        // What the game is let tell, and then tells.
        if self.takes_telemetry() {
            self.fetch_consent(token.clone());
        }
        // The FTP and the heart the HUD's zones are made of, and the
        // plan the rider follows.
        self.fetch_fitness(token.clone(), false);
        self.fetch_training(token.clone());
    }

    /// On with the server that answered: its first account, the session
    /// remembered, or the login.
    pub(super) fn proceed(&mut self, config: &Config) {
        let initialized = self
            .server_info
            .as_ref()
            .is_some_and(|info| info.initialized);
        if !initialized {
            self.screen = Screen::Setup;
        } else if let Some(token) = config.token.clone() {
            let server = self.server.clone();
            self.run(move || Reply::Me(Client::new(&server).me(&token)));
        } else {
            self.screen = Screen::Login;
        }
    }

    /// A session opened: the account's menu, and what comes with it.
    fn opened(&mut self, session: Session, config: &mut Config, recorder: &Recorder) {
        config.token = Some(session.token.clone());
        config.username = Some(session.user.username.clone());
        self.rider_in(config, &session.user);
        let _ = config.save();
        let server = normalize_server(&self.server);
        secrets::remember_session(&server, &session.user.username, Some(&session.token));
        wear(config, &session.user);
        self.forget_session();
        self.country = session.user.country.clone();
        self.user = Some(session.user);
        self.password.clear();
        self.password_again.clear();
        self.code.clear();
        self.message.clear();
        self.account_state = None;
        self.screen = Screen::Menu;
        self.rides_of_the_session(config, recorder);
        self.open_vault(config);
    }

    /// The account of the session kept, as the server answered: its
    /// pages, and what comes with them.
    fn known(&mut self, user: UserInfo, config: &mut Config, recorder: &Recorder) {
        self.rider_in(config, &user);
        wear(config, &user);
        self.forget_session();
        self.country = user.country.clone();
        // An account the server holds to adding a second factor can do
        // nothing else: it is asked to.
        self.enrol = user.enrol.clone().filter(|enrol| enrol.restricted);
        self.screen = if self.enrol.is_some() {
            Screen::Enrol
        } else {
            Screen::Menu
        };
        self.user = Some(user);
        if self.enrol.is_none() {
            self.rides_of_the_session(config, recorder);
            if self.sealed.open.is_none() {
                self.open_vault(config);
            }
        }
    }

    /// What an answer of the server leads to.
    pub fn answer(
        &mut self,
        reply: Reply,
        config: &mut Config,
        recorder: &Recorder,
        updater: &mut Updater,
    ) {
        match reply {
            Reply::Server(server, Ok(mut reached)) => {
                // The directory's list, read with it: what it is judged
                // against, and the choice of a server.
                if let Some((instances, signed)) = reached.listed.take() {
                    self.directory = usable(instances);
                    self.signed = signed;
                    self.directory_asked = true;
                }
                // A session belongs to the server that gave it: never show
                // its token to another one.
                if config.server.as_deref() != Some(server.as_str()) {
                    config.token = None;
                }
                // The session this computer keeps for it; one an older
                // game wrote in the configuration goes there.
                let kept = reached.session.take();
                info!(
                    %server,
                    session_kept = kept.is_some() || config.token.is_some(),
                    "server: reached"
                );
                match (&config.token, kept, &config.username) {
                    (None, Some(kept), _) => config.token = Some(kept.0),
                    (Some(token), kept, Some(username))
                        if kept.as_ref().map(|k| &k.0) != Some(token) =>
                    {
                        secrets::remember_session(
                            &normalize_server(&server),
                            username,
                            Some(token),
                        );
                    }
                    _ => {}
                }
                config.server = Some(server.clone());
                let goes_on = self.judge_server(&server, &reached);
                let info = reached.info;
                // Its short name: the directory's word for it, else its
                // own.
                config.handle = match &self.standing {
                    Some(Standing::Official { handle } | Standing::Listed { handle }) => {
                        Some(handle.clone())
                    }
                    _ => self.picked.take().or_else(|| info.handle.clone()),
                };
                self.picked = None;
                let _ = config.save();
                let ours = env!("CARGO_PKG_VERSION");
                let needed = newer_game_needed(&info, ours);
                self.server_info = Some(info);
                if let Some(needed) = needed {
                    warn!(ours, %needed, "server: asks for a newer game");
                    self.error = Some(tr!("connect.too_old", ours = ours, needed = needed));
                    self.screen = Screen::Connect;
                    // An update that was put off is what this server asks
                    // for.
                    updater.require(needed);
                } else if goes_on {
                    self.starting = false;
                    self.proceed(config);
                } else {
                    // Nothing of the player's goes to it before they say.
                    info!(standing = ?self.standing, "server: its standing asked of the player");
                    self.starting = false;
                    self.screen = Screen::Identity;
                }
            }
            Reply::Server(_, Err(e)) => {
                self.picked = None;
                self.error = Some(e.message());
                self.screen = Screen::Connect;
            }
            Reply::Profile(Ok(user)) => self.profile_saved(user),
            Reply::Profile(Err(e)) => self.error = Some(e.message()),
            Reply::Language(answer) => self.language_kept(answer),
            Reply::Directory(Ok((instances, signed))) => {
                self.directory = usable(instances);
                self.signed = signed;
            }
            Reply::Directory(Err(e)) => {
                // The address can still be typed.
                warn!("directory: {}", e.message());
            }
            Reply::Session(Ok(session)) => self.opened(session, config, recorder),
            Reply::SignedIn(username, Ok(SignedIn::Session(session))) => {
                info!(%username, enrol = session.enrol.is_some(), "sign-in: signed in");
                // Signed in by a proof, or by the password one last time
                // with its keys: never the password again here.
                if self.proves() {
                    trust::proven(&normalize_server(&self.server), &username);
                }
                if let Some(grant) = session.trusted.clone() {
                    // Off the thread that draws: the system's store may
                    // take a moment.
                    let key = secrets::device_key(&normalize_server(&self.server), &username);
                    std::thread::spawn(move || secrets::set(&key, &grant.token));
                }
                self.second = None;
                let enrol = session.enrol.clone();
                self.opened(*session, config, recorder);
                if let Some(enrol) = enrol {
                    self.enrol = Some(enrol);
                    self.screen = Screen::Enrol;
                }
            }
            Reply::SignedIn(username, Ok(SignedIn::SecondFactor(challenge))) => {
                info!(methods = ?challenge.methods, "sign-in: a second factor asked");
                self.password.clear();
                let mut step = mfa::SecondStep::new(challenge.challenge, username);
                step.methods = challenge.methods;
                self.second = Some(step);
                self.screen = Screen::SecondFactor;
            }
            Reply::SignedIn(_, Ok(SignedIn::Waiting)) => self.still_waiting(),
            Reply::ToBrowser(Ok(approval)) => self.approve_in_browser(approval),
            Reply::ToBrowser(Err(e)) => self.error = Some(e.message()),
            // A look at the browser's approval that did not come through:
            // the next one may.
            Reply::SignedIn(_, Err(ApiError::Network(_)))
                if self
                    .second
                    .as_ref()
                    .is_some_and(|step| step.browser.is_some()) =>
            {
                self.still_waiting()
            }
            Reply::SignedIn(_, Err(e)) if self.screen == Screen::SecondFactor => {
                if matches!(
                    e,
                    ApiError::Refused {
                        code: Some(ErrorCode::InvalidToken),
                        ..
                    }
                ) {
                    // Too old, or tried too often: the password again.
                    self.second = None;
                    self.screen = Screen::Login;
                    self.error = Some(t("second.expired").to_string());
                } else {
                    if let Some(step) = self.second.as_mut() {
                        step.code.clear();
                    }
                    self.error = Some(e.message());
                }
            }
            Reply::SignedIn(_, Err(e)) => match e.account_state() {
                Some(state) => {
                    info!(?state, "sign-in: the account may not sign in yet");
                    self.account_state = Some(state);
                    self.screen = Screen::Account;
                }
                None => self.error = Some(e.message()),
            },
            Reply::Nothing => {}
            Reply::Sealed(answer) => self.sealed_answer(answer, config, recorder),
            Reply::Session(Err(e)) => match e.account_state() {
                // The password is right: say where the account stands
                // rather than refuse.
                Some(state) => {
                    info!(?state, "login: the account may not log in yet");
                    self.account_state = Some(state);
                    self.screen = Screen::Account;
                }
                None => self.error = Some(e.message()),
            },
            Reply::Me(Ok(user)) => self.known(user, config, recorder),
            Reply::Registered(Ok(status)) => {
                self.account_state = Some(status.state);
                self.screen = Screen::Account;
            }
            Reply::Registered(Err(e)) | Reply::Resent(Err(e)) => self.error = Some(e.message()),
            Reply::Resent(Ok(())) => {
                self.notice = Some(t("account.sent_again").to_string());
            }
            Reply::Rides(Ok(rides)) => {
                self.rides.latest = Some(rides);
                self.rides.failed = false;
            }
            Reply::Rides(Err(e)) => {
                warn!("rides: {}", e.message());
                self.rides.failed = self.rides.latest.is_none();
            }
            // Answers about a ride no longer looked at are nobody's.
            Reply::Ride(id, answer) => {
                if let Some(shown) = self.rides.shown.as_mut().filter(|s| s.summary.id == id) {
                    match answer {
                        Ok(detail) => shown.detail = Some(*detail),
                        Err(e) => shown.failed = Some(e.message()),
                    }
                }
            }
            Reply::RideDeleted(id, Ok(())) => {
                if let Some(latest) = &mut self.rides.latest {
                    latest.retain(|ride| ride.id != id);
                }
                self.rides.shown = None;
                self.screen = self.rides.back.take().unwrap_or(Screen::Menu);
                // The list has room for an older one.
                if let Some(token) = config.token.clone() {
                    self.fetch_rides(token);
                }
            }
            Reply::RideDeleted(_, Err(e)) => self.error = Some(e.message()),
            Reply::Connections(Ok(connections)) => {
                self.settings.connections = Some(connections);
                self.settings.failed = false;
                // The link shows: the wait for the browser is over.
                if self.settings.linked() {
                    self.settings.linking = false;
                }
            }
            Reply::Connections(Err(e)) => {
                warn!("connections: {}", e.message());
                self.settings.failed = self.settings.connections.is_none();
            }
            Reply::Circle(Ok(circle)) => self.circle_changed(circle, config.token.clone()),
            Reply::Circle(Err(e)) => {
                warn!("circle: {}", e.message());
                self.people.circle_failed = self.people.circle.is_none();
                if self.screen == Screen::People {
                    self.error = Some(e.message());
                }
            }
            Reply::Feed(Ok(feed)) => {
                self.people.feed = Some(feed);
                self.people.feed_failed = false;
            }
            Reply::Feed(Err(e)) => {
                warn!("feed: {}", e.message());
                self.people.feed_failed = self.people.feed.is_none();
            }
            Reply::Riding(Ok(riding)) => {
                self.people.riding = riding;
                self.came.riding += 1;
            }
            Reply::Waiting(Ok(waiting)) => {
                self.admin_waiting = Some(waiting);
                self.came.waiting += 1;
            }
            Reply::Waiting(Err(e)) => warn!("what waits for the administrators: {}", e.message()),
            // Nobody to list rather than who rode a while ago.
            Reply::Riding(Err(e)) => {
                warn!("riding: {}", e.message());
                self.people.riding.clear();
            }
            Reply::Meetups(Ok(meetups)) => self.people.meetups = meetups,
            Reply::Meetups(Err(e)) => warn!("meetups: {}", e.message()),
            Reply::Meetup(Ok(answered)) => {
                for meetup in &mut self.people.meetups {
                    if meetup.id == answered.id {
                        *meetup = answered.clone();
                    }
                }
            }
            Reply::Meetup(Err(e)) => self.error = Some(e.message()),
            // What was looked for before what is typed now is nobody's.
            Reply::Found(typed, Ok(found)) => {
                if typed == self.people.query.trim() {
                    self.people.found = Some((typed, found));
                }
            }
            Reply::Found(_, Err(e)) => warn!("search: {}", e.message()),
            Reply::Bravo(id, Ok(bravos)) => self.bravo_given(id, bravos),
            Reply::Bravo(_, Err(e)) => {
                if self.screen == Screen::People {
                    self.error = Some(e.message());
                }
            }
            Reply::Bravos(id, answer) => {
                if let (Some(shown), Ok(bravos)) = (
                    self.rides.shown.as_mut().filter(|s| s.summary.id == id),
                    answer,
                ) {
                    shown.bravos = Some(bravos);
                }
            }
            Reply::Notices(asked, Ok(notices)) => self.take_notices(asked, notices, config),
            // An older server tells nothing: the tab counts the requests.
            Reply::Notices(_, Err(e)) => warn!("notices: {}", e.message()),
            Reply::Mails(Ok(mails)) => self.people.mails = Some(mails),
            Reply::Mails(Err(e)) => {
                warn!("mails: {}", e.message());
                if self.screen == Screen::People && self.people.mails.is_some() {
                    self.error = Some(e.message());
                }
            }
            Reply::Reported(sent) => self.reported(sent),
            Reply::RouteReported(sent) => self.route_reported(sent),
            Reply::Board(room, answer) => self.board_came(room, answer),
            Reply::Rooms(answer) => self.rooms_came(answer),
            Reply::Stats(Ok(stats)) => self.stats = Some(stats),
            Reply::Avatar(username, answer) => self.avatar_came(username, answer),
            Reply::Card(username, answer) => self.card_came(username, answer),
            Reply::Stats(Err(e)) => warn!("stats: {}", e.message()),
            Reply::Rated(room, answer) => self.rated(room, answer),
            Reply::TrackRead(read) => self.track_read(read),
            Reply::Proposals(answer) => self.proposals_came(answer),
            Reply::Proposed(answer) => self.proposed(answer),
            Reply::Consent(answer, first) => self.consent_came(answer, first),
            Reply::Told(Ok(())) => {}
            Reply::Told(Err(e)) => warn!("telemetry: {}", e.message()),
            Reply::Fitness(answer, after_ride) => self.fitness_came(answer, after_ride, config),
            Reply::WelcomeKept(answer) => self.welcome_kept(answer, config),
            Reply::FitnessSaved(answer) => self.fitness_saved(answer, config),
            Reply::Achievements(answer) => self.achievements_came(answer),
            Reply::Training(answer, changed) => self.training_came(answer, changed, config),
            Reply::RiderAchievements(username, answer) => {
                self.rider_achievements_came(username, answer)
            }
            Reply::Declined(Ok(())) => {}
            Reply::Declined(Err(e)) => warn!("declined: {}", e.message()),
            Reply::LinkStarted(Ok(start)) => self.settings.open = Some(start.url),
            Reply::Unlinked(Ok(())) => {
                if let Some(connections) = &mut self.settings.connections {
                    connections.strava = None;
                }
            }
            Reply::LinkStarted(Err(e)) | Reply::Unlinked(Err(e)) => self.error = Some(e.message()),
            Reply::Export { id, answer, asked } => match answer {
                Ok(export) => self.rides.set_export(id, export),
                Err(e) if asked => self.error = Some(e.message()),
                // A look that gave nothing: the next one may.
                Err(_) => {}
            },
            Reply::Me(Err(e)) => {
                self.forget_session();
                if e.is_unauthorized() {
                    config.token = None;
                    let _ = config.save();
                    if let Some(username) = &config.username {
                        secrets::remember_session(&normalize_server(&self.server), username, None);
                    }
                    self.screen = Screen::Login;
                } else {
                    // The server the game is on, to try again.
                    self.error = Some(e.message());
                    self.starting = true;
                    self.screen = Screen::Connect;
                }
            }
            Reply::LoggedOut => {
                self.close_vault(config, recorder);
                // Their own settings stay theirs: who signs in next gets
                // theirs, or a newcomer's (`crate::riders`).
                self.riders.keep(config);
                let _ = self.riders.save();
                config.token = None;
                if let Some(username) = &config.username {
                    secrets::remember_session(&normalize_server(&self.server), username, None);
                }
                let _ = config.save();
                self.user = None;
                self.forget_session();
                recorder.forget_session();
                self.screen = Screen::Login;
            }
        }
    }
}

/// Screens that otherwise take a server and an account in the right
/// state to reach, to look at them (`--preview`, development builds):
/// `locker`, `people`, `routes`, `video`, `trainer` (`trainer-measure`, its
/// delay being measured, `trainer-measured`, measured), `home` (or `rides`), `ride-end`,
/// `rides-list`, `activity`, `settings`, `settings-new`,
/// `settings-video`, `directory`, `register`, `unverified`, `pending`,
/// `feedback` (a comment written), `report` (a problem offered, what goes
/// shown), `board` (a route's best times), `rate` (the stars asked for),
/// `community` (a community route), `community-empty`, `propose` (a track
/// to propose), `privacy` (what the game may tell), `fitness` (the FTP and
/// the heart), `fitness-offer` (a rise offered after a ride),
/// `fitness-tested` (what a test said), `second-factor` (a sign-in's
/// code), `second-factor-key` (a security key in the browser), `enrol`
/// and `enrol-required` (a second factor asked for), `identity-changed`
/// and `identity-impostor` (a server that does not prove who it should
/// be).
/// Says whether it was one.
#[cfg(debug_assertions)]
impl Menus {
    pub fn preview(&mut self, screen: &str, found: &mut Vec<Found>) -> bool {
        match screen {
            "ride-end" => {
                // A demo's ride, asked whether it is to end.
                self.ride_from = Screen::Ride;
                self.screen = Screen::Ride;
                self.ending = true;
            }
            "achievements" => {
                // Léa, a few reached, the rest on their way: every metal,
                // the stars, the col's gold and the climber's dots.
                use rustine_net::achievements::{Audience, Got, Key, Mine, Progress};
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false,"country":"FR"}"#,
                )
                .ok();
                self.server = EXAMPLE_SERVER.to_string();
                let got = |key, tier| Got {
                    key,
                    tier,
                    at: 1,
                    gold: false,
                };
                let along = |key, value| Progress { key, value };
                self.achievements.mine = Some(Mine {
                    got: vec![
                        got(Key::FirstRide, 1),
                        got(Key::Kilometres, 5),
                        got(Key::Century, 2),
                        got(Key::VerticalKm, 1),
                        got(Key::Everest, 3),
                        Got {
                            gold: true,
                            ..got(Key::Lurenberg, 1)
                        },
                        got(Key::TrackLaps, 1),
                        got(Key::Regular, 4),
                        got(Key::Supporter, 1),
                        got(Key::Peak, 6),
                        got(Key::Climber, 3),
                        got(Key::Rainbow, 1),
                        got(Key::NightRide, 2),
                    ],
                    progress: vec![
                        along(Key::Kilometres, 41_200.0),
                        along(Key::Century, 7.0),
                        along(Key::TrackLaps, 340.0),
                        along(Key::Everest, 6240.0),
                        along(Key::EverestMonth, 3100.0),
                        along(Key::Regular, 3.0),
                        along(Key::Supporter, 14.0),
                        along(Key::Popular, 21.0),
                        along(Key::Peak, 850.0),
                        along(Key::Energy, 0.4),
                    ],
                    showcase: vec![Key::Century, Key::Lurenberg, Key::Peak],
                    audience: Audience::Followers,
                });
                self.screen = Screen::Achievements;
            }
            "locker" => {
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false,"country":"FR"}"#,
                )
                .ok();
                self.country = Some("FR".to_string());
                self.server = EXAMPLE_SERVER.to_string();
                self.screen = Screen::Locker;
            }
            "welcome" | "welcome-trainer" | "welcome-rider" | "welcome-strava"
            | "welcome-picture" | "welcome-locker" => {
                // A first start's way round, at one of its steps.
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false,"country":"FR"}"#,
                )
                .ok();
                self.server_info = serde_json::from_str(
                    r#"{"name":"Rustine","version":"0","initialized":true,"activities":true,"strava":true,"fitness":true}"#,
                )
                .ok();
                self.server = EXAMPLE_SERVER.to_string();
                self.settings.connections = Some(Default::default());
                self.welcome.step = match screen {
                    "welcome-trainer" => welcome::Step::Trainer,
                    "welcome-rider" => {
                        // Léa said her year, which gives her heart.
                        self.fitness.birth_year = Some(1985);
                        self.fitness.sex = Some("female".to_string());
                        welcome::Step::Rider
                    }
                    "welcome-strava" => welcome::Step::Strava,
                    "welcome-picture" => welcome::Step::Picture,
                    "welcome-locker" => welcome::Step::Locker,
                    _ => welcome::Step::Equipment,
                };
                self.screen = Screen::Welcome;
            }
            "loading" | "loading-poster" => {
                // A route of no poster, whose poster the game draws; or
                // the col's, which has its own.
                let found = Found {
                    path: std::path::PathBuf::from("corniche.route.json"),
                    name: "La corniche".to_string(),
                    length_m: 43_800.0,
                    climb_m: 513.0,
                    country: Some("FR".to_string()),
                    unpaved: None,
                    author: None,
                };
                let col = (screen == "loading-poster")
                    .then(crate::listenbourg::col)
                    .flatten();
                self.loading = match col {
                    Some(col) => Loading {
                        facts: std::fs::read_to_string(&col.path)
                            .ok()
                            .and_then(|json| rustine_world::Route::parse(&json).ok())
                            .map(|route| crate::facts::of(&route))
                            .unwrap_or_default(),
                        poster: crate::poster::of(&col.path, crate::i18n::language()),
                        route: Some((col.name, col.length_m, col.climb_m)),
                        step: Some(crate::prepare::Step::Ground),
                        share: 0.3,
                        overview: None,
                    },
                    None => Loading {
                        route: Some((found.name.clone(), found.length_m, found.climb_m)),
                        step: Some(crate::prepare::Step::Ground),
                        share: 0.3,
                        poster: None,
                        overview: Some(crate::overview::preview(&found)),
                        facts: Vec::new(),
                    },
                };
                self.ride_from = Screen::Routes;
                self.screen = Screen::Loading;
            }
            "routes" => {
                *found = preview_routes();
                self.tried_from = Some(Screen::Connect);
                self.screen = Screen::Routes;
            }
            "training" | "session-done" | "training-plan" | "ride-done" => {
                // Léa, whose FTP is known, a session picked; and one
                // ridden, nearly as asked.
                *found = preview_routes();
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false}"#,
                )
                .ok();
                self.server_info = serde_json::from_str(
                    r#"{"name":"Rustine","version":"0","initialized":true,"activities":true,"social":true,"training":true,"fitness":true,"achievements":true}"#,
                )
                .ok();
                self.server = EXAMPLE_SERVER.to_string();
                self.pick_session("seiler_4x8");
                self.screen = Screen::Training;
                // The plan she follows (the shell keeps it as the
                // account would, `training::preview`).
                if screen == "training-plan" {
                    self.training.plan = Some("threshold");
                    self.training.days = training::FIRST_DAYS;
                    self.training.reminder_hour = Some(training::FIRST_REMINDER_HOUR);
                }
                if screen == "session-done" {
                    let done = crate::session::preview();
                    self.session_done(done, true);
                }
                // What the ride came to, and what it achieved.
                if matches!(screen, "session-done" | "ride-done") {
                    if screen == "ride-done" {
                        self.screen = Screen::Menu;
                    }
                    let (recap, mine) = recap::preview();
                    self.achievements.mine = Some(mine);
                    self.ride_done(recap);
                }
            }
            "video" | "video-screens" | "video-hdr" | "trainer" | "trainer-measure"
            | "trainer-measured" | "sound" | "hud" => {
                // As from the foot of the first screen: no account.
                self.settings.tab = match screen {
                    "video" | "video-screens" | "video-hdr" => settings::Tab::Video,
                    "trainer" | "trainer-measure" | "trainer-measured" => settings::Tab::Trainer,
                    "hud" => settings::Tab::Hud,
                    _ => settings::Tab::Sound,
                };
                self.settings.back = Some(Screen::Connect);
                self.screen = Screen::Settings;
            }
            "home" | "rides" | "rides-list" | "activity" | "settings" | "settings-new"
            | "settings-video" | "settings-hud" | "settings-general" => {
                if screen == "home" {
                    *found = preview_routes();
                    // Three she follows ride now: on a route she has, on
                    // the track, and on a route she does not have.
                    let riding = |name: &str, shown: &str, room: Option<String>, m: f64, mps| {
                        rustine_net::social::RidingNow {
                            rider: rustine_net::social::Rider {
                                username: name.to_string(),
                                display_name: shown.to_string(),
                                country: Some("FR".to_string()),
                            },
                            room,
                            distance_m: m,
                            speed_mps: mps,
                        }
                    };
                    let room = |name: &str, m: f32| Some(rustine_net::ride::route_room(name, m));
                    self.people.riding = vec![
                        riding("ines", "Inès", room("Tour du lac", 24_600.0), 8_340.0, 7.9),
                        riding("tom", "Tom H.", None, 12_250.0, 10.4),
                        riding(
                            "max",
                            "Max le Grimpeur",
                            room("Ailleurs", 5_000.0),
                            930.0,
                            4.2,
                        ),
                    ];
                }
                // Somebody who rode, on a server that kept it and has an
                // application at Strava.
                self.rides = rides::preview();
                self.settings = settings::preview(screen != "settings-new");
                self.settings.tab = match screen {
                    "settings-video" => settings::Tab::Video,
                    // The HUD's page, wider than the others, under the bar.
                    "settings-hud" => settings::Tab::Hud,
                    "settings-general" => settings::Tab::General,
                    _ => settings::Tab::Rides,
                };
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false}"#,
                )
                .ok();
                self.server_info = serde_json::from_str(
                    r#"{"name":"Rustine","version":"0","initialized":true,"activities":true,"strava":true,"social":true,"feedback":true,"stats":true,"profiles":true}"#,
                )
                .ok();
                // What all the members rode.
                self.stats = Some(rustine_net::api::ServerStats {
                    members: 14,
                    rides: 362,
                    distance_m: 12_845_300.0,
                    climb_m: 98_740.0,
                    moving_s: 1_652_400,
                    ..Default::default()
                });
                self.server = EXAMPLE_SERVER.to_string();
                self.screen = match screen {
                    "home" | "rides" => Screen::Menu,
                    "rides-list" => Screen::Rides,
                    "activity" => Screen::Activity,
                    _ => Screen::Settings,
                };
            }
            "people" | "card" => {
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false,"country":"FR"}"#,
                )
                .ok();
                self.server_info = serde_json::from_str(
                    r#"{"name":"Rustine","version":"0","initialized":true,"activities":true,"social":true,"profiles":true,"follow_back":true}"#,
                )
                .ok();
                self.server = EXAMPLE_SERVER.to_string();
                self.people = people::preview();
                self.screen = Screen::People;
                if screen == "card" {
                    self.card = serde_json::from_str(
                        r#"{"rider":{"username":"ines","display_name":"Inès","country":"ES"},
                            "region":"Empordà","strava_url":"https://www.strava.com/athletes/42"}"#,
                    )
                    .ok()
                    .map(|card| profile::Card::Got(Box::new(card)));
                    // Her picture: the game's icon will do.
                    self.avatars
                        .preview("ines", include_bytes!("../../../../godot/icon.png"));
                }
            }
            "profile" | "profile-pin" => {
                // Who said who they are, and chose their name a few days
                // ago; and (`profile-pin`) who gives themselves a code.
                let user = format!(
                    r#"{{"username":"lea","display_name":"Léa du Vexin","is_admin":false,"country":"FR",
                        "first_name":"Léa","last_name":"Martin","region":"Vexin",
                        "strava_url":"https://www.strava.com/athletes/42","rename_from":{}}}"#,
                    crate::clock::now() + 24 * 86_400
                );
                self.user = serde_json::from_str(&user).ok();
                self.server_info = serde_json::from_str(
                    r#"{"name":"Rustine","version":"0","initialized":true,"activities":true,"social":true,"profiles":true,"fitness":true}"#,
                )
                .ok();
                self.server = EXAMPLE_SERVER.to_string();
                self.open_profile();
                if screen == "profile-pin" {
                    self.edit_pin(true);
                }
            }
            "fitness" | "fitness-offer" | "fitness-tested" => {
                // Who rode for a few months, a strap on: FTPs taken,
                // what the rides say, and (`fitness-offer`) a rise
                // offered after a ride.
                let now = crate::clock::now();
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false,"birth_year":1984,"sex":"female"}"#,
                )
                .ok();
                self.server_info = serde_json::from_str(
                    r#"{"name":"Rustine","version":"0","initialized":true,"activities":true,"profiles":true,"fitness":true}"#,
                )
                .ok();
                self.server = EXAMPLE_SERVER.to_string();
                let day = 86_400;
                let fitness = format!(
                    r#"{{"ftp":{{"kind":"ftp","value":238,"at":{a3},"how":"test"}},
                        "max_heart":{{"kind":"max_heart","value":182,"at":{a1},"how":"rides","ride":4}},
                        "history":[{{"kind":"ftp","value":210,"at":{a1},"how":"entered"}},
                                   {{"kind":"max_heart","value":182,"at":{a1},"how":"rides","ride":4}},
                                   {{"kind":"ftp","value":224,"at":{a2},"how":"rides","ride":9}},
                                   {{"kind":"ftp","value":238,"at":{a3},"how":"test"}}],
                        "curve":[{{"s":5,"w":812,"at":{r},"ride":12}},{{"s":60,"w":402,"at":{r},"ride":12}},
                                 {{"s":300,"w":291,"at":{r},"ride":12}},{{"s":1200,"w":262,"at":{r},"ride":12}}],
                        "ftp_estimate":{{"value":249,"at":{r},"ride":12,"effort":{{"s":1200,"w":262}}}},
                        "heart_estimate":{{"value":184,"at":{r},"ride":12}},
                        "offers":[{{"kind":"ftp","value":249,"was":238,"ride":12,"at":{r},"effort":{{"s":1200,"w":262}}}}]}}"#,
                    a1 = now - 120 * day,
                    a2 = now - 70 * day,
                    a3 = now - 30 * day,
                    r = now - day,
                );
                let mut config = Config::default();
                if let Ok(fitness) = serde_json::from_str(&fitness) {
                    self.fitness_came(Ok(fitness), screen == "fitness-offer", &mut config);
                }
                if screen == "fitness-tested" {
                    self.fitness.offered = None;
                    self.test_done(crate::ftp_test::Outcome {
                        ftp_w: 251,
                        mean_w: 264,
                        real: true,
                        ramp: false,
                    });
                }
                if screen != "fitness" {
                    self.rides = rides::preview();
                    self.screen = Screen::Menu;
                } else {
                    self.open_fitness(None);
                }
            }
            "board" | "rate" => {
                let mut routes = preview_routes();
                // La corniche first: the country looked at first.
                routes.sort_by_key(|route| route.name != "La corniche");
                self.boards = boards::preview(&routes);
                *found = routes;
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false}"#,
                )
                .ok();
                self.server_info = serde_json::from_str(
                    r#"{"name":"Rustine","version":"0","initialized":true,"activities":true,"boards":true,"ghosts":true}"#,
                )
                .ok();
                self.server = EXAMPLE_SERVER.to_string();
                if screen == "board" {
                    self.screen = Screen::Routes;
                } else {
                    self.rides = rides::preview();
                    self.screen = Screen::Menu;
                    self.ask_rating("La corniche", 43_800.0);
                }
            }
            "community" | "community-empty" | "propose" => {
                let mut routes = preview_routes();
                if screen == "community" {
                    routes[0].author = Some("Tom".to_string());
                }
                *found = routes;
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false}"#,
                )
                .ok();
                self.server_info = serde_json::from_str(
                    r#"{"name":"Rustine","version":"0","initialized":true,"routes":true,"boards":true,"proposals":true}"#,
                )
                .ok();
                self.server = EXAMPLE_SERVER.to_string();
                self.proposals.mine = serde_json::from_str(
                    r#"[{"id":2,"name":"Le col des Aravis","points":812,"length_m":38200,"created_at":1794400000,"state":"waiting"},
                        {"id":1,"name":"Tour du lac","points":402,"length_m":24600,"created_at":1794000000,"state":"published","route":"Tour du lac"}]"#,
                )
                .ok();
                self.choice.country = Some(routes::COMMUNITY);
                self.screen = Screen::Routes;
                if screen == "propose" {
                    self.feedback.form = Some(feedback::Form::Propose {
                        file: "aravis.gpx".to_string(),
                        points: 812,
                        length_m: 38_214.0,
                    });
                    self.feedback.title = "Le col des Aravis".to_string();
                }
            }
            "feedback" | "report" | "device" | "device-whole" => {
                *found = preview_routes();
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false}"#,
                )
                .ok();
                self.server_info = serde_json::from_str(
                    r#"{"name":"Rustine","version":"0","initialized":true,"activities":true,"feedback":true}"#,
                )
                .ok();
                self.server = EXAMPLE_SERVER.to_string();
                self.rides = rides::preview();
                self.screen = Screen::Menu;
                if screen.starts_with("device") {
                    self.feedback.form = Some(feedback::Form::Device(crate::compat::preview(
                        screen == "device-whole",
                    )));
                } else if screen == "feedback" {
                    self.open_comment();
                    self.feedback.text =
                        "Le pont de Conflans est trop étroit pour les camions.".to_string();
                    self.feedback.with_log = true;
                } else {
                    self.feedback.form = Some(feedback::Form::Problem(crate::reports::Pending {
                        id: "0-preview".to_string(),
                        what: "index out of bounds: the len is 3 but the index is 3\n\
                               crates/game/src/roundabout.rs:120:5, thread “route”"
                            .to_string(),
                        stack: Some("   0: rustine_game::roundabout::ringed".to_string()),
                        route: Some("Route des Crêtes".to_string()),
                        version: env!("CARGO_PKG_VERSION").to_string(),
                        at: 0,
                        times: 1,
                        log: "INFO route ~/.config/rustine/routes/cretes.route.json\n\
                              INFO loading: ground"
                            .to_string(),
                        panic: true,
                        device: None,
                    }));
                    self.feedback.details = true;
                }
            }
            "second-factor" | "second-factor-key" => {
                self.server = EXAMPLE_SERVER.to_string();
                let mut step = mfa::SecondStep::new("c".into(), "lea".into());
                step.methods.push(rustine_net::mfa::Method::Passkey);
                self.second = Some(step);
                self.screen = Screen::SecondFactor;
                if screen == "second-factor-key" {
                    self.approve_in_browser(BrowserApproval {
                        url: format!("{}/fr/valider#token=t", normalize_server(EXAMPLE_SERVER)),
                        code: "4821".into(),
                        expires_at: 0,
                    });
                }
            }
            "recovery-key" | "vault-locked" | "vault-start-again" | "shield" => {
                self.server = EXAMPLE_SERVER.to_string();
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false}"#,
                )
                .ok();
                self.screen = match screen {
                    "recovery-key" => {
                        let key = rustine_vault::password::RecoveryKey::from_bytes([0x5a; 16]);
                        self.sealed.recovery = Some(sealed::Shown(key.display()));
                        Screen::RecoveryKey
                    }
                    "shield" => Screen::Shield,
                    _ => {
                        self.sealed.start_again_asked = screen == "vault-start-again";
                        Screen::VaultLocked
                    }
                };
            }
            "identity-changed" | "identity-impostor" => {
                self.server = EXAMPLE_SERVER.to_string();
                self.standing = Some(if screen == "identity-changed" {
                    Standing::KeyChanged
                } else {
                    Standing::Impostor
                });
                self.screen = Screen::Identity;
            }
            "enrol" | "enrol-required" => {
                self.server = EXAMPLE_SERVER.to_string();
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false}"#,
                )
                .ok();
                self.enrol = Some(if screen == "enrol" {
                    Enrol {
                        policy: Policy::Recommended,
                        deadline: None,
                        restricted: false,
                    }
                } else {
                    Enrol {
                        policy: Policy::Required,
                        deadline: Some(1_801_353_600),
                        restricted: true,
                    }
                });
                self.screen = Screen::Enrol;
            }
            "directory" => {
                let instance = |handle: &str, name: &str, description: &str| Instance {
                    handle: handle.to_string(),
                    name: name.to_string(),
                    url: format!("https://{handle}.example.org"),
                    description: description.to_string(),
                    ..Instance::default()
                };
                self.directory = vec![
                    instance("rustine", "Rustine", "Le serveur du projet."),
                    instance("copains", "Les Copains", "Un serveur entre amis, à Lyon."),
                ];
                self.directory_asked = true;
                self.screen = Screen::Connect;
            }
            "privacy" => {
                self.user = serde_json::from_str(
                    r#"{"username":"lea","display_name":"Léa","is_admin":false}"#,
                )
                .ok();
                self.server_info = serde_json::from_str(
                    r#"{"name":"Rustine","version":"0","initialized":true,"activities":true,"telemetry":true}"#,
                )
                .ok();
                self.server = EXAMPLE_SERVER.to_string();
                self.privacy.consent = Some(rustine_net::telemetry::Consent {
                    devices: true,
                    ..Default::default()
                });
                self.settings.tab = settings::Tab::Privacy;
                self.screen = Screen::Settings;
            }
            "riders" => {
                // Two riders this computer keeps, the first one's card
                // where the focus is.
                self.server = EXAMPLE_SERVER.to_string();
                for (username, display_name) in [("lea", "Léa"), ("sam", "Sam")] {
                    let rider = serde_json::json!({
                        "server": normalize_server(EXAMPLE_SERVER),
                        "username": username,
                        "display_name": display_name,
                        "handle": "rustine",
                    });
                    if let Ok(rider) = serde_json::from_value(rider) {
                        self.riders.riders.push(rider);
                    }
                }
                self.screen = Screen::Riders;
            }
            "register" | "unverified" | "pending" => {
                self.server_info = serde_json::from_str(
                    r#"{"name":"Rustine","version":"0","initialized":true,"registration":"approval","telemetry":true,"profiles":true}"#,
                )
                .ok();
                self.server = EXAMPLE_SERVER.to_string();
                self.account_state = match screen {
                    "unverified" => Some(AccountState::Unverified),
                    "pending" => Some(AccountState::Pending),
                    _ => None,
                };
                self.screen = if self.account_state.is_some() {
                    Screen::Account
                } else {
                    Screen::Register
                };
            }
            _ => return false,
        }
        true
    }
}

/// A few routes that are nobody's, in countries enough to show the list
/// (`--preview`).
#[cfg(debug_assertions)]
fn preview_routes() -> Vec<Found> {
    let route = |name: &str, country: Option<&str>, km: f32, climb: f32| Found {
        path: std::path::PathBuf::from(format!("{name}.route.json")),
        name: name.to_string(),
        length_m: km * 1000.0,
        climb_m: climb,
        country: country.map(str::to_string),
        unpaved: None,
        author: None,
    };
    vec![
        route("Tour du lac", Some("FR"), 24.6, 180.0),
        route("Les trois clochers", Some("FR"), 11.3, 98.0),
        route("La corniche", Some("ES-CT"), 43.8, 513.0),
        route("Meseta", Some("ES"), 61.2, 240.0),
        route("Vieux fichier", None, 8.0, 35.0),
    ]
}

/// Dresses the rider as the account says, when it says: the server's
/// word is the one others see.
fn wear(config: &mut Config, user: &UserInfo) {
    if user.appearance.is_some() && config.appearance != user.appearance {
        config.appearance = user.appearance;
        let _ = config.save();
    }
}

/// The entries of a directory the game will offer: those with an address
/// it would connect to, each handle once.
pub fn usable(instances: Vec<Instance>) -> Vec<Instance> {
    let mut kept: Vec<Instance> = Vec::new();
    for instance in instances {
        let fine = validate_url(&instance.url).is_ok()
            && rules::validate_username(&instance.handle).is_ok()
            && !kept.iter().any(|k| k.handle == instance.handle);
        if fine {
            kept.push(instance);
        }
    }
    kept
}

/// The version a server asks for, when this build is older.
pub fn newer_game_needed(info: &ServerInfo, ours: &str) -> Option<Version> {
    let needed = Version::parse(info.min_client.as_deref()?)?;
    (Version::parse(ours)? < needed).then_some(needed)
}

pub fn username_problem(name: &str) -> Option<&'static str> {
    rules::validate_username(name).err().map(|e| match e {
        UsernameError::Length => t("error.username_length"),
        UsernameError::Characters => t("error.username_characters"),
        UsernameError::Start => t("error.username_start"),
    })
}

pub fn password_problem(password: &str) -> Option<String> {
    rules::validate_password(password).err().map(|e| match e {
        PasswordError::TooShort => tr!("error.password_too_short", n = rules::PASSWORD_MIN_CHARS),
        PasswordError::TooLong => tr!("error.password_too_long", n = rules::PASSWORD_MAX_CHARS),
    })
}

/// A server's host, from its address.
pub fn host(server: &str) -> String {
    let s = server.split("://").last().unwrap_or(server);
    s.split([':', '/']).next().unwrap_or(s).to_string()
}
