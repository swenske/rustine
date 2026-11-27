//! What the player tells the administrators of their server
//! (`rustine_net::feedback`): a comment written from the bar of an
//! account's pages, or a problem the game met (`reports.rs`), offered as
//! soon as the player is on an account's pages. Either has the screen
//! until it is sent or put aside; nothing goes without the player's word.
//! So does what the game found a device can do, the first time
//! (`compat.rs`): whole, or what does not work, and a report of it to
//! send.

use rustine_net::feedback::{MAX_TEXT_CHARS, NewReport, ReportKind};

use super::{Menus, Reply, Screen};
use crate::api::Client;
use crate::compat::Verdict;
use crate::config::Config;
use crate::i18n::t;
use crate::reports::{self, Pending};

/// What has the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Form {
    /// A comment the player writes.
    Comment,
    /// A problem the game met, to send or not.
    Problem(Pending),
    /// What the game found a device can do, the first time.
    Device(Verdict),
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
            Self::Device(verdict) => format!("device {}", verdict.key),
            Self::Sent(kind) => format!("sent {}", kind.as_str()),
            Self::Rate { room, .. } => format!("rate {room}"),
            Self::Propose { file, .. } => format!("propose {file}"),
            Self::Proposed => "proposed".to_string(),
        }
    }
}

/// What became of what the player saw wrong on a route, sent from the
/// photo mode (`photo.rs`): the photo mode says it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum RouteReport {
    /// Nothing sent yet.
    #[default]
    Idle,
    Sending,
    Sent,
    /// It did not go, and why.
    Failed(String),
}

/// The form, and what the player typed and ticked in it.
#[derive(Debug, Default)]
pub struct Feedback {
    /// What the photo mode last sent.
    pub route_report: RouteReport,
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
    /// What the game found devices can do, to be told.
    pub devices: Vec<Verdict>,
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

    /// Whether a player logged in may tell the administrators of this
    /// server what they saw wrong on a route, with its picture.
    pub fn takes_route_reports(&self) -> bool {
        self.user.is_some() && self.server_info.as_ref().is_some_and(|i| i.route_reports)
    }

    /// Sends what the player saw wrong on a route (`report`, made by the
    /// photo mode, `photo::route_report`) and the picture they saw it in,
    /// with nobody waiting: the photo mode says how it went.
    pub fn send_route_report(
        &mut self,
        token: Option<String>,
        report: NewReport,
        picture: Vec<u8>,
    ) {
        if self.feedback.route_report == RouteReport::Sending {
            return;
        }
        let Some(token) = token.filter(|_| self.takes_route_reports()) else {
            self.feedback.route_report = RouteReport::Failed(t("error.not_logged_in").to_string());
            return;
        };
        self.feedback.route_report = RouteReport::Sending;
        let server = self.server.clone();
        self.run_quietly(move || {
            Reply::RouteReported(Client::patient(&server).report_route(&token, &report, &picture))
        });
    }

    /// What the server said of what the photo mode sent.
    pub(super) fn route_reported(&mut self, sent: Result<(), crate::api::ApiError>) {
        self.feedback.route_report = match sent {
            Ok(()) => RouteReport::Sent,
            Err(e) => RouteReport::Failed(e.message()),
        };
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
                place: None,
            },
            _ => NewReport {
                kind: ReportKind::Comment,
                text,
                version: env!("CARGO_PKG_VERSION").to_string(),
                system,
                route: None,
                problem: None,
                log: None,
                place: None,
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

    /// Every frame: what the game found a device can do is told once the
    /// player is on an account's pages with nothing else up; remembered
    /// at once, so as never to be told again (`Config::devices_told`).
    pub(super) fn offer_devices(&mut self, config: &mut Config) {
        if self.feedback.form.is_some()
            || self.busy()
            || self.user.is_none()
            || !offered_on(self.screen)
            || self.feedback.devices.is_empty()
        {
            return;
        }
        let verdict = self.feedback.devices.remove(0);
        if config.devices_told.contains(&verdict.key) {
            return;
        }
        config.devices_told.push(verdict.key.clone());
        let _ = config.save();
        self.feedback.form = Some(Form::Device(verdict));
        self.feedback.details = false;
    }

    /// The player asks for a report of the device told: what it would
    /// say, to send or not.
    pub fn report_device(&mut self) {
        if let Some(Form::Device(verdict)) = &self.feedback.form {
            self.feedback.form = Some(Form::Problem(reports::device(verdict)));
            self.feedback.details = false;
            self.error = None;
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
            device: None,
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
    fn a_route_s_problem_goes_only_where_the_server_takes_them() {
        let mut m = menus(true);
        assert!(!m.takes_route_reports(), "a server before them");
        m.server_info = serde_json::from_str(
            r#"{"name":"R","version":"0","initialized":true,"feedback":true,"route_reports":true}"#,
        )
        .ok();
        assert!(m.takes_route_reports());
        let report = NewReport {
            kind: ReportKind::Route,
            text: "Un arbre sur la route".to_string(),
            version: "0.73.0".to_string(),
            system: String::new(),
            route: Some("Tour du lac".to_string()),
            problem: None,
            log: None,
            place: None,
        };
        // Without a session, it says so rather than send.
        m.send_route_report(None, report, vec![0xff, 0xd8, 0xff]);
        assert!(matches!(m.feedback.route_report, RouteReport::Failed(_)));
        m.route_reported(Ok(()));
        assert_eq!(m.feedback.route_report, RouteReport::Sent);
        m.route_reported(Err(crate::api::ApiError::Network("down".to_string())));
        assert!(
            matches!(m.feedback.route_report, RouteReport::Failed(ref why) if why.contains("down"))
        );
        // Logged out, none.
        m.user = None;
        assert!(!m.takes_route_reports());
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

    fn verdict(key: &str, lines: Vec<crate::compat::Line>) -> Verdict {
        Verdict {
            key: key.to_string(),
            name: "Domyos-Bike".to_string(),
            kind: crate::compat::Kind::Trainer,
            lines,
            report: "service 0x1826\n".to_string(),
        }
    }

    #[test]
    fn a_device_is_told_once_on_an_account_s_pages_and_its_report_offered() {
        use crate::compat::Line;
        let mut config = Config::default();
        // Even where the server takes no report.
        let mut m = menus(false);
        let half = verdict("trainer|domyos|bike|1.0", vec![Line::PowerNone]);
        m.feedback.devices = vec![half.clone(), half.clone()];
        // Not in a ride.
        m.screen = Screen::Ride;
        m.offer_devices(&mut config);
        assert_eq!(m.feedback.form, None);
        m.screen = Screen::Menu;
        m.offer_devices(&mut config);
        assert_eq!(m.feedback.form, Some(Form::Device(half.clone())));
        assert_eq!(config.devices_told, std::slice::from_ref(&half.key));
        // Its report: what it found, and what the device is.
        m.report_device();
        let Some(Form::Problem(report)) = &m.feedback.form else {
            panic!("{:?}", m.feedback.form)
        };
        assert_eq!(report.device.as_deref(), Some("Domyos-Bike"));
        assert!(report.problem().contains("no power received"));
        assert!(report.problem().contains("service 0x1826"));
        // Closed: the same is never told again.
        m.close_feedback();
        m.offer_devices(&mut config);
        assert_eq!(m.feedback.form, None);
        assert!(m.feedback.devices.is_empty());
        // Nor without an account.
        m.user = None;
        m.feedback.devices = vec![verdict("heart|polar|h10|", vec![Line::HeartRate])];
        m.offer_devices(&mut config);
        assert_eq!(m.feedback.form, None);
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
