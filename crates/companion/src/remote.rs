//! The phone's end of the remote (`rustine_net::remote`): a line to the
//! server while the app's remote is shown, on which the rider's game
//! says where its ride stands and the phone asks it for what the Ride's
//! pad would. What is shown of the ride is worded here ([`Seen::said`]),
//! as the rest of the app's pages; nothing of it is kept.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rustine_game::camera::View;
use rustine_game::i18n;
// The game's own texts, by another name than the app's (`crate::texts`),
// which a test looks for in these sources.
use rustine_game::i18n::t as game;
use rustine_game::socket::{self, Event, Failed, Line};
use rustine_net::remote::{Command, Done, PATH, ROLE_QUERY, Role, Status, Word};
use rustine_net::ride::Emote;
use serde_json::{Value, json};

use crate::session;
use crate::texts::t;

/// The longest a look at the line waits, whatever is asked.
const LONGEST_WAIT: Duration = Duration::from_secs(5);

/// Where the line to the server stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Link {
    /// Not open: the remote is not shown.
    #[default]
    Off,
    /// Being made, or made again.
    Connecting,
    On,
    /// The server does not relay the remote (an older one).
    Unsupported,
    /// The server does not take the session.
    Refused,
}

/// What the phone knows of its rider's game.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Seen {
    link: Link,
    /// A game of the account is there.
    game: bool,
    /// Where its ride stands, as it last said.
    status: Option<Status>,
    /// What came of something asked, until it is said once.
    done: Option<Done>,
}

impl Seen {
    /// What the line tells: whether it is over.
    fn take(&mut self, event: Event<Word>) -> bool {
        match event {
            Event::Open => self.link = Link::On,
            Event::Lost => {
                *self = Self {
                    link: Link::Connecting,
                    done: self.done,
                    ..Self::default()
                };
            }
            Event::Ended(why) => {
                *self = Self {
                    link: match why {
                        Failed::Refused => Link::Refused,
                        Failed::Unsupported | Failed::Lost => Link::Unsupported,
                    },
                    ..Self::default()
                };
                return true;
            }
            Event::Word(Word::There { game, .. }) => {
                self.game = game;
                if !game {
                    self.status = None;
                }
            }
            Event::Word(Word::Status(status)) => {
                self.status = status.riding.then_some(*status);
            }
            Event::Word(Word::Done { done }) => {
                if done == Done::Ended {
                    self.status = None;
                }
                if done != Done::Unknown {
                    self.done = Some(done);
                }
            }
            Event::Word(Word::Command(_) | Word::Unknown) => {}
        }
        false
    }

    /// What the remote shows, worded; what came of something asked is
    /// said once.
    fn said(&mut self) -> Value {
        let link = match self.link {
            Link::Off => "off",
            Link::Connecting => "connecting",
            Link::On => "on",
            Link::Unsupported => "unsupported",
            Link::Refused => "refused",
        };
        let done = self.done.take().and_then(|done| match done {
            Done::PhotoKept => Some("photo_kept"),
            Done::PhotoFailed => Some("photo_failed"),
            Done::Ended => Some("ended"),
            Done::Unknown => None,
        });
        let mut said = json!({ "link": link, "game": self.game, "riding": false, "done": done });
        if let Some(status) = &self.status {
            said["riding"] = json!(true);
            said["ride"] = ride(status);
        }
        said
    }
}

