//! The photo mode's panel (`rustine_game::photo`): the lens, the light,
//! the hour, the weather and the season of the picture, what is in it
//! (the rider, how it stands and which way it faces), its size, and the buttons that take it and open its folder; the
//! form that reports something wrong on the route with the picture, where
//! the server takes such reports; and the
//! grid of thirds over the picture. Built once when the mode starts; what
//! it shows follows the photo as it changes, without building it again
//! (a slider would be let go of as it moves).

use std::cell::RefCell;
use std::rc::Rc;

use godot::builtin::{Color, Vector2};
use godot::classes::control::{FocusMode, LayoutPreset, MouseFilter, SizeFlags};
use godot::classes::{
    Button, CanvasLayer, CheckBox, ColorRect, Control, HSlider, Label, MarginContainer,
    OptionButton, TextEdit, VBoxContainer,
};
use godot::obj::{Gd, NewAlloc};
use rustine_game::config::{SeasonChoice, WeatherChoice};
use rustine_game::i18n::{number, t};
use rustine_game::menus::settings::{season_name, weather_name};
use rustine_game::photo::{
    APERTURES, Ask, EXPOSURE_EV, FOCALS_MM, NEAREST_M, POSTURES, Photo, Posture, SIZES, WEBSITE,
};
use rustine_game::season::Season;
use rustine_game::tr;
use rustine_game::weather::Kind;

use crate::menus::Action;
use crate::menus::ui::{
    Actions, SOFT, TEXT, boxed, button, check, column, primary, row, strong, text, text_area,
    theme, word,
};

/// The weathers a picture can be taken in.
const WEATHERS: [Kind; 6] = [
    Kind::Fine,
    Kind::Hazy,
    Kind::Overcast,
    Kind::Fog,
    Kind::Rain,
    Kind::Snow,
];
const SEASONS: [Season; 4] = [
    Season::Spring,
    Season::Summer,
    Season::Autumn,
    Season::Winter,
];
/// How far the focus goes, metres: from the nearest to a thousand times
/// as far, on a slider from 0 to 1.
const FOCUS_RANGE: f32 = 1000.0;

/// What the panel shows besides the photo.
pub struct Scene {
    pub hour: f32,
    pub weather: Kind,
    pub season: Season,
    /// The window, pixels.
    pub window: (u32, u32),
    /// What it last said: a picture taken, a season on its way, a report
    /// sent.
    pub note: Option<String>,
    /// Whether something wrong on the route can be reported here (a
    /// player logged in on a server that takes such reports), and the
    /// form to do it, while it is open: what is written in it, and where
    /// the report would say it was.
    pub can_report: bool,
    pub report: Option<String>,
    pub place: String,
    /// A report on its way: the form waits.
    pub sending: bool,
}

pub struct PhotoView {
    pub layer: Gd<CanvasLayer>,
    actions: Actions,
    panel: Gd<Control>,
    grid: Gd<Control>,
    aperture: Gd<OptionButton>,
    focal: Gd<OptionButton>,
    focus_auto: Gd<CheckBox>,
    focus: Gd<HSlider>,
    focus_said: Gd<Label>,
    exposure: Gd<HSlider>,
    exposure_said: Gd<Label>,
    hour: Gd<HSlider>,
    hour_said: Gd<Label>,
    weather: Gd<OptionButton>,
    season: Gd<OptionButton>,
    rider: Gd<CheckBox>,
    posture: Gd<OptionButton>,
    facing: Gd<HSlider>,
    facing_said: Gd<Label>,
    grid_box: Gd<CheckBox>,
    still: Gd<CheckBox>,
    size: Gd<OptionButton>,
    note: Gd<Label>,
    report: Gd<Button>,
    report_box: Gd<VBoxContainer>,
    report_text: Gd<TextEdit>,
    report_goes: Gd<Label>,
    report_send: Gd<Button>,
    /// The camera's settings, which the report's form takes the place of.
    settings: Gd<VBoxContainer>,
}

