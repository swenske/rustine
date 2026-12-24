//! The menus, drawn: `rustine_game::menus::Menus` says which screen is up
//! and what it holds; here its page is built, again whenever what it
//! shows changes (the focus staying where it was), over the world
//! blurred, with the devices in a corner; what the player does with it is
//! queued as [`Action`]s for the game to take in.

pub mod devices;
pub mod screens;
pub mod splash;
pub mod ui;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use godot::builtin::{Color, Vector2};
use godot::classes::{
    CanvasLayer, ColorRect, Control, Label, LineEdit, Node, ProgressBar, TextEdit,
};
use godot::obj::{Gd, NewAlloc};
use rustine_game::config::SortBy;
use rustine_game::i18n::Lang;
use rustine_game::menus::Screen;
use rustine_game::menus::locker::Part;
use rustine_game::menus::routes::Pick;
use rustine_game::menus::settings::{Change, Tab};

use self::devices::DevicesView;
use self::screens::{Context, LIVE, Live, Shown};
use self::ui::{AT_ONCE, Actions, DEVICES_SLOT, FIRST, FOCUS, Frame, PRIMARY, backdrop, full};

/// A field the player types in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Server,
    Code,
    Username,
    DisplayName,
    Email,
    Password,
    PasswordAgain,
    /// The code of a sign-in's second factor.
    MfaCode,
    /// The vault's recovery key, typed.
    RecoveryKey,
    Message,
    /// What is typed to look for a rider.
    RiderSearch,
    /// What the player tells the administrators.
    Feedback,
    /// The name of a route proposed.
    ProposalName,
    /// The profile's (the names also on the form to ask for an account).
    FirstName,
    LastName,
    ProfileName,
    Region,
    StravaUrl,
    /// The code of a rider chosen, asked before they ride.
    Pin,
    /// The code a rider gives themselves, and again.
    NewPin,
    NewPinAgain,
}

