//! The settings: where rides go on to, the video, the trainer; in the
//! frame of the bar with an account, in a panel without.

use godot::builtin::Vector2;
use godot::classes::control::SizeFlags;
use godot::classes::{CenterContainer, CheckBox, HSlider, OptionButton, VBoxContainer};
use godot::meta::ToGodot;
use godot::obj::{Gd, NewAlloc};
use rustine_game::config::{AntiAliasing, RENDER_SCALES, SeasonChoice, WeatherChoice};
use rustine_game::gpu::{Driver, DriverChoice, GpuId};
use rustine_game::i18n::t;
use rustine_game::menus::privacy::Kind;
use rustine_game::menus::settings::{
    Change, START_HOURS, Tab, anti_aliasing_name, hour_name, season_name, trainer_state,
    weather_name,
};
use rustine_game::window::Monitor;
use rustine_game::{latency, news, tr};

use super::super::Action;
use super::super::ui::{
    AT_ONCE, Actions, INK, PAPER, Panel, SOFT, Shell, TEXT, badge, button, check, keyed, link,
    paint, pin_badge, primary, rgb, row, strong, text, word,
};
use super::{Context, card, error, heading, muted, spinner};

/// A choice among a few, queuing the action of the one picked.
fn choice<T: Copy + PartialEq + 'static>(
    options: &[(T, String)],
    current: T,
    enabled: bool,
    actions: &Actions,
    action: impl Fn(T) -> Action + 'static,
) -> Gd<OptionButton> {
    let mut picker = OptionButton::new_alloc();
    for (k, (value, name)) in options.iter().enumerate() {
        picker.add_item(name);
        if *value == current {
            picker.select(k as i32);
        }
    }
    picker.set_disabled(!enabled);
    let key = format!(
        "choice {}",
        options.first().map_or("", |(_, name)| name.as_str())
    );
    let values: Vec<T> = options.iter().map(|(value, _)| *value).collect();
    let actions = actions.clone();
    picker.signals().item_selected().connect(move |k: i64| {
        if let Some(value) = values.get(k as usize) {
            actions.borrow_mut().push(action(*value));
        }
    });
    keyed(picker, &key)
}

/// A box to tick for a setting.
pub(super) fn tick(
    caption: &str,
    on: bool,
    enabled: bool,
    actions: &Actions,
    change: fn(bool) -> Change,
) -> Gd<CheckBox> {
    let mut box_ = check(caption, on, actions, move |on| Action::Change(change(on)));
    box_.set_disabled(!enabled);
    box_
}

/// What draws the game: what to draw with, where the system has more
/// than one way (Windows: Vulkan or Direct3D 12), and the graphics card,
/// where the computer has two to choose from, else the one it has.
/// Chosen, they hold from the next start, or at once if the game starts
/// again.
fn gpu_choice(b: &mut Gd<VBoxContainer>, context: &Context, actions: &Actions) {
    // What to draw with. A pick is kept as said, the game's own way too:
    // it stays the player's when the game changes its own.
    let offered = Driver::offered();
    let wanted = context.config.video.driver.driver(context.by_itself);
    let another = offered.len() > 1 && context.driver.is_some_and(|draws| draws != wanted);
    if offered.len() > 1 {
        let options: Vec<(Driver, String)> = offered
            .iter()
            .map(|driver| {
                let name = if *driver == context.by_itself {
                    tr!("video.driver_default", driver = driver.label())
                } else {
                    driver.label().to_string()
                };
                (*driver, name)
            })
            .collect();
        let mut r = row();
        r.add_child(&word(t("video.driver"), 18, TEXT));
        let mut picker = choice(&options, wanted, true, actions, |driver| {
            Action::Change(Change::Driver(DriverChoice::of(driver)))
        });
        picker.set_tooltip_text(t("video.driver_hint"));
        r.add_child(&picker);
        if news::is_new(context.config, news::DRIVER) {
            let mut dot = CenterContainer::new_alloc();
            dot.add_child(&badge(None));
            r.add_child(&dot);
        }
        b.add_child(&r);
        if let Some(draws) = context.driver.filter(|_| another) {
            muted(b, &tr!("video.driver_next_start", driver = draws.label()));
        }
    }
    let cards = context.cards;
    let choosable = cards.choosable();
    let mut other_card = false;
    if choosable.len() < 2 {
        if !context.gpu.is_empty() {
            muted(b, &tr!("video.gpu", gpu = context.gpu));
        }
    } else {
        let options: Vec<(Option<GpuId>, String)> = choosable
            .iter()
            .map(|(k, card)| match cards.kept(*k) {
                None => (None, tr!("video.gpu_default", gpu = card.name)),
                kept => (kept, card.name.clone()),
            })
            .collect();
        let chosen = cards.chosen(context.config.video.gpu);
        let current = chosen.and_then(|k| cards.kept(k));
        let mut r = row();
        r.add_child(&word(t("video.gpu_choice"), 18, TEXT));
        let mut picker = choice(&options, current, true, actions, |card| {
            Action::Change(Change::Gpu(card))
        });
        picker.set_tooltip_text(t("video.gpu_hint"));
        r.add_child(&picker);
        if news::is_new(context.config, news::GPU) {
            let mut dot = CenterContainer::new_alloc();
            dot.add_child(&badge(None));
            r.add_child(&dot);
        }
        b.add_child(&r);
        // Another card than the one drawing: from the next start, or now.
        let wanted = chosen.and_then(|k| cards.list.get(k));
        other_card = wanted.is_some_and(|card| card.name != context.gpu);
        if other_card {
            muted(b, &tr!("video.gpu_next_start", gpu = context.gpu));
        }
    }
    // Either is for the next start: or for now, the game started again.
    if another || other_card {
        let mut r = row();
        r.add_child(&button(
            t("video.gpu_restart"),
            true,
            actions,
            Action::RestartOnGpu,
        ));
        b.add_child(&r);
        error(b, &context.menus.error);
    }
    if context.driver_undone {
        muted(b, t("video.driver_undone"));
    }
    if let Some(card) = context.gpu_undone {
        muted(b, &tr!("video.gpu_undone", gpu = card));
    }
}