/// A row: what it is, then the control.
fn labelled(
    b: &mut Gd<VBoxContainer>,
    name: &str,
    control: &Gd<impl godot::obj::Inherits<Control>>,
) {
    let mut r = row();
    let mut said = word(name, 16, SOFT);
    said.set_custom_minimum_size(Vector2::new(130.0, 0.0));
    r.add_child(&said);
    let mut control = control.clone().upcast::<Control>();
    control.set_h_size_flags(SizeFlags::EXPAND_FILL);
    r.add_child(&control);
    b.add_child(&r);
}

/// A slider from `min` to `max`, by `step`, queuing `ask(value)` as it
/// moves, with what it says after it.
fn slider(
    min: f64,
    max: f64,
    step: f64,
    actions: &Actions,
    ask: impl Fn(f64) -> Ask + 'static,
) -> (Gd<HSlider>, Gd<Label>) {
    let mut slider = HSlider::new_alloc();
    slider.set_min(min);
    slider.set_max(max);
    slider.set_step(step);
    slider.set_h_size_flags(SizeFlags::EXPAND_FILL);
    slider.set_custom_minimum_size(Vector2::new(150.0, 0.0));
    let actions = actions.clone();
    slider
        .signals()
        .value_changed()
        .connect(move |value: f64| actions.borrow_mut().push(Action::Photo(ask(value))));
    let mut said = word("", 16, TEXT);
    said.set_custom_minimum_size(Vector2::new(78.0, 0.0));
    (slider, said)
}

/// A row: what it is, then a slider and what it says.
fn slid(b: &mut Gd<VBoxContainer>, name: &str, slider: &Gd<HSlider>, said: &Gd<Label>) {
    let mut r = row();
    let mut name = word(name, 16, SOFT);
    name.set_custom_minimum_size(Vector2::new(130.0, 0.0));
    r.add_child(&name);
    r.add_child(slider);
    r.add_child(said);
    b.add_child(&r);
}

/// What a posture is called.
fn posture_key(posture: Posture) -> &'static str {
    match posture {
        Posture::AsItWas => "photo.posture_as_it_was",
        Posture::FootDown => "photo.posture_foot_down",
        Posture::Seated => "photo.posture_seated",
        Posture::Dancing => "photo.posture_dancing",
        Posture::Beside => "photo.posture_beside",
        Posture::Overhead => "photo.posture_overhead",
    }
}

/// A choice among a few, queuing `ask(k)` for the one picked.
fn choice(
    names: &[String],
    actions: &Actions,
    ask: impl Fn(usize) -> Ask + 'static,
) -> Gd<OptionButton> {
    let mut picker = OptionButton::new_alloc();
    for name in names {
        picker.add_item(name);
    }
    let actions = actions.clone();
    picker.signals().item_selected().connect(move |k: i64| {
        actions.borrow_mut().push(Action::Photo(ask(k as usize)));
    });
    picker
}

fn weather_choice(kind: Kind) -> WeatherChoice {
    match kind {
        Kind::Fine => WeatherChoice::Fine,
        Kind::Hazy => WeatherChoice::Hazy,
        Kind::Overcast => WeatherChoice::Overcast,
        Kind::Fog => WeatherChoice::Fog,
        Kind::Rain => WeatherChoice::Rain,
        Kind::Snow => WeatherChoice::Snow,
    }
}

fn season_choice(season: Season) -> SeasonChoice {
    match season {
        Season::Spring => SeasonChoice::Spring,
        Season::Summer => SeasonChoice::Summer,
        Season::Autumn => SeasonChoice::Autumn,
        Season::Winter => SeasonChoice::Winter,
    }
}

/// Says `words`, unless it says them already.
fn say(label: &mut Gd<Label>, words: &str) {
    if label.get_text() != words {
        label.set_text(words);
    }
}

/// The focus on its slider, from metres, and back.
fn focus_slid(m: f32) -> f64 {
    f64::from((m / NEAREST_M).max(1.0).ln() / FOCUS_RANGE.ln())
}
fn focus_m(slid: f64) -> f32 {
    NEAREST_M * FOCUS_RANGE.powf(slid as f32)
}

