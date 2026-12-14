//! Where to ride: a tab for each country (the velodrome's first), its
//! roads in a table, and on the right the details of the road picked,
//! with the way to ride it.

use godot::builtin::{Color, Side, Vector2};
use godot::classes::control::SizeFlags;
use godot::classes::{Button, CenterContainer, GridContainer, VBoxContainer};
use godot::global::HorizontalAlignment;
use godot::meta::ToGodot;
use godot::obj::{Gd, NewAlloc, Singleton};
use rustine_game::company::PACERS;
use rustine_game::config::GhostPick;
use rustine_game::config::WarmUp;
use rustine_game::config::{RouteSort, SortBy};
use rustine_game::i18n::{number, t};
use rustine_game::map::Plan;
use rustine_game::menus::boards::{Known as Board, room_of};
use rustine_game::menus::rides::day_of;
use rustine_game::menus::routes::{
    COMMUNITY, HOME, Pick, country_key, duration, groups, riding_words,
};
use rustine_game::news;
use rustine_game::overview::{ESTIMATE_W_PER_KG, Ground, Known, estimate_s};
use rustine_game::route::Found;
use rustine_game::velodrome::LAP_M;
use rustine_game::{big_screen, clock};
use rustine_game::{tr, trn};
use rustine_net::ride::track_room;
use rustine_net::routes::ProposalState;

use super::super::Action;
use super::super::ui::{
    ACCENT, Actions, DEVICES_SLOT, FIRST, INK, PAPER, QUIET_HOVER, SOFT, STRONG_BUTTON, Shell,
    TEXT, badge, button, check, chip, column, end_stops, link, primary, rgb, rgba, row, scrolled,
    spring, strong, style, text, word,
};
use super::ground::{self, picto};
use super::map::plan;
use super::profile::profile;
use super::{Cell, Context, card, cell, figure, muted, name_cell, rule, spinner, table_row};

/// The widths of the table's columns, but the name's.
const RIDING: f32 = 140.0;
const DISTANCE: f32 = 120.0;
const CLIMB: f32 = 120.0;
const TIME: f32 = 130.0;
/// The panel of the road picked.
const DETAILS: f32 = 520.0;
/// What is inside it, as wide as its margins leave.
const INSIDE: f32 = DETAILS - 52.0;
/// The road seen from above, in it.
const MAP: f32 = 190.0;
/// The room the devices take in it.
const DEVICES_HEIGHT: f32 = 128.0;

/// A country's tab: its name, and how many roads it has.
fn country_tab(
    caption: &str,
    count: usize,
    lit: bool,
    actions: &Actions,
    action: Action,
) -> Gd<Button> {
    let mut b = button(
        &format!("{}   {count}", caption.to_uppercase()),
        true,
        actions,
        action,
    );
    b.set_theme_type_variation(STRONG_BUTTON);
    b.add_theme_font_size_override("font_size", 15);
    let look = |fill: Color| {
        let mut look = style(fill, 10, 9.0);
        look.set_content_margin(Side::LEFT, 18.0);
        look.set_content_margin(Side::RIGHT, 18.0);
        look
    };
    let (normal, hover) = if lit {
        (rgb(PAPER), rgb(PAPER))
    } else {
        (rgba(INK, 215), rgb(QUIET_HOVER))
    };
    b.add_theme_stylebox_override("normal", &look(normal));
    b.add_theme_stylebox_override("hover", &look(hover));
    b.add_theme_stylebox_override("pressed", &look(hover));
    let words = if lit { rgb(INK) } else { rgb(TEXT) };
    for name in [
        "font_color",
        "font_hover_color",
        "font_pressed_color",
        "font_focus_color",
    ] {
        b.add_theme_color_override(name, words);
    }
    b
}

