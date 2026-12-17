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

use crate::near::{Houses, Line, Rails, Ways};
use crate::{CLEAR_M, Cover, FOOTWAY_M, PARAPET_M, Route, Tree, Way};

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
            if on_a_way(tree.0, tree.1)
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
}
