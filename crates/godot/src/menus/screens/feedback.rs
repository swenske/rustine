//! What the player tells the administrators of their server
//! (`rustine_game::menus::feedback`): a comment written from the bar, a
//! problem the game met offered to send, with what would go shown on
//! demand, and the thanks once it went; the stars of a route ridden
//! whole; a track proposed for a route. It has the screen, in a panel,
//! until it is sent or put aside; never in a ride.

use godot::classes::control::SizeFlags;
use rustine_game::i18n::{number, t};
use rustine_game::menus::Screen;
use rustine_game::menus::feedback::Form;
use rustine_game::tr;
use rustine_net::feedback::ReportKind;

use rustine_game::compat::{Kind, Line, Verdict};

use super::super::ui::{
    Actions, ERROR, FOUND, Panel, SOFT, TEXT, button, check, end_stops, link, primary, row, text,
    text_area, word,
};
use super::super::{Action, Field};
use super::{Context, error, input, muted, spinner};

/// The panel of the form up, if one is.
pub fn feedback(context: &Context, actions: &Actions) -> Option<Panel> {
    let m = context.menus;
    if matches!(m.screen, Screen::Ride | Screen::Loading) {
        return None;
    }
    let form = m.feedback.form.as_ref()?;
    let instance = m.server_name();
    let busy = m.busy();
    let typed = || -> Option<Box<dyn Fn(String) -> Action>> {
        Some(Box::new(|words| Action::Typed(Field::Feedback, words)))
    };
    let panel = match form {
        Form::Comment => {
            let mut panel = Panel::new(
                t("feedback.comment_title"),
                &tr!("feedback.comment_hint", instance = instance),
            );
            let b = &mut panel.body;
            text_area(
                b,
                "",
                &m.feedback.text,
                t("feedback.comment_placeholder"),
                "feedback",
                190.0,
                actions,
                typed(),
            );
            b.add_child(&check(
                t("feedback.with_log"),
                m.feedback.with_log,
                actions,
                Action::FeedbackLog,
            ));
            muted(b, t("feedback.with_log_hint"));
            error(b, &m.error);
            if busy {
                spinner(b, t("feedback.sending"));
            }
            b.add_child(&primary(
                t("feedback.send"),
                !busy,
                actions,
                Action::SendFeedback,
            ));
            b.add_child(&button(
                t("common.cancel"),
                !busy,
                actions,
                Action::CloseFeedback,
            ));
            panel
        }
        Form::Device(verdict) => device(verdict, m.takes_feedback(), actions),
        Form::Problem(pending) => {
            let subtitle = match (&pending.route, pending.panic, &pending.device) {
                (_, _, Some(_)) => t("compat.report_subtitle").to_string(),
                (Some(route), false, _) => tr!("feedback.problem_unread", route = route),
                (Some(route), true, _) => tr!("feedback.problem_on_route", route = route),
                (None, _, _) => t("feedback.problem_game").to_string(),
            };
            let title = match &pending.device {
                Some(name) => tr!("compat.report_title", name = name),
                None => t("feedback.problem_title").to_string(),
            };
            let mut panel = Panel::new(&title, &subtitle);
            let b = &mut panel.body;
            b.add_child(&text(
                &tr!("feedback.problem_ask", instance = instance),
                18,
                TEXT,
            ));
            text_area(
                b,
                t("feedback.problem_word"),
                &m.feedback.text,
                t("feedback.problem_word_hint"),
                "feedback",
                80.0,
                actions,
                typed(),
            );
            let shown = m.feedback.details;
            b.add_child(&link(
                if shown {
                    t("feedback.details_hide")
                } else {
                    t("feedback.details_show")
                },
                16,
                actions,
                Action::FeedbackDetails(!shown),
            ));
            if shown {
                muted(
                    b,
                    &tr!("feedback.details_intro", version = pending.version.as_str()),
                );
                let mut all = pending.problem();
                if !pending.log.is_empty() {
                    all += "\n\n";
                    all += &pending.log;
                }
                text_area(b, "", &all, "", "feedback-details", 240.0, actions, None);
            }
            error(b, &m.error);
            if busy {
                spinner(b, t("feedback.sending"));
            }
            b.add_child(&primary(
                t("feedback.send_report"),
                !busy,
                actions,
                Action::SendFeedback,
            ));
            b.add_child(&button(
                t("feedback.dont_send"),
                !busy,
                actions,
                Action::CloseFeedback,
            ));
            panel
        }
        Form::Rate { name, .. } => {
            let mut panel = Panel::new(t("rating.title"), &tr!("rating.whole", route = name));
            let b = &mut panel.body;
            // One star to five, side by side: the pad goes along them.
            let mut stars = row();
            stars.add_theme_constant_override("separation", 10);
            for count in 1..=5u8 {
                let mut star = button(
                    &"★".repeat(usize::from(count)),
                    !busy,
                    actions,
                    Action::Rate(count),
                );
                star.add_theme_font_size_override("font_size", 22);
                star.set_h_size_flags(SizeFlags::EXPAND_FILL);
                stars.add_child(&star);
            }
            end_stops(&stars);
            b.add_child(&stars);
            muted(b, t("rating.hint"));
            error(b, &m.error);
            if busy {
                spinner(b, t("feedback.sending"));
            }
            b.add_child(&button(
                t("rating.later"),
                !busy,
                actions,
                Action::CloseFeedback,
            ));
            panel
        }
        Form::Propose {
            file,
            points,
            length_m,
        } => {
            let mut panel = Panel::new(
                t("proposal.title"),
                &tr!(
                    "proposal.file",
                    file = file,
                    km = number(length_m / 1000.0, 1),
                    points = points
                ),
            );
            let b = &mut panel.body;
            input(
                b,
                actions,
                Field::ProposalName,
                t("proposal.name"),
                &m.feedback.title,
                false,
                "",
                None,
            );
            text_area(
                b,
                t("proposal.note"),
                &m.feedback.text,
                t("proposal.note_hint"),
                "feedback",
                100.0,
                actions,
                typed(),
            );
            muted(b, &tr!("proposal.warning", instance = instance));
            error(b, &m.error);
            if busy {
                spinner(b, t("feedback.sending"));
            }
            b.add_child(&primary(
                t("proposal.send"),
                !busy,
                actions,
                Action::SendFeedback,
            ));
            b.add_child(&button(
                t("common.cancel"),
                !busy,
                actions,
                Action::CloseFeedback,
            ));
            panel
        }
        Form::Proposed => {
            let mut panel = Panel::new(
                t("feedback.thanks_title"),
                &tr!("proposal.thanks", instance = instance),
            );
            panel.body.add_child(&primary(
                t("feedback.close"),
                true,
                actions,
                Action::CloseFeedback,
            ));
            panel
        }
        Form::Sent(kind) => {
            let words = match kind {
                ReportKind::Problem => tr!("feedback.thanks_problem", instance = instance),
                _ => tr!("feedback.thanks_comment", instance = instance),
            };
            let mut panel = Panel::new(t("feedback.thanks_title"), &words);
            panel.body.add_child(&primary(
                t("feedback.close"),
                true,
                actions,
                Action::CloseFeedback,
            ));
            panel
        }
    };
    Some(panel)
}