/// The head of a column the roads can be sorted by: the order in use
/// says which way it goes, and a click on it turns it round.
fn sort_head(
    caption: &str,
    width: Option<f32>,
    by: SortBy,
    sort: RouteSort,
    actions: &Actions,
) -> Gd<Button> {
    let active = sort.by == by;
    let caption = match (active, sort.descending) {
        (false, _) => caption.to_string(),
        (true, false) => format!("{caption}  ⬆"),
        (true, true) => format!("{caption}  ⬇"),
    };
    let mut b = button(&caption, true, actions, Action::Sort(by));
    // Sorting is the mouse's: the pad goes from the rows to the tabs.
    b.set_focus_mode(godot::classes::control::FocusMode::CLICK);
    b.set_theme_type_variation(STRONG_BUTTON);
    b.add_theme_font_size_override("font_size", 13);
    b.set_text_alignment(HorizontalAlignment::LEFT);
    let mut flat = style(Color::from_rgba(0.0, 0.0, 0.0, 0.0), 6, 2.0);
    flat.set_content_margin(Side::LEFT, 0.0);
    for name in ["normal", "hover", "pressed"] {
        b.add_theme_stylebox_override(name, &flat);
    }
    let words = rgb(if active { ACCENT } else { SOFT });
    for name in [
        "font_color",
        "font_hover_color",
        "font_pressed_color",
        "font_focus_color",
    ] {
        b.add_theme_color_override(name, words);
    }
    match width {
        Some(width) => b.set_custom_minimum_size(Vector2::new(width, 0.0)),
        None => b.set_h_size_flags(SizeFlags::EXPAND_FILL),
    }
    b
}

/// A road's row: what it is ridden on, its name, who rides it now (where
/// the server says, `riding`), distance, climb and time.
fn cells(
    name: &str,
    ground: Option<Ground>,
    riding: Option<String>,
    km: String,
    climb: String,
    time: String,
) -> Vec<Cell> {
    let mut cells = vec![Cell {
        ground: Some(ground),
        ..name_cell(name)
    }];
    if let Some(riding) = riding {
        cells.push(cell(riding, Some(RIDING)));
    }
    cells.extend([
        cell(km, Some(DISTANCE)),
        cell(climb, Some(CLIMB)),
        cell(time, Some(TIME)),
    ]);
    cells
}

fn km(metres: f32) -> String {
    format!("{} km", number(f64::from(metres) / 1000.0, 1))
}

/// What the table says of a route's time, as far as its overview is read.
fn time_of(context: &Context, found: &Found) -> String {
    match context.overviews.of(found) {
        Known::Read(overview) => duration(estimate_s(overview, context.config.weight_kg)),
        Known::Reading => "…".to_string(),
        Known::Failed => "–".to_string(),
    }
}

/// A road's row: picked, the first to have the focus; with the focus,
/// its details show; pressed, on to the way to ride it.
fn road_row(cells: &[Cell], picked: &Pick, pick: Pick, actions: &Actions) -> Gd<Button> {
    let mut b = table_row(
        cells,
        *picked == pick,
        actions,
        Action::Select(pick.clone()),
    );
    if *picked == pick {
        b.set_meta(FIRST, &true.to_variant());
    }
    // Not under the mouse: the click that gave the focus picks the road
    // when it ends, which a page built again in between would lose.
    let hovered = actions.clone();
    b.signals().focus_entered().connect(move || {
        if !godot::classes::Input::singleton()
            .is_mouse_button_pressed(godot::global::MouseButton::LEFT)
        {
            hovered.borrow_mut().push(Action::Hover(pick.clone()));
        }
    });
    b
}

/// What the riders of a route think of it: its stars on average, and how
/// many gave some.
fn stars_of(context: &Context, route: &Found) -> Option<String> {
    match context.menus.boards.of(route) {
        Some(Board::Got(board)) if board.rating.count > 0 => Some(trn!(
            "routes.rating",
            board.rating.count,
            stars = number(f64::from(board.rating.average), 1)
        )),
        _ => None,
    }
}

