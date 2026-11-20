//! What the player tells the administrators of their server
//! (`rustine_net::feedback`): a comment written from the bar of an
//! account's pages, or a problem the game met (`reports.rs`), offered as
//! soon as the player is on an account's pages. Either has the screen
//! until it is sent or put aside; nothing goes without the player's word.

use rustine_net::feedback::{MAX_TEXT_CHARS, NewReport, ReportKind};

use super::{Menus, Reply, Screen};
use crate::api::Client;
use crate::i18n::t;
use crate::reports::{self, Pending};

/// What has the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Form {
    /// A comment the player writes.
    Comment,
    /// A problem the game met, to send or not.
    Problem(Pending),
    /// What was sent went: thanks.
    Sent(ReportKind),
    /// The stars of a route ridden whole (`boards.rs`): its name, and its
    /// room.
    Rate { name: String, room: String },
    /// A track to propose for a route (`proposals.rs`): its file's name,
    /// how many points it has and how long it is, metres.
    Propose {
        file: String,
        points: usize,
        length_m: f64,
    },
    /// The track went: thanks.
    Proposed,
}

impl Form {
    /// What the form is, in a word: what a page is built again for when
    /// it changes (a problem's log is long, and the same).
    pub fn key(&self) -> String {
        match self {
            Self::Comment => "comment".to_string(),
            Self::Problem(pending) => format!("problem {}", pending.id),
            Self::Sent(kind) => format!("sent {}", kind.as_str()),
            Self::Rate { room, .. } => format!("rate {room}"),
            Self::Propose { file, .. } => format!("propose {file}"),
            Self::Proposed => "proposed".to_string(),
        }
    }
}

/// The form, and what the player typed and ticked in it.
#[derive(Debug, Default)]
pub struct Feedback {
    pub form: Option<Form>,
    pub text: String,
    /// The name of a route proposed.
    pub title: String,
    /// The end of the game's log goes with a comment.
    pub with_log: bool,
    /// What a problem's report holds is shown.
    pub details: bool,
    /// The reports' changes as last read (`reports::changes`).
    read: u64,
    /// The reports waiting on this computer, as last read, the oldest
    /// first.
    waiting: Vec<Pending>,
    /// Those put off until the next start (Escape, or B).
    put_off: Vec<String>,
}

/// The pages a problem is offered on: an account's.
fn offered_on(screen: Screen) -> bool {
    matches!(
        screen,
        Screen::Menu
            | Screen::Routes
            | Screen::Rides
            | Screen::People
            | Screen::Locker
            | Screen::Activity
            | Screen::Settings
    )
}

impl Menus {
    /// Whether the administrators of this server can be told anything,
    /// by a player logged in.
    pub fn takes_feedback(&self) -> bool {
        self.user.is_some() && self.server_info.as_ref().is_some_and(|i| i.feedback)
    }

    /// The comment's form is up.
    pub fn open_comment(&mut self) {
        self.feedback.form = Some(Form::Comment);
        self.feedback.details = false;
        self.error = None;
    }

    /// The form goes: a problem not sent is forgotten.
    pub fn close_feedback(&mut self) {
        if let Some(Form::Problem(pending)) = self.feedback.form.take() {
            reports::forget(&pending.id);
        }
        self.forget_track();
        self.feedback.text.clear();
        self.feedback.with_log = false;
        self.feedback.details = false;
        self.error = None;
    }

    /// The form goes for now (Escape): a problem is offered again at the
    /// next start, a comment keeps what was typed.
    pub fn put_off_feedback(&mut self) {
        if let Some(Form::Problem(pending)) = self.feedback.form.take() {
            self.feedback.put_off.push(pending.id);
        }
        self.feedback.details = false;
        self.error = None;
    }

    /// Whether what the form holds can be sent.
    pub fn feedback_ready(&self) -> bool {
        match &self.feedback.form {
            Some(Form::Comment) => !self.feedback.text.trim().is_empty(),
            Some(Form::Problem(_)) => true,
            Some(Form::Propose { .. }) => !self.feedback.title.trim().is_empty(),
            _ => false,
        }
    }

    /// Sends what the form holds, saying what the game runs on
    /// (`system`).
    pub fn send_feedback(&mut self, token: Option<String>, system: String) {
        let Some(token) = token else {
            return;
        };
        if let Some(Form::Propose { .. }) = self.feedback.form {
            if self.feedback_ready() {
                self.propose(token);
            } else {
                self.error = Some(t("proposal.no_name").to_string());
            }
            return;
        }
        if !self.feedback_ready() {
            self.error = Some(t("feedback.empty").to_string());
            return;
        }
        let text: String = self
            .feedback
            .text
            .trim()
            .chars()
            .take(MAX_TEXT_CHARS)
            .collect();
        let with_log = self.feedback.with_log;
        let report = match &self.feedback.form {
            Some(Form::Problem(pending)) => NewReport {
                kind: ReportKind::Problem,
                text,
                version: pending.version.clone(),
                system,
                route: pending.route.clone(),
                problem: Some(pending.problem()),
                log: Some(pending.log.clone()).filter(|log| !log.is_empty()),
            },
            _ => NewReport {
                kind: ReportKind::Comment,
                text,
                version: env!("CARGO_PKG_VERSION").to_string(),
                system,
                route: None,
                problem: None,
                log: None,
            },
        };
        let server = self.server.clone();
        self.run(move || {
            let mut report = report;
            // The log as it is when the comment goes.
            if with_log {
                report.log = reports::log_now();
            }
            Reply::Reported(Client::new(&server).report(&token, &report))
        });
    }