/// What a line of a verdict says, in the player's language.
fn said(line: &Line) -> String {
    match line {
        Line::PowerMeasured => t("compat.power_measured").to_string(),
        Line::PowerEstimated => t("compat.power_estimated").to_string(),
        Line::PowerNone => t("compat.power_none").to_string(),
        Line::Cadence => t("compat.cadence").to_string(),
        Line::CadenceNone => t("compat.cadence_none").to_string(),
        Line::RoadFollowed => t("compat.road_followed").to_string(),
        Line::RoadUnticked => t("compat.road_unticked").to_string(),
        Line::RoadRefused => t("compat.road_refused").to_string(),
        Line::ControlRefused => t("compat.control_refused").to_string(),
        Line::Gears(true) => t("compat.gears_yes").to_string(),
        Line::Gears(false) => t("compat.gears_no").to_string(),
        Line::Erg(true) => t("compat.erg_yes").to_string(),
        Line::Erg(false) => t("compat.erg_no").to_string(),
        Line::Firmware(firmware) => tr!("compat.firmware", firmware = firmware),
        Line::DontUpdate => t("compat.dont_update").to_string(),
        Line::Locked => t("compat.locked").to_string(),
        Line::TooNew(firmware) => tr!("compat.too_new", firmware = firmware),
        Line::ButtonsUnread => t("compat.buttons_unread").to_string(),
        Line::HeartRate => t("compat.heart_rate").to_string(),
        Line::HeartSilent => t("compat.heart_silent").to_string(),
        Line::Unknown => t("compat.unknown").to_string(),
    }
}

/// What the game found a device can do: whole, or what does not work and
/// a report of it to send (where the server takes them).
fn device(verdict: &Verdict, takes_feedback: bool, actions: &Actions) -> Panel {
    let name = verdict.name.as_str();
    let title = match (verdict.kind, verdict.whole()) {
        (Kind::Unknown, _) => tr!("compat.title_unknown", name = name),
        (_, true) => tr!("compat.title_whole", name = name),
        (_, false) => tr!("compat.title_partial", name = name),
    };
    let subtitle = match verdict.kind {
        Kind::Trainer => t("compat.subtitle_trainer"),
        Kind::Controllers => t("compat.subtitle_controllers"),
        Kind::Heart => t("compat.subtitle_heart"),
        Kind::Unknown => t("compat.subtitle_unknown"),
    };
    let mut panel = Panel::new(&title, subtitle);
    let b = &mut panel.body;
    for line in &verdict.lines {
        let mut r = row();
        let (mark, colour) = match line.works() {
            Some(true) => ("✓", FOUND),
            Some(false) => ("!", ERROR),
            None => ("·", SOFT),
        };
        let mut mark = word(mark, 18, colour);
        mark.set_custom_minimum_size(godot::builtin::Vector2::new(20.0, 0.0));
        r.add_child(&mark);
        let mut words = text(&said(line), 17, TEXT);
        words.set_h_size_flags(SizeFlags::EXPAND_FILL);
        r.add_child(&words);
        b.add_child(&r);
    }
    if verdict.whole() {
        b.add_child(&primary(
            t("compat.great"),
            true,
            actions,
            Action::CloseFeedback,
        ));
        return panel;
    }
    if takes_feedback {
        muted(b, t("compat.send_ask"));
        b.add_child(&primary(
            t("compat.send"),
            true,
            actions,
            Action::DeviceReport,
        ));
    } else {
        muted(b, t("compat.no_feedback"));
    }
    b.add_child(&button(
        t("feedback.close"),
        true,
        actions,
        Action::CloseFeedback,
    ));
    panel
}
