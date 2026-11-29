//! What the menus show of a route besides its name: its profile, its
//! steepest climb, what is off the asphalt (`rustine_world::Overview`),
//! read from its file on a thread of its own and kept; and how long it
//! takes a rider who keeps a given power.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver};

use rustine_sim::Rider;
use rustine_world::{Overview, Route};
use tracing::warn;

use crate::config::DEFAULT_WEIGHT_KG;
use crate::ride::BIKE_KG;
use crate::route::Found;

/// Points of an overview: as many as a profile in a list has room for.
pub const POINTS: usize = 240;
/// The power a route's time is told at: watts a kilo.
pub const ESTIMATE_W_PER_KG: f32 = 2.5;
/// How fast a descent is ridden, at most, m/s (54 km/h).
const DOWNHILL_MPS: f32 = 15.0;
/// How slowly a wall is climbed, at least, m/s.
const CRAWL_MPS: f32 = 1.5;
/// How much of a route off the asphalt makes it a gravel one.
pub const GRAVEL_SHARE: f32 = 0.2;

/// What a route is ridden on: asphalt, or mostly so; or stones and earth
/// for a good part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ground {
    Road,
    Gravel,
}

impl Ground {
    /// A route with `unpaved` of it (0 to 1) off the asphalt.
    pub fn of_share(unpaved: f32) -> Self {
        if unpaved >= GRAVEL_SHARE {
            Ground::Gravel
        } else {
            Ground::Road
        }
    }

    /// A route's, from its overview.
    pub fn of(overview: &Overview) -> Self {
        Self::of_share(overview.unpaved_m / overview.length.max(1.0))
    }
}

/// A route's overview, as far as it is known.
#[derive(Debug, Clone, PartialEq)]
pub enum Known {
    /// Being read.
    Reading,
    Read(Overview),
    /// The file could not be read: nothing to show but its name.
    Failed,
}

/// The overviews of the routes listed, read on a thread and kept. A file
/// is read again when its length changes (a shared route replaced).
#[derive(Default)]
pub struct Overviews {
    known: HashMap<PathBuf, (f32, Known)>,
    coming: Option<Mutex<Receiver<(PathBuf, f32, Known)>>>,
}

impl Overviews {
    /// Starts reading those of `found` that are not known yet, one after
    /// the other on a thread.
    pub fn want(&mut self, found: &[Found]) {
        let wanted: Vec<(PathBuf, f32)> = found
            .iter()
            .filter(|f| {
                self.known
                    .get(&f.path)
                    .is_none_or(|(length, _)| *length != f.length_m)
            })
            .map(|f| (f.path.clone(), f.length_m))
            .collect();
        if wanted.is_empty() {
            return;
        }
        for (path, length) in &wanted {
            self.known.insert(path.clone(), (*length, Known::Reading));
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for (path, length) in wanted {
                let read = std::fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|json| Route::overview(&json, POINTS));
                let known = match read {
                    Ok(overview) => Known::Read(overview),
                    Err(e) => {
                        warn!("overview of {}: {e}", path.display());
                        Known::Failed
                    }
                };
                if tx.send((path, length, known)).is_err() {
                    return;
                }
            }
        });
        // Those asked before are still on their way: they come too.
        let before = self.coming.take();
        self.coming = Some(Mutex::new(rx));
        if let Some(before) = before
            && let Ok(before) = before.into_inner()
        {
            for (path, length, known) in before.try_iter() {
                self.keep(path, length, known);
            }
        }
    }

    fn keep(&mut self, path: PathBuf, length: f32, known: Known) {
        // A file listed again with another length meanwhile is read
        // again: what came of the old one is not its.
        if self.known.get(&path).is_some_and(|(l, _)| *l == length) {
            self.known.insert(path, (length, known));
        }
    }

    /// Takes in what the thread read; says whether anything came.
    pub fn receive(&mut self) -> bool {
        let came: Vec<(PathBuf, f32, Known)> = self
            .coming
            .as_ref()
            .and_then(|rx| rx.lock().ok().map(|rx| rx.try_iter().collect()))
            .unwrap_or_default();
        let any = !came.is_empty();
        for (path, length, known) in came {
            self.keep(path, length, known);
        }
        any
    }

    /// What is known of a route of the list.
    pub fn of(&self, found: &Found) -> &Known {
        match self.known.get(&found.path) {
            Some((length, known)) if *length == found.length_m => known,
            _ => &Known::Reading,
        }
    }

    /// What a route of the list is ridden on: its file said when it was
    /// listed; a server's says once its overview is read.
    pub fn ground(&self, found: &Found) -> Option<Ground> {
        match (found.unpaved, self.of(found)) {
            (Some(unpaved), _) => Some(Ground::of_share(unpaved)),
            (None, Known::Read(overview)) => Some(Ground::of(overview)),
            (None, _) => None,
        }
    }

    /// How many are read: what the menus are built again for.
    pub fn read(&self) -> usize {
        self.known
            .values()
            .filter(|(_, known)| !matches!(known, Known::Reading))
            .count()
    }

    /// Puts an overview in, as if read: for the screens shown without
    /// routes on the disk (`--preview`).
    pub fn put(&mut self, found: &Found, overview: Overview) {
        self.known
            .insert(found.path.clone(), (found.length_m, Known::Read(overview)));
    }
}

