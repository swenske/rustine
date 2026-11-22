//! The photo mode of a route looked over (`inspect.rs`): the ride paused
//! and, if the player likes, the world standing still; the camera free
//! around a point it looks at (turned with the mouse, nearer or further
//! with the wheel, the point moved with the arrows), through a lens of a
//! chosen focal length and aperture, which focuses on that point (or as
//! far as it is told) and blurs what is nearer and further as a lens of
//! that aperture would; the hour, the weather and the season of the
//! picture, how the rider stands in it (`Posture`) and which way it
//! faces; and the picture
//! taken, as large as the screen or larger, with
//! nothing over it. The game shell (`crates/godot`'s `photo.rs`) draws its
//! panel, moves the camera and takes the picture.

use glam::{Vec2, Vec3};

use crate::clock::{Shown, local_offset_s, shown};
use crate::rider::Stance;
use crate::season::Season;
use crate::weather::Kind;

/// The focal lengths of the lens, millimetres on a full frame.
pub const FOCALS_MM: [f32; 12] = [
    14.0, 18.0, 24.0, 28.0, 35.0, 50.0, 70.0, 85.0, 105.0, 135.0, 200.0, 300.0,
];
/// The apertures, as f-numbers.
pub const APERTURES: [f32; 9] = [1.4, 2.0, 2.8, 4.0, 5.6, 8.0, 11.0, 16.0, 22.0];
/// The aperture a photo starts with: the game's own soft depth.
pub const FIRST_APERTURE: usize = 4;
/// The sizes of a picture: so many times the window, each way.
pub const SIZES: [u32; 3] = [1, 2, 3];
/// The size a photo starts with.
pub const FIRST_SIZE: usize = 1;
/// How high a full frame is, mm (its field of view, from a focal length),
/// and the largest blur still sharp on it.
const FRAME_MM: f32 = 24.0;
const CONFUSION_MM: f32 = 0.03;
/// How near the camera goes to what it looks at, and how far.
pub const NEAREST_M: f32 = 0.6;
pub const FURTHEST_M: f32 = 600.0;
/// How far the exposure goes either way, in stops.
pub const EXPOSURE_EV: f32 = 2.0;
/// How low and how high the camera looks from, radians: from below the
/// horizon (where the ground lets it) to straight down, nearly.
const LOWEST: f32 = -1.2;
const HIGHEST: f32 = 1.52;
/// How far a pixel of mouse turns the camera, radians.
const TURN_PER_PIXEL: f32 = 0.005;
/// How much nearer a notch of the wheel goes.
const NOTCH: f32 = 0.88;
/// How far above the ground the camera stays, metres.
pub const ABOVE_GROUND_M: f32 = 0.25;

/// What the player asks of the photo mode: by a key, the mouse, or its
/// panel.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// In or out of the photo mode.
    Toggle,
    /// Everything over the picture shown, or hidden.
    Hud,
    /// The thirds of the picture drawn over it, or not.
    Grid,
    /// The rider in the picture, or not.
    Rider,
    /// How the rider stands in it.
    Posture(Posture),
    /// Which way the rider faces: turned so many degrees on the spot, to
    /// its right, from the way it faced.
    Face(f32),
    /// The world standing still, or going on.
    Still,
    /// The camera back where it started.
    Reset,
    /// The picture taken.
    Take,
    /// The folder the pictures go to, opened.
    Folder,
    /// The aperture: one of `APERTURES`, or none (everything sharp).
    Aperture(Option<usize>),
    /// A wider aperture (-1) or a narrower one (+1).
    Stop(i32),
    /// The focal length: one of `FOCALS_MM`.
    Focal(usize),
    /// Where the lens focuses: on what the camera looks at (none), or
    /// so far, metres.
    Focus(Option<f32>),
    /// The exposure, in stops either way.
    Exposure(f32),
    /// The size of the picture: one of `SIZES`.
    Size(usize),
    /// The hour, 0 to 24.
    Hour(f32),
    Weather(Kind),
    Season(Season),
    /// The camera turned round its pivot, as by the mouse dragged so many
    /// pixels across and down.
    Turn(f32, f32),
    /// Nearer by so many notches of the wheel (further, negative).
    Zoom(f32),
    /// A longer lens (+1) or a shorter one (-1).
    Lens(i32),
    /// The pivot moved so far right, ahead and up, metres.
    Slide(f32, f32, f32),
}

