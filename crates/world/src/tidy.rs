//! What a route file says that is not drawn as said.
//!
//! A wood knows nothing of the path that goes through it, nor a hedge of
//! the pond it runs into, nor either of the houses at their edge: files
//! made before the importer knew better hold trees on paths, in streams
//! and in the water, and in houses (and on railways: a file that says
//! where they are is one the importer kept them off already), and at the
//! mouths of tunnels, where the game opens the ground for their portals
//! (a trunk stood in the air in front of one, or rose through its stone
//! and its vault). They are taken out when a route is read, by the rule
//! the importer now applies itself (`scripts/import-route.py`, "trees
//! keep off the ways", "no tree at a tunnel's mouth"), which is a few
//! centimetres stricter: nothing is taken from a file it made. And the
//! decks of the other roads' bridges rest on the ground at their ends.
//!
//! Nor does a hedge know of the trees that grow in it: the surface model
//! says their tops where the hedge is, and files held "bushes" of 14 m
//! under the planes of an avenue (`bushes`).

use crate::near::{Houses, Line, Near, Rails, Ways};
use crate::{CLEAR_M, Cover, FOOTWAY_M, PARAPET_M, PoiKind, Route, Tree, Way};

/// Raises the ends of the other roads' bridges (a way with heights) to
/// the ground they rest on, where the file has them lower: from that end
/// up to the deck's highest point. The importer took the ground at an
/// end from the relief's pixels of five metres, which the steep side of
/// an embankment pulled down by metres: the deck ended in the bank, under
/// the road that goes on from it. A deck the ground at an end stands
/// above all of is left as said there (the file and the ground do not
/// agree on what it is).
pub(crate) fn decks(route: &mut Route) {
    let (grid, ways) = (&route.grid, &mut route.ways);
    for way in ways.iter_mut() {
        let Some(heights) = way.heights.as_mut() else {
            continue;
        };
        let count = heights.len();
        if count != way.points.len() || count < 2 {
            continue;
        }
        let (peak_at, peak) =
            heights
                .iter()
                .copied()
                .enumerate()
                .fold(
                    (0, f32::MIN),
                    |best, (k, h)| if h > best.1 { (k, h) } else { best },
                );
        for (end, from, to) in [(0, 0, peak_at), (count - 1, peak_at, count - 1)] {
            let [x, z] = way.points[end];
            let level = grid.height(x, z);
            if level > heights[end] && level <= peak {
                for height in &mut heights[from..=to] {
                    *height = height.max(level);
                }
            }
        }
    }
}

/// How far around its middle a tree stands at the height of a rider: a
/// trunk, or a bush down to the ground.
fn foot(tree: &Tree) -> f32 {
    match tree.3 {
        Tree::HEDGE => (0.45 * tree.2).clamp(1.2, 1.9),
        Tree::ORCHARD => 1.7,
        Tree::OLIVE => (0.5 * tree.2).min(2.0),
        _ => 0.6,
    }
}

/// How far from the middle of a way no tree stands: half its width and a
/// margin, wider beside a road than beside a path or a stream.
fn reach(way: &Way) -> f32 {
    way.width / 2.0
        + if matches!(way.kind, Way::ROAD | Way::MOTORWAY) {
            1.0
        } else {
            0.6
        }
}

/// Takes out of a route the trees that stand on a way, in a stream or in
/// the water, in a house (or against its wall), by its road on a bridge,
/// or at a tunnel's mouth (`Route::at_a_portal`), and moves back the
/// bushes that hang over its road.
pub(crate) fn trees(route: &mut Route) {
    let mut kept = Vec::with_capacity(route.trees.len());
    let mut species = Vec::with_capacity(route.species.len());
    {
        let (line, ways, rails) = (Line::of(route), Ways::of(route), Rails::of(route));
        let houses = Houses::of(&route.buildings);
        // A bridge: what stands under it stays.
        let on_a_way =
            |x: f32, z: f32| ways.within(x, z, |way| way.heights.is_none().then(|| reach(way)));
        let on_a_railway = |x: f32, z: f32| rails.near(x, z, 1.45);
        for (n, tree) in route.trees.iter().enumerate() {
            let mut tree = *tree;
            if route.at_a_portal(tree.0, tree.1, foot(&tree)) {
                continue;
            }
            if let Some((d, k, away)) = line.off(tree.0, tree.1) {
                // Where the road is on a bridge: its deck, and room beyond.
                let deck = route.surfaces[k].half_width() + FOOTWAY_M + PARAPET_M + CLEAR_M;
                if route.on_bridge(k) && d < deck {
                    continue;
                }
                let need = route.surfaces[k].half_width() + (0.3 + foot(&tree)).max(1.2);
                if d < need {
                    // A bush that would hang over the road: further back,
                    // where it is its whole width away. Where the road
                    // comes back on itself, that may be onto its other
                    // stretch.
                    tree.0 += away[0] * (need + 0.1 - d);
                    tree.1 += away[1] * (need + 0.1 - d);
                    if line.off(tree.0, tree.1).is_some_and(|(d, ..)| d < need) {
                        continue;
                    }
                }
            }
            // Nor in what is built that is no house: a wash house, a
            // monument.
            let in_a_monument = route.pois.iter().any(|poi| {
                let around = match poi.kind {
                    PoiKind::Lavoir => 4.2,
                    PoiKind::Memorial | PoiKind::Transformer | PoiKind::BusStop => 1.9,
                    PoiKind::Calvary | PoiKind::Statue => 1.3,
                    _ => return false,
                };
                (poi.x - tree.0).hypot(poi.z - tree.1) < around + foot(&tree) * 0.5
            });
            if in_a_monument
                || on_a_way(tree.0, tree.1)
                || on_a_railway(tree.0, tree.1)
                || houses.within(tree.0, tree.1, foot(&tree))
                || route.grid.cover_at(tree.0, tree.1) == Some(Cover::Water)
            {
                continue;
            }
            kept.push(tree);
            if let Some(said) = route.species.get(n) {
                species.push(*said);
            }
        }
    }
    route.trees = kept;
    route.species = species;
    bushes(route);
}

