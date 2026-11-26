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
use crate::life::{Mover, Roadside, movers_saying};
use crate::route::{self as roads, World};
use crate::season::Look;
use crate::traffic::{Car, Network, cars};

/// How far a route is on its way to the screen: each thing the world is
/// made of, what lives in it, its traffic, said as it is made, so that a
/// large town's long wait is seen to go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    Reading,
    // Its world (`route::World::build_saying`), in the order it is made.
    Houses,
    Landmarks,
    StreetLamps,
    Ground,
    Undergrowth,
    Tunnels,
    Road,
    Ways,
    Bridges,
    Railways,
    Cemeteries,
    CarParks,
    Campsites,
    Walls,
    Waterworks,
    Fences,
    Pools,
    Roundabouts,
    Vines,
    Trees,
    PowerLines,
    Herds,
    Signs,
    Squares,
    Clouds,
    // What lives in it (`life::movers_saying`).
    Walkers,
    Animals,
    Water,
    Terraces,
    // Its traffic.
    Network,
    Cars,
    /// Into the engine, a piece at a time: the shell's part.
    Placing,
}

/// The steps in their order, each with how long it takes, about (tenths
/// of a second, as a large town takes them on a laptop's processor, a
/// tenth at least so that each moves the bar).
const STEPS: [(Step, f32); 33] = [
    (Step::Reading, 11.0),
    (Step::Houses, 4.0),
    (Step::Landmarks, 1.0),
    (Step::StreetLamps, 1.0),
    (Step::Ground, 3.5),
    (Step::Undergrowth, 5.0),
    (Step::Tunnels, 1.0),
    (Step::Road, 3.0),
    (Step::Ways, 28.0),
    (Step::Bridges, 1.0),
    (Step::Railways, 1.0),
    (Step::Cemeteries, 2.0),
    (Step::CarParks, 2.7),
    (Step::Campsites, 1.5),
    (Step::Walls, 1.0),
    (Step::Waterworks, 1.0),
    (Step::Fences, 1.0),
    (Step::Pools, 1.0),
    (Step::Roundabouts, 1.5),
    (Step::Vines, 1.0),
    (Step::Trees, 1.0),
    (Step::PowerLines, 1.0),
    (Step::Herds, 2.5),
    (Step::Signs, 8.0),
    (Step::Squares, 2.0),
    (Step::Clouds, 1.0),
    (Step::Walkers, 2.0),
    (Step::Animals, 1.0),
    (Step::Water, 1.0),
    (Step::Terraces, 8.0),
    (Step::Network, 5.0),
    (Step::Cars, 1.0),
    (Step::Placing, 0.0),
];

/// Where putting it on the screen starts, as a share of the whole wait.
const PLACING_FROM: f32 = 0.65;

impl Step {
    /// What the loading screen says of it.
    pub fn words(self) -> &'static str {
        t(match self {
            Self::Reading => "loading.reading",
            Self::Houses => "loading.houses",
            Self::Landmarks => "loading.landmarks",
            Self::StreetLamps => "loading.street_lamps",
            Self::Ground => "loading.ground",
            Self::Undergrowth => "loading.undergrowth",
            Self::Tunnels => "loading.tunnels",
            Self::Road => "loading.road",
            Self::Ways => "loading.ways",
            Self::Bridges => "loading.bridges",
            Self::Railways => "loading.railways",
            Self::Cemeteries => "loading.cemeteries",
            Self::CarParks => "loading.car_parks",
            Self::Campsites => "loading.campsites",
            Self::Walls => "loading.walls",
            Self::Waterworks => "loading.waterworks",
            Self::Fences => "loading.fences",
            Self::Pools => "loading.pools",
            Self::Roundabouts => "loading.roundabouts",
            Self::Vines => "loading.vines",
            Self::Trees => "loading.trees",
            Self::PowerLines => "loading.power_lines",
            Self::Herds => "loading.herds",
            Self::Signs => "loading.signs",
            Self::Squares => "loading.squares",
            Self::Clouds => "loading.clouds",
            Self::Walkers => "loading.walkers",
            Self::Animals => "loading.animals",
            Self::Water => "loading.water",
            Self::Terraces => "loading.terraces",
            Self::Network => "loading.network",
            Self::Cars => "loading.cars",
            Self::Placing => "loading.placing",
        })
    }

    /// Where it starts, as a share of the whole wait: what the thread
    /// makes as long as each step takes, then putting it on the screen.
    pub fn from(self) -> f32 {
        if self == Self::Placing {
            return PLACING_FROM;
        }
        let total: f32 = STEPS.iter().map(|(_, tenths)| tenths).sum();
        let before: f32 = STEPS
            .iter()
            .take_while(|(step, _)| *step != self)
            .map(|(_, tenths)| tenths)
            .sum();
        PLACING_FROM * before / total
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
        let mut say = |step: Step| {
            let _ = tx.send(Event::Step(step));
        };
        let world = World::build_saying(&route, true, look, &mut say);
        let mut movers = movers_saying(&route, &mut say);
        movers.retain(|mover| mover.in_season(look.season));
        // The fires that are out light the night.
        let mut world = world;
        world
            .nightscape
            .fires
            .extend(movers.iter().filter_map(|mover| match mover {
                Mover::Lake(Lake::Fire { at, .. }) => Some(*at),
                _ => None,
            }));
        say(Step::Network);
        let roadside = Roadside::of(&route);
        let network = Network::of(route.clone(), &roadside);
        say(Step::Cars);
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
        // Each of the thread's steps, once, in their order.
        let thread: Vec<Step> = STEPS
            .iter()
            .map(|(step, _)| *step)
            .filter(|step| !matches!(step, Step::Reading | Step::Placing))
            .collect();
        assert_eq!(steps, thread);
        assert!(matches!(events.first(), Some(Event::Read { .. })));
        let Some(Event::Ready(ready)) = events.last() else {
            panic!("not ready");
        };
        assert!(!ready.world.tiles.is_empty() && !ready.movers.is_empty());
        // The steps go forward, from nothing to the screen's part.
        let shares: Vec<f32> = STEPS.iter().map(|(step, _)| step.from()).collect();
        assert!(
            shares.windows(2).all(|pair| pair[0] < pair[1]),
            "{shares:?}"
        );
        assert_eq!(Step::Reading.from(), 0.0);
        assert_eq!(Step::Placing.from(), PLACING_FROM);
        // Each of them says something.
        for (step, _) in STEPS {
            assert!(!step.words().is_empty());
        }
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
        let _ = tx.send(Event::Step(Step::Houses));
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