/// The board shown under the list: whose it is, what the server said of
/// it, and the room its ghosts are of (none on the velodrome's track,
/// whose times are to the tenth).
struct Shown<'a> {
    name: &'a str,
    known: Option<&'a Board>,
    ghosts_of: Option<String>,
}

impl<'a> Shown<'a> {
    fn route(context: &'a Context, route: &'a Found) -> Self {
        Self {
            name: &route.name,
            known: context.menus.boards.of(route),
            ghosts_of: Some(room_of(route)),
        }
    }

    fn track(context: &'a Context) -> Self {
        Self {
            name: t("routes.velodrome"),
            known: context.menus.track_known(),
            ghosts_of: None,
        }
    }
}

/// A road's best times, as far as the server said: each rider's best
/// over the last 90 days or since the beginning, the fastest first, and
/// the player's own under them when it is not among them.
fn best_times(d: &mut Gd<VBoxContainer>, context: &Context, shown: Shown, actions: &Actions) {
    let m = context.menus;
    let Some(Board::Got(board)) = shown.known else {
        return;
    };
    let ever = m.boards.ever;
    d.add_child(&rule());
    let mut head = row();
    head.add_child(&strong(
        &tr!("routes.best_times", route = shown.name).to_uppercase(),
        13,
        SOFT,
    ));
    head.add_child(&spring());
    for (caption, which) in [(t("routes.recent"), false), (t("routes.ever"), true)] {
        if which == ever {
            head.add_child(&word(caption, 14, TEXT));
        } else {
            head.add_child(&link(caption, 14, actions, Action::BoardEver(which)));
        }
    }
    d.add_child(&head);
    let (times, mine) = if ever {
        (&board.ever, &board.mine_ever)
    } else {
        (&board.recent, &board.mine_recent)
    };
    let rule_said = tr!(
        "routes.times_rule",
        pct = rustine_net::activity::MIN_GRADE_PCT
    );
    if times.is_empty() {
        muted(d, t("routes.no_times"));
        climbers(d, context, board, actions);
        muted(d, &rule_said);
        return;
    }
    // Each time a ghost to ride against, where the server gives them.
    let room = shown.ghosts_of;
    let ghosts = room.is_some() && m.server_info.as_ref().is_some_and(|info| info.ghosts);
    // The track's to the tenth, as its big screen says them.
    let tenths = room.is_none();
    let mut grid = GridContainer::new_alloc();
    grid.set_columns(if ghosts { 5 } else { 4 });
    grid.add_theme_constant_override("h_separation", 24);
    grid.add_theme_constant_override("v_separation", 3);
    let me = m.user.as_ref().map(|u| u.username.as_str());
    let mine = mine.as_ref().filter(|mine| {
        !times
            .iter()
            .any(|t| t.rider.username == mine.rider.username)
    });
    for time in times.iter().chain(mine) {
        let colour = if Some(time.rider.username.as_str()) == me {
            ACCENT
        } else {
            TEXT
        };
        grid.add_child(&word(&format!("{}.", time.rank), 15, SOFT));
        grid.add_child(&super::avatar::rider_button(
            context,
            &time.rider,
            15,
            colour,
            actions,
        ));
        let said = if tenths {
            big_screen::time_text(time)
        } else {
            clock::span(time.time_s)
        };
        grid.add_child(&strong(&said, 15, colour));
        grid.add_child(&word(&day_of(time.at, None), 13, SOFT));
        if let Some(room) = room.as_ref().filter(|_| ghosts) {
            let pick = GhostPick {
                room: room.clone(),
                rider: time.rider.username.clone(),
                recent: !ever,
            };
            let chosen = context
                .config
                .company
                .has_ghost(&pick.room, &pick.rider, pick.recent);
            let mut ghost = check(t("routes.ghost"), chosen, actions, move |_| {
                Action::Ghost(pick.clone())
            });
            ghost.add_theme_font_size_override("font_size", 13);
            grid.add_child(&ghost);
        }
    }
    d.add_child(&grid);
    if ghosts {
        muted(d, t("routes.ghost_hint"));
    }
    climbers(d, context, board, actions);
    muted(d, &rule_said);
    let mut gap = godot::classes::Control::new_alloc();
    gap.set_custom_minimum_size(Vector2::new(0.0, 8.0));
    d.add_child(&gap);
}