/// What the settings say of the page up.
fn subtitle(context: &Context) -> &'static str {
    match context.menus.settings_tab() {
        Tab::General => t("general.subtitle"),
        Tab::Rides => t("settings.subtitle"),
        // No window on Android.
        Tab::Video if rustine_game::TOUCH => t("video.subtitle_touch"),
        Tab::Video => t("video.subtitle"),
        Tab::Trainer => t("trainer.subtitle"),
        Tab::Privacy => t("privacy.subtitle"),
        Tab::Sound => t("sound.subtitle"),
        Tab::Hud => t("hud_settings.subtitle"),
    }
}

/// A slider of a percentage, and what it says beside it, which follows it
/// at once: the page is not built again while it moves.
pub(super) fn percent(
    value: u8,
    enabled: bool,
    actions: &Actions,
    key: &str,
    change: fn(u8) -> Change,
) -> Gd<godot::classes::HBoxContainer> {
    let mut r = row();
    let mut slider = HSlider::new_alloc();
    slider.set_min(0.0);
    slider.set_max(100.0);
    slider.set_step(1.0);
    slider.set_value_no_signal(f64::from(value));
    slider.set_editable(enabled);
    slider.set_h_size_flags(SizeFlags::EXPAND_FILL);
    let mut said = word(&format!("{value} %"), 18, TEXT);
    said.set_custom_minimum_size(Vector2::new(60.0, 0.0));
    let mut follows = said.clone();
    let moved = actions.clone();
    slider.signals().value_changed().connect(move |value: f64| {
        let pct = value.round() as u8;
        follows.set_text(&format!("{pct} %"));
        moved.borrow_mut().push(Action::Change(change(pct)));
    });
    r.add_child(&keyed(slider, key));
    r.add_child(&said);
    r
}

/// What a kind of what the game may tell is called.
pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Devices => t("privacy.devices"),
        Kind::Usage => t("privacy.usage"),
        Kind::System => t("privacy.system"),
    }
}

/// What a kind holds, in more words.
fn kind_hint(kind: Kind) -> &'static str {
    match kind {
        Kind::Devices => t("privacy.devices_hint"),
        Kind::Usage => t("privacy.usage_hint"),
        Kind::System => t("privacy.system_hint"),
    }
}

