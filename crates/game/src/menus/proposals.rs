//! The tracks a player proposes for routes (`rustine_net::routes::
//! NewProposal`), from the community routes' tab: a GPX file chosen on
//! this computer, read to say what it is, named, sent with a word for the
//! administrators; and the player's proposals, as the server says where
//! each stands.

use std::path::PathBuf;

use rustine_net::routes::{MAX_GPX_BYTES, NewProposal, Proposal};
use rustine_world::gpx::{self, Track};

use super::feedback::Form;
use super::{Menus, Reply, Screen};
use crate::api::{ApiError, Client};
use crate::i18n::t;
use crate::tr;

/// The player's proposals, and the track on its way.
#[derive(Debug, Default)]
pub struct Proposals {
    /// As the server last said, the latest first.
    pub mine: Option<Vec<Proposal>>,
    asked: bool,
    /// The GPX file of the track being proposed, as it is.
    gpx: Option<String>,
}

/// A GPX file read: its name, its text and what it holds; or why not, in
/// the player's words.
pub type TrackRead = Result<(String, String, Track), String>;

/// Reads a GPX file of this computer, no larger than a server takes.
pub fn read_track(path: &std::path::Path) -> TrackRead {
    let file = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let size = std::fs::metadata(path)
        .map_err(|e| tr!("proposal.unread", why = e))?
        .len();
    if size > MAX_GPX_BYTES as u64 {
        return Err(t("proposal.too_large").to_string());
    }
    let text = std::fs::read_to_string(path).map_err(|e| tr!("proposal.unread", why = e))?;
    let track = gpx::read(&text).map_err(|_| t("proposal.not_gpx").to_string())?;
    Ok((file, text, track))
}

impl Menus {
    /// Whether this server takes proposed tracks, from a player logged in.
    pub fn takes_proposals(&self) -> bool {
        self.user.is_some() && self.server_info.as_ref().is_some_and(|i| i.proposals)
    }

    /// Every frame: the player's proposals are asked for once a session,
    /// when the routes show.
    pub fn want_proposals(&mut self, token: Option<&str>) {
        if self.screen != Screen::Routes || !self.takes_proposals() || self.proposals.asked {
            return;
        }
        let Some(token) = token else {
            return;
        };
        self.proposals.asked = true;
        let (server, token) = (self.server.clone(), token.to_string());
        self.run_quietly(move || Reply::Proposals(Client::new(&server).my_proposals(&token)));
    }

    /// A GPX file was chosen: it is read, then named and sent.
    pub fn choose_track(&mut self, path: PathBuf) {
        self.run(move || Reply::TrackRead(read_track(&path)));
    }

    /// What the file chosen holds: the form to send it, or why not.
    pub(super) fn track_read(&mut self, read: TrackRead) {
        match read {
            Ok((file, text, track)) => {
                self.feedback.title = track
                    .name
                    .clone()
                    .unwrap_or_else(|| file.trim_end_matches(".gpx").to_string());
                self.feedback.text.clear();
                self.proposals.gpx = Some(text);
                self.feedback.form = Some(Form::Propose {
                    file,
                    points: track.points,
                    length_m: track.length_m,
                });
                self.error = None;
            }
            Err(why) => self.error = Some(why),
        }
    }

    /// The track proposed, as the form holds it.
    pub(super) fn proposal(&self) -> Option<NewProposal> {
        Some(NewProposal {
            name: self.feedback.title.trim().to_string(),
            note: self.feedback.text.trim().to_string(),
            gpx: self.proposals.gpx.clone()?,
        })
    }

    /// The form is closed: the track goes with it.
    pub(super) fn forget_track(&mut self) {
        self.proposals.gpx = None;
        self.feedback.title.clear();
    }

    /// Sends the track proposed.
    pub(super) fn propose(&mut self, token: String) {
        let Some(proposal) = self.proposal() else {
            return;
        };
        let server = self.server.clone();
        self.run(move || Reply::Proposed(Client::patient(&server).propose(&token, &proposal)));
    }

    /// What the server said of the player's proposals.
    pub(super) fn proposals_came(&mut self, answer: Result<Vec<Proposal>, ApiError>) {
        match answer {
            Ok(mine) => self.proposals.mine = Some(mine),
            Err(e) => tracing::warn!("proposals: {}", e.message()),
        }
    }

    /// What the server said of the track sent.
    pub(super) fn proposed(&mut self, answer: Result<Proposal, ApiError>) {
        match answer {
            Ok(proposal) => {
                self.proposals
                    .mine
                    .get_or_insert_with(Vec::new)
                    .insert(0, proposal);
                self.forget_track();
                self.feedback.text.clear();
                self.feedback.form = Some(Form::Proposed);
            }
            Err(e) => self.error = Some(e.message()),
        }
    }
}

#[cfg(test)]
mod tests {
    use rustine_net::api::{ServerInfo, UserInfo};

    use super::*;

    const TRACK: &str = r#"<gpx version="1.1" creator="t"><trk><name>Ma boucle</name><trkseg>
        <trkpt lat="45" lon="6"/><trkpt lat="45.01" lon="6"/><trkpt lat="45.02" lon="6"/>
        </trkseg></trk></gpx>"#;

    fn menus() -> Menus {
        let user: UserInfo =
            serde_json::from_str(r#"{"username":"lea","display_name":"Léa","is_admin":false}"#)
                .unwrap();
        let info: ServerInfo = serde_json::from_str(
            r#"{"name":"R","version":"0","initialized":true,"routes":true,"proposals":true}"#,
        )
        .unwrap();
        Menus {
            user: Some(user),
            server_info: Some(info),
            screen: Screen::Routes,
            ..Menus::default()
        }
    }

    #[test]
    fn a_track_chosen_is_read_named_and_sent_as_typed() {
        let dir = std::env::temp_dir().join(format!("rustine-track-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("boucle.gpx");
        std::fs::write(&path, TRACK).unwrap();
        let mut m = menus();
        assert!(m.takes_proposals());
        m.track_read(read_track(&path));
        let Some(Form::Propose { file, points, .. }) = &m.feedback.form else {
            panic!("no form");
        };
        assert_eq!((file.as_str(), *points), ("boucle.gpx", 3));
        assert_eq!(m.feedback.title, "Ma boucle", "the name it gives itself");
        m.feedback.title = " Le tour du lac ".to_string();
        m.feedback.text = "Le dimanche.".to_string();
        let proposal = m.proposal().unwrap();
        assert_eq!(
            (proposal.name.as_str(), proposal.note.as_str()),
            ("Le tour du lac", "Le dimanche.")
        );
        assert_eq!(proposal.gpx, TRACK);
        // Not a track: said, and no form.
        std::fs::write(&path, "<html/>").unwrap();
        let mut other = menus();
        other.track_read(read_track(&path));
        assert!(other.error.is_some() && other.feedback.form.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