impl PhotoView {
    pub fn new() -> Self {
        let actions: Actions = Rc::new(RefCell::new(Vec::new()));
        let mut layer = CanvasLayer::new_alloc();
        layer.set_layer(3);
        let mut root = Control::new_alloc();
        root.set_anchors_preset(LayoutPreset::FULL_RECT);
        root.set_mouse_filter(MouseFilter::IGNORE);
        root.set_theme(&theme());
        layer.add_child(&root);
        // The thirds, under the panel.
        let mut grid = Control::new_alloc();
        grid.set_anchors_preset(LayoutPreset::FULL_RECT);
        grid.set_mouse_filter(MouseFilter::IGNORE);
        for third in [1.0 / 3.0, 2.0 / 3.0] {
            for across in [true, false] {
                let mut line = ColorRect::new_alloc();
                line.set_color(crate::menus::ui::seen(Color::from_rgba(
                    1.0, 1.0, 1.0, 0.45,
                )));
                line.set_mouse_filter(MouseFilter::IGNORE);
                use godot::builtin::Side;
                if across {
                    line.set_anchor(Side::LEFT, third);
                    line.set_anchor(Side::RIGHT, third);
                    line.set_anchor(Side::TOP, 0.0);
                    line.set_anchor(Side::BOTTOM, 1.0);
                    line.set_offset(Side::RIGHT, 1.0);
                } else {
                    line.set_anchor(Side::TOP, third);
                    line.set_anchor(Side::BOTTOM, third);
                    line.set_anchor(Side::LEFT, 0.0);
                    line.set_anchor(Side::RIGHT, 1.0);
                    line.set_offset(Side::BOTTOM, 1.0);
                }
                grid.add_child(&line);
            }
        }
        grid.set_visible(false);
        root.add_child(&grid);

        let mut b = column(8);
        b.set_custom_minimum_size(Vector2::new(420.0, 0.0));
        // The title, and beside it the way to report something wrong on
        // the route, where the server takes such reports: its form then
        // takes the place of the camera's settings.
        let mut head = row();
        let mut title = strong(t("photo.title"), 26, TEXT);
        title.set_h_size_flags(SizeFlags::EXPAND_FILL);
        head.add_child(&title);
        let mut report = button(
            t("photo.report"),
            true,
            &actions,
            Action::Photo(Ask::Report),
        );
        report.add_theme_font_size_override("font_size", 14);
        report.set_v_size_flags(SizeFlags::SHRINK_CENTER);
        report.set_visible(false);
        head.add_child(&report);
        b.add_child(&head);
        // What it last said, under the title, where it is seen whatever
        // the height of the window.
        let mut note = text("", 15, TEXT);
        note.set_autowrap_mode(godot::classes::text_server::AutowrapMode::WORD_SMART);
        note.set_custom_minimum_size(Vector2::new(400.0, 0.0));
        note.set_visible(false);
        b.add_child(&note);
        let mut s = column(8);
        s.add_child(&text(t("photo.keys_camera"), 13, SOFT));
        s.add_child(&text(t("photo.keys_more"), 13, SOFT));

        let mut apertures = vec![t("photo.sharp").to_string()];
        apertures.extend(
            APERTURES
                .iter()
                .map(|n| format!("f/{}", number(f64::from(*n), 1))),
        );
        let aperture = choice(&apertures, &actions, |k| Ask::Aperture(k.checked_sub(1)));
        labelled(&mut s, t("photo.aperture"), &aperture);
        let focals: Vec<String> = FOCALS_MM
            .iter()
            .map(|mm| tr!("photo.focal_value", mm = format!("{mm:.0}")))
            .collect();
        let focal = choice(&focals, &actions, Ask::Focal);
        labelled(&mut s, t("photo.focal"), &focal);
        let focus_auto = check(t("photo.focus_auto"), true, &actions, |on| {
            Action::Photo(Ask::Focus(if on { None } else { Some(-1.0) }))
        });
        labelled(&mut s, t("photo.focus"), &focus_auto);
        let (focus, focus_said) =
            slider(0.0, 1.0, 0.001, &actions, |v| Ask::Focus(Some(focus_m(v))));
        let mut r = row();
        r.add_child(&focus);
        r.add_child(&focus_said);
        s.add_child(&r);
        let (exposure, exposure_said) = slider(
            f64::from(-EXPOSURE_EV),
            f64::from(EXPOSURE_EV),
            0.1,
            &actions,
            |v| Ask::Exposure(v as f32),
        );
        slid(&mut s, t("photo.exposure"), &exposure, &exposure_said);
        let (hour, hour_said) = slider(0.0, 24.0, 0.25, &actions, |v| Ask::Hour(v as f32));
        slid(&mut s, t("photo.hour"), &hour, &hour_said);
        let weathers: Vec<String> = WEATHERS
            .iter()
            .map(|kind| weather_name(weather_choice(*kind)).to_string())
            .collect();
        let weather = choice(&weathers, &actions, |k| Ask::Weather(WEATHERS[k]));
        labelled(&mut s, t("photo.weather"), &weather);
        let seasons: Vec<String> = SEASONS
            .iter()
            .map(|season| season_name(season_choice(*season)).to_string())
            .collect();
        let season = choice(&seasons, &actions, |k| Ask::Season(SEASONS[k]));
        labelled(&mut s, t("photo.season"), &season);
        let rider = check(t("photo.rider"), true, &actions, |_| {
            Action::Photo(Ask::Rider)
        });
        s.add_child(&rider);
        let postures: Vec<String> = POSTURES
            .iter()
            .map(|posture| t(posture_key(*posture)).to_string())
            .collect();
        let posture = choice(&postures, &actions, |k| Ask::Posture(POSTURES[k]));
        labelled(&mut s, t("photo.posture"), &posture);
        let (facing, facing_said) = slider(-180.0, 180.0, 5.0, &actions, |v| Ask::Face(v as f32));
        slid(&mut s, t("photo.facing"), &facing, &facing_said);
        let grid_box = check(t("photo.grid"), false, &actions, |_| {
            Action::Photo(Ask::Grid)
        });
        s.add_child(&grid_box);
        let still = check(t("photo.still"), true, &actions, |_| {
            Action::Photo(Ask::Still)
        });
        s.add_child(&still);
        let mut sizes: Vec<String> = SIZES.iter().map(|times| format!("{times}×")).collect();
        sizes.push(t("photo.size_website").to_string());
        let size = choice(&sizes, &actions, Ask::Size);
        labelled(&mut s, t("photo.size"), &size);
        let take = primary(t("photo.take"), true, &actions, Action::Photo(Ask::Take));
        s.add_child(&take);
        let mut r = row();
        let folder = button(
            t("photo.folder"),
            true,
            &actions,
            Action::Photo(Ask::Folder),
        );
        let leave = button(t("photo.leave"), true, &actions, Action::Photo(Ask::Toggle));
        r.add_child(&folder);
        r.add_child(&leave);
        s.add_child(&r);
        b.add_child(&s);
        let mut report_box = column(6);
        report_box.add_child(&strong(t("photo.report_title"), 18, TEXT));
        let report_text = text_area(
            &mut report_box,
            t("photo.report_ask"),
            "",
            "",
            "photo-report",
            96.0,
            &actions,
            Some(Box::new(|typed| Action::Photo(Ask::ReportText(typed)))),
        );
        let mut report_goes = text("", 13, SOFT);
        report_goes.set_autowrap_mode(godot::classes::text_server::AutowrapMode::WORD_SMART);
        report_goes.set_custom_minimum_size(Vector2::new(400.0, 0.0));
        report_box.add_child(&report_goes);
        let mut r = row();
        let report_send = primary(
            t("photo.report_send"),
            true,
            &actions,
            Action::Photo(Ask::SendReport),
        );
        let report_cancel = button(
            t("photo.report_cancel"),
            true,
            &actions,
            Action::Photo(Ask::Report),
        );
        r.add_child(&report_send);
        r.add_child(&report_cancel);
        report_box.add_child(&r);
        report_box.set_visible(false);
        b.add_child(&report_box);
        // The keys are the camera's: nothing of the panel takes them (an
        // arrow would move a slider, Enter press a button), but the words
        // of a report, written once clicked into.
        let controls: [Gd<Control>; 20] = [
            aperture.clone().upcast(),
            focal.clone().upcast(),
            focus_auto.clone().upcast(),
            focus.clone().upcast(),
            exposure.clone().upcast(),
            hour.clone().upcast(),
            weather.clone().upcast(),
            season.clone().upcast(),
            rider.clone().upcast(),
            posture.clone().upcast(),
            facing.clone().upcast(),
            grid_box.clone().upcast(),
            still.clone().upcast(),
            size.clone().upcast(),
            take.upcast(),
            folder.upcast(),
            leave.upcast(),
            report.clone().upcast(),
            report_send.clone().upcast(),
            report_cancel.upcast(),
        ];
        for mut control in controls {
            control.set_focus_mode(FocusMode::NONE);
        }
        let mut report_text = report_text;
        report_text.set_focus_mode(FocusMode::CLICK);

        let mut margin = MarginContainer::new_alloc();
        for side in ["margin_left", "margin_top"] {
            margin.add_theme_constant_override(side, 24);
        }
        margin.set_mouse_filter(MouseFilter::IGNORE);
        let panel = boxed(&b, 225, 18.0);
        margin.add_child(&panel);
        root.add_child(&margin);
        Self {
            layer,
            actions,
            panel: margin.upcast(),
            grid,
            aperture,
            focal,
            focus_auto,
            focus,
            focus_said,
            exposure,
            exposure_said,
            hour,
            hour_said,
            weather,
            season,
            rider,
            posture,
            facing,
            facing_said,
            grid_box,
            still,
            size,
            note,
            report,
            report_box,
            report_text,
            report_goes,
            report_send,
            settings: s,
        }
    }