/// What the player did on a card.
#[derive(Debug, Clone)]
pub enum Action {
    Typed(Field, String),
    /// The eye beside a password: shown as typed, or hidden again.
    RevealPassword,
    /// What is asked of the photo mode, on its panel.
    Photo(rustine_game::photo::Ask),
    /// A tab of the bar.
    Go(Screen),
    /// Asks the server typed who it is.
    CheckServer,
    /// Picks the instance of the directory at this place.
    Pick(usize),
    /// Types an address rather than choose from the list, or back to it.
    OtherServer(bool),
    /// The choice of a server, rather than the one the game starts with.
    ChooseServer,
    TryWithoutAccount,
    Show(Screen),
    Login,
    /// On with a server that did not prove who it should be.
    TrustAnyway,
    /// The code typed for a sign-in's second factor; whether to trust
    /// this computer from now on.
    GiveCode,
    TrustComputer(bool),
    /// A security key instead, in the browser; not any more.
    UseKey,
    StopKey,
    /// A second factor to add: the website's account page, where it is
    /// added; not now; added, look again.
    OpenAccountPage,
    EnrolLater,
    EnrolCheck,
    /// The vault's recovery key: noted, copied, to be saved in a file
    /// (the system's window), saved there; a new one.
    RecoveryNoted,
    CopyRecovery,
    SaveRecoveryAsk,
    SaveRecovery(PathBuf),
    RenewRecovery,
    /// A locked vault: opened by its recovery key, started again without
    /// what it held, left for later.
    UnlockVault,
    StartVaultAgain,
    VaultLater,
    /// The password given again, for the vault.
    Shield,
    Setup,
    Register,
    Resend,
    /// The page of the server's website to set a new password.
    Forgot,
    /// The rides to ride: the velodrome (none), or a route's file.
    Ride(Option<PathBuf>),
    /// A route's file, to look it over rather than ride it.
    /// Looking a route over, or the track (none).
    Inspect(Option<PathBuf>),
    /// A road of the list is picked: its details show (and the list,
    /// from the home page).
    Select(Pick),
    /// A road of the list has the focus: its details show.
    Hover(Pick),
    /// The roads of another country.
    Country(&'static str),
    /// The warm-up before a route: wanted or not, a lap more or fewer.
    WarmUp(bool),
    WarmUpLaps(i32),
    /// Its laps kept as a ride of their own, or not.
    WarmUpKeep(bool),
    /// A pacer chosen or left, by its tenths of a watt a kilo.
    Pacer(u8),
    /// The server's virtual riders ride with the player, or not.
    VirtualRiders(bool),
    /// A ghost chosen or left.
    Ghost(rustine_game::config::GhostPick),
    /// The Training tab: a session picked, the FTP it is ridden at,
    /// where (none: the velodrome), in ERG or not, and on to ride it.
    PickSession(&'static str),
    SessionFtp(u16),
    SessionRoad(Option<PathBuf>),
    /// The road made for the session.
    SessionMadeRoad(rustine_world::corridor::Landscape),
    SessionErg(bool),
    /// A training plan looked at; a day of it ticked or not (0 Monday);
    /// its reminder by mail or not, and its hour; followed, or left.
    PickPlan(&'static str),
    PlanDay(u8, bool),
    PlanRemind(bool),
    PlanHour(u8),
    FollowPlan,
    LeavePlan,
    /// One of the player's own sessions picked; a `.zwo` file to take
    /// among them asked for, then chosen.
    PickOwn(PathBuf),
    /// From the home page: the session a plan suggests, on the Training
    /// tab.
    PlanSession(&'static str),
    ImportZwo,
    ZwoFile(PathBuf),
    RideSession,
    /// The ride ends (asked), or goes on.
    EndRide,
    Resume,
    Sort(SortBy),
    /// Back from the choice of a road.
    BackFromRoutes,
    /// Not waiting for the route that loads.
    StopLoading,
    OpenRoutesFolder,
    Quit,
    LogOut,
    /// Rides as the rider remembered at that place (`Screen::Riders`).
    ChooseRider(usize),
    /// Someone new to this computer signs in.
    AddRider,
    /// Asks whether to forget the rider at that place; none: not to.
    AskForget(Option<usize>),
    /// Forgets the rider asked about.
    ForgetRider,
    /// "Changer d'utilisateur": back to who rides, the session kept.
    StepAside,
    /// The trainer's delay measured on its page (`latency.rs`), or not
    /// any more; the rider felt the grade.
    Measure(bool),
    Felt,
    /// What the measure said is taken, milliseconds.
    UseMeasure(u16),
    /// The code typed of the rider chosen is tried.
    Unlock,
    /// Their code is not typed after all.
    CancelPin,
    /// Their code is forgotten: their password instead.
    ForgotPin,
    /// The form to give oneself a code, open or not.
    EditPin(bool),
    SavePin,
    RemovePin,
    /// To ride beside someone followed who rides now, by their user
    /// name.
    Join(String),
    /// A ride with friends (`rustine_game::meetup`), by the server's
    /// number for it: whether the player comes, and going there when it
    /// is time.
    MeetupAnswer(i64, bool),
    MeetupGo(i64),
    /// A first start's way round: on, back, out of it.
    WelcomeNext,
    WelcomeBack,
    WelcomeSkip,
    OpenRide(i64),
    Settings(Tab),
    Logs,
    Language(Lang),
    /// The locker: a part's colour, the weight, keep it, back.
    Colour(Part, u32),
    /// A page of the locker.
    LockerGroup(rustine_game::menus::locker::Group),
    /// The jersey's pattern, the bike's brakes.
    Pattern(rustine_net::appearance::Pattern),
    Brakes(rustine_net::appearance::Brakes),
    Weight(f32),
    /// The country the rider says they are from; none, they say none.
    RiderCountry(Option<&'static str>),
    /// The community: look for riders, ask to follow one (or no longer),
    /// let one follow (or no longer), give a ride a bravo (or take it
    /// back).
    SearchRiders,
    Follow(String, bool),
    LetFollow(String, bool),
    /// The box « follow back »: who is let follow is followed back.
    FollowBack(bool),
    Bravo(i64, bool),
    /// Of what the player is told by mail: follow requests and answers,
    /// bravos.
    MailFollows(bool),
    MailBravos(bool),
    MailFirsts(bool),
    MailNews(bool),
    SaveLocker,
    BackToMenu,
    /// The profile: the page, keep it, a picture to choose (the window,
    /// then the file chosen) or none.
    OpenProfile,
    SaveProfile,
    ChooseAvatar,
    AvatarFile(PathBuf),
    RemoveAvatar,
    /// The fitness page: opened, an FTP and a highest heart rate typed,
    /// the year of birth and the sex chosen, what the rides or the age
    /// say taken, kept.
    OpenFitness,
    Ftp(u16),
    MaxHeart(u16),
    BirthYear(Option<u16>),
    Sex(Option<&'static str>),
    FtpFromRides,
    HeartFromRides,
    HeartFromAge,
    SaveFitness,
    /// What the rides offer, over the page: taken, declined, for later.
    TakeOffer,
    DeclineOffer,
    PutOffOffer,
    /// The FTP test on the Col du Lurenberg: whole, or without its
    /// warm-up; what it said kept, or not.
    FitnessTest(bool),
    TakeTest,
    PutOffTest,
    /// What the rider achieves: the page, one on their card or off it,
    /// who sees the rest.
    OpenAchievements,
    Showcase(rustine_net::achievements::Key),
    Audience(rustine_net::achievements::Audience),
    /// A rider's card, over the page; closed; their page at Strava.
    Card(String),
    CloseCard,
    OpenStrava(String),
    /// The settings: a page, a change, Strava, back.
    Tab(Tab),
    Change(Change),
    /// The HUD's page: the element chosen, whether elements stick to what
    /// is near, whether the Ride's pad places the element chosen.
    HudSelect(rustine_game::hud_layout::Element),
    HudMagnets(bool),
    HudPlacing(bool),
    LinkStrava,
    StopWaiting,
    Unlink,
    StravaAuto(bool),
    Position(bool),
    LeaveSettings,
    /// A ride looked at: back, delete (asked, then said), to Strava, its
    /// page there, its file, a site's page to hand the file to.
    CloseRide,
    ConfirmDelete(bool),
    DeleteRide,
    SendStrava,
    ViewStrava,
    SaveRide,
    /// The ride's file written, shown, and Garmin Connect's import page
    /// opened.
    ToGarmin,
    Open(&'static str),
    /// What the player tells the administrators: the comment's form, the
    /// log with it or not, what a problem's report holds shown or not,
    /// sent, not sent (or closed).
    Comment,
    FeedbackLog(bool),
    FeedbackDetails(bool),
    SendFeedback,
    CloseFeedback,
    /// A report of the device the game told of, to look at and send.
    DeviceReport,
    /// The stars given to the route ridden whole.
    Rate(u8),
    /// A route's best times since the beginning, or of the last 90 days.
    BoardEver(bool),
    /// A track to propose for a route: the window to choose it, then the
    /// file chosen.
    Propose,
    ProposeFile(PathBuf),
    /// What the game may tell: on the Privacy page, on the form to ask for
    /// an account.
    Consent(rustine_game::menus::privacy::Kind, bool),
    AskConsent(rustine_game::menus::privacy::Kind, bool),
    /// The update: install it (again), later, start the new game, or
    /// offer again the one put off.
    Install,
    Later,
    Restart,
    UpdateAgain,
    /// The game again, on the graphics card the settings now name.
    RestartOnGpu,
}

impl Action {
    /// Whether the card is to be built again after it: not for what is
    /// typed, which the field shows already, nor for a road that has the
    /// focus (its row gets it again on the page built again: the page says
    /// whether the road changed).
    fn changes_the_card(&self) -> bool {
        !matches!(
            self,
            Action::Typed(..)
                | Action::Weight(_)
                | Action::SessionFtp(_)
                | Action::PlanHour(_)
                | Action::Change(Change::Difficulty(_))
                | Action::Hover(_)
        )
    }
}

/// The menus' layer: over the HUD (1), which is made again with the
/// world, after them; under the photo mode's panel (3) and the frames a
/// second (4).
const LAYER: i32 = 2;

pub struct MenusView {
    pub layer: Gd<CanvasLayer>,
    root: Gd<Control>,
    /// The world behind the pages, blurred.
    backdrop: Gd<ColorRect>,
    page: Option<Frame>,
    /// The page the last one replaced, shown until that one has its size
    /// (`Frame::settled`): never a panel as high as the screen for a frame.
    leaving: Option<Gd<Control>>,
    /// That page is the Accueil.
    leaving_splash: bool,
    /// The page is the Accueil, hidden until it has its size: it covers
    /// all, and the page it replaces, over the world, is not to be seen
    /// over its cream.
    hidden: bool,
    devices: DevicesView,
    /// The place the page keeps for the devices, if it keeps one.
    slot: Option<Gd<Control>>,
    /// What changes on the page as it goes, changed in place.
    live: Vec<(Live, Gd<Control>)>,
    /// The focus goes to the page's main button when it is built again.
    to_primary: bool,
    /// What had the focus at the last frame.
    focus_seen: Option<String>,
    pub actions: Actions,
    /// What the page was built from: built again when it changes.
    built: Option<u64>,
}

impl MenusView {
    pub fn new() -> Self {
        let mut layer = CanvasLayer::new_alloc();
        layer.set_layer(LAYER);
        let mut root = full();
        root.set_theme(&ui::theme());
        let backdrop = backdrop();
        root.add_child(&backdrop);
        let devices = DevicesView::new();
        root.add_child(&devices.root);
        layer.add_child(&root);
        Self {
            layer,
            root,
            backdrop,
            page: None,
            leaving: None,
            leaving_splash: false,
            hidden: false,
            devices,
            slot: None,
            live: Vec::new(),
            to_primary: false,
            focus_seen: None,
            actions: Actions::default(),
            built: None,
        }
    }

    /// What the player did since the last frame.
    pub fn take(&mut self) -> Vec<Action> {
        let taken: Vec<Action> = std::mem::take(&mut *self.actions.borrow_mut());
        if taken.iter().any(Action::changes_the_card) {
            self.built = None;
        }
        // A road taken from the list: on to the way to ride it.
        if taken
            .iter()
            .any(|action| matches!(action, Action::Select(_)))
        {
            self.to_primary = true;
        }
        taken
    }

    /// Gives the focus to the page's first choice when nothing has it;
    /// says whether it did.
    pub fn focus_first(&mut self) -> bool {
        let owner = self
            .root
            .get_viewport()
            .and_then(|viewport| viewport.gui_get_focus_owner());
        if owner.is_some() {
            return false;
        }
        let Some(page) = &self.page else {
            return false;
        };
        let root: Gd<Node> = page.root().upcast();
        let first = find_meta(root.clone(), FIRST)
            .or_else(|| find_meta(root.clone(), PRIMARY))
            .or_else(|| find_focusable(root));
        match first {
            Some(mut control) => {
                control.grab_focus();
                true
            }
            None => false,
        }
    }

    /// The page has its size: the one it replaced goes, and it shows.
    fn settle(&mut self) {
        let Some(page) = &self.page else {
            return;
        };
        if !page.settled() {
            return;
        }
        if let Some(mut old) = self.leaving.take() {
            old.queue_free();
        }
        if std::mem::take(&mut self.hidden) {
            page.root().set_modulate(Color::WHITE);
        }
    }

    /// Shows the page of the screen up, in a picture `size` big; nothing
    /// during a ride.
    pub fn show(&mut self, context: &Context, size: Vector2) {
        let screen = context.menus.screen;
        // In a ride, only the question whether it is to end.
        let riding = screen == Screen::Ride && !context.menus.ending;
        self.layer.set_visible(!riding);
        if riding {
            self.built = None;
            return;
        }
        // Where the focus goes, for who looks into the log.
        let owner = self
            .root
            .get_viewport()
            .and_then(|viewport| viewport.gui_get_focus_owner())
            .map(|control| {
                if control.has_meta(FOCUS) {
                    control.get_meta(FOCUS).to_string()
                } else {
                    control.get_class().to_string()
                }
            });
        if owner != self.focus_seen {
            tracing::debug!("focus: {owner:?}");
            self.focus_seen = owner;
        }
        // The rider turns in the locker, sharp.
        self.backdrop.set_visible(screen != Screen::Locker);
        let mut hasher = DefaultHasher::new();
        context.signature().hash(&mut hasher);
        context.hello.hash(&mut hasher);
        context.on_splash().hash(&mut hasher);
        (size.x as i32, size.y as i32).hash(&mut hasher);
        let signature = hasher.finish();
        if self.built == Some(signature) {
            if let Some(page) = &mut self.page {
                page.place(size);
            }
            self.settle();
            self.show_devices(context, size, false);
            self.show_live(context);
            return;
        }
        // Where the focus was, to give it back on the page built again.
        let focused = self
            .root
            .get_viewport()
            .and_then(|viewport| viewport.gui_get_focus_owner())
            .filter(|control| control.has_meta(FOCUS))
            .map(|control| control.get_meta(FOCUS).to_string());
        // The field the page shown gave the keyboard to as it came.
        let typed_in = self
            .page
            .as_ref()
            .and_then(|page| find_meta(page.root().upcast(), AT_ONCE))
            .map(|control| control.get_meta(FOCUS).to_string());
        // The page shown stays until the new one has its size; one never
        // shown is let go for the newer one, the one before it staying.
        if let Some(page) = self.page.take() {
            if page.settled() || self.leaving.is_none() {
                if let Some(mut old) = self.leaving.take() {
                    old.queue_free();
                }
                self.leaving_splash = matches!(page, Frame::Splash(_));
                self.leaving = Some(page.root());
            } else {
                page.root().queue_free();
            }
        }
        tracing::debug!("page built: {:?}", screen);
        let mut page = screens::page(context, &self.actions);
        let mut root = page.root();
        self.root.add_child(&root);
        // Under the devices' corner, and under the page it replaces.
        self.root.move_child(&root, 1);
        self.hidden =
            matches!(page, Frame::Splash(_)) && self.leaving.is_some() && !self.leaving_splash;
        if self.hidden {
            root.set_modulate(Color::from_rgba(1.0, 1.0, 1.0, 0.0));
        }
        page.place(size);
        self.page = Some(page);
        self.settle();
        self.built = Some(signature);
        self.slot = find_meta(root.clone().upcast(), DEVICES_SLOT);
        self.live.clear();
        find_live(root.clone().upcast(), &mut self.live);
        self.show_devices(context, size, true);
        let to_primary = std::mem::take(&mut self.to_primary);
        let primary = find_meta(root.clone().upcast(), PRIMARY).filter(|_| to_primary);
        // A field that comes with this page has the keyboard, whatever
        // was pressed to bring it.
        let at_once = find_meta(root.clone().upcast(), AT_ONCE)
            .filter(|field| Some(field.get_meta(FOCUS).to_string()) != typed_in);
        if let Some(mut field) = at_once {
            field.grab_focus();
        } else if focused.is_some()
            && let Some(mut primary) = primary
        {
            primary.grab_focus();
        } else if let Some(key) = focused
            && let Some(mut control) = find(root.upcast(), &key)
        {
            control.grab_focus();
            match control.try_cast::<LineEdit>() {
                Ok(mut edit) => {
                    let end = edit.get_text().len() as i32;
                    edit.set_caret_column(end);
                }
                // Several lines: the caret at the end of the last.
                Err(control) => {
                    if let Ok(mut edit) = control.try_cast::<TextEdit>() {
                        let last = (edit.get_line_count() - 1).max(0);
                        edit.set_caret_line(last);
                        let end = edit.get_line(last).len() as i32;
                        edit.set_caret_column(end);
                    }
                }
            }
        }
    }
}

impl MenusView {
    /// The devices: where the page keeps a place for them, else in the
    /// corner; not on the Accueil, nor over the locker's rider, an update,
    /// a loading or what a ride or a session came to.
    /// `fresh`: the page was built in this frame.
    fn show_devices(&mut self, context: &Context, size: Vector2, fresh: bool) {
        let screen = context.menus.screen;
        let shown = !context.updater.busy()
            && !context.on_splash()
            && !context.hello
            && !matches!(
                screen,
                Screen::Locker
                    | Screen::Loading
                    | Screen::Ride
                    | Screen::SessionDone
                    | Screen::RideDone
            );
        let slot = self
            .slot
            .as_ref()
            .filter(|slot| slot.is_instance_valid())
            .map(|slot| slot.get_global_rect());
        // A page built in this frame is laid out at its end: its place for
        // the devices is not where it will be yet, and they wait for it.
        let waiting = fresh && slot.is_some();
        self.devices.show(
            context.devices,
            rustine_game::devices::Uses::of(&context.config.trainer),
            size,
            slot,
            shown && !waiting,
        );
    }
}

impl MenusView {
    /// What changes as it goes, as it is now: a bar's share, a line's
    /// words; set only when it changed.
    fn show_live(&mut self, context: &Context) {
        for (live, control) in &self.live {
            if !control.is_instance_valid() {
                continue;
            }
            match context.live(*live) {
                Shown::Share(share) => {
                    if let Ok(mut bar) = control.clone().try_cast::<ProgressBar>()
                        && (bar.get_value() - share).abs() > 1e-4
                    {
                        bar.set_value(share);
                    }
                }
                Shown::Words(words) => {
                    if let Ok(mut label) = control.clone().try_cast::<Label>()
                        && label.get_text().to_string() != words
                    {
                        label.set_text(&words);
                    }
                }
            }
        }
    }
}

/// Every control under `node` that changes as it goes ([`LIVE`]).
fn find_live(node: Gd<Node>, found: &mut Vec<(Live, Gd<Control>)>) {
    if let Ok(control) = node.clone().try_cast::<Control>()
        && control.has_meta(LIVE)
        && let Some(live) = Live::of_key(&control.get_meta(LIVE).to_string())
    {
        found.push((live, control));
    }
    for child in node.get_children().iter_shared() {
        find_live(child, found);
    }
}

/// The first control under `node` that carries the meta `name`.
fn find_meta(node: Gd<Node>, name: &str) -> Option<Gd<Control>> {
    if let Ok(control) = node.clone().try_cast::<Control>()
        && control.has_meta(name)
    {
        return Some(control);
    }
    node.get_children()
        .iter_shared()
        .find_map(|child| find_meta(child, name))
}

/// The first control under `node` that can have the focus.
fn find_focusable(node: Gd<Node>) -> Option<Gd<Control>> {
    if let Ok(control) = node.clone().try_cast::<Control>()
        && control.get_focus_mode() == godot::classes::control::FocusMode::ALL
        && control.is_visible_in_tree()
    {
        return Some(control);
    }
    node.get_children().iter_shared().find_map(find_focusable)
}

/// The control under `node` that carries the focus key `key`.
fn find(node: Gd<Node>, key: &str) -> Option<Gd<Control>> {
    if let Ok(control) = node.clone().try_cast::<Control>()
        && control.has_meta(FOCUS)
        && control.get_meta(FOCUS).to_string() == key
    {
        return Some(control);
    }
    node.get_children()
        .iter_shared()
        .find_map(|child| find(child, key))
}