/// As many climbs as the best times say the fastest up.
const CLIMBS_SHOWN: usize = 3;

/// The fastest up each of the route's climbs over 90 days, and the
/// player's own time beside.
fn climbers(
    d: &mut Gd<VBoxContainer>,
    context: &Context,
    board: &rustine_net::routes::Board,
    actions: &Actions,
) {
    if board.climbs.is_empty() {
        return;
    }
    d.add_child(&strong(&t("routes.climbers").to_uppercase(), 13, SOFT));
    let mut grid = GridContainer::new_alloc();
    grid.set_columns(4);
    grid.add_theme_constant_override("h_separation", 24);
    grid.add_theme_constant_override("v_separation", 3);
    let km = |m: u32| number(f64::from(m) / 1000.0, 1);
    for up in board.climbs.iter().take(CLIMBS_SHOWN) {
        grid.add_child(&word(
            &tr!(
                "routes.climb_span",
                from = km(up.climb.from_m),
                to = km(up.climb.to_m)
            ),
            15,
            SOFT,
        ));
        grid.add_child(&super::avatar::rider_button(
            context,
            &up.leader.rider,
            15,
            TEXT,
            actions,
        ));
        grid.add_child(&strong(&clock::span(up.leader.time_s), 15, TEXT));
        let mine = up
            .mine
            .as_ref()
            .filter(|mine| mine.rank > 1)
            .map(|mine| tr!("routes.climb_mine", time = clock::span(mine.time_s)))
            .unwrap_or_default();
        grid.add_child(&word(&mine, 13, ACCENT));
    }
    d.add_child(&grid);
}

/// The pacers to ride with, each lit once chosen (`company.rs`): on
/// every route, for the rider alone.
fn pacers(d: &mut Gd<VBoxContainer>, context: &Context, actions: &Actions) {
    let mut head = row();
    let mut name = word(
        &format!("{} ({})", t("routes.pacers"), t("routes.pacers_unit")),
        16,
        TEXT,
    );
    name.set_tooltip_text(t("routes.pacers_hint"));
    name.set_mouse_filter(godot::classes::control::MouseFilter::PASS);
    head.add_child(&name);
    if news::is_new(context.config, news::COMPANY) {
        let mut dot = CenterContainer::new_alloc();
        dot.add_child(&badge(None));
        head.add_child(&dot);
    }
    head.add_child(&spring());
    for tenths in PACERS {
        let chosen = context.config.company.pacers.contains(&tenths);
        head.add_child(&chip(
            &number(f64::from(tenths) / 10.0, 1),
            chosen,
            actions,
            Action::Pacer(tenths),
        ));
    }
    d.add_child(&head);
}

/// The server's virtual riders, ticked unless the player said no, where
/// the server has them.
fn virtual_riders(d: &mut Gd<VBoxContainer>, context: &Context, actions: &Actions) {
    if !context.menus.counts_riders() {
        return;
    }
    let mut ticked = check(
        t("routes.virtual_riders"),
        context.config.company.virtual_riders(),
        actions,
        Action::VirtualRiders,
    );
    ticked.set_tooltip_text(t("routes.virtual_riders_hint"));
    let mut r = row();
    r.add_child(&ticked);
    if news::is_new(context.config, news::VIRTUAL_RIDERS) {
        let mut dot = CenterContainer::new_alloc();
        dot.add_child(&badge(None));
        r.add_child(&dot);
    }
    r.add_child(&spring());
    d.add_child(&r);
}

