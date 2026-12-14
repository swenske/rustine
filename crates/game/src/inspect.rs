//! Looking a route over rather than riding it: the rider is set along the
//! road, played forward at a chosen pace or paused, moved by hand a few
//! metres or to any place of its profile. Its pace, whatever the slope:
//! 1× ([`ONE_X_KMH`]), or two, three or five times as fast. Round a
//! loop, it counts the laps as a ride does: one more each time the line
//! is crossed going on, one less going back. Nothing of it is kept, nobody
//! is met, and the trainer is left alone (`trainer::wish`, as in a demo).

use rustine_world::Route;

use crate::tr;

/// The paces it can play at: so many times [`ONE_X_KMH`].
pub const PACES: [u8; 4] = [1, 2, 3, 5];
/// The pace of 1×, whatever the slope, km/h.
pub const ONE_X_KMH: f32 = 30.0;
/// How far a step by hand goes, metres, and with Shift.
pub const STEP_M: f64 = 10.0;
pub const LONG_STEP_M: f64 = 100.0;

/// What is asked of an inspection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ask {
    /// Play, or pause.
    Toggle,
    Faster,
    Slower,
    /// That pace of [`PACES`], playing.
    Pace(usize),
    /// Forward (or back) so many metres.
    By(f64),
    /// To that share of the road, from 0 to 1.
    To(f64),
    /// A map of the world opened where the rider is (the game's to do:
    /// nothing moves).
    Map(Map),
    /// The place's coordinates copied, to paste elsewhere (the game's to
    /// do: nothing moves).
    Copy,
}

/// A map of the world, opened in the browser where the rider is paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Map {
    OpenStreetMap,
    /// Google Maps, a pin on the place.
    GoogleMaps,
    /// Google's Street View, looking along the road where it has one
    /// (its map there where it has none).
    StreetView,
    /// The map of the country's own mapping agency, whose data the
    /// importer took (`Place::agency`).
    Agency,
}

/// The mapping agency of a country the importer reads (`scripts/
/// import-route.py`, a class each), whose map shows what the route was
/// made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agency {
    /// The IGN, on cartes.gouv.fr (which took over from the Géoportail in
    /// 2026).
    France,
    /// The IGN of Spain, on its IBERPIX.
    Spain,
}

impl Agency {
    fn of(country: Option<&str>) -> Option<Self> {
        match country? {
            "FR" => Some(Self::France),
            "ES" => Some(Self::Spain),
            _ => None,
        }
    }
}

/// Where the rider is on Earth, and which way the road goes there: what
/// opens a map of the world at the place looked at. The game makes the
/// address itself from the route's file; nothing goes to the server.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub lat: f64,
    pub lon: f64,
    /// Clockwise from the north, degrees.
    pub heading_deg: f64,
    /// Whose map shows what the route was made of, in a country the
    /// importer reads.
    pub agency: Option<Agency>,
}

/// How far along the road its direction is read, metres.
const HEADING_OVER_M: f64 = 8.0;
/// The radius Web Mercator takes the Earth to have, metres.
const EARTH_M: f64 = 6_378_137.0;

impl Place {
    /// Where `at` metres along `route` is, on a road that is somewhere
    /// on Earth: none of Listenbourg's (the country on no map, its places
    /// made up), and none where its file does not say.
    pub fn on(route: &Route, at: f64) -> Option<Self> {
        if route.country.as_deref() == Some(rustine_world::LISTENBOURG) {
            return None;
        }
        let length = f64::from(route.length);
        let (from, to) = if route.closed || at + HEADING_OVER_M <= length {
            (at, at + HEADING_OVER_M)
        } else {
            (at - HEADING_OVER_M, at)
        };
        let (lat, lon) = route.position(at)?;
        let (a, b) = (route.position(from)?, route.position(to)?);
        // On so short a stretch, the Earth is flat.
        let north = b.0 - a.0;
        let east = (b.1 - a.1) * lat.to_radians().cos();
        let heading_deg = east.atan2(north).to_degrees().rem_euclid(360.0);
        Some(Self {
            lat,
            lon,
            heading_deg,
            agency: Agency::of(route.country.as_deref()),
        })
    }

