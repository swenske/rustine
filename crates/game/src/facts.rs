//! What the loading screen tells of a route while it gets ready: three
//! lines of what it holds, counted once it is read (`prepare.rs`): what
//! stands along it, then what is most its own of its col, its bridges and
//! tunnels, what is off the asphalt, the cycle routes it follows, what a
//! village keeps of its past, where to stop for a coffee; and, under
//! them, what the weather is like there in the month of the ride
//! (`climate`).

use rustine_world::{BridgeStyle, Normals, PoiKind, Route, Surface};

use crate::i18n::{t, whole};
use crate::{tr, trn};

/// As many lines as the screen shows.
pub const LINES: usize = 3;

/// What it says of `route`, a line each, at most [`LINES`].
pub fn of(route: &Route) -> Vec<String> {
    let mut lines = Vec::new();
    let (built, trees) = (route.buildings.len(), route.trees.len());
    if built >= 20 && trees >= 20 {
        lines.push(tr!(
            "loading.fact_world",
            built = whole(built as f64),
            trees = whole(trees as f64)
        ));
    }
    let kind = |kind: PoiKind| route.pois.iter().filter(move |poi| poi.kind == kind);
    if let Some(col) = kind(PoiKind::Col).find_map(|poi| poi.name.as_ref().map(|n| (n, poi))) {
        lines.push(match col.1.number {
            Some(m) => tr!("loading.fact_col", name = col.0, m = whole(f64::from(m))),
            None => col.0.clone(),
        });
    }
    let mut crossings = Vec::new();
    let bridges = route.bridges.len();
    let stone = route
        .bridges
        .iter()
        .filter(|bridge| bridge.style == BridgeStyle::Arches)
        .count();
    if bridges > 0 {
        crossings.push(if stone > 0 {
            trn!("loading.fact_bridges_stone", bridges, stone = stone)
        } else {
            trn!("loading.fact_bridges", bridges)
        });
    }
    if !route.tunnels.is_empty() {
        crossings.push(trn!("loading.fact_tunnels", route.tunnels.len()));
    }
    if !crossings.is_empty() {
        lines.push(crossings.join(" · "));
    }
    let points = route.surfaces.len().max(1);
    let unpaved = route
        .surfaces
        .iter()
        .filter(|surface| **surface != Surface::Paved)
        .count();
    let share = (100 * unpaved / points) as u32;
    if share >= 5 {
        lines.push(tr!("loading.fact_unpaved", pct = share));
    }
    let mut cycling: Vec<&str> = kind(PoiKind::CycleRoute)
        .filter_map(|poi| poi.name.as_deref())
        .collect();
    cycling.sort_unstable();
    cycling.dedup();
    if !cycling.is_empty() {
        let names = cycling.join(", ");
        lines.push(trn!("loading.fact_cycle", cycling.len(), names = names));
    }
    let past: Vec<String> = [
        (PoiKind::Lavoir, "loading.fact_lavoirs"),
        (PoiKind::Calvary, "loading.fact_calvaries"),
        (PoiKind::Memorial, "loading.fact_memorials"),
    ]
    .into_iter()
    .filter_map(|(what, key)| {
        let n = kind(what).count();
        (n > 0).then(|| crate::i18n::count(key, n as u64, &[]))
    })
    .collect();
    if !past.is_empty() {
        lines.push(past.join(", "));
    }
    let stops = [
        PoiKind::Cafe,
        PoiKind::Restaurant,
        PoiKind::Bar,
        PoiKind::Bakery,
        PoiKind::Shop,
    ]
    .into_iter()
    .map(|what| kind(what).count())
    .sum::<usize>();
    if stops > 0 {
        lines.push(trn!("loading.fact_stops", stops));
    }
    lines.truncate(LINES);
    lines
}

/// What the weather is like where the route is in a month, 1 to 12, as
/// its normals say: its days' lows and highs (else its mean) and its days
/// of rain.
pub fn climate(normals: &Normals, month: u32) -> Option<String> {
    let (mean, rain) = normals.month(month)?;
    let name = t(crate::menus::rides::MONTHS.get(month as usize - 1)?);
    let degrees = |c: f32| format!("{}", c.round() as i32);
    let days = rain.round().max(0.0) as u64;
    Some(match normals.range(month) {
        Some((low, high)) => trn!(
            "loading.fact_climate",
            days,
            month = name,
            low = degrees(low),
            high = degrees(high)
        ),
        None => trn!(
            "loading.fact_climate_mean",
            days,
            month = name,
            mean = degrees(mean)
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_says_what_it_holds_in_three_lines() {
        let village =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let said = of(&village);
        assert!(!said.is_empty() && said.len() <= LINES, "{said:?}");
        // Its ravine's bridge, before what is further down the list.
        assert!(said.iter().any(|line| line.contains("pont")), "{said:?}");
        let col = Route::parse(&rustine_world::listenbourg::col_du_lurenberg()).unwrap();
        let said = of(&col);
        assert!(
            said.iter()
                .any(|line| line == "Col du Lurenberg, 1\u{a0}616 m"),
            "{said:?}"
        );
    }

    #[test]
    fn the_climate_of_the_month_in_a_line() {
        let village =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let mut normals = village.normals.clone().expect("the village's normals");
        let july = climate(&normals, 7).unwrap();
        let (low, high) = normals.range(7).unwrap();
        assert_eq!(
            july,
            format!(
                "En juillet : {} à {} °C, 7 jours de pluie",
                low.round(),
                high.round()
            )
        );
        normals.low.clear();
        let mean = normals.month(7).unwrap().0.round();
        assert_eq!(
            climate(&normals, 7).unwrap(),
            format!("En juillet : {mean} °C en moyenne, 7 jours de pluie")
        );
        assert!(climate(&normals, 13).is_none());
    }
}