/// What a road's row says of who rides it now, in its column: none where
/// the server does not say, empty where nobody rides.
fn riding_cell(context: &Context, room: &str) -> Option<String> {
    if !context.menus.counts_riders() {
        return None;
    }
    Some(match context.menus.rooms.of(room) {
        Some((riders, 0)) => riders.to_string(),
        Some((riders, virtual_riders)) => tr!(
            "routes.riding_cell",
            riders = riders,
            virtual_riders = virtual_riders
        ),
        None => String::new(),
    })
}

/// What the details of a road say of who rides it now, if anybody does.
fn riding_said(context: &Context, room: &str) -> Option<String> {
    let (riders, virtual_riders) = context.menus.rooms.of(room)?;
    Some(riding_words(riders, virtual_riders))
}

/// The community's tab: the tracks the player proposed and where each
/// stands, and (`button_too`) the way to propose another, where the
/// panel beside shows a road rather than its own way to.
fn proposals(d: &mut Gd<VBoxContainer>, context: &Context, actions: &Actions, button_too: bool) {
    let m = context.menus;
    let mine = m.proposals.mine.as_deref().unwrap_or_default();
    if !mine.is_empty() || button_too {
        d.add_child(&rule());
    }
    if !mine.is_empty() {
        d.add_child(&strong(&t("routes.my_proposals").to_uppercase(), 13, SOFT));
        for proposal in mine.iter().take(4) {
            let state = match proposal.state {
                ProposalState::Waiting => t("routes.proposal_waiting"),
                ProposalState::Published => t("routes.proposal_published"),
                ProposalState::Declined => t("routes.proposal_declined"),
                ProposalState::Unknown => "…",
            };
            d.add_child(&word(
                &tr!("routes.proposal_line", name = proposal.name, state = state),
                15,
                TEXT,
            ));
        }
    }
    if button_too {
        let mut r = row();
        r.add_child(&button(
            t("routes.propose"),
            !m.busy(),
            actions,
            Action::Propose,
        ));
        r.add_child(&spring());
        d.add_child(&r);
    }
}

