//! A GPX track, as a player proposes it for a route: its points (a
//! track's, else a route's), how long it is and the name it gives
//! itself. Only read to say what it is: the route is made from it by the
//! importer (`scripts/import-route.py`), out of the game.

/// What a GPX file holds, in short.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// Its name, when it gives one.
    pub name: Option<String>,
    /// How many points it has.
    pub points: usize,
    /// How long it is along its points, metres.
    pub length_m: f64,
    /// Its first point: latitude and longitude, degrees.
    pub start: (f64, f64),
}

/// The radius of the Earth, as GPS sees it on average, metres.
const EARTH_M: f64 = 6_371_008.8;

/// The distance between two points, metres (on a sphere: close enough
/// for a few kilometres at a time).
fn between(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (lat_a, lat_b) = (a.0.to_radians(), b.0.to_radians());
    let d_lat = lat_b - lat_a;
    let d_lon = (b.1 - a.1).to_radians();
    let h = (d_lat / 2.0).sin().powi(2) + lat_a.cos() * lat_b.cos() * (d_lon / 2.0).sin().powi(2);
    2.0 * EARTH_M * h.sqrt().asin()
}

/// Reads a GPX file: its track's points, or its route's when it has no
/// track; an error, in English, when it is not one or has no way in it.
pub fn read(text: &str) -> Result<Track, String> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        ..roxmltree::ParsingOptions::default()
    };
    let document = roxmltree::Document::parse_with_options(text, options)
        .map_err(|e| format!("not XML: {e}"))?;
    let root = document.root_element();
    if root.tag_name().name() != "gpx" {
        return Err("not a GPX file".to_string());
    }
    let point = |node: roxmltree::Node| -> Option<(f64, f64)> {
        let lat: f64 = node.attribute("lat")?.trim().parse().ok()?;
        let lon: f64 = node.attribute("lon")?.trim().parse().ok()?;
        ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some((lat, lon))
    };
    let of = |kind: &str| -> Vec<(f64, f64)> {
        root.descendants()
            .filter(|node| node.is_element() && node.tag_name().name() == kind)
            .filter_map(point)
            .collect()
    };
    let mut points = of("trkpt");
    if points.is_empty() {
        points = of("rtept");
    }
    let (Some(first), true) = (points.first().copied(), points.len() >= 2) else {
        return Err("no track in it".to_string());
    };
    let length_m = points
        .windows(2)
        .map(|pair| between(pair[0], pair[1]))
        .sum();
    // The name of its track, else of its route, else of the file.
    let name = ["trk", "rte", "metadata"].iter().find_map(|parent| {
        root.children()
            .filter(|node| node.tag_name().name() == *parent)
            .flat_map(|node| node.children())
            .find(|node| node.tag_name().name() == "name")
            .and_then(|node| node.text())
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
    });
    Ok(Track {
        name,
        points: points.len(),
        length_m,
        start: first,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACK: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1">
  <metadata><name>Fichier</name></metadata>
  <trk>
    <name> Tour du lac </name>
    <trkseg>
      <trkpt lat="45.0000" lon="6.0000"><ele>400</ele></trkpt>
      <trkpt lat="45.0090" lon="6.0000"><ele>410</ele></trkpt>
      <trkpt lat="45.0090" lon="6.0127"><ele>405</ele></trkpt>
    </trkseg>
  </trk>
</gpx>"#;

    #[test]
    fn a_track_says_its_name_its_points_and_its_length() {
        let track = read(TRACK).unwrap();
        assert_eq!(track.name.as_deref(), Some("Tour du lac"));
        assert_eq!(track.points, 3);
        assert_eq!(track.start, (45.0, 6.0));
        // A kilometre north, then a kilometre east.
        assert!((track.length_m - 2000.0).abs() < 5.0, "{}", track.length_m);
    }

    #[test]
    fn a_route_does_when_there_is_no_track() {
        let route = r#"<gpx version="1.1" creator="x"><rte><name>Col</name>
            <rtept lat="45" lon="6"/><rtept lat="45.01" lon="6"/></rte></gpx>"#;
        let track = read(route).unwrap();
        assert_eq!((track.name.as_deref(), track.points), (Some("Col"), 2));
    }

    #[test]
    fn what_is_not_a_track_is_refused() {
        for junk in [
            "not xml at all",
            r#"{"format": 1}"#,
            r#"<kml><Placemark/></kml>"#,
            r#"<gpx version="1.1"><trk><trkseg><trkpt lat="45" lon="6"/></trkseg></trk></gpx>"#,
            r#"<gpx version="1.1"><trk><trkseg><trkpt lat="95" lon="6"/><trkpt lat="91" lon="6"/></trkseg></trk></gpx>"#,
            r#"<!DOCTYPE gpx [<!ENTITY x "y">]><gpx version="1.1"/>"#,
        ] {
            assert!(read(junk).is_err(), "{junk}");
        }
    }
}