/// How the rider is in the picture: as it was when the photo mode began
/// (riding: as if still riding; stopped: a foot on the ground), or as
/// chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Posture {
    #[default]
    AsItWas,
    FootDown,
    Seated,
    Dancing,
    /// Standing, holding the bike.
    Beside,
    /// Standing, the bike held up at arm's length.
    Overhead,
}

/// The postures, as the panel offers them.
pub const POSTURES: [Posture; 6] = [
    Posture::AsItWas,
    Posture::FootDown,
    Posture::Seated,
    Posture::Dancing,
    Posture::Beside,
    Posture::Overhead,
];

impl Posture {
    /// The rider's stance, how far its foot is down (`rider::ease_stand`)
    /// and how far it leans into the bend: from how far they were when
    /// the photo mode began. Only a rider on its pedals leans so.
    pub fn rider(self, stand: f32, lean: f32) -> (Stance, f32, f32) {
        match self {
            Posture::AsItWas => (Stance::Seated, stand, lean),
            Posture::FootDown => (Stance::Seated, 1.0, 0.0),
            Posture::Seated => (Stance::Seated, 0.0, lean),
            Posture::Dancing => (Stance::Dancing, 0.0, lean),
            Posture::Beside => (Stance::Beside, 0.0, 0.0),
            Posture::Overhead => (Stance::Overhead, 0.0, 0.0),
        }
    }
}

/// An angle the rider is turned by, degrees, from -180 to 180.
fn facing(deg: f32) -> f32 {
    if deg.is_finite() {
        180.0 - (180.0 - deg).rem_euclid(360.0)
    } else {
        0.0
    }
}

/// How a lens of that aperture blurs: sharp from `near` to `far` metres
/// (always sharp beyond, when `far` is none), blurring fully over `near_fade`
/// metres nearer and `far_fade` further, as much as `amount` (Godot's
/// share of the picture).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Depth {
    pub near: f32,
    pub near_fade: f32,
    pub far: Option<f32>,
    pub far_fade: f32,
    pub amount: f32,
}

/// The photo mode, while it is on.
#[derive(Debug, Clone, PartialEq)]
pub struct Photo {
    /// What the camera turns around and looks at.
    pub pivot: Vec3,
    /// Where the camera is from it: its bearing (radians, round the
    /// vertical), how high (radians above the horizontal), how far.
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub focal_mm: f32,
    /// One of `APERTURES`; none: everything sharp.
    pub aperture: Option<usize>,
    /// Where the lens focuses, metres; none: on the pivot.
    pub focus_m: Option<f32>,
    /// The exposure, stops.
    pub exposure: f32,
    /// What is shown over the picture: the panel, the grid if asked.
    pub hud: bool,
    pub grid: bool,
    pub rider: bool,
    pub posture: Posture,
    /// How far the rider is turned on the spot, degrees (-180 to 180),
    /// to its right from the way it faced when the mode began.
    pub facing_deg: f32,
    /// The world stands still: no time passes, nothing moves.
    pub still: bool,
    /// One of `SIZES`.
    pub size: usize,
    /// Where it started, for `Ask::Reset`.
    start: (Vec3, f32, f32, f32, f32),
}