/// Strava, as the server says the account stands with it: linked (as
/// whom, and whether rides go by themselves), on its way (the browser is
/// there), or the way to link it. On the settings' page of the rides and
/// in a first start's way round.
pub(super) fn strava(b: &mut Gd<VBoxContainer>, context: &Context, actions: &Actions) {
    let m = context.menus;
    let offered = m.server_info.as_ref().is_some_and(|info| info.strava);
    let known = m.settings.connections.as_ref();
    match known {
        _ if !offered => muted(b, t("settings.strava_none")),
        None if m.settings.failed => muted(b, t("settings.failed")),
        None => spinner(b, ""),
        Some(connections) => {
            let link_ = connections.strava.as_ref();
            match link_ {
                Some(link_) if !link_.broken => {
                    b.add_child(&text(
                        &tr!("settings.strava_linked", athlete = link_.athlete),
                        18,
                        TEXT,
                    ));
                    b.add_child(&check(
                        t("settings.strava_auto"),
                        link_.auto,
                        actions,
                        Action::StravaAuto,
                    ));
                }
                _ if m.settings.linking => {
                    spinner(b, t("settings.strava_waiting"));
                    b.add_child(&link(t("common.cancel"), 18, actions, Action::StopWaiting));
                }
                _ => {
                    if link_.is_some() {
                        b.add_child(&text(t("settings.strava_broken"), 18, TEXT));
                    }
                    let mut connect = primary(
                        t("settings.strava_connect"),
                        !m.busy(),
                        actions,
                        Action::LinkStrava,
                    );
                    // Strava's own orange, in every state.
                    super::super::ui::paint(
                        &mut connect,
                        0xfc5200,
                        0xe34a00,
                        godot::builtin::Color::WHITE,
                    );
                    b.add_child(&connect);
                    muted(b, t("settings.strava_how"));
                }
            }
            if link_.is_some() {
                b.add_child(&button(
                    t("settings.strava_unlink"),
                    !m.busy(),
                    actions,
                    Action::Unlink,
                ));
            }
        }
    }
}

/// Seconds, to the tenth, of so many milliseconds.
fn seconds(ms: u32) -> String {
    rustine_game::i18n::number(f64::from(ms) / 1000.0, 1)
}

/// The trainer's delay measured (`rustine_game::latency`), at the
/// player's word: the button that starts it, where the trainer follows
/// the road; the tries as they go, nothing on the page saying when the
/// grade comes; and what they said, offered.
fn measure(b: &mut Gd<VBoxContainer>, context: &Context, actions: &Actions) {
    let offered =
        context.config.trainer.resistance && context.devices.control.is_some() && !context.demo;
    let Some(measure) = &context.menus.settings.latency else {
        b.add_child(&keyed(
            button(
                t("trainer.measure"),
                offered,
                actions,
                Action::Measure(true),
            ),
            "measure",
        ));
        if !offered {
            muted(b, t("trainer.measure_needs"));
        }
        return;
    };
    if let Some(ms) = measure.result_ms() {
        let tries: Vec<String> = measure.tries.iter().map(|ms| seconds(*ms)).collect();
        b.add_child(&text(
            &tr!(
                "trainer.measure_done",
                s = seconds(ms),
                tries = tries.join(" · ")
            ),
            18,
            TEXT,
        ));
        let mut r = row();
        r.add_child(&keyed(
            primary(
                &tr!("trainer.measure_use", s = seconds(ms)),
                true,
                actions,
                Action::UseMeasure(ms as u16),
            ),
            "measure_use",
        ));
        r.add_child(&keyed(
            button(
                t("trainer.measure_again"),
                true,
                actions,
                Action::Measure(true),
            ),
            "measure_again",
        ));
        b.add_child(&r);
        return;
    }
    let how = if rustine_game::TOUCH {
        tr!("trainer.measure_how_touch", n = latency::TRIES)
    } else {
        tr!("trainer.measure_how", n = latency::TRIES)
    };
    muted(b, &how);
    let done = measure.tries.len();
    b.add_child(&strong(
        &tr!(
            "trainer.measure_try",
            n = (done + 1).min(latency::TRIES),
            of = latency::TRIES
        ),
        18,
        TEXT,
    ));
    let said = match measure.said {
        _ if !measure.pedalling => t("trainer.measure_pedal").to_string(),
        latency::Said::Felt(ms) => tr!("trainer.measure_felt", s = seconds(ms)),
        latency::Said::TooEarly => t("trainer.measure_early").to_string(),
        latency::Said::Missed => t("trainer.measure_missed").to_string(),
        latency::Said::Nothing => t("trainer.measure_wait").to_string(),
    };
    b.add_child(&text(&said, 18, TEXT));
    // The button has the keyboard as it comes: Space, Enter or the
    // controllers press it.
    let mut r = row();
    let mut press = primary(t("trainer.measure_press"), true, actions, Action::Felt);
    press.set_custom_minimum_size(Vector2::new(0.0, 72.0));
    press.set_meta(AT_ONCE, &true.to_variant());
    r.add_child(&keyed(press, "measure_press"));
    r.add_child(&keyed(
        button(
            t("trainer.measure_stop"),
            true,
            actions,
            Action::Measure(false),
        ),
        "measure_stop",
    ));
    b.add_child(&r);
}

