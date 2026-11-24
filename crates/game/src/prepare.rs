//! A route made ready for a ride, on a thread of its own: read, its world
//! built, what lives along it placed and its cars set out. The game shell
//! shows how far it is ([`Step`]) and, once it is [`Ready`], puts it on
//! the screen: only that last part touches the engine.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use rustine_world::Route;

use crate::i18n::t;
use crate::lake::Lake;
use crate::life::{Mover, Roadside, movers};
use crate::route::{self as roads, World};
use crate::season::Look;
use crate::traffic::{Car, Network, cars};

/// How far a route is on its way to the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    Reading,
    Ground,
    Life,
    Traffic,
    /// Into the engine, a piece at a time: the shell's part.
    Placing,
}

impl Step {
    /// What the loading screen says of it.
    pub fn words(self) -> &'static str {
        t(match self {
            Self::Reading => "loading.reading",
            Self::Ground => "loading.ground",
            Self::Life => "loading.life",
            Self::Traffic => "loading.traffic",
            Self::Placing => "loading.placing",
        })
    }

    /// Where it starts, as a share of the whole wait: the world takes
    /// most of it, then putting it on the screen.
    pub fn from(self) -> f32 {
        match self {
            Self::Reading => 0.0,
            Self::Ground => 0.05,
            Self::Life => 0.55,
            Self::Traffic => 0.6,
            Self::Placing => 0.65,
        }
    }
}

/// A route ready to be put on the screen.
pub struct Ready {
    pub route: Arc<Route>,
    pub world: World,
    pub movers: Vec<Mover>,
    pub network: Network,
    pub cars: Vec<Car>,
}

/// What the thread says as it goes.
pub enum Event {
    /// The file is read: its name, length (m) and climb (m), what the
    /// loading screen tells of it (`facts.rs`) and what the weather is like
    /// there, month by month, where it says.
    Read {
        name: String,
        length_m: f32,
        climb_m: f32,
        facts: Vec<String>,
        normals: Option<rustine_world::Normals>,
    },
    Step(Step),
    Ready(Box<Ready>),
    /// It cannot be ridden: why, in the reader's words.
    Failed(String),
}

/// Makes the route of `path` ready on a thread of its own, as the season
/// has it (`look`); what it says comes on the channel. Dropping the
/// channel lets it finish for nothing. A file that is not read, or a
/// panic on the way, is kept for the player to report (`reports.rs`, the
/// panic by the log's hook) and said as a failure.
pub fn start(path: PathBuf, look: Look) -> Receiver<Event> {
    let (tx, rx) = mpsc::channel();
    let said = tx.clone();
    let work = move || {
        let route = match roads::read(&path) {
            Ok(route) => Arc::new(route),
            Err(why) => {
                tracing::warn!("route {}: {why}", path.display());
                let file = path
                    .file_name()
                    .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
                crate::reports::route_failed(&file, &why);
                let _ = tx.send(Event::Failed(why));
                return;
            }
        };
        let _ = tx.send(Event::Read {
            name: route.name.clone(),
            length_m: route.length,
            climb_m: route.climb,
            facts: crate::facts::of(&route),
            normals: route.normals.clone(),
        });
        let _ = tx.send(Event::Step(Step::Ground));
        let world = World::build_in(&route, true, look);
        let _ = tx.send(Event::Step(Step::Life));
        let mut movers = movers(&route);
        movers.retain(|mover| mover.in_season(look.season));
        // The fires that are out light the night.
        let mut world = world;
        world.nightscape.fires = movers
            .iter()
            .filter_map(|mover| match mover {
                Mover::Lake(Lake::Fire { at, .. }) => Some(*at),
                _ => None,
            })
            .collect();
        let _ = tx.send(Event::Step(Step::Traffic));
        let roadside = Roadside::of(&route);
        let network = Network::of(route.clone(), &roadside);
        let cars = cars(&network);
        let _ = tx.send(Event::Ready(Box::new(Ready {
            route,
            world,
            movers,
            network,
            cars,
        })));
    };
    let guarded = move || {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_err() {
            let _ = said.send(Event::Failed(t("loading.broke").to_string()));
        }
    };
    if let Err(e) = std::thread::Builder::new()
        .name("route".into())
        .spawn(guarded)
    {
        tracing::warn!("no thread to make a route ready: {e}");
    }
    rx
}

/// What the thread said since the last look. A thread that is gone
/// without saying it was ready, or that it failed (it panicked), is said
/// to have failed: the loading screen never waits for it.
pub fn drain(events: &Receiver<Event>) -> Vec<Event> {
    let mut said = Vec::new();
    loop {
        match events.try_recv() {
            Ok(event) => said.push(event),
            Err(mpsc::TryRecvError::Empty) => break,
            Err(mpsc::TryRecvError::Disconnected) => {
                let ended = said
                    .iter()
                    .any(|event| matches!(event, Event::Ready(_) | Event::Failed(_)));
                if !ended {
                    said.push(Event::Failed(t("loading.broke").to_string()));
                }
                break;
            }
        }
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_made_ready_step_by_step() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scripts/tests/village.route.json");
        let events: Vec<Event> = start(path, Look::default()).iter().collect();
        let steps: Vec<Step> = events
            .iter()
            .filter_map(|event| match event {
                Event::Step(step) => Some(*step),
                _ => None,
            })
            .collect();
        assert_eq!(steps, [Step::Ground, Step::Life, Step::Traffic]);
        assert!(matches!(events.first(), Some(Event::Read { .. })));
        let Some(Event::Ready(ready)) = events.last() else {
            panic!("not ready");
        };
        assert!(!ready.world.tiles.is_empty() && !ready.movers.is_empty());
        // The steps go forward.
        let shares: Vec<f32> = [
            Step::Reading,
            Step::Ground,
            Step::Life,
            Step::Traffic,
            Step::Placing,
        ]
        .map(Step::from)
        .to_vec();
        assert!(shares.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn a_route_made_ready_is_not_a_failure_once_its_thread_is_gone() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scripts/tests/village.route.json");
        let events = start(path, Look::default());
        // Looked at as the game does, until the route is ready: its thread
        // is gone by the last look (or about to be), which is no failure.
        let mut said = Vec::new();
        while !said
            .iter()
            .any(|event| matches!(event, Event::Ready(_) | Event::Failed(_)))
        {
            std::thread::sleep(std::time::Duration::from_millis(30));
            said.extend(drain(&events));
        }
        assert!(matches!(said.last(), Some(Event::Ready(_))));
        assert!(!said.iter().any(|event| matches!(event, Event::Failed(_))));
    }

    #[test]
    fn a_failure_said_is_said_once() {
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(Event::Failed("not a route".to_string()));
        drop(tx);
        assert!(matches!(drain(&rx).as_slice(), [Event::Failed(why)] if why == "not a route"));
    }

    #[test]
    fn a_thread_gone_without_a_word_has_failed() {
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(Event::Step(Step::Ground));
        drop(tx);
        let said = drain(&rx);
        assert!(matches!(
            said.as_slice(),
            [Event::Step(_), Event::Failed(_)]
        ));
        assert!(drain(&rx).iter().all(|e| matches!(e, Event::Failed(_))));
    }

    #[test]
    fn a_file_that_cannot_be_read_says_why() {
        let events: Vec<Event> =
            start(PathBuf::from("/nowhere/at/all.route.json"), Look::default())
                .iter()
                .collect();
        assert!(matches!(events.as_slice(), [Event::Failed(_)]));
    }
}