    /// The maps that open there, in the order the bar shows them.
    pub fn maps(&self) -> Vec<Map> {
        let mut maps = vec![Map::OpenStreetMap, Map::GoogleMaps, Map::StreetView];
        if self.agency.is_some() {
            maps.push(Map::Agency);
        }
        maps
    }

    /// Its latitude and longitude, as maps read them pasted (to a tenth of
    /// a metre).
    pub fn coordinates(&self) -> String {
        format!("{:.6}, {:.6}", self.lat, self.lon)
    }

    /// The address of `map` there.
    pub fn url(&self, map: Map) -> String {
        let (lat, lon) = (self.lat, self.lon);
        match map {
            Map::OpenStreetMap => format!(
                "https://www.openstreetmap.org/?mlat={lat:.6}&mlon={lon:.6}#map=18/{lat:.6}/{lon:.6}"
            ),
            // Google's documented addresses (Maps URLs): a pin, a
            // panorama.
            Map::GoogleMaps => {
                format!("https://www.google.com/maps/search/?api=1&query={lat:.6},{lon:.6}")
            }
            Map::StreetView => format!(
                "https://www.google.com/maps/@?api=1&map_action=pano&viewpoint={lat:.6},{lon:.6}&heading={:.0}",
                self.heading_deg
            ),
            // What its permalinks read: the centre and a point marked,
            // longitude first.
            Map::Agency if self.agency == Some(Agency::France) => format!(
                "https://cartes.gouv.fr/explorer-les-cartes/?c={lon:.6},{lat:.6}&z=17&p={lon:.6},{lat:.6}&permalink=yes"
            ),
            // Its centre in Web Mercator's metres (it reads degrees as
            // metres).
            Map::Agency => {
                let x = lon.to_radians() * EARTH_M;
                let y = (std::f64::consts::FRAC_PI_4 + lat.to_radians() / 2.0)
                    .tan()
                    .ln()
                    * EARTH_M;
                format!("https://www.ign.es/iberpix?center={x:.0},{y:.0}&zoom=17&srs=EPSG:3857")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Inspection {
    pub playing: bool,
    pace: usize,
    laps: u32,
}

/// Where `at` metres is on a road `length` long: round a loop, between the
/// ends of a road that has ends.
fn on_the_road(at: f64, length: f64, closed: bool) -> f64 {
    if closed {
        at.rem_euclid(length.max(1.0))
    } else {
        at.clamp(0.0, (length - 0.5).max(0.0))
    }
}

impl Inspection {
    /// The laps done round a loop.
    pub fn laps(&self) -> u32 {
        self.laps
    }

    /// From `at` to `to` metres (not yet put on the road): round a loop,
    /// over its line one way or the other.
    fn going(&mut self, to: f64, length: f64, closed: bool) -> f64 {
        if closed {
            let turns = (to / length.max(1.0)).floor();
            if turns >= 1.0 {
                self.laps += turns as u32;
            } else if turns < 0.0 {
                self.laps = self.laps.saturating_sub((-turns) as u32);
            }
        }
        on_the_road(to, length, closed)
    }

    /// The pace taken, of [`PACES`].
    pub fn pace(&self) -> usize {
        self.pace
    }

    /// How fast it goes, m/s.
    pub fn speed_mps(&self) -> f32 {
        if self.playing {
            ONE_X_KMH / 3.6 * f32::from(PACES[self.pace])
        } else {
            0.0
        }
    }

    /// Takes in what was asked, with the rider `at` metres along a road
    /// `length` long: where the rider is now.
    pub fn ask(&mut self, ask: Ask, at: f64, length: f64, closed: bool) -> f64 {
        match ask {
            Ask::Toggle => self.playing = !self.playing,
            Ask::Faster => self.pace = (self.pace + 1).min(PACES.len() - 1),
            Ask::Slower => self.pace = self.pace.saturating_sub(1),
            Ask::Pace(pace) => {
                self.pace = pace.min(PACES.len() - 1);
                self.playing = true;
            }
            Ask::By(by) => return self.going(at + by, length, closed),
            Ask::To(share) => return on_the_road(share.clamp(0.0, 1.0) * length, length, closed),
            Ask::Map(_) | Ask::Copy => {}
        }
        at
    }

    /// Where the rider is `dt` seconds later, from `at` metres: playing,
    /// at its pace; at the end of a road that has ends, it stops there.
    pub fn advance(&mut self, at: f64, length: f64, closed: bool, dt: f32) -> f64 {
        if !self.playing {
            return at;
        }
        let next = self.going(at + f64::from(self.speed_mps() * dt), length, closed);
        if !closed && next >= length - 0.5 {
            self.playing = false;
        }
        next
    }
}

/// A pace's words, "2×".
pub fn pace_words(pace: usize) -> String {
    tr!("hud.inspect_pace", n = PACES[pace.min(PACES.len() - 1)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_opens_where_the_rider_is_on_a_road_somewhere_on_earth() {
        // A road going north, then one going east.
        let road = |geo: &str| {
            Route::parse(&format!(
                r#"{{"format":1,"name":"Tout droit","country":"FR","closed":false,"length":100,"climb":0,"base":0,
                    "line":[[0,0,0],[0,0,-100]],"geo":{geo},
                    "grid":{{"x0":0,"z0":0,"cell":4,"nx":1,"nz":1,"heights":"AAAAAAAAAAA=","cover":"AA==","detail":"AA=="}}}}"#
            ))
            .unwrap()
        };
        let north = road("[[48.5,2.25],[48.5009,2.25]]");
        let place = Place::on(&north, 50.0).unwrap();
        assert!((place.lat - 48.50045).abs() < 1e-7 && (place.lon - 2.25).abs() < 1e-9);
        assert!(place.heading_deg.abs() < 0.5 || place.heading_deg > 359.5);
        // At its very end, its direction is read behind.
        let east = road("[[48.5,2.25],[48.5,2.2514]]");
        let at_end = Place::on(&east, 99.9).unwrap();
        assert!(
            (at_end.heading_deg - 90.0).abs() < 0.5,
            "{}",
            at_end.heading_deg
        );
        assert_eq!(
            place.url(Map::OpenStreetMap),
            "https://www.openstreetmap.org/?mlat=48.500450&mlon=2.250000#map=18/48.500450/2.250000"
        );
        assert_eq!(
            at_end.url(Map::StreetView),
            "https://www.google.com/maps/@?api=1&map_action=pano&viewpoint=48.500000,2.251399&heading=90"
        );
        assert_eq!(
            place.url(Map::GoogleMaps),
            "https://www.google.com/maps/search/?api=1&query=48.500450,2.250000"
        );
        assert_eq!(place.coordinates(), "48.500450, 2.250000");
        // In France, the IGN's map, a point marked.
        assert_eq!(place.agency, Some(Agency::France));
        assert_eq!(
            place.maps(),
            [
                Map::OpenStreetMap,
                Map::GoogleMaps,
                Map::StreetView,
                Map::Agency
            ]
        );
        assert_eq!(
            place.url(Map::Agency),
            "https://cartes.gouv.fr/explorer-les-cartes/?c=2.250000,48.500450&z=17&p=2.250000,48.500450&permalink=yes"
        );
        // In Spain, its IGN's: Madrid's Kilómetro Cero, where IBERPIX
        // opened (2026-12-14).
        let sol = Place {
            lat: 40.4169,
            lon: -3.7035,
            heading_deg: 0.0,
            agency: Agency::of(Some("ES")),
        };
        assert_eq!(
            sol.url(Map::Agency),
            "https://www.ign.es/iberpix?center=-412272,4926711&zoom=17&srs=EPSG:3857"
        );
        // Elsewhere, the world's maps only.
        let away = Place {
            agency: Agency::of(Some("IT")),
            ..sol
        };
        assert_eq!(away.maps().len(), 3);
        // A real route the importer wrote: somewhere in France.
        let village =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let place = Place::on(&village, 300.0).unwrap();
        assert!((41.0..51.5).contains(&place.lat) && (-5.5..10.0).contains(&place.lon));
        // None in Listenbourg, the country on no map, whose places are
        // made up.
        let col = Route::parse(&rustine_world::listenbourg::col_du_lurenberg()).unwrap();
        assert!(col.position(100.0).is_some());
        assert_eq!(Place::on(&col, 100.0), None);
        // A map asked moves nothing.
        let mut look = Inspection::default();
        assert_eq!(
            look.ask(Ask::Map(Map::StreetView), 42.0, 100.0, false),
            42.0
        );
        assert_eq!(look.ask(Ask::Copy, 42.0, 100.0, false), 42.0);
        assert!(!look.playing);
    }

    #[test]
    fn it_plays_at_its_pace_and_stops_at_the_end_of_a_road() {
        let mut look = Inspection::default();
        // Paused at first: nothing moves.
        assert_eq!(look.advance(100.0, 1000.0, false, 1.0), 100.0);
        look.ask(Ask::Toggle, 100.0, 1000.0, false);
        // 1×: 30 km/h, 8.33 m a second, whatever the slope.
        let at = look.advance(100.0, 1000.0, false, 1.0);
        assert!((at - 108.333).abs() < 0.01, "{at}");
        look.ask(Ask::Faster, at, 1000.0, false);
        assert!((look.speed_mps() - 60.0 / 3.6).abs() < 1e-4);
        // A pace taken from the bar plays.
        look.ask(Ask::Toggle, at, 1000.0, false);
        look.ask(Ask::Pace(3), at, 1000.0, false);
        assert!(look.playing);
        assert!((look.speed_mps() - 150.0 / 3.6).abs() < 1e-4);
        assert_eq!(pace_words(look.pace()), "5×");
        // The end of a road with ends: there, and paused.
        assert!(look.advance(990.0, 1000.0, false, 10.0) < 1000.0);
        assert!(!look.playing);
        // Round a loop.
        look.ask(Ask::Pace(0), 0.0, 1000.0, true);
        let round = look.advance(990.0, 1000.0, true, 2.0);
        assert!((round - 6.667).abs() < 0.01, "{round}");
    }

    #[test]
    fn it_goes_where_it_is_asked() {
        let mut look = Inspection::default();
        assert_eq!(look.ask(Ask::By(STEP_M), 100.0, 1000.0, false), 110.0);
        assert_eq!(look.ask(Ask::By(-LONG_STEP_M), 50.0, 1000.0, false), 0.0);
        assert_eq!(look.ask(Ask::By(-LONG_STEP_M), 50.0, 1000.0, true), 950.0);
        assert_eq!(look.ask(Ask::To(0.25), 0.0, 1000.0, false), 250.0);
        // The paces end somewhere.
        for _ in 0..10 {
            look.ask(Ask::Slower, 0.0, 1000.0, false);
        }
        assert_eq!(look.pace(), 0);
        for _ in 0..10 {
            look.ask(Ask::Faster, 0.0, 1000.0, false);
        }
        assert_eq!(look.pace(), PACES.len() - 1);
        assert!(!look.playing);
    }

    #[test]
    fn round_a_loop_it_counts_the_laps() {
        let mut look = Inspection::default();
        look.ask(Ask::Toggle, 0.0, 1000.0, true);
        // Over the line in two seconds, twice.
        let at = look.advance(990.0, 1000.0, true, 2.0);
        assert_eq!(look.laps(), 1);
        let at = look.advance(at + 990.0, 1000.0, true, 2.0);
        assert_eq!(look.laps(), 2);
        // Back over the line by hand, then on again.
        let at = look.ask(Ask::By(-LONG_STEP_M), at, 1000.0, true);
        assert_eq!(look.laps(), 1);
        look.ask(Ask::By(LONG_STEP_M), at, 1000.0, true);
        assert_eq!(look.laps(), 2);
        // Never fewer than none; a road with ends has none.
        let mut back = Inspection::default();
        back.ask(Ask::By(-LONG_STEP_M), 50.0, 1000.0, true);
        assert_eq!(back.laps(), 0);
        back.ask(Ask::By(LONG_STEP_M), 950.0, 1000.0, false);
        assert_eq!(back.laps(), 0);
    }
}
