//! The game's end of a phone's remote (`rustine_net::remote`, the
//! companion): during a ride, for who is signed in to a server that
//! relays it, a line to that server. While a phone of the account
//! listens, the game says where the ride stands, what its HUD shows its
//! rider; and what the phone asks is handed to the game shell, which does
//! it as it does the Ride's pad's and the keys' (a camera, a sign, a gear
//! through the same wish as the shifters', the next step of a session,
//! the end of the ride, a picture). Nothing of it without a ride, in a
//! demo, nor for a route looked over.

use rustine_net::remote::{
    Command, Done, Gear as GearSaid, PATH, ROLE_QUERY, Role, STATUS_PER_SECOND, Status, Step, Word,
};

use tracing::info;

use crate::camera::View;
use crate::ride::RideSession;
use crate::session::Strip;
use crate::socket::{self, Event, Line};
use crate::trainer::Gear;

/// What a phone asked, as the game does it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Camera(View),
    Emote(rustine_net::ride::Emote),
    /// A gear harder (1) or easier (-1).
    Shift(i32),
    Skip,
    End,
    Photo,
}

/// What a phone's word asks of the game, where the game knows it: a
/// camera it has, a gear at a time.
pub fn asked(command: &Command) -> Option<Asked> {
    match command {
        Command::Camera { view } => View::ALL
            .into_iter()
            .find(|known| known.key() == view)
            .map(Asked::Camera),
        Command::Emote { emote } => Some(Asked::Emote(*emote)),
        Command::Shift { by } if *by != 0 => Some(Asked::Shift(i32::from(by.signum()))),
        Command::Shift { .. } | Command::Unknown => None,
        Command::Skip => Some(Asked::Skip),
        Command::End => Some(Asked::End),
        Command::Photo => Some(Asked::Photo),
    }
}

/// Where a ride stands, as its phone is told: what the HUD shows.
pub fn status(
    session: &RideSession,
    route: Option<&str>,
    camera: View,
    gear: Option<Gear>,
    strip: Option<&Strip>,
) -> Status {
    Status {
        riding: true,
        route: route.map(str::to_string),
        elapsed_s: session.motion.elapsed_s.max(0.0) as u32,
        distance_m: session.motion.distance_m,
        speed_mps: session.motion.speed_mps,
        grade_pm: (session.grade * 1000.0).round() as i16,
        power_w: Some(session.power_w.max(0.0).round() as u16),
        cadence_rpm: Some(session.cadence_rpm.max(0.0).round() as u16),
        heart_bpm: session.heart_rate,
        camera: camera.key().to_string(),
        cameras: View::ALL
            .iter()
            .map(|view| view.key().to_string())
            .collect(),
        gear: gear.map(|gear| GearSaid {
            at: gear.0 as u8,
            of: Gear::COUNT as u8,
        }),
        step: strip.map(|strip| Step {
            session: strip.name.clone(),
            step: strip.step.clone(),
            target: strip.target.clone(),
            left: strip.left.clone(),
            next: strip.next.clone(),
        }),
    }
}

/// The game's end of the remote.
#[derive(Default)]
pub struct Remote {
    /// Dropping it is what ends its thread.
    line: Option<Line<Word, Word>>,
    /// How many phones of the account listen.
    phones: u32,
    /// Seconds since the ride was last said, and the camera and the gear
    /// it was in then.
    since_said: f32,
    said: Option<(View, Option<Gear>)>,
}

impl Remote {
    /// Opens the line for the ride that begins, with this session.
    pub fn connect(&mut self, server: &str, token: String) {
        self.leave();
        let Some(url) =
            socket::address(server, &format!("{PATH}?{ROLE_QUERY}={}", Role::Game.key()))
        else {
            return;
        };
        self.line = Line::open("remote", url, token);
    }

    /// The ride is over: the phones are told, and the line let go.
    pub fn leave(&mut self) {
        if let Some(line) = self.line.take()
            && self.phones > 0
        {
            line.say(Word::Done { done: Done::Ended });
        }
        self.phones = 0;
        self.since_said = 0.0;
        self.said = None;
    }

    /// Whether a phone of the account listens.
    pub fn listening(&self) -> bool {
        self.line.is_some() && self.phones > 0
    }