/// A ride as the remote shows it: its figures, as a HUD's, and what the
/// phone may ask of it.
fn ride(status: &Status) -> Value {
    let figure = |key: &str, name: &str, value: String, unit: &str| json!({ "key": key, "name": name, "value": value, "unit": unit });
    let or_dash = |value: Option<u16>| value.map_or_else(|| "–".to_string(), |v| v.to_string());
    let figures = vec![
        figure("power", t("remote.power"), or_dash(status.power_w), "W"),
        figure("heart", t("remote.heart"), or_dash(status.heart_bpm), "bpm"),
        figure(
            "cadence",
            t("remote.cadence"),
            or_dash(status.cadence_rpm),
            game("hud.cadence_unit"),
        ),
        figure(
            "speed",
            t("remote.speed"),
            i18n::number(f64::from(status.speed_mps) * 3.6, 1),
            "km/h",
        ),
        figure(
            "distance",
            t("remote.distance"),
            i18n::number(status.distance_m / 1000.0, 2),
            "km",
        ),
        figure(
            "grade",
            t("remote.grade"),
            i18n::number(f64::from(status.grade_pm) / 10.0, 1),
            "%",
        ),
    ];
    // The cameras the game says it has, those this app can name.
    let cameras: Vec<Value> = status
        .cameras
        .iter()
        .filter_map(|key| View::ALL.into_iter().find(|view| view.key() == key))
        .map(|view| {
            json!({
                "key": view.key(),
                "name": game(view.name_key()),
                "on": view.key() == status.camera,
            })
        })
        .collect();
    let signs: Vec<Value> = Emote::ALL
        .into_iter()
        .map(|emote| json!({ "key": emote, "glyph": emote.glyph() }))
        .collect();
    json!({
        "route": status.route.clone().unwrap_or_else(|| game("routes.velodrome").to_string()),
        "time": rustine_game::clock::span(status.elapsed_s),
        "figures": figures,
        "cameras": cameras,
        "signs": signs,
        "gear": status.gear.map(|gear| format!("{} / {}", gear.at, gear.of)),
        "step": status.step,
    })
}

/// The line, and what came on it.
struct Phone {
    /// None once the server said there is no point.
    line: Option<Arc<Line<Word, Word>>>,
    seen: Seen,
}

static PHONE: Mutex<Option<Phone>> = Mutex::new(None);

fn phone() -> std::sync::MutexGuard<'static, Option<Phone>> {
    PHONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The remote is shown: the line opens, for who is signed in to a server
/// that relays it. What it shows at once.
pub fn open() -> Value {
    let relays = session::with(|s| s.info.as_ref().is_some_and(|info| info.remote));
    let mut seen = Seen::default();
    let line = match session::signed_in() {
        Some((server, token)) if relays => {
            let path = format!("{PATH}?{ROLE_QUERY}={}", Role::Phone.key());
            socket::address(&server, &path)
                .and_then(|url| Line::open("remote", url, token))
                .map(Arc::new)
        }
        Some(_) => {
            seen.link = Link::Unsupported;
            None
        }
        None => None,
    };
    if line.is_some() {
        seen.link = Link::Connecting;
    }
    let said = seen.said();
    *phone() = Some(Phone { line, seen });
    said
}

/// What the remote shows now: the next thing the line says is waited for
/// `wait` at most (off the thread that draws), then all that came is
/// taken in.
pub fn next(wait: Duration) -> Value {
    let line = phone().as_ref().and_then(|phone| phone.line.clone());
    let first = line
        .as_ref()
        .and_then(|line| line.wait(wait.min(LONGEST_WAIT)));
    let mut held = phone();
    let Some(phone) = held.as_mut() else {
        return Seen::default().said();
    };
    let came = first
        .into_iter()
        .chain(line.iter().flat_map(|line| line.heard()));
    for event in came {
        if phone.seen.take(event) {
            phone.line = None;
        }
    }
    phone.seen.said()
}

/// Asks the game for something, if a line is there to carry it.
pub fn send(command: Command) {
    if let Some(line) = phone().as_ref().and_then(|phone| phone.line.as_ref()) {
        line.say(Word::Command(command));
    }
}

/// The remote is shown no more: the line is let go.
pub fn close() {
    *phone() = None;
}

#[cfg(test)]
mod tests {
    use rustine_net::remote::{Gear, Step};

    use super::*;

    fn status() -> Status {
        Status {
            riding: true,
            route: Some("Tour du lac".into()),
            elapsed_s: 125,
            distance_m: 1_240.0,
            speed_mps: 9.5,
            grade_pm: 52,
            power_w: Some(215),
            cadence_rpm: Some(88),
            heart_bpm: None,
            camera: "drone".into(),
            cameras: vec!["behind".into(), "drone".into(), "helicopter".into()],
            gear: Some(Gear { at: 12, of: 24 }),
            step: Some(Step {
                session: "4 × 8".into(),
                step: "Effort 2 / 4".into(),
                target: "250 W".into(),
                left: "3:20".into(),
                next: Some("Récupération".into()),
            }),
        }
    }