impl Photo {
    /// The photo mode from the camera as it was: at `eye`, looking at
    /// `pivot`, its field of view `fov_deg` high, through the focal length
    /// of `FOCALS_MM` nearest to it (the game's 45 degrees, 29 mm, are
    /// 28 mm).
    pub fn from_view(eye: Vec3, pivot: Vec3, fov_deg: f32) -> Self {
        let (yaw, pitch, distance) = bearing(eye - pivot);
        let focal_mm = FOCALS_MM[nearest_focal(focal_of(fov_deg))];
        Self {
            pivot,
            yaw,
            pitch,
            distance,
            focal_mm,
            aperture: Some(FIRST_APERTURE),
            focus_m: None,
            exposure: 0.0,
            hud: true,
            grid: false,
            rider: true,
            posture: Posture::AsItWas,
            facing_deg: 0.0,
            still: true,
            size: FIRST_SIZE,
            start: (pivot, yaw, pitch, distance, focal_mm),
        }
    }

    /// Where the camera is.
    pub fn eye(&self) -> Vec3 {
        self.pivot + direction(self.yaw, self.pitch) * self.distance
    }

    /// Where the camera is, kept above the ground there.
    pub fn eye_over(&self, ground: impl Fn(f32, f32) -> f32) -> Vec3 {
        let eye = self.eye();
        eye.with_y(eye.y.max(ground(eye.x, eye.z) + ABOVE_GROUND_M))
    }

    /// Its field of view, degrees, from top to bottom.
    pub fn fov_deg(&self) -> f32 {
        fov_of(self.focal_mm)
    }

    /// The mouse dragged so many pixels across and down: the camera goes
    /// round the pivot, and up or down.
    pub fn turn(&mut self, across: f32, down: f32) {
        self.yaw += across * TURN_PER_PIXEL;
        self.pitch = (self.pitch + down * TURN_PER_PIXEL).clamp(LOWEST, HIGHEST);
    }

    /// The wheel turned so many notches (towards the screen: nearer).
    pub fn zoom(&mut self, notches: f32) {
        self.distance = (self.distance * NOTCH.powf(notches)).clamp(NEAREST_M, FURTHEST_M);
    }

    /// A longer (+1) or shorter (-1) lens, among `FOCALS_MM`.
    pub fn lens(&mut self, by: i32) {
        let now = FOCALS_MM
            .iter()
            .position(|f| *f >= self.focal_mm - 0.5)
            .unwrap_or(FOCALS_MM.len() - 1) as i32;
        let next = if by > 0 && FOCALS_MM[now as usize] > self.focal_mm + 0.5 {
            now
        } else {
            now + by
        };
        self.focal_mm = FOCALS_MM[next.clamp(0, FOCALS_MM.len() as i32 - 1) as usize];
    }

    /// The pivot moved so far to the right of the picture, so far into
    /// it (on the level) and up, metres.
    pub fn slide(&mut self, right: f32, ahead: f32, up: f32) {
        let into = -Vec2::new(self.yaw.cos(), self.yaw.sin());
        let side = Vec2::new(-into.y, into.x);
        let on_ground = side * right + into * ahead;
        self.pivot += Vec3::new(on_ground.x, up, on_ground.y);
    }

    /// How fast the arrows move the pivot, metres a second: the further
    /// the camera, the faster.
    pub fn pace(&self) -> f32 {
        (self.distance * 0.8).clamp(1.5, 60.0)
    }

    /// The camera back where it started.
    pub fn reset(&mut self) {
        (
            self.pivot,
            self.yaw,
            self.pitch,
            self.distance,
            self.focal_mm,
        ) = self.start;
    }

    /// A wider aperture (-1) or a narrower one (+1): from none, the
    /// widest or the narrowest.
    pub fn stop(&mut self, by: i32) {
        let last = APERTURES.len() as i32 - 1;
        self.aperture = Some(match self.aperture {
            Some(at) => (at as i32 + by).clamp(0, last) as usize,
            None if by < 0 => 0,
            None => last as usize,
        });
    }