/// How long a rider of `weight_kg` (none: the weight assumed) takes over
/// a route keeping [`ESTIMATE_W_PER_KG`]: from one point of its overview
/// to the next at the speed that power holds on that grade and that
/// surface. Seconds.
pub fn estimate_s(overview: &Overview, weight_kg: Option<f32>) -> f32 {
    overview
        .points
        .windows(2)
        .map(|pair| {
            let ((d0, h0, surface), (d1, h1, _)) = (pair[0], pair[1]);
            let run = d1 - d0;
            if run <= 0.0 {
                return 0.0;
            }
            run / pace_mps(weight_kg, (h1 - h0) / run, surface)
        })
        .sum()
}

/// How fast a rider of `weight_kg` (none: the weight assumed) rides a
/// road of `grade` and `surface` at the power a route's time is told at:
/// a descent at most at 54 km/h, a wall at least at a walker's pace. m/s.
pub fn pace_mps(weight_kg: Option<f32>, grade: f32, surface: rustine_world::Surface) -> f32 {
    let weight = weight_kg.unwrap_or(DEFAULT_WEIGHT_KG);
    let rider = Rider {
        mass_kg: weight + BIKE_KG,
        crr: surface.rolling(),
        ..Rider::default()
    };
    rider
        .steady_speed_mps(ESTIMATE_W_PER_KG * weight, grade, DOWNHILL_MPS)
        .max(CRAWL_MPS)
}

/// The profile of a route that is nobody's, for the screens shown
/// without routes on the disk (`--preview`): hills as high as it climbs,
/// and stones on one in two.
#[cfg(debug_assertions)]
pub fn preview(found: &Found) -> Overview {
    use rustine_world::Surface;
    let seed = found.name.len() as f32;
    let points: Vec<(f32, f32, Surface)> = (0..POINTS)
        .map(|k| {
            let x = k as f32 / (POINTS - 1) as f32;
            let hills = (x * (5.0 + seed % 3.0)).sin() + 0.4 * (x * (17.0 + seed)).sin();
            let surface = if found.name.len() % 2 == 1 && (0.55..0.75).contains(&x) {
                Surface::Gravel
            } else {
                Surface::Paved
            };
            (
                x * found.length_m,
                120.0 + found.climb_m * 0.25 * hills,
                surface,
            )
        })
        .collect();
    let unpaved_m = if found.name.len() % 2 == 1 {
        0.2 * found.length_m
    } else {
        0.0
    };
    // A loop that wanders, as long as the route.
    let radius = found.length_m / std::f32::consts::TAU;
    let plan = (0..POINTS)
        .map(|k| {
            let a = k as f32 / (POINTS - 1) as f32 * std::f32::consts::TAU;
            let wobble = 1.0 + 0.25 * (a * (2.0 + seed % 3.0)).sin();
            [
                radius * wobble * a.cos() * 1.3,
                radius * wobble * a.sin() * (0.8 + 0.1 * (seed % 4.0)),
            ]
        })
        .collect();
    Overview {
        length: found.length_m,
        climb: found.climb_m,
        closed: false,
        points,
        plan,
        max_grade: 0.02 + found.climb_m / found.length_m.max(1.0) * 4.0,
        unpaved_m,
        normals: None,
    }
}