    /// A frame of the ride, `dt` seconds: what the phones asked since
    /// the last, and the ride said to them (`status`, asked only when it
    /// is to be said) a few times a second while one listens, at once to
    /// one that comes and when the camera or the gear is no more what was
    /// said.
    pub fn step(
        &mut self,
        dt: f32,
        camera: View,
        gear: Option<Gear>,
        status: impl FnOnce() -> Status,
    ) -> Vec<Asked> {
        let Some(line) = &self.line else {
            return Vec::new();
        };
        let mut all = Vec::new();
        let mut came = false;
        let mut over = false;
        for event in line.heard() {
            match event {
                Event::Word(Word::There { phones, .. }) => {
                    came |= phones > self.phones;
                    self.phones = phones;
                }
                Event::Word(Word::Command(command)) => all.extend(asked(&command)),
                Event::Open => info!("remote: the line is open"),
                Event::Word(_) => {}
                Event::Lost => {
                    info!("remote: the line dropped, tried again");
                    self.phones = 0;
                }
                // A server that does not relay, or takes the session no
                // more: no more tries.
                Event::Ended(why) => {
                    info!(?why, "remote: no line to this server");
                    over = true;
                }
            }
        }
        if over {
            self.line = None;
            self.phones = 0;
            return all;
        }
        self.since_said += dt;
        let due = self.since_said >= 1.0 / STATUS_PER_SECOND as f32;
        let changed = self.said != Some((camera, gear));
        if self.phones > 0 && (due || came || changed) {
            self.since_said = 0.0;
            self.said = Some((camera, gear));
            line.say(Word::Status(Box::new(status())));
        }
        all
    }

    /// What came of something a phone asked.
    pub fn done(&self, done: Done) {
        if let Some(line) = self.line.as_ref().filter(|_| self.phones > 0) {
            line.say(Word::Done { done });
        }
    }
}

#[cfg(test)]
mod tests {
    use rustine_net::ride::Emote;

    use super::*;

    #[test]
    fn a_phone_asks_only_what_the_game_knows() {
        let camera = |view: &str| Command::Camera {
            view: view.to_string(),
        };
        assert_eq!(asked(&camera("drone")), Some(Asked::Camera(View::Drone)));
        // A camera a newer game has: let go, not the camera behind.
        assert_eq!(asked(&camera("helicopter")), None);
        // A gear at a time, whatever the phone says.
        assert_eq!(asked(&Command::Shift { by: 5 }), Some(Asked::Shift(1)));
        assert_eq!(asked(&Command::Shift { by: -3 }), Some(Asked::Shift(-1)));
        assert_eq!(asked(&Command::Shift { by: 0 }), None);
        assert_eq!(asked(&Command::Unknown), None);
        assert_eq!(
            asked(&Command::Emote { emote: Emote::Fire }),
            Some(Asked::Emote(Emote::Fire))
        );
        assert_eq!(asked(&Command::End), Some(Asked::End));
    }

    #[test]
    fn a_ride_is_said_as_its_hud_shows_it() {
        let mut session = RideSession::default();
        session.motion.elapsed_s = 125.7;
        session.motion.distance_m = 1_240.0;
        session.motion.speed_mps = 9.5;
        session.grade = 0.0523;
        session.power_w = 214.6;
        session.cadence_rpm = 88.4;
        session.heart_rate = Some(141);
        let said = status(
            &session,
            Some("Tour du lac"),
            View::Side,
            Some(Gear(12)),
            None,
        );
        assert!(said.riding);
        assert_eq!(said.route.as_deref(), Some("Tour du lac"));
        assert_eq!((said.elapsed_s, said.grade_pm), (125, 52));
        assert_eq!(
            (said.power_w, said.cadence_rpm, said.heart_bpm),
            (Some(215), Some(88), Some(141))
        );
        assert_eq!(said.camera, "side");
        assert_eq!(said.cameras.len(), View::ALL.len());
        assert_eq!(
            said.gear,
            Some(GearSaid {
                at: 12,
                of: Gear::COUNT as u8
            })
        );
        assert_eq!(said.step, None);
        // On the track, on a trainer without gears.
        let said = status(&session, None, View::Behind, None, None);
        assert_eq!((said.route, said.gear), (None, None));
    }

    #[test]
    fn without_a_line_nothing_is_asked_nor_said() {
        let mut remote = Remote::default();
        assert!(!remote.listening());
        let asked = remote.step(1.0, View::Behind, None, || unreachable!("nobody to tell"));
        assert!(asked.is_empty());
        remote.done(Done::PhotoKept);
        remote.leave();
    }
}