pub fn routes(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let found = context.found;
    let page = m.routes_page(context.demo);
    let sort = context.config.routes_sort.unwrap_or_default();
    let name_of = |key: &'static str| t(key).to_string();
    let country = m.country(found, name_of);
    let picked = m.picked(found, sort, name_of);
    let groups = groups(found, sort, name_of);
    let mut shell = Shell::new(false, false);
    let b = &mut shell.body;
    // A route that would not load says why here, where it was asked.
    super::error(b, &m.error);

    // A tab for each country with roads.
    let mut tabs = row();
    tabs.add_theme_constant_override("separation", 8);
    for group in &groups {
        let count = group.routes.len() + usize::from(group.key == HOME);
        if count > 0 {
            tabs.add_child(&country_tab(
                t(group.key),
                count,
                group.key == country,
                actions,
                Action::Country(group.key),
            ));
        }
    }
    // The community's, to propose a track, before any route is made of
    // one.
    if m.takes_proposals() && !groups.iter().any(|group| group.key == COMMUNITY) {
        tabs.add_child(&country_tab(
            t(COMMUNITY),
            0,
            country == COMMUNITY,
            actions,
            Action::Country(COMMUNITY),
        ));
    }
    end_stops(&tabs);
    tabs.add_child(&spring());
    if let Some((done, total)) = context.fetching {
        let mut fetching = word(
            &tr!("routes.fetching", done = done, total = total),
            14,
            SOFT,
        );
        fetching.set_meta(super::LIVE, &super::Live::Fetching.key().to_variant());
        tabs.add_child(&fetching);
    }
    b.add_child(&tabs);

    let mut split = row();
    split.add_theme_constant_override("separation", 18);
    split.set_v_size_flags(SizeFlags::EXPAND_FILL);

    // The country's roads.
    let (mut table, mut inside) = card(0);
    table.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let mut head = row();
    head.add_theme_constant_override("separation", 12);
    // As far from the left as the rows' names, after their pictures.
    let mut pad = godot::classes::Control::new_alloc();
    pad.set_custom_minimum_size(Vector2::new(4.0 + ground::SIZE.x + 12.0, 0.0));
    head.add_child(&pad);
    head.add_child(&sort_head(
        t("routes.column_name"),
        None,
        SortBy::Name,
        sort,
        actions,
    ));
    if m.counts_riders() {
        let mut riding_head = strong(t("routes.column_riding"), 13, SOFT);
        riding_head.set_custom_minimum_size(Vector2::new(RIDING, 0.0));
        head.add_child(&riding_head);
    }
    head.add_child(&sort_head(
        t("activity.distance"),
        Some(DISTANCE),
        SortBy::Distance,
        sort,
        actions,
    ));
    head.add_child(&sort_head(
        t("activity.climb"),
        Some(CLIMB),
        SortBy::Climb,
        sort,
        actions,
    ));
    let mut time_head = strong(
        &tr!(
            "routes.column_time",
            wkg = number(f64::from(ESTIMATE_W_PER_KG), 1)
        ),
        13,
        SOFT,
    );
    time_head.set_custom_minimum_size(Vector2::new(TIME, 0.0));
    head.add_child(&time_head);
    let mut pad = godot::classes::Control::new_alloc();
    pad.set_custom_minimum_size(Vector2::new(4.0, 0.0));
    head.add_child(&pad);
    inside.add_child(&head);
    inside.add_child(&rule());
    let mut rows: Gd<VBoxContainer> = column(0);
    rows.set_h_size_flags(SizeFlags::EXPAND_FILL);
    if country == HOME {
        let lap = format!("{LAP_M:.0} m");
        rows.add_child(&road_row(
            &cells(
                t("routes.velodrome"),
                Some(Ground::Road),
                riding_cell(context, &track_room()),
                lap,
                "–".to_string(),
                "–".to_string(),
            ),
            &picked,
            Pick::Velodrome,
            actions,
        ));
        rows.add_child(&rule());
    }
    if let Some(group) = groups.iter().find(|group| group.key == country) {
        for route in &group.routes {
            let pick = Pick::Route(route.path.clone());
            let name = match &route.author {
                Some(author) => tr!("routes.named_by", name = route.name, author = author),
                None => route.name.clone(),
            };
            rows.add_child(&road_row(
                &cells(
                    &name,
                    context.overviews.ground(route),
                    riding_cell(context, &room_of(route)),
                    km(route.length_m),
                    format!("{:.0} m", route.climb_m),
                    time_of(context, route),
                ),
                &picked,
                pick,
                actions,
            ));
            rows.add_child(&rule());
        }
    }
    let empty_community = country == COMMUNITY
        && !groups
            .iter()
            .any(|group| group.key == COMMUNITY && !group.routes.is_empty());
    if empty_community {
        muted(&mut rows, t("routes.community_none"));
    }
    inside.add_child(&scrolled(&rows));
    // The best times of the road picked, under the list.
    match &picked {
        Pick::Route(path) if !empty_community => {
            if let Some(route) = found.iter().find(|f| &f.path == path) {
                best_times(&mut inside, context, Shown::route(context, route), actions);
            }
        }
        Pick::Velodrome if country == HOME => {
            best_times(&mut inside, context, Shown::track(context), actions);
        }
        _ => {}
    }
    // The community's: the player's proposals, and the way to another.
    if country == COMMUNITY && m.takes_proposals() {
        proposals(&mut inside, context, actions, !empty_community);
    }
    let mut foot = row();
    let mut subtitle = text(page.subtitle, 14, SOFT);
    subtitle.set_h_size_flags(SizeFlags::EXPAND_FILL);
    foot.add_child(&subtitle);
    // A folder to open, but on Android, where it is the game's alone.
    if !rustine_game::TOUCH {
        foot.add_child(&link(
            t("routes.open_folder"),
            14,
            actions,
            Action::OpenRoutesFolder,
        ));
    }
    inside.add_child(&foot);
    if found.is_empty() {
        muted(&mut inside, t("routes.none"));
    }
    split.add_child(&table);

    // The road picked.
    let (mut details, mut inside) = card(12);
    details.set_custom_minimum_size(Vector2::new(DETAILS, 0.0));
    let d = &mut inside;
    let ride = if empty_community {
        d.add_child(&strong(t(COMMUNITY), 26, TEXT));
        d.add_child(&text(
            &tr!("routes.community_intro", instance = m.server_name()),
            17,
            TEXT,
        ));
        None
    } else {
        Some(match &picked {
            Pick::Velodrome => {
                d.add_child(&strong(t("routes.velodrome"), 26, TEXT));
                let place = match riding_said(context, &track_room()) {
                    Some(riding) => format!("{}  ·  {riding}", t(HOME)),
                    None => t(HOME).to_string(),
                };
                d.add_child(&word(&place, 16, SOFT));
                d.add_child(&text(
                    &tr!("routes.velodrome_detail", lap = format!("{LAP_M:.0}")),
                    17,
                    TEXT,
                ));
                virtual_riders(d, context, actions);
                Action::Ride(None)
            }
            Pick::Route(path) => {
                let route = found.iter().find(|f| &f.path == path);
                if let Some(route) = route {
                    let mut name = text(&route.name, 26, TEXT);
                    name.set_theme_type_variation(super::super::ui::STRONG);
                    d.add_child(&name);
                    // What it is ridden on, and where.
                    let mut kind = row();
                    let ground = context.overviews.ground(route);
                    if let Some(ground) = ground {
                        kind.add_child(&picto(Some(ground)));
                    }
                    // Its own country, in the community's tab too.
                    let filed = country_key(route.country.as_deref());
                    let mut said = match ground {
                        Some(ground) => format!("{}  ·  {}", ground::word(ground), t(filed)),
                        None => t(filed).to_string(),
                    };
                    // Whose track it was made of.
                    if let Some(author) = &route.author {
                        said = format!("{said}  ·  {}", tr!("routes.by", author = author));
                    }
                    // What its riders think of it.
                    if let Some(stars) = stars_of(context, route) {
                        said = format!("{said}  ·  {stars}");
                    }
                    // Who rides it now.
                    if let Some(riding) = riding_said(context, &room_of(route)) {
                        said = format!("{said}  ·  {riding}");
                    }
                    kind.add_child(&word(&said, 16, SOFT));
                    d.add_child(&kind);
                    let mut grid = GridContainer::new_alloc();
                    grid.set_columns(2);
                    grid.add_theme_constant_override("h_separation", 24);
                    grid.add_theme_constant_override("v_separation", 10);
                    figure(
                        &mut grid,
                        &number(f64::from(route.length_m) / 1000.0, 1),
                        "km",
                        t("activity.distance"),
                    );
                    figure(
                        &mut grid,
                        &format!("{:.0}", route.climb_m),
                        "m",
                        t("activity.climb"),
                    );
                    // The road seen from above beside its figures.
                    let mut figures = row();
                    figures.add_theme_constant_override("separation", 18);
                    match context.overviews.of(route) {
                        Known::Read(overview) => {
                            d.add_child(&profile(overview, Vector2::new(INSIDE, 96.0), 40.0));
                            if let Some(seen) = Plan::of_overview(overview) {
                                figures.add_child(&plan(&seen, Vector2::new(MAP, MAP), 3.0, true));
                            }
                            figure(
                                &mut grid,
                                &number(f64::from(overview.max_grade) * 100.0, 1),
                                "%",
                                t("routes.max_grade"),
                            );
                            figure(
                                &mut grid,
                                &duration(estimate_s(overview, context.config.weight_kg)),
                                "",
                                &tr!(
                                    "routes.estimate",
                                    wkg = number(f64::from(ESTIMATE_W_PER_KG), 1)
                                ),
                            );
                            if overview.unpaved_m >= 50.0 {
                                figure(
                                    &mut grid,
                                    &number(f64::from(overview.unpaved_m) / 1000.0, 1),
                                    "km",
                                    t("routes.unpaved"),
                                );
                            }
                        }
                        Known::Reading => spinner(d, t("routes.reading")),
                        Known::Failed => muted(d, t("routes.unreadable")),
                    }
                    grid.set_h_size_flags(SizeFlags::EXPAND_FILL);
                    grid.set_v_size_flags(SizeFlags::SHRINK_CENTER);
                    figures.add_child(&grid);
                    d.add_child(&figures);
                    // A few laps of the track first, while it gets ready;
                    // where rides are kept, those laps kept as a ride of
                    // their own if asked (new beside the warm-up until
                    // that box shows).
                    let warm_up = context.config.warm_up;
                    let laps = warm_up.laps();
                    let kept = !context.demo && context.config.token.is_some() && m.keeps_rides();
                    let new = kept && news::is_new(context.config, news::WARM_UP_RIDE);
                    let dot = || {
                        let mut dot = CenterContainer::new_alloc();
                        dot.add_child(&badge(None));
                        dot
                    };
                    let mut warm = row();
                    warm.add_child(&check(
                        t("routes.warm_up"),
                        warm_up.on,
                        actions,
                        Action::WarmUp,
                    ));
                    if new && !warm_up.on {
                        warm.add_child(&dot());
                    }
                    warm.add_child(&spring());
                    if warm_up.on {
                        warm.add_child(&button(
                            "−",
                            laps > WarmUp::LAPS.0,
                            actions,
                            Action::WarmUpLaps(-1),
                        ));
                        warm.add_child(&word(&trn!("routes.warm_up_laps", laps), 16, TEXT));
                        warm.add_child(&button(
                            "+",
                            laps < WarmUp::LAPS.1,
                            actions,
                            Action::WarmUpLaps(1),
                        ));
                    }
                    d.add_child(&warm);
                    if kept && warm_up.on {
                        let mut keep = row();
                        let mut ticked = check(
                            t("routes.warm_up_keep"),
                            warm_up.keep,
                            actions,
                            Action::WarmUpKeep,
                        );
                        ticked.set_tooltip_text(t("routes.warm_up_keep_hint"));
                        keep.add_child(&ticked);
                        if new {
                            keep.add_child(&dot());
                        }
                        keep.add_child(&spring());
                        d.add_child(&keep);
                    }
                    pacers(d, context, actions);
                    virtual_riders(d, context, actions);
                }
                Action::Ride(route.map(|r| r.path.clone()))
            }
        })
    };
    let mut gap = spring();
    gap.set_v_size_flags(SizeFlags::EXPAND_FILL);
    d.add_child(&gap);
    // What is found on the bike, before riding: the devices show here.
    let mut slot = godot::classes::Control::new_alloc();
    slot.set_custom_minimum_size(Vector2::new(0.0, DEVICES_HEIGHT));
    slot.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
    slot.set_meta(DEVICES_SLOT, &true.to_variant());
    d.add_child(&slot);
    let Some(ride) = ride else {
        d.add_child(&primary(
            t("routes.propose"),
            !m.busy(),
            actions,
            Action::Propose,
        ));
        split.add_child(&details);
        b.add_child(&split);
        return shell;
    };
    let looked_over = match &ride {
        Action::Ride(path) => Some(path.clone()),
        _ => None,
    };
    d.add_child(&primary(t("menu.ride"), true, actions, ride));
    // Or looked over, a place at a time, nothing kept.
    if let Some(path) = looked_over {
        let mut row = row();
        row.add_child(&spring());
        row.add_child(&link(
            t("routes.inspect"),
            15,
            actions,
            Action::Inspect(path),
        ));
        row.add_child(&spring());
        d.add_child(&row);
    }
    split.add_child(&details);
    b.add_child(&split);
    shell
}