#[cfg(test)]
mod tests {
    use rustine_world::Surface;

    use super::*;

    fn flat(length: f32, surface: Surface) -> Overview {
        Overview {
            length,
            climb: 0.0,
            closed: false,
            points: (0..=10)
                .map(|k| (length * k as f32 / 10.0, 100.0, surface))
                .collect(),
            plan: (0..=10).map(|k| [length * k as f32 / 10.0, 0.0]).collect(),
            max_grade: 0.0,
            unpaved_m: 0.0,
            normals: None,
        }
    }

    #[test]
    fn a_flat_road_is_ridden_at_the_speed_of_the_power() {
        // 30 km at 187.5 W: a little over 34 km/h, about 53 minutes.
        let s = estimate_s(&flat(30_000.0, Surface::Paved), None);
        assert!((3000.0..3300.0).contains(&s), "{s} s");
        // Stones are slower, and a heavier rider keeps more power: on the
        // flat, a little faster.
        assert!(estimate_s(&flat(30_000.0, Surface::Gravel), None) > s);
        assert!(estimate_s(&flat(30_000.0, Surface::Paved), Some(90.0)) < s);
    }

    #[test]
    fn a_route_off_the_asphalt_for_a_fifth_of_it_is_a_gravel_one() {
        assert_eq!(Ground::of_share(0.0), Ground::Road);
        assert_eq!(Ground::of_share(0.15), Ground::Road);
        assert_eq!(Ground::of_share(0.2), Ground::Gravel);
        let mut stones = flat(1000.0, Surface::Gravel);
        stones.unpaved_m = 600.0;
        assert_eq!(Ground::of(&stones), Ground::Gravel);
        assert_eq!(Ground::of(&flat(1000.0, Surface::Paved)), Ground::Road);
    }

    #[test]
    fn a_climb_takes_longer_than_the_flat() {
        let mut hill = flat(10_000.0, Surface::Paved);
        for (k, point) in hill.points.iter_mut().enumerate() {
            point.1 = 100.0 + 60.0 * k as f32;
        }
        let up = estimate_s(&hill, Some(70.0));
        let level = estimate_s(&flat(10_000.0, Surface::Paved), Some(70.0));
        // 6 % at 175 W: about 12 km/h, three times as long.
        assert!(up > 2.5 * level, "{up} s up, {level} s on the flat");
    }

    #[test]
    fn overviews_come_from_a_thread_and_go_with_the_file_s_length() {
        let dir = std::env::temp_dir().join(format!("rustine-overviews-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("village.route.json");
        let village = include_str!("../../../scripts/tests/village.route.json");
        std::fs::write(&path, village).unwrap();
        let summary = Route::summary(village).unwrap();
        let found = Found {
            path: path.clone(),
            unpaved: Some(summary.unpaved()),
            name: summary.name,
            length_m: summary.length,
            climb_m: summary.climb,
            country: summary.country,
            author: None,
        };
        let mut overviews = Overviews::default();
        overviews.want(std::slice::from_ref(&found));
        assert_eq!(overviews.of(&found), &Known::Reading);
        let started = std::time::Instant::now();
        while overviews.read() == 0 && started.elapsed().as_secs() < 20 {
            overviews.receive();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let Known::Read(overview) = overviews.of(&found) else {
            panic!("{:?}", overviews.of(&found));
        };
        assert_eq!(overview.length, found.length_m);
        assert!(overview.points.len() > 2);
        // Asked again: nothing to read.
        overviews.want(std::slice::from_ref(&found));
        assert!(matches!(overviews.of(&found), Known::Read(_)));
        // The same file, listed with another length: read again.
        let longer = Found {
            length_m: found.length_m + 1.0,
            ..found
        };
        assert_eq!(overviews.of(&longer), &Known::Reading);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