    #[test]
    fn a_ride_is_shown_as_its_hud_would() {
        // Tests read French.
        let mut seen = Seen::default();
        assert!(!seen.take(Event::Open));
        seen.take(Event::Word(Word::There {
            game: true,
            phones: 1,
        }));
        let said = seen.said();
        assert_eq!((&said["link"], &said["game"]), (&json!("on"), &json!(true)));
        assert_eq!(said["riding"], false);

        seen.take(Event::Word(Word::Status(Box::new(status()))));
        let said = seen.said();
        assert_eq!(said["riding"], true);
        let ride = &said["ride"];
        assert_eq!(ride["route"], "Tour du lac");
        assert_eq!(ride["time"], "0:02:05");
        let figure = |key: &str| {
            ride["figures"]
                .as_array()
                .unwrap()
                .iter()
                .find(|figure| figure["key"] == key)
                .unwrap()
                .clone()
        };
        assert_eq!(figure("power")["value"], "215");
        assert_eq!(figure("power")["name"], "Puissance");
        // No strap: a dash, not a zero.
        assert_eq!(figure("heart")["value"], "–");
        assert_eq!(figure("speed")["value"], "34,2");
        assert_eq!(figure("distance")["value"], "1,24");
        assert_eq!(figure("grade")["value"], "5,2");
        // The cameras this app can name, the one in use marked.
        let cameras = ride["cameras"].as_array().unwrap();
        assert_eq!(cameras.len(), 2);
        assert_eq!(cameras[1]["name"], "Drone");
        assert_eq!(cameras[1]["on"], true);
        assert_eq!(cameras[0]["on"], false);
        assert_eq!(ride["signs"].as_array().unwrap().len(), Emote::ALL.len());
        assert_eq!(ride["signs"][0]["key"], "thumbs_up");
        assert_eq!(ride["gear"], "12 / 24");
        assert_eq!(ride["step"]["target"], "250 W");
    }

    #[test]
    fn what_came_of_an_ask_is_said_once_and_a_ride_over_shows_no_more() {
        let mut seen = Seen::default();
        seen.take(Event::Open);
        seen.take(Event::Word(Word::Status(Box::new(status()))));
        seen.take(Event::Word(Word::Done {
            done: Done::PhotoKept,
        }));
        assert_eq!(seen.said()["done"], "photo_kept");
        assert_eq!(seen.said()["done"], Value::Null);
        seen.take(Event::Word(Word::Done { done: Done::Ended }));
        let said = seen.said();
        assert_eq!(
            (&said["done"], &said["riding"]),
            (&json!("ended"), &json!(false))
        );
        // The game gone, then the line: nothing of the ride stays.
        seen.take(Event::Word(Word::Status(Box::new(status()))));
        seen.take(Event::Word(Word::There {
            game: false,
            phones: 1,
        }));
        assert_eq!(seen.said()["riding"], false);
        seen.take(Event::Word(Word::Status(Box::new(status()))));
        seen.take(Event::Lost);
        let said = seen.said();
        assert_eq!(
            (&said["link"], &said["riding"]),
            (&json!("connecting"), &json!(false))
        );
    }

    #[test]
    fn a_server_that_does_not_relay_ends_the_line() {
        let mut seen = Seen::default();
        assert!(seen.take(Event::Ended(Failed::Unsupported)));
        assert_eq!(seen.said()["link"], "unsupported");
        let mut seen = Seen::default();
        assert!(seen.take(Event::Ended(Failed::Refused)));
        assert_eq!(seen.said()["link"], "refused");
    }

    #[test]
    fn without_a_line_the_remote_is_off() {
        let _alone = crate::session::tests::fresh();
        close();
        assert_eq!(next(Duration::ZERO)["link"], "off");
        // Nobody signed in: nothing opens.
        assert_eq!(open()["link"], "off");
        send(Command::End);
        close();
    }
}