    /// Takes in what is asked of the camera, the lens and what is shown;
    /// what is the shell's (to leave, the picture, its folder, the hour,
    /// the weather, the season) comes back.
    pub fn ask(&mut self, ask: Ask) -> Option<Ask> {
        match ask {
            Ask::Hud => self.hud = !self.hud,
            Ask::Grid => self.grid = !self.grid,
            Ask::Rider => self.rider = !self.rider,
            Ask::Posture(posture) => self.posture = posture,
            Ask::Face(deg) => self.facing_deg = facing(deg),
            Ask::Still => self.still = !self.still,
            Ask::Reset => self.reset(),
            Ask::Aperture(at) => self.aperture = at.filter(|at| *at < APERTURES.len()),
            Ask::Stop(by) => self.stop(by),
            Ask::Focal(at) => {
                if let Some(focal) = FOCALS_MM.get(at) {
                    self.focal_mm = *focal;
                }
            }
            // A focus below nothing: from the pivot's, by hand.
            Ask::Focus(focus) => {
                self.focus_m = focus.map(|m| {
                    if m < 0.0 {
                        self.distance
                    } else {
                        m.clamp(0.2, 2000.0)
                    }
                })
            }
            Ask::Exposure(ev) => self.exposure = ev.clamp(-EXPOSURE_EV, EXPOSURE_EV),
            Ask::Size(at) => self.size = at.min(SIZES.len() - 1),
            Ask::Turn(across, down) => self.turn(across, down),
            Ask::Zoom(notches) => self.zoom(notches),
            Ask::Lens(by) => self.lens(by),
            Ask::Slide(right, ahead, up) => self.slide(right, ahead, up),
            other => return Some(other),
        }
        None
    }

    /// How far the lens focuses, metres.
    pub fn focus_distance(&self) -> f32 {
        self.focus_m.unwrap_or(self.distance).max(0.2)
    }

    /// How the lens blurs; none with no aperture.
    pub fn depth(&self) -> Option<Depth> {
        let n = APERTURES[self.aperture?];
        Some(depth_of(self.focal_mm, n, self.focus_distance()))
    }

    /// How much more light than the game's the picture takes.
    pub fn exposure_factor(&self) -> f32 {
        2f32.powf(self.exposure.clamp(-EXPOSURE_EV, EXPOSURE_EV))
    }

    /// How large the picture is, from a window so large.
    pub fn picture_size(&self, window: (u32, u32)) -> (u32, u32) {
        let times = SIZES[self.size.min(SIZES.len() - 1)];
        // No side larger than a texture may be.
        let largest = window.0.max(window.1).max(1) * times;
        let fit = (16_384.0 / largest as f32).min(1.0);
        (
            ((window.0 * times) as f32 * fit) as u32,
            ((window.1 * times) as f32 * fit) as u32,
        )
    }
}

/// How a lens of `focal_mm` at f/`n` focused at `focus_m` blurs (the
/// thin lens, on a full frame).
pub fn depth_of(focal_mm: f32, n: f32, focus_m: f32) -> Depth {
    let f = focal_mm;
    let s = focus_m * 1000.0;
    let hyperfocal = f * f / (n * CONFUSION_MM) + f;
    let near = s * (hyperfocal - f) / (hyperfocal + s - 2.0 * f) / 1000.0;
    let far = (s < hyperfocal - f).then(|| s * (hyperfocal - f) / (hyperfocal - s) / 1000.0);
    // The wider the lens's opening, the more it blurs.
    let amount = (f / n / 150.0).clamp(0.01, 0.3);
    Depth {
        near,
        near_fade: (near * 0.6).max(0.05),
        far,
        far_fade: far.map_or(1.0, |far| (far - focus_m).max(0.5) * 1.5),
        amount,
    }
}

/// The focal length that sees so much from top to bottom, degrees.
pub fn focal_of(fov_deg: f32) -> f32 {
    FRAME_MM / 2.0 / (fov_deg.to_radians() / 2.0).tan()
}

/// What a focal length sees from top to bottom, degrees.
pub fn fov_of(focal_mm: f32) -> f32 {
    2.0 * (FRAME_MM / 2.0 / focal_mm).atan().to_degrees()
}

/// Which of `FOCALS_MM` is nearest to `focal_mm`.
fn nearest_focal(focal_mm: f32) -> usize {
    (0..FOCALS_MM.len())
        .min_by(|a, b| {
            (FOCALS_MM[*a] - focal_mm)
                .abs()
                .total_cmp(&(FOCALS_MM[*b] - focal_mm).abs())
        })
        .unwrap_or(0)
}