    /// Whether the words of a report are being written: the keys are
    /// theirs, not the camera's.
    pub fn typing(&self) -> bool {
        self.report_box.is_visible() && self.report_text.has_focus()
    }

    /// What was asked on the panel since the last frame.
    pub fn take(&mut self) -> Vec<Ask> {
        self.actions
            .borrow_mut()
            .drain(..)
            .filter_map(|action| match action {
                Action::Photo(ask) => Some(ask),
                _ => None,
            })
            .collect()
    }

    /// Shows the photo as it is, and the scene.
    pub fn show(&mut self, photo: &Photo, scene: &Scene) {
        self.layer.set_visible(photo.hud);
        self.grid.set_visible(photo.grid);
        self.panel.set_visible(photo.hud);
        let pick = |picker: &mut Gd<OptionButton>, k: usize| {
            if picker.get_selected() != k as i32 {
                picker.select(k as i32);
            }
        };
        pick(&mut self.aperture, photo.aperture.map_or(0, |k| k + 1));
        let focal = FOCALS_MM
            .iter()
            .position(|f| (*f - photo.focal_mm).abs() < 0.5);
        match focal {
            Some(k) => pick(&mut self.focal, k),
            None => self.focal.select(-1),
        }
        let auto = photo.focus_m.is_none();
        if self.focus_auto.is_pressed() != auto {
            self.focus_auto.set_pressed_no_signal(auto);
        }
        self.focus.set_editable(!auto);
        let focus = photo.focus_distance();
        let slid = focus_slid(focus);
        if (self.focus.get_value() - slid).abs() > 0.002 {
            self.focus.set_value_no_signal(slid);
        }
        say(
            &mut self.focus_said,
            &tr!(
                "photo.distance_value",
                m = number(f64::from(focus), if focus < 10.0 { 1 } else { 0 })
            ),
        );
        if (self.exposure.get_value() - f64::from(photo.exposure)).abs() > 0.01 {
            self.exposure.set_value_no_signal(f64::from(photo.exposure));
        }
        say(
            &mut self.exposure_said,
            &tr!(
                "photo.exposure_value",
                ev = format!("{:+.1}", photo.exposure)
            ),
        );
        if (self.hour.get_value() - f64::from(scene.hour)).abs() > 0.13 {
            self.hour.set_value_no_signal(f64::from(scene.hour));
        }
        let minutes = (scene.hour.rem_euclid(24.0) * 60.0).round() as u32;
        say(
            &mut self.hour_said,
            &tr!(
                "photo.hour_value",
                h = format!("{}", minutes / 60 % 24),
                m = format!("{:02}", minutes % 60)
            ),
        );
        if let Some(k) = WEATHERS.iter().position(|kind| *kind == scene.weather) {
            pick(&mut self.weather, k);
        }
        if let Some(k) = SEASONS.iter().position(|season| *season == scene.season) {
            pick(&mut self.season, k);
        }
        if let Some(k) = POSTURES
            .iter()
            .position(|posture| *posture == photo.posture)
        {
            pick(&mut self.posture, k);
        }
        // -180° and 180° are the same way: the slider stays at its end.
        let facing = self.facing.get_value() as f32;
        if (180.0 - (180.0 - (facing - photo.facing_deg)).rem_euclid(360.0)).abs() > 0.5 {
            self.facing.set_value_no_signal(f64::from(photo.facing_deg));
        }
        let deg = photo.facing_deg.round();
        let said = format!("{:.0}", deg.abs());
        let said = match deg {
            0.0 | 180.0 => tr!("photo.facing_value", deg = said),
            _ if deg > 0.0 => tr!("photo.facing_right", deg = said),
            _ => tr!("photo.facing_left", deg = said),
        };
        say(&mut self.facing_said, &said);
        for (check, on) in [
            (&mut self.rider, photo.rider),
            (&mut self.grid_box, photo.grid),
            (&mut self.still, photo.still),
        ] {
            if check.is_pressed() != on {
                check.set_pressed_no_signal(on);
            }
        }
        for (k, times) in SIZES.iter().enumerate() {
            let mut sized = photo.clone();
            sized.size = k;
            let (width, height) = sized.picture_size(scene.window);
            let said = tr!(
                "photo.size_value",
                times = times.to_string(),
                width = width.to_string(),
                height = height.to_string()
            );
            if self.size.get_item_text(k as i32).to_string() != said {
                self.size.set_item_text(k as i32, &said);
            }
        }
        let website = tr!(
            "photo.size_website",
            width = WEBSITE.0.to_string(),
            height = WEBSITE.1.to_string()
        );
        if self.size.get_item_text(SIZES.len() as i32).to_string() != website {
            self.size.set_item_text(SIZES.len() as i32, &website);
        }
        pick(&mut self.size, photo.size);
        let said = scene.note.as_deref().unwrap_or_default();
        say(&mut self.note, said);
        if self.note.is_visible() == said.is_empty() {
            self.note.set_visible(!said.is_empty());
        }
        // The report: its button where it can be sent, its form once
        // asked for, the words in it as written (put back only when they
        // differ: the caret stays where it is).
        let open = scene.can_report && scene.report.is_some();
        self.report
            .set_visible(scene.can_report && scene.report.is_none());
        if self.report_box.is_visible() != open {
            self.report_box.set_visible(open);
            self.settings.set_visible(!open);
            if open {
                self.report_text.grab_focus();
            } else {
                self.report_text.release_focus();
            }
        }
        if let Some(words) = &scene.report
            && self.report_text.get_text().to_string() != *words
        {
            self.report_text.set_text(words);
        }
        say(
            &mut self.report_goes,
            &tr!("photo.report_goes", place = scene.place.clone()),
        );
        self.report_send.set_disabled(scene.sending);
    }
}