/// A road longer than this is a street with a car park beside it, not the
/// aisle of the car park.
const AISLE_MOST_M: f32 = 90.0;

/// Makes a car park's aisle of the short one-way street that runs along
/// it: the data draws a car park beside the lane that serves it, and a
/// kerb and a pavement stood between the lane and its bays.
pub(crate) fn aisles(route: &mut Route) {
    for way in &mut route.ways {
        let length: f32 = way
            .points
            .windows(2)
            .map(|pair| (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]))
            .sum();
        if way.kind == Way::ROAD
            && way.oneway != 0
            && way.heights.is_none()
            && !way.parking
            && length <= AISLE_MOST_M
            && route.car_parks.iter().any(|park| way.runs_by(park))
        {
            way.parking = true;
        }
    }
}

/// The tallest a hedge is, metres: what the file has taller is a row of
/// trees, the surface model having said their tops.
const HEDGE_MOST_M: f32 = 5.0;
/// Up to here a bush is undergrowth, and may grow under a tree.
const UNDERGROWTH_M: f32 = 3.0;

/// How far around its middle a tree's leaves go, about as the game draws
/// them.
fn crown(tree: &Tree) -> f32 {
    let height = tree.2;
    match tree.3 {
        Tree::HEDGE => (0.45 * height).clamp(1.2, 3.2),
        Tree::ORCHARD => 1.7,
        Tree::OLIVE => 0.5 * height,
        Tree::PINE => (0.42 * height).clamp(2.2, 5.5),
        Tree::CONIFER => (0.2 * height).clamp(1.6, 4.5),
        _ => (0.3 * height).clamp(2.0, 6.5),
    }
}

/// Makes of the hedges too tall to be one a row of trees, where no tree
/// stands already, and takes out the tall bushes under a tree or against
/// its leaves. The importer does the same (`bushes_and_trees`).
fn bushes(route: &mut Route) {
    let mut standing = Near::new();
    for tree in route.trees.iter().filter(|tree| tree.3 != Tree::HEDGE) {
        standing.add(tree.0, tree.1, (tree.0, tree.1, crown(tree)));
    }
    let clear = |standing: &Near<(f32, f32, f32)>, tree: &Tree, own: f32| {
        !standing
            .around(tree.0, tree.1)
            .any(|(x, z, leaves)| (x - tree.0).hypot(z - tree.1) < leaves + own)
    };
    let mut stays = vec![true; route.trees.len()];
    for (tree, stays) in route.trees.iter_mut().zip(&mut stays) {
        if tree.3 == Tree::HEDGE && tree.2 > HEDGE_MOST_M {
            tree.3 = Tree::BROADLEAF;
            let leaves = crown(tree);
            // The crowns of a row meet.
            *stays = clear(&standing, tree, leaves * 0.5);
            if *stays {
                standing.add(tree.0, tree.1, (tree.0, tree.1, leaves));
            }
        }
    }
    for (tree, stays) in route.trees.iter().zip(&mut stays) {
        if tree.3 == Tree::HEDGE && tree.2 > UNDERGROWTH_M {
            *stays = clear(&standing, tree, crown(tree));
        }
    }
    if route.species.len() == stays.len() {
        let mut each = stays.iter();
        route.species.retain(|_| *each.next().unwrap());
    }
    let mut each = stays.iter();
    route.trees.retain(|_| *each.next().unwrap());
}