/// The way from the pivot to the camera, as its bearing, height and
/// length.
fn bearing(from_pivot: Vec3) -> (f32, f32, f32) {
    let distance = from_pivot.length().clamp(NEAREST_M, FURTHEST_M);
    let unit = from_pivot.normalize_or(Vec3::new(-1.0, 0.3, 0.0));
    let pitch = unit.y.clamp(-1.0, 1.0).asin().clamp(LOWEST, HIGHEST);
    let yaw = unit.z.atan2(unit.x);
    (yaw, pitch, distance)
}

/// The unit vector of a bearing and a height.
fn direction(yaw: f32, pitch: f32) -> Vec3 {
    Vec3::new(
        pitch.cos() * yaw.cos(),
        pitch.sin(),
        pitch.cos() * yaw.sin(),
    )
}

/// The name of a picture of a route taken at a Unix time, this computer's
/// clock: what the route is called, then when.
pub fn file_name(route: &str, unix: i64) -> String {
    let Shown {
        year,
        month,
        day,
        hour,
        minute,
    } = shown(unix, local_offset_s(unix));
    let second = unix.rem_euclid(60);
    let mut name: String = route
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-");
    if name.is_empty() {
        name = "Rustine".to_string();
    }
    format!("{name} {year:04}-{month:02}-{day:02} {hour:02}.{minute:02}.{second:02}.png")
}