    /// What the server said of what was sent.
    pub(super) fn reported(&mut self, sent: Result<(), crate::api::ApiError>) {
        match sent {
            Ok(()) => {
                let kind = match self.feedback.form.take() {
                    Some(Form::Problem(pending)) => {
                        reports::forget(&pending.id);
                        ReportKind::Problem
                    }
                    _ => ReportKind::Comment,
                };
                self.feedback.text.clear();
                self.feedback.with_log = false;
                self.feedback.details = false;
                self.feedback.form = Some(Form::Sent(kind));
            }
            Err(e) => self.error = Some(e.message()),
        }
    }

    /// Every frame: a problem waiting is offered once the player is on an
    /// account's pages with nothing else up.
    pub(super) fn offer_problems(&mut self) {
        if self.feedback.form.is_some()
            || self.busy()
            || !self.takes_feedback()
            || !offered_on(self.screen)
        {
            return;
        }
        let changes = reports::changes();
        if changes != self.feedback.read {
            self.feedback.read = changes;
            self.feedback.waiting = reports::pending();
        }
        let put_off = &self.feedback.put_off;
        if let Some(first) = self
            .feedback
            .waiting
            .iter()
            .find(|pending| !put_off.contains(&pending.id))
        {
            self.feedback.form = Some(Form::Problem(first.clone()));
            self.feedback.details = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use rustine_net::api::{ServerInfo, UserInfo};

    use super::*;

    fn menus(feedback: bool) -> Menus {
        let user: UserInfo =
            serde_json::from_str(r#"{"username":"lea","display_name":"Léa","is_admin":false}"#)
                .unwrap();
        let info: ServerInfo = serde_json::from_str(&format!(
            r#"{{"name":"R","version":"0","initialized":true,"feedback":{feedback}}}"#
        ))
        .unwrap();
        Menus {
            user: Some(user),
            server_info: Some(info),
            screen: Screen::Menu,
            ..Menus::default()
        }
    }

    fn problem() -> Pending {
        Pending {
            id: "100-0000abcd".to_string(),
            what: "index out of bounds\nx.rs:3:5, thread “route”".to_string(),
            stack: Some("0: x::y".to_string()),
            route: Some("Tour du lac".to_string()),
            version: "0.49.0".to_string(),
            at: 100,
            times: 1,
            log: "INFO une ligne".to_string(),
            panic: true,
        }
    }

    #[test]
    fn a_comment_needs_words() {
        let mut m = menus(true);
        assert!(m.takes_feedback());
        assert!(!menus(false).takes_feedback());
        m.open_comment();
        assert!(!m.feedback_ready());
        m.feedback.text = "  \n".to_string();
        assert!(!m.feedback_ready());
        m.feedback.text = "Bravo !".to_string();
        assert!(m.feedback_ready());
        // Put off, the words stay; closed, they go.
        m.put_off_feedback();
        assert_eq!(m.feedback.form, None);
        assert_eq!(m.feedback.text, "Bravo !");
        m.open_comment();
        m.close_feedback();
        assert!(m.feedback.text.is_empty());
    }

    #[test]
    fn what_was_sent_is_thanked_for_and_a_refusal_said() {
        let mut m = menus(true);
        m.open_comment();
        m.feedback.text = "Bravo !".to_string();
        m.reported(Err(crate::api::ApiError::Network("down".to_string())));
        assert!(m.error.is_some());
        assert_eq!(m.feedback.form, Some(Form::Comment));
        m.reported(Ok(()));
        assert_eq!(m.feedback.form, Some(Form::Sent(ReportKind::Comment)));
        assert!(m.feedback.text.is_empty());
    }

    #[test]
    fn a_problem_put_off_is_not_offered_again_before_the_next_start() {
        let mut m = menus(true);
        m.feedback.read = reports::changes();
        m.feedback.waiting = vec![problem()];
        // Not in a ride, nor on a server that takes nothing.
        m.screen = Screen::Ride;
        m.offer_problems();
        assert_eq!(m.feedback.form, None);
        m.screen = Screen::Routes;
        m.offer_problems();
        assert_eq!(m.feedback.form, Some(Form::Problem(problem())));
        m.put_off_feedback();
        m.offer_problems();
        assert_eq!(m.feedback.form, None);
        let mut elsewhere = menus(false);
        elsewhere.feedback.read = reports::changes();
        elsewhere.feedback.waiting = vec![problem()];
        elsewhere.offer_problems();
        assert_eq!(elsewhere.feedback.form, None);
    }
}
