//! A first start's way round what matters (`rustine_game::menus::welcome`):
//! a panel, a step at a time, each with the same ticks as the settings'
//! own pages; on, back, or out of it for good.

use godot::builtin::Vector2;
use godot::classes::{Control, VBoxContainer};
use godot::obj::Gd;
use rustine_game::i18n::t;
use rustine_game::menus::settings::Change;
use rustine_game::menus::welcome::Step;
use rustine_game::{tr, zones};

use super::super::Action;
use super::super::ui::{
    Actions, Panel, TEXT, button, link, primary, row, spring, strong, text, word,
};
use super::fitness::{sex_picker, spin, year_picker};
use super::rider_profile::weight_box;
use super::settings::{percent, strava, tick};
use super::{Context, error, muted};

/// How wide the panel is: it holds sentences to read.
const WIDTH: f32 = 620.0;
/// The names of the rider's figures, before their boxes.
const LABEL: f32 = 180.0;

/// The step up: what it is about, in a line and a few words, then what
/// there is to choose.
fn step(b: &mut Gd<VBoxContainer>, context: &Context, actions: &Actions) {
    let (config, m) = (context.config, context.menus);
    let trainer = &config.trainer;
    let about = |b: &mut Gd<VBoxContainer>, title: &str, words: &str| {
        b.add_child(&strong(title, 22, TEXT));
        b.add_child(&text(words, 17, TEXT));
    };
    match m.welcome.step {
        Step::Equipment => {
            about(b, t("welcome.equipment_title"), t("welcome.equipment_text"));
            b.add_child(&tick(
                t("trainer.uses_controllers"),
                trainer.controllers,
                true,
                actions,
                Change::Controllers,
            ));
            b.add_child(&tick(
                t("trainer.uses_heart"),
                trainer.heart,
                true,
                actions,
                Change::HeartMonitor,
            ));
            muted(b, t("welcome.equipment_hint"));
        }
        Step::Trainer => {
            about(b, t("welcome.trainer_title"), t("welcome.trainer_text"));
            b.add_child(&tick(
                t("trainer.resistance"),
                trainer.resistance,
                true,
                actions,
                Change::Resistance,
            ));
            let mut r = row();
            r.add_child(&word(t("trainer.difficulty"), 18, TEXT));
            let mut slider = percent(
                trainer.difficulty_pct,
                trainer.resistance,
                actions,
                "difficulty",
                Change::Difficulty,
            );
            slider.set_h_size_flags(godot::classes::control::SizeFlags::EXPAND_FILL);
            r.add_child(&slider);
            b.add_child(&r);
            muted(b, t("trainer.difficulty_hint"));
            // The paddles only where there are controllers.
            if trainer.controllers {
                b.add_child(&tick(
                    t("trainer.brakes"),
                    trainer.brakes,
                    trainer.virtual_gears(),
                    actions,
                    Change::Brakes,
                ));
                muted(
                    b,
                    t(if rustine_game::TOUCH {
                        "trainer.brakes_hint_touch"
                    } else {
                        "trainer.brakes_hint"
                    }),
                );
            }
        }
        Step::Rider => {
            about(b, t("welcome.rider_title"), t("welcome.rider_text"));
            // Each with what it does, none needed.
            let field = |b: &mut Gd<VBoxContainer>, name: &str, what: Gd<Control>, hint: &str| {
                let mut r = row();
                let mut label = word(name, 18, TEXT);
                label.set_custom_minimum_size(Vector2::new(LABEL, 0.0));
                r.add_child(&label);
                r.add_child(&what);
                r.add_child(&spring());
                b.add_child(&r);
                muted(b, hint);
            };
            field(
                b,
                t("locker.weight"),
                weight_box(context, actions).upcast(),
                t("welcome.rider_weight_hint"),
            );
            if m.takes_fitness() {
                let page = &m.fitness;
                // The year they were born and their sex, side by side.
                let mut r = row();
                let mut label = word(t("fitness.birth_year"), 18, TEXT);
                label.set_custom_minimum_size(Vector2::new(LABEL, 0.0));
                r.add_child(&label);
                r.add_child(&year_picker(
                    page.birth_year,
                    zones::year_of(context.now),
                    actions,
                ));
                r.add_child(&spring());
                r.add_child(&word(t("fitness.sex"), 18, TEXT));
                r.add_child(&sex_picker(page.sex.as_deref(), actions));
                b.add_child(&r);
                muted(b, t("fitness.you_hint"));
                field(
                    b,
                    t("fitness.ftp"),
                    spin(
                        page.ftp.map_or(0, |f| f.value),
                        (0, 2000),
                        "W",
                        "ftp",
                        actions,
                        Action::Ftp,
                    )
                    .upcast(),
                    t("welcome.rider_ftp_hint"),
                );
                // The heart, and what the age says of it once it is said.
                let mut r = row();
                let mut label = word(t("fitness.max_heart"), 18, TEXT);
                label.set_custom_minimum_size(Vector2::new(LABEL, 0.0));
                r.add_child(&label);
                r.add_child(&spin(
                    page.max_heart.map_or(0, |h| h.value),
                    (0, 240),
                    "bpm",
                    "max_heart",
                    actions,
                    Action::MaxHeart,
                ));
                if let Some(bpm) = m.heart_by_age(context.now) {
                    r.add_child(&button(
                        &tr!("fitness.heart_from_age", bpm = bpm),
                        true,
                        actions,
                        Action::HeartFromAge,
                    ));
                }
                r.add_child(&spring());
                b.add_child(&r);
                muted(b, t("welcome.rider_heart_hint"));
                b.add_child(&text(t("welcome.rider_later"), 16, TEXT));
            } else {
                b.add_child(&text(t("welcome.rider_later_weight"), 16, TEXT));
            }
        }
        Step::Strava => {
            about(b, t("welcome.strava_title"), t("welcome.strava_text"));
            strava(b, context, actions);
            error(b, &m.error);
        }
        Step::Picture => {
            about(b, t("welcome.picture_title"), t("welcome.picture_text"));
            b.add_child(&tick(
                t("video.low"),
                config.low_graphics || context.low_forced,
                !context.low_forced,
                actions,
                Change::Low,
            ));
            b.add_child(&tick(
                t("video.fullscreen"),
                config.video.fullscreen,
                true,
                actions,
                Change::Fullscreen,
            ));
            muted(b, t("welcome.picture_hint"));
        }
        Step::Locker => {
            about(b, t("welcome.locker_title"), t("welcome.locker_text"));
        }
    }
}

/// The way round, at its step.
pub fn welcome(context: &Context, actions: &Actions) -> Panel {
    let m = context.menus;
    let (at, of) = m.welcome_place();
    let name = m
        .user
        .as_ref()
        .map_or(String::new(), |user| user.display_name.clone());
    let mut panel = Panel::wide(
        &tr!("welcome.title", name = name),
        &tr!("welcome.subtitle", n = at, of = of),
        WIDTH,
    );
    step(&mut panel.body, context, actions);
    let last = m.welcome.step == Step::Locker;
    panel.body.add_child(&primary(
        if last {
            t("welcome.to_locker")
        } else {
            t("welcome.next")
        },
        true,
        actions,
        Action::WelcomeNext,
    ));
    let mut ways = row();
    ways.add_child(&button(
        t("common.back"),
        at > 1,
        actions,
        Action::WelcomeBack,
    ));
    // Nothing left to skip at the last step.
    if !last {
        ways.add_child(&super::super::ui::spring());
        ways.add_child(&link(t("welcome.skip"), 16, actions, Action::WelcomeSkip));
    }
    panel.body.add_child(&ways);
    panel
}