/// What `--photo` asks, in order (`;` between): `turn=across,down`,
/// `zoom=notches`, `slide=right,ahead,up`, `focal=mm`, `aperture=f` or
/// `none`, `focus=m` or `auto`, `exposure=ev`, `size=times`, `hour=h`,
/// `weather=fine|hazy|overcast|fog|rain|snow`,
/// `season=spring|summer|autumn|winter`,
/// `posture=now|foot|seated|dancing|beside|overhead`, `face=degrees`
/// (to the rider's right), and `hud`, `grid`,
/// `rider`,
/// `still`, `reset`, `take`: a picture made without a person at the
/// keys.
pub fn script(text: &str) -> Result<Vec<Ask>, String> {
    let numbers = |value: &str| -> Result<Vec<f32>, String> {
        value
            .split(',')
            .map(|n| {
                n.trim()
                    .parse::<f32>()
                    .map_err(|_| format!("not a number: {n}"))
            })
            .collect()
    };
    let one = |value: &str| -> Result<f32, String> {
        numbers(value)?
            .first()
            .copied()
            .ok_or_else(|| format!("no number in {value}"))
    };
    let mut asks = Vec::new();
    for item in text
        .split(';')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        let (name, value) = item.split_once('=').unwrap_or((item, ""));
        asks.push(match name {
            "turn" => match numbers(value)?[..] {
                [across, down] => Ask::Turn(across, down),
                _ => return Err(format!("turn=across,down: {item}")),
            },
            "zoom" => Ask::Zoom(one(value)?),
            "slide" => match numbers(value)?[..] {
                [right, ahead, up] => Ask::Slide(right, ahead, up),
                _ => return Err(format!("slide=right,ahead,up: {item}")),
            },
            "focal" => Ask::Focal(nearest_focal(one(value)?)),
            "aperture" if value == "none" => Ask::Aperture(None),
            "aperture" => {
                let n = one(value)?;
                Ask::Aperture((0..APERTURES.len()).min_by(|a, b| {
                    (APERTURES[*a] - n)
                        .abs()
                        .total_cmp(&(APERTURES[*b] - n).abs())
                }))
            }
            "focus" if value == "auto" => Ask::Focus(None),
            "focus" => Ask::Focus(Some(one(value)?)),
            "exposure" => Ask::Exposure(one(value)?),
            "size" => {
                let times = one(value)? as u32;
                Ask::Size(SIZES.iter().position(|s| *s == times).unwrap_or(FIRST_SIZE))
            }
            "hour" => Ask::Hour(one(value)?),
            "weather" => Ask::Weather(match value {
                "fine" => Kind::Fine,
                "hazy" => Kind::Hazy,
                "overcast" => Kind::Overcast,
                "fog" => Kind::Fog,
                "rain" => Kind::Rain,
                "snow" => Kind::Snow,
                _ => return Err(format!("no such weather: {value}")),
            }),
            "season" => Ask::Season(match value {
                "spring" => Season::Spring,
                "summer" => Season::Summer,
                "autumn" => Season::Autumn,
                "winter" => Season::Winter,
                _ => return Err(format!("no such season: {value}")),
            }),
            "posture" => Ask::Posture(match value {
                "now" => Posture::AsItWas,
                "foot" => Posture::FootDown,
                "seated" => Posture::Seated,
                "dancing" => Posture::Dancing,
                "beside" => Posture::Beside,
                "overhead" => Posture::Overhead,
                _ => return Err(format!("no such posture: {value}")),
            }),
            "face" => Ask::Face(one(value)?),
            "hud" => Ask::Hud,
            "grid" => Ask::Grid,
            "rider" => Ask::Rider,
            "still" => Ask::Still,
            "reset" => Ask::Reset,
            "take" => Ask::Take,
            _ => return Err(format!("not understood: {item}")),
        });
    }
    Ok(asks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_goes_to_the_camera_or_back_to_the_shell() {
        let mut photo = Photo::from_view(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, 50.0);
        assert_eq!(photo.ask(Ask::Hud), None);
        assert!(!photo.hud);
        assert_eq!(photo.ask(Ask::Focal(7)), None);
        assert_eq!(photo.focal_mm, 85.0);
        assert_eq!(photo.ask(Ask::Focus(Some(-1.0))), None);
        assert_eq!(photo.focus_m, Some(10.0));
        assert_eq!(photo.ask(Ask::Exposure(9.0)), None);
        assert_eq!(photo.exposure, EXPOSURE_EV);
        assert_eq!(photo.ask(Ask::Posture(Posture::Overhead)), None);
        assert_eq!(photo.posture, Posture::Overhead);
        assert_eq!(photo.ask(Ask::Face(90.0)), None);
        assert_eq!(photo.facing_deg, 90.0);
        for back in [
            Ask::Take,
            Ask::Toggle,
            Ask::Hour(19.5),
            Ask::Weather(Kind::Fog),
        ] {
            assert_eq!(photo.ask(back.clone()), Some(back));
        }
        let asks = script("turn=200,40; zoom=2; focal=85; aperture=2.8; focus=auto; hour=19.5; weather=fog; season=winter; size=3; hud; take").unwrap();
        assert_eq!(asks.len(), 11);
        assert_eq!(asks[3], Ask::Aperture(Some(2)));
        assert_eq!(asks[8], Ask::Size(2));
        assert!(script("weather=sunny").is_err());
        assert_eq!(
            script("posture=dancing").unwrap(),
            [Ask::Posture(Posture::Dancing)]
        );
        assert!(script("posture=lying").is_err());
        assert_eq!(script("face=-45").unwrap(), [Ask::Face(-45.0)]);
        assert!(script("turn=1").is_err());
    }

    #[test]
    fn the_rider_stays_as_it_was_or_as_chosen() {
        // Riding into a bend when the photo mode began: so it stays,
        // unless it is to stand.
        let (stand, lean) = (0.0, 0.3);
        assert_eq!(
            Posture::AsItWas.rider(stand, lean),
            (Stance::Seated, 0.0, 0.3)
        );
        assert_eq!(
            Posture::Dancing.rider(stand, lean),
            (Stance::Dancing, 0.0, 0.3)
        );
        assert_eq!(
            Posture::FootDown.rider(stand, lean),
            (Stance::Seated, 1.0, 0.0)
        );
        assert_eq!(
            Posture::Beside.rider(stand, lean),
            (Stance::Beside, 0.0, 0.0)
        );
        // Stopped: a foot down, unless it is to ride.
        assert_eq!(Posture::AsItWas.rider(1.0, 0.0), (Stance::Seated, 1.0, 0.0));
        assert_eq!(Posture::Seated.rider(1.0, 0.0), (Stance::Seated, 0.0, 0.0));
        assert_eq!(POSTURES.len(), 6);
    }

    #[test]
    fn the_rider_turns_on_the_spot_either_way_half_round_at_most() {
        let mut photo = Photo::from_view(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, 50.0);
        assert_eq!(photo.facing_deg, 0.0);
        for (asked, turned) in [
            (30.0, 30.0),
            (-120.0, -120.0),
            (180.0, 180.0),
            (270.0, -90.0),
            (-200.0, 160.0),
            (720.0, 0.0),
            (f32::NAN, 0.0),
        ] {
            photo.ask(Ask::Face(asked));
            assert!(
                (photo.facing_deg - turned).abs() < 1e-3,
                "{asked} -> {}",
                photo.facing_deg
            );
        }
        // Turning it leaves the camera where it was.
        photo.ask(Ask::Face(90.0));
        assert!(photo.eye().distance(Vec3::new(0.0, 0.0, 10.0)) < 1e-3);
        photo.ask(Ask::Reset);
        assert_eq!(photo.facing_deg, 90.0);
    }

    #[test]
    fn the_camera_starts_where_it_was_and_goes_round_its_pivot() {
        let (eye, pivot) = (Vec3::new(0.0, 4.4, -8.5), Vec3::new(0.0, 0.9, 0.0));
        let mut photo = Photo::from_view(eye, pivot, 45.0);
        assert!(photo.eye().distance(eye) < 1e-3, "{}", photo.eye());
        // Through the list's 28 mm, nearly the game's 45 degrees.
        assert!((photo.fov_deg() - 45.0).abs() < 1.5, "{}", photo.fov_deg());
        // Round it, as far from it.
        photo.turn(300.0, 0.0);
        assert!((photo.eye().distance(pivot) - eye.distance(pivot)).abs() < 1e-3);
        assert!(photo.eye().distance(eye) > 3.0);
        // Never over the top nor under it.
        photo.turn(0.0, 10_000.0);
        assert!(photo.pitch <= HIGHEST);
        photo.turn(0.0, -20_000.0);
        assert!(photo.pitch >= LOWEST);
        // Kept above the ground.
        let over = photo.eye_over(|_, _| 3.0);
        assert!(over.y >= 3.0 + ABOVE_GROUND_M - 1e-4);
        // Nearer with the wheel, within bounds.
        photo.zoom(100.0);
        assert_eq!(photo.distance, NEAREST_M);
        photo.zoom(-1000.0);
        assert_eq!(photo.distance, FURTHEST_M);
        // Back where it started.
        photo.reset();
        assert!(photo.eye().distance(eye) < 1e-3);
    }

    #[test]
    fn the_arrows_move_the_pivot_across_and_into_the_picture() {
        // The camera south of the pivot (+z), looking north (-z).
        let mut photo = Photo::from_view(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, 50.0);
        photo.slide(2.0, 0.0, 0.0);
        // Right of a camera looking north is east (+x).
        assert!(
            (photo.pivot - Vec3::new(2.0, 0.0, 0.0)).length() < 1e-4,
            "{}",
            photo.pivot
        );
        photo.slide(0.0, 3.0, 1.0);
        assert!(
            (photo.pivot - Vec3::new(2.0, 1.0, -3.0)).length() < 1e-4,
            "{}",
            photo.pivot
        );
        // The camera goes with it.
        assert!((photo.eye() - Vec3::new(2.0, 1.0, 7.0)).length() < 1e-3);
    }

    #[test]
    fn a_lens_goes_through_its_focal_lengths() {
        let mut photo = Photo::from_view(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, 60.0);
        // 60 degrees high: about 21 mm, nearer 18 than 24.
        assert_eq!(photo.focal_mm, 18.0);
        photo.lens(1);
        assert_eq!(photo.focal_mm, 24.0);
        photo.lens(1);
        assert_eq!(photo.focal_mm, 28.0);
        photo.lens(-2);
        assert_eq!(photo.focal_mm, 18.0);
        // A length off the list goes to the next one either way.
        photo.focal_mm = 20.8;
        photo.lens(1);
        assert_eq!(photo.focal_mm, 24.0);
        photo.focal_mm = 20.8;
        photo.lens(-1);
        assert_eq!(photo.focal_mm, 18.0);
        for _ in 0..20 {
            photo.lens(1);
        }
        assert_eq!(photo.focal_mm, 300.0);
        assert!(photo.fov_deg() < 5.0);
    }

    #[test]
    fn the_mode_opens_on_a_focal_length_of_its_list() {
        // The game's camera, 45 degrees high (29 mm): its list shows 28,
        // and the reset comes back to it.
        let mut photo = Photo::from_view(Vec3::new(0.0, 2.0, 8.0), Vec3::ZERO, 45.0);
        assert_eq!(photo.focal_mm, 28.0);
        photo.lens(1);
        assert_eq!(photo.focal_mm, 35.0);
        photo.reset();
        assert_eq!(photo.focal_mm, 28.0);
    }

    #[test]
    fn a_wider_aperture_blurs_more_and_keeps_less_sharp() {
        let wide = depth_of(50.0, 1.4, 5.0);
        let narrow = depth_of(50.0, 11.0, 5.0);
        assert!(wide.amount > narrow.amount);
        assert!(wide.near > narrow.near && wide.near < 5.0);
        let (wide_far, narrow_far) = (wide.far.unwrap(), narrow.far.unwrap());
        assert!(wide_far < narrow_far && wide_far > 5.0);
        // Focused beyond its hyperfocal distance (7.6 m at f/11), sharp to
        // the horizon.
        assert!(depth_of(50.0, 11.0, 10.0).far.is_none());
        // A wide lens at f/16 focused beyond its hyperfocal distance:
        // sharp to the horizon.
        let deep = depth_of(14.0, 16.0, 10.0);
        assert!(deep.far.is_none() && deep.near < 1.0);
        // A long lens at f/2.8 on a rider 15 m away: a few metres sharp.
        let portrait = depth_of(200.0, 2.8, 15.0);
        let sharp = portrait.far.unwrap() - portrait.near;
        assert!(sharp > 0.2 && sharp < 1.0, "{sharp}");
        // From the photo: none without an aperture, the pivot focused.
        let mut photo = Photo::from_view(Vec3::new(0.0, 0.0, 12.0), Vec3::ZERO, 40.0);
        assert!(photo.depth().is_some());
        assert!((photo.focus_distance() - 12.0).abs() < 1e-3);
        photo.aperture = None;
        assert!(photo.depth().is_none());
        photo.stop(-1);
        assert_eq!(photo.aperture, Some(0));
        photo.stop(-1);
        assert_eq!(photo.aperture, Some(0));
        photo.stop(3);
        assert_eq!(photo.aperture, Some(3));
    }

    #[test]
    fn a_picture_is_larger_than_the_window_within_what_a_texture_takes() {
        let mut photo = Photo::from_view(Vec3::new(0.0, 0.0, 12.0), Vec3::ZERO, 40.0);
        assert_eq!(photo.picture_size((2560, 1600)), (5120, 3200));
        photo.size = 2;
        assert_eq!(photo.picture_size((1600, 900)), (4800, 2700));
        assert!(photo.picture_size((7680, 4320)).0 <= 16_384);
        assert!((photo.exposure_factor() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_picture_is_named_by_its_route_and_when() {
        let name = file_name("Vallée de la Viosne", 1_763_600_000);
        assert!(name.starts_with("Vallée-de-la-Viosne 20"), "{name}");
        assert!(name.ends_with(".png"));
        assert!(file_name("", 0).starts_with("Rustine "));
        assert!(!file_name("a/b:c", 0).contains(['/', ':']));
    }
}