/// The settings of an account, in the frame of the bar.
pub fn settings_shell(context: &Context, actions: &Actions) -> Shell {
    let mut shell = Shell::new(true, false);
    let (mut panel, mut inside) = card(8);
    panel.set_h_size_flags(SizeFlags::SHRINK_BEGIN);
    // The HUD's page holds a picture of the screen: wider.
    let wide = context.menus.settings_tab() == Tab::Hud;
    panel.set_custom_minimum_size(Vector2::new(if wide { 1440.0 } else { 720.0 }, 0.0));
    inside.add_child(&strong(t("settings.title"), 30, TEXT));
    inside.add_child(&text(subtitle(context), 17, SOFT));
    fill(&mut inside, context, actions);
    shell.body.add_child(&panel);
    shell
}

/// The settings without an account, in a panel.
pub fn settings_panel(context: &Context, actions: &Actions) -> Panel {
    let mut panel = Panel::new(t("settings.title"), subtitle(context));
    fill(&mut panel.body, context, actions);
    panel
}

/// The settings, in three pages: where rides go on to (with an account
/// on a server that keeps them), the video, the trainer.
fn fill(b: &mut Gd<VBoxContainer>, context: &Context, actions: &Actions) {
    let m = context.menus;
    let config = context.config;
    let tab = m.settings_tab();
    // Android: no page General (`settings_tab`), no window.
    let android = rustine_game::TOUCH;
    let rides = m.user.is_some() && m.keeps_rides();
    let privacy = m.user.is_some() && m.takes_telemetry();
    let mut tabs = row();
    for (page, name) in [
        (Tab::General, t("settings.tab_general")),
        (Tab::Rides, t("settings.tab_rides")),
        (Tab::Video, t("settings.tab_video")),
        (Tab::Trainer, t("settings.tab_trainer")),
        (Tab::Sound, t("settings.tab_sound")),
        (Tab::Hud, t("settings.tab_hud")),
        (Tab::Privacy, t("settings.tab_privacy")),
    ] {
        if (page == Tab::Rides && !rides)
            || (page == Tab::Privacy && !privacy)
            || (page == Tab::General && android)
        {
            continue;
        }
        let mut b = button(name, true, actions, Action::Tab(page));
        if page == tab {
            paint(&mut b, PAPER, PAPER, rgb(INK));
        }
        // Something new on that page, until it is left.
        if news::on_page(config, page) {
            pin_badge(&mut b, None);
        }
        tabs.add_child(&b);
    }
    b.add_child(&tabs);
    let title = |b: &mut Gd<VBoxContainer>, words: &str| heading(b, words);
    match tab {
        Tab::General => {
            // What the window's cross does: where the game has an icon in
            // the notification area.
            let tray = config.here.tray;
            title(b, t("general.window"));
            if tray {
                b.add_child(&tick(
                    t("general.tray_on_close"),
                    config.tray.on_close,
                    true,
                    actions,
                    Change::TrayOnClose,
                ));
                muted(b, t("general.tray_hint"));
                // What it tells while it waits there.
                b.add_child(&tick(
                    t("general.notify"),
                    config.tray.notify,
                    true,
                    actions,
                    Change::Notify,
                ));
            } else {
                muted(b, t("general.no_tray"));
            }
            // Where it starts out of sight: unticked where no icon would
            // bring it back.
            title(b, t("general.start"));
            b.add_child(&tick(
                t("general.at_login"),
                config.tray.at_login,
                tray || config.tray.at_login,
                actions,
                Change::AtLogin,
            ));
        }
        Tab::Video => {
            b.add_theme_constant_override("separation", 5);
            let video = &config.video;
            title(b, t("video.display"));
            // A window, its size and its screen: none on Android, where
            // the game has the whole of the tablet's screen
            // (`video::window`).
            if !android {
                b.add_child(&tick(
                    t("video.fullscreen"),
                    video.fullscreen,
                    true,
                    actions,
                    Change::Fullscreen,
                ));
                let mut r = row();
                r.add_child(&word(t("video.size"), 18, TEXT));
                let name = |size: Option<(u32, u32)>| match size {
                    Some((width, height)) => {
                        tr!("video.size_value", width = width, height = height)
                    }
                    None => t("video.size_auto").to_string(),
                };
                let mut sizes = vec![(None, name(None))];
                sizes.extend(
                    rustine_game::window::sizes_for(context.screen)
                        .into_iter()
                        .map(|size| (Some(size), name(Some(size)))),
                );
                r.add_child(&choice(
                    &sizes,
                    video.size,
                    !video.fullscreen,
                    actions,
                    |size| Action::Change(Change::Size(size)),
                ));
                b.add_child(&r);
            }
            // The screen, where the computer has several: the system's
            // main one unless a player says another.
            let display = context.display;
            if display.screens.len() > 1 && !android {
                let screens: Vec<(Option<Monitor>, String)> = display
                    .screens
                    .iter()
                    .enumerate()
                    .map(|(k, (width, height))| {
                        let name = if k == display.main {
                            tr!(
                                "video.monitor_main",
                                n = k + 1,
                                width = width,
                                height = height
                            )
                        } else {
                            tr!(
                                "video.monitor_value",
                                n = k + 1,
                                width = width,
                                height = height
                            )
                        };
                        (display.kept(k), name)
                    })
                    .collect();
                let mut r = row();
                r.add_child(&word(t("video.monitor"), 18, TEXT));
                let mut picker = choice(
                    &screens,
                    display.kept(display.chosen(video.monitor)),
                    true,
                    actions,
                    |monitor| Action::Change(Change::Monitor(monitor)),
                );
                picker.set_tooltip_text(t("video.monitor_hint"));
                r.add_child(&picker);
                if news::is_new(config, news::MONITOR) {
                    let mut dot = CenterContainer::new_alloc();
                    dot.add_child(&badge(None));
                    r.add_child(&dot);
                }
                b.add_child(&r);
            }
            let mut vsync = tick(t("video.vsync"), video.vsync, true, actions, Change::Vsync);
            vsync.set_tooltip_text(t("video.vsync_hint"));
            b.add_child(&vsync);
            // The screen's high dynamic range, only where the screen the
            // window is on can show it now.
            if display.hdr {
                let mut r = row();
                let mut hdr = tick(t("video.hdr"), video.hdr, true, actions, Change::Hdr);
                hdr.set_tooltip_text(t("video.hdr_hint"));
                r.add_child(&hdr);
                if news::is_new(config, news::HDR) {
                    let mut dot = CenterContainer::new_alloc();
                    dot.add_child(&badge(None));
                    r.add_child(&dot);
                }
                b.add_child(&r);
            }
            let mut r = row();
            let mut fps = tick(t("video.fps"), video.fps, true, actions, Change::Fps);
            fps.set_tooltip_text(t("video.fps_hint"));
            r.add_child(&fps);
            if news::is_new(config, news::FPS) {
                let mut dot = CenterContainer::new_alloc();
                dot.add_child(&badge(None));
                r.add_child(&dot);
            }
            b.add_child(&r);
            let mut r = row();
            let mut details = tick(
                t("video.details"),
                video.details,
                true,
                actions,
                Change::Details,
            );
            details.set_tooltip_text(t("video.details_hint"));
            r.add_child(&details);
            if news::is_new(config, news::DETAILS) {
                let mut dot = CenterContainer::new_alloc();
                dot.add_child(&badge(None));
                r.add_child(&dot);
            }
            b.add_child(&r);
            gpu_choice(b, context, actions);
            title(b, t("video.picture"));
            let low = config.low_graphics || context.low_forced;
            b.add_child(&tick(
                t("video.low"),
                low,
                !context.low_forced,
                actions,
                Change::Low,
            ));
            muted(b, t("video.low_hint"));
            let mut r = row();
            r.add_child(&word(t("video.anti_aliasing"), 18, TEXT));
            let ways: Vec<_> = AntiAliasing::ALL
                .into_iter()
                .map(|way| (way, anti_aliasing_name(way).to_string()))
                .collect();
            r.add_child(&choice(&ways, video.anti_aliasing, !low, actions, |way| {
                Action::Change(Change::AntiAliasing(way))
            }));
            b.add_child(&r);
            // How many pixels: for the light mode too.
            let mut r = row();
            r.add_child(&word(t("video.render_scale"), 18, TEXT));
            let scales: Vec<_> = RENDER_SCALES
                .into_iter()
                .map(|pct| (pct, tr!("video.render_scale_pct", pct = pct)))
                .collect();
            r.add_child(&choice(&scales, video.render_scale, true, actions, |pct| {
                Action::Change(Change::RenderScale(pct))
            }));
            if news::is_new(config, news::RENDER_SCALE) {
                let mut dot = CenterContainer::new_alloc();
                dot.add_child(&badge(None));
                r.add_child(&dot);
            }
            b.add_child(&r);
            muted(b, t("video.render_scale_hint"));
            b.add_child(&tick(
                t("video.bokeh"),
                video.bokeh,
                !low,
                actions,
                Change::Bokeh,
            ));
            let multisample = video.anti_aliasing == AntiAliasing::Multisample;
            let mut occlusion = tick(
                t("video.ambient_occlusion"),
                video.ambient_occlusion,
                !low && !multisample,
                actions,
                Change::Occlusion,
            );
            if multisample {
                occlusion.set_tooltip_text(t("video.ambient_occlusion_not"));
            }
            b.add_child(&occlusion);
            b.add_child(&tick(
                t("video.light_shafts"),
                video.light_shafts,
                !low,
                actions,
                Change::Shafts,
            ));
            let mut r = row();
            let mut reflections = tick(
                t("video.reflections"),
                video.reflections,
                !low,
                actions,
                Change::Reflections,
            );
            reflections.set_tooltip_text(t("video.reflections_hint"));
            r.add_child(&reflections);
            if news::is_new(config, news::REFLECTIONS) {
                let mut dot = CenterContainer::new_alloc();
                dot.add_child(&badge(None));
                r.add_child(&dot);
            }
            b.add_child(&r);
            let mut r = row();
            let mut falling = tick(
                t("video.falling"),
                video.falling,
                !low,
                actions,
                Change::Falling,
            );
            falling.set_tooltip_text(t("video.falling_hint"));
            r.add_child(&falling);
            if news::is_new(config, news::FALLING) {
                let mut dot = CenterContainer::new_alloc();
                dot.add_child(&badge(None));
                r.add_child(&dot);
            }
            b.add_child(&r);
            let mut r = row();
            let mut wind = tick(t("video.wind"), video.wind, !low, actions, Change::Wind);
            wind.set_tooltip_text(t("video.wind_hint"));
            r.add_child(&wind);
            if news::is_new(config, news::WIND) {
                let mut dot = CenterContainer::new_alloc();
                dot.add_child(&badge(None));
                r.add_child(&dot);
            }
            b.add_child(&r);
            b.add_child(&tick(
                t("video.fine_shadows"),
                video.fine_shadows,
                !low,
                actions,
                Change::FineShadows,
            ));
            let sharpens = rustine_game::picture::sharpens(video);
            let mut sharpening = tick(
                t("video.sharpening"),
                video.sharpening,
                !low && sharpens,
                actions,
                Change::Sharpening,
            );
            if !sharpens {
                sharpening.set_tooltip_text(t("video.sharpening_not"));
            }
            b.add_child(&sharpening);
            b.add_child(&tick(
                t("video.bloom"),
                video.bloom,
                true,
                actions,
                Change::Bloom,
            ));
            // The hour of the world, and whether it goes by.
            title(b, t("video.ambiance"));
            let ambiance = &config.ambiance;
            let mut r = row();
            r.add_child(&word(t("video.start_hour"), 18, TEXT));
            let mut hours: Vec<_> = START_HOURS.iter().map(|h| (*h, hour_name(*h))).collect();
            if !START_HOURS
                .iter()
                .any(|h| (h - ambiance.start_hour).abs() < 0.01)
            {
                hours.push((ambiance.start_hour, hour_name(ambiance.start_hour)));
            }
            r.add_child(&choice(
                &hours,
                ambiance.start_hour,
                true,
                actions,
                |hour| Action::Change(Change::StartHour(hour)),
            ));
            b.add_child(&r);
            b.add_child(&tick(
                t("video.time_passes"),
                ambiance.time_passes,
                true,
                actions,
                Change::TimePasses,
            ));
            muted(b, t("video.time_passes_hint"));
            b.add_child(&tick(
                t("video.route_hour"),
                ambiance.route_hour,
                true,
                actions,
                Change::RouteHour,
            ));
            muted(b, t("video.route_hour_hint"));
            let mut r = row();
            r.add_child(&word(t("video.weather"), 18, TEXT));
            let weathers: Vec<_> = WeatherChoice::ALL
                .into_iter()
                .map(|choice| (choice, weather_name(choice).to_string()))
                .collect();
            r.add_child(&choice(
                &weathers,
                ambiance.weather,
                true,
                actions,
                |choice| Action::Change(Change::Weather(choice)),
            ));
            b.add_child(&r);
            let mut r = row();
            r.add_child(&word(t("video.season"), 18, TEXT));
            let seasons: Vec<_> = SeasonChoice::ALL
                .into_iter()
                .map(|choice| (choice, season_name(choice).to_string()))
                .collect();
            r.add_child(&choice(
                &seasons,
                ambiance.season,
                true,
                actions,
                |choice| Action::Change(Change::Season(choice)),
            ));
            b.add_child(&r);
        }
        Tab::Trainer => {
            let trainer = &config.trainer;
            title(b, t("trainer.resistance_title"));
            b.add_child(&tick(
                t("trainer.resistance"),
                trainer.resistance,
                true,
                actions,
                Change::Resistance,
            ));
            muted(b, t("trainer.resistance_hint"));
            let mut r = row();
            r.add_child(&word(t("trainer.difficulty"), 18, TEXT));
            let mut slider = HSlider::new_alloc();
            slider.set_min(0.0);
            slider.set_max(100.0);
            slider.set_step(1.0);
            slider.set_value_no_signal(f64::from(trainer.difficulty_pct));
            slider.set_editable(trainer.resistance);
            slider.set_h_size_flags(SizeFlags::EXPAND_FILL);
            // What it says follows the slider at once: the page is not
            // built again while it moves.
            let mut said = word(&format!("{} %", trainer.difficulty_pct), 18, TEXT);
            said.set_custom_minimum_size(Vector2::new(60.0, 0.0));
            let mut follows = said.clone();
            let moved = actions.clone();
            slider.signals().value_changed().connect(move |value: f64| {
                let pct = value.round() as u8;
                follows.set_text(&format!("{pct} %"));
                moved
                    .borrow_mut()
                    .push(Action::Change(Change::Difficulty(pct)));
            });
            r.add_child(&keyed(slider, "difficulty"));
            r.add_child(&said);
            b.add_child(&r);
            muted(b, t("trainer.difficulty_hint"));
            // How far ahead the road is asked: as long as the trainer
            // takes to change, set by hand or measured here.
            title(b, t("trainer.anticipation_title"));
            let mut r = row();
            r.add_child(&word(t("trainer.anticipation"), 18, TEXT));
            let mut slider = HSlider::new_alloc();
            slider.set_min(0.0);
            slider.set_max(f64::from(latency::MOST_MS));
            slider.set_step(100.0);
            slider.set_value_no_signal(f64::from(trainer.anticipation_ms));
            slider.set_editable(trainer.resistance);
            slider.set_h_size_flags(SizeFlags::EXPAND_FILL);
            let ahead = u32::from(trainer.anticipation_ms);
            let mut said = word(
                &tr!("trainer.anticipation_value", s = seconds(ahead)),
                18,
                TEXT,
            );
            said.set_custom_minimum_size(Vector2::new(60.0, 0.0));
            let mut follows = said.clone();
            let moved = actions.clone();
            slider.signals().value_changed().connect(move |value: f64| {
                let ms = value.round() as u16;
                follows.set_text(&tr!(
                    "trainer.anticipation_value",
                    s = seconds(u32::from(ms))
                ));
                moved
                    .borrow_mut()
                    .push(Action::Change(Change::Anticipation(ms)));
            });
            r.add_child(&keyed(slider, "anticipation"));
            r.add_child(&said);
            if news::is_new(config, news::ANTICIPATION) {
                let mut dot = CenterContainer::new_alloc();
                dot.add_child(&badge(None));
                r.add_child(&dot);
            }
            b.add_child(&r);
            muted(b, t("trainer.anticipation_hint"));
            measure(b, context, actions);
            // Zwift's protocol, where a trainer speaks it: its virtual
            // gears, or the bike's.
            let mut r = row();
            r.add_child(&tick(
                t("trainer.virtual_gears"),
                trainer.virtual_gears(),
                true,
                actions,
                Change::VirtualGears,
            ));
            if news::is_new(config, news::VIRTUAL_GEARS) {
                let mut dot = CenterContainer::new_alloc();
                dot.add_child(&badge(None));
                r.add_child(&dot);
            }
            b.add_child(&r);
            muted(
                b,
                t(if android {
                    "trainer.virtual_gears_hint_touch"
                } else {
                    "trainer.virtual_gears_hint"
                }),
            );
            title(b, t("trainer.brakes_title"));
            let mut r = row();
            // Greyed without the virtual gears, what it says kept.
            let gears = trainer.virtual_gears();
            r.add_child(&tick(
                t("trainer.brakes"),
                trainer.brakes,
                gears,
                actions,
                Change::Brakes,
            ));
            if news::is_new(config, news::BRAKES) {
                let mut dot = CenterContainer::new_alloc();
                dot.add_child(&badge(None));
                r.add_child(&dot);
            }
            b.add_child(&r);
            muted(
                b,
                t(if !gears {
                    "trainer.brakes_gears"
                } else if android {
                    "trainer.brakes_hint_touch"
                } else {
                    "trainer.brakes_hint"
                }),
            );
            // What the rider rides with besides the trainer: what the
            // sign of the devices misses.
            title(b, t("trainer.equipment_title"));
            let mut r = row();
            r.add_child(&tick(
                t("trainer.uses_controllers"),
                trainer.controllers,
                true,
                actions,
                Change::Controllers,
            ));
            if news::is_new(config, news::EQUIPMENT) {
                let mut dot = CenterContainer::new_alloc();
                dot.add_child(&badge(None));
                r.add_child(&dot);
            }
            b.add_child(&r);
            b.add_child(&tick(
                t("trainer.uses_heart"),
                trainer.heart,
                true,
                actions,
                Change::HeartMonitor,
            ));
            muted(b, t("trainer.equipment_hint"));
            // What is not yet tried on a bike, for who has it to try.
            b.add_child(&tick(
                t("trainer.trials"),
                trainer.trials,
                true,
                actions,
                Change::Trials,
            ));
            muted(b, t("trainer.trials_hint"));
            title(b, t("trainer.state"));
            b.add_child(&text(
                &trainer_state(context.devices, trainer.resistance, context.demo),
                18,
                TEXT,
            ));
            if context.devices.gears() {
                muted(
                    b,
                    t(if android {
                        "trainer.gears_hint_touch"
                    } else {
                        "trainer.gears_hint"
                    }),
                );
            }
        }
        Tab::Hud => super::hud_settings::fill(b, context, actions),
        Tab::Sound => {
            let sound = &config.sound;
            let mut r = row();
            r.add_child(&tick(
                t("sound.on"),
                sound.on,
                true,
                actions,
                Change::SoundOn,
            ));
            if news::is_new(config, news::SOUND) {
                let mut dot = CenterContainer::new_alloc();
                dot.add_child(&badge(None));
                r.add_child(&dot);
            }
            b.add_child(&r);
            title(b, t("sound.volume"));
            b.add_child(&percent(
                sound.volume_pct,
                sound.on,
                actions,
                "volume",
                Change::Volume,
            ));
            title(b, t("sound.bike"));
            b.add_child(&percent(
                sound.bike_pct,
                sound.on,
                actions,
                "bike_volume",
                Change::BikeVolume,
            ));
            muted(b, t("sound.bike_hint"));
            title(b, t("sound.world"));
            b.add_child(&percent(
                sound.world_pct,
                sound.on,
                actions,
                "world_volume",
                Change::WorldVolume,
            ));
            muted(b, t("sound.world_hint"));
            title(b, t("sound.cues"));
            b.add_child(&percent(
                sound.cues_pct,
                sound.on,
                actions,
                "cues_volume",
                Change::CuesVolume,
            ));
            muted(b, t("sound.cues_hint"));
        }
        Tab::Privacy => {
            muted(b, &tr!("privacy.intro", instance = m.server_name()));
            let consent = m.consent();
            for kind in Kind::ALL {
                title(b, kind_name(kind));
                b.add_child(&check(
                    t("privacy.tell"),
                    kind.of(consent),
                    actions,
                    move |on| Action::Consent(kind, on),
                ));
                muted(b, kind_hint(kind));
            }
            // The devices seen this run, as they would be told.
            let seen = &context.devices.seen;
            if !seen.is_empty() {
                title(b, t("privacy.seen"));
                for device in seen {
                    let firmware = device.info.firmware.as_deref().unwrap_or("?");
                    muted(
                        b,
                        &tr!(
                            "privacy.seen_device",
                            name = device.name,
                            firmware = firmware
                        ),
                    );
                }
            }
            muted(b, t("privacy.erased"));
            // The vault, once open: a new recovery key.
            if m.sealed.open.is_some() {
                title(b, t("vault.section"));
                muted(b, t("vault.section_text"));
                b.add_child(&button(
                    t("vault.renew"),
                    !m.busy(),
                    actions,
                    Action::RenewRecovery,
                ));
            }
        }
        Tab::Rides => {
            let known = m.settings.connections.as_ref();
            title(b, "Strava");
            strava(b, context, actions);
            title(b, t("settings.position"));
            match known {
                Some(connections) => {
                    b.add_child(&check(
                        t("settings.position_on"),
                        connections.export_position,
                        actions,
                        Action::Position,
                    ));
                    muted(b, t("settings.position_hint"));
                }
                None if m.settings.failed => muted(b, t("settings.failed")),
                None => spinner(b, ""),
            }
            error(b, &m.error);
        }
    }
    let mut r = row();
    r.add_child(&button(
        t("common.back"),
        true,
        actions,
        Action::LeaveSettings,
    ));
    b.add_child(&r);
}
