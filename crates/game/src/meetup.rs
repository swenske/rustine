//! A ride with friends as the game rides it (`rustine_net::meetups`):
//! gone to from the home page a little before its hour, on its road among
//! this computer's, with those who ride it.
//!
//! Its riders set off together: who is there before its hour is held at
//! the line, the legs turning and the bike still, until it strikes
//! ([`Riding::held_for`]); the ride's clock starts then. Who comes later
//! sets off at once: beside one of its riders who is on the road, where
//! the server says one is ([`beside`], as `crate::join` carries a rider
//! to a friend), else from the line.
//!
//! Where its host ticked it, they stay together: each game draws its own
//! rider towards the others of the meetup who ride nearby
//! ([`pull_mps`]), back when ahead of them and on when behind, whatever the
//! legs; as every game does the same, they ride as one group at about the
//! pace of its middle. This is the one place where the game's speed does
//! not come from the power alone (the owner's choice of 2026-12-24): a
//! ride so ridden says so (`Recorder::together`), and makes no time on a
//! board.

use rustine_net::meetups::{Answer, Meetup};
use rustine_net::ride::{route_room, track_room};
use rustine_net::social::RidingNow;

use crate::clock;
use crate::i18n::t;
use crate::join::Place;
use crate::menus::rides::day_of;
use crate::route::Found;
use crate::tr;

/// Riders further than this from the rider, metres, are not of the
/// group: nobody is drawn towards who dropped off, nor waits for them.
pub const REACH_M: f32 = 250.0;
/// How much of what is between the rider and the middle of the others is
/// closed a second: two riders whose legs make 2 m/s of difference ride
/// 4 m apart (seen with two games on 2026-12-24: 8 m at a quarter, a
/// little far for riding together).
const CLOSES_PER_S: f32 = 0.5;
/// How fast the rider is drawn at most, m/s: a push one feels, not a jump.
const FASTEST_MPS: f32 = 3.0;
/// Within this, metres, the group is together: nobody is drawn.
const TOGETHER_M: f32 = 1.5;
/// The legs have to turn this hard, watts, for a rider to be drawn on:
/// who stops is not carried.
pub const PEDALLING_W: f32 = 30.0;

/// The meetup a ride is, as the game needs it while riding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Riding {
    pub id: i64,
    /// When it sets off: Unix time.
    pub starts_at: i64,
    /// Whether its riders stay together.
    pub together: bool,
    /// The user names of the others: its host and its guests, but the
    /// player.
    pub riders: Vec<String>,
}

impl Riding {
    /// The ride `meetup` is for the player whose user name is `me`.
    pub fn of(meetup: &Meetup, me: &str) -> Self {
        let riders = std::iter::once(&meetup.host)
            .chain(meetup.guests.iter().map(|guest| &guest.rider))
            .map(|rider| rider.username.clone())
            .filter(|username| username != me)
            .collect();
        Self {
            id: meetup.id,
            starts_at: meetup.starts_at,
            together: meetup.together,
            riders,
        }
    }

    /// How long the rider is still held at the line, at `now` (Unix
    /// time), seconds: none once it has set off.
    pub fn held_for(&self, now: i64) -> Option<i64> {
        (now < self.starts_at).then(|| self.starts_at - now)
    }
}

/// As many meetups as the home page lists: the next ones.
pub const SHOWN: usize = 3;

/// What the home page offers of a meetup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// Asked along, and nothing said yet: yes or no.
    Answer,
    /// It is time: to go there.
    Go,
    /// The rider goes, when it is time.
    Going,
    /// This computer does not have its road.
    Missing,
}

/// The meetups the home page lists, the next first: those the player
/// goes to or has yet to answer (one declined is the phone's to come
/// back on).
pub fn listed(meetups: &[Meetup]) -> impl Iterator<Item = &Meetup> {
    meetups
        .iter()
        .filter(|meetup| meetup.going() || meetup.answer == Some(Answer::Invited))
        .take(SHOWN)
}

/// What the home page offers of `meetup` at `now` (Unix time), this
/// computer having its road (`here`) or not.
pub fn offer(meetup: &Meetup, here: bool, now: i64) -> Offer {
    if !meetup.going() {
        Offer::Answer
    } else if !here {
        Offer::Missing
    } else if meetup.open(now) {
        Offer::Go
    } else {
        Offer::Going
    }
}

/// Who to set off beside when coming to a meetup after its hour: the
/// first of its riders the server says ride it now, among those the
/// player follows (`riding`). None before its hour, when all set off
/// from the line, or while nobody is on its road.
pub fn beside<'a>(meetup: &Meetup, riding: &'a [RidingNow], now: i64) -> Option<&'a RidingNow> {
    if now < meetup.starts_at {
        return None;
    }
    let track = track_room();
    riding.iter().find(|one| {
        one.room.as_deref().unwrap_or(&track) == meetup.room
            && (one.rider.username == meetup.host.username
                || meetup
                    .guests
                    .iter()
                    .any(|guest| guest.rider.username == one.rider.username))
    })
}

/// Where a meetup is among this computer's roads: the track, or the
/// route whose room is its own; elsewhere, there is nowhere to go.
pub fn place_of<'a>(meetup: &Meetup, found: &'a [Found]) -> Place<'a> {
    if meetup.room == track_room() {
        return Place::Velodrome;
    }
    found
        .iter()
        .find(|route| route_room(&route.name, route.length_m) == meetup.room)
        .map_or(Place::Elsewhere, Place::Route)
}

/// When a meetup starts, on this computer's clock: its day and its hour.
pub fn when(meetup: &Meetup) -> String {
    let at = clock::shown(meetup.starts_at, clock::local_offset_s(meetup.starts_at));
    tr!(
        "home.meetup_when",
        day = day_of(meetup.starts_at, None),
        hour = at.hour,
        minute = format!("{:02}", at.minute)
    )
}

/// Where it is and who hosts it, in a line.
pub fn about(meetup: &Meetup) -> String {
    let place = match &meetup.route {
        Some(route) => route.clone(),
        None => t("routes.velodrome").to_string(),
    };
    if meetup.yours {
        tr!("home.meetup_yours", place = place)
    } else {
        tr!(
            "home.meetup_by",
            place = place,
            name = meetup.host.display_name
        )
    }
}

/// What the middle of the screen says while the rider is held at the
/// line: how long until the ride sets off.
pub fn waiting(seconds: i64) -> String {
    let seconds = seconds.max(0);
    tr!(
        "hud.meetup_wait",
        time = format!("{}:{:02}", seconds / 60, seconds % 60)
    )
}

/// How fast the others of the group draw the rider along the road, m/s,
/// on (positive) or back: towards the middle of those within reach,
/// `gaps_m` being how far ahead of the rider each is, and never past it
/// in a step of `dt` seconds. A rider whose legs do not turn
/// (`pedalling`) is not drawn on.
pub fn pull_mps(gaps_m: &[f32], pedalling: bool, dt: f32) -> f32 {
    let near: Vec<f32> = gaps_m
        .iter()
        .copied()
        .filter(|gap| gap.abs() <= REACH_M)
        .collect();
    if near.is_empty() || dt <= 0.0 {
        return 0.0;
    }
    // The middle of the group, the rider counted in it, where they are.
    let middle = near.iter().sum::<f32>() / (near.len() + 1) as f32;
    if middle.abs() <= TOGETHER_M || (middle > 0.0 && !pedalling) {
        return 0.0;
    }
    let most = FASTEST_MPS.min(middle.abs() / dt);
    (middle * CLOSES_PER_S).clamp(-most, most)
}

#[cfg(test)]
mod tests {
    use rustine_net::meetups::Guest;
    use rustine_net::social::Rider;

    use super::*;

    fn rider(name: &str) -> Rider {
        Rider {
            username: name.into(),
            display_name: name.to_uppercase(),
            country: None,
        }
    }

    fn meetup() -> Meetup {
        Meetup {
            id: 4,
            host: rider("seb"),
            title: "Dimanche".into(),
            route: None,
            room: "abc".into(),
            starts_at: 10_000,
            together: true,
            guests: vec![
                Guest {
                    rider: rider("lea"),
                    answer: Answer::Yes,
                },
                Guest {
                    rider: rider("tom"),
                    answer: Answer::Invited,
                },
            ],
            yours: false,
            answer: Some(Answer::Yes),
        }
    }

    #[test]
    fn a_ride_with_friends_knows_the_others_and_its_hour() {
        let riding = Riding::of(&meetup(), "lea");
        assert_eq!(riding.riders, ["seb", "tom"]);
        assert!(riding.together);
        // Held until its hour, then no more.
        assert_eq!(riding.held_for(9_940), Some(60));
        assert_eq!(riding.held_for(10_000), None);
        assert_eq!(riding.held_for(10_500), None);
        // Its host is one of the others for a guest, not for themselves.
        assert_eq!(Riding::of(&meetup(), "seb").riders, ["lea", "tom"]);
    }

    #[test]
    fn the_group_draws_its_riders_towards_its_middle() {
        let dt = 0.1;
        // Alone, or the others too far: nothing.
        assert_eq!(pull_mps(&[], true, dt), 0.0);
        assert_eq!(pull_mps(&[REACH_M + 1.0, -400.0], true, dt), 0.0);
        // One rider 40 m ahead: the middle is 20 m on; drawn on, no faster
        // than the push allows.
        let on = pull_mps(&[40.0], true, dt);
        assert!((on - FASTEST_MPS).abs() < 1e-6, "{on}");
        // The one ahead is drawn back as much: they close on each other.
        assert!((pull_mps(&[-40.0], true, dt) + on).abs() < 1e-6);
        // Near the middle, gently; together, not at all.
        let gentle = pull_mps(&[6.0], true, dt);
        assert!(gentle > 0.0 && gentle < on);
        assert_eq!(pull_mps(&[2.0], true, dt), 0.0);
        assert_eq!(pull_mps(&[10.0, -10.0], true, dt), 0.0);
        // Who stops pedalling is not carried on, but still held back.
        assert_eq!(pull_mps(&[40.0], false, dt), 0.0);
        assert!(pull_mps(&[-40.0], false, dt) < 0.0);
        // Never past the middle, however long the step.
        assert!((pull_mps(&[8.0], true, 60.0) * 60.0 - 4.0).abs() < 1e-4);
    }

    #[test]
    fn a_meetup_is_said_on_the_home_page_and_found_among_the_roads() {
        // Tests read French.
        let mut meetup = meetup();
        assert_eq!(about(&meetup), "Vélodrome de Lurenberg · proposée par SEB");
        meetup.route = Some("Tour du lac".into());
        meetup.yours = true;
        assert_eq!(about(&meetup), "Tour du lac · tu l'organises");
        assert_eq!(waiting(92), "Départ dans 1:32");
        assert_eq!(waiting(-3), "Départ dans 0:00");
        // The track's room is the track; another is a route of this
        // computer's, or nowhere.
        meetup.room = track_room();
        assert_eq!(place_of(&meetup, &[]), Place::Velodrome);
        meetup.room = route_room("Tour du lac", 10_480.0);
        assert_eq!(place_of(&meetup, &[]), Place::Elsewhere);
    }

    #[test]
    fn the_home_page_offers_what_a_meetup_is_ready_for() {
        let mut meetup = meetup();
        let hour = meetup.starts_at;
        // A guest who goes: nothing to press until a little before its
        // hour, then the way there, for as long as it is listed.
        assert_eq!(offer(&meetup, true, hour - 3600), Offer::Going);
        assert_eq!(offer(&meetup, true, hour - 300), Offer::Go);
        assert_eq!(offer(&meetup, true, hour + 3600), Offer::Go);
        // Without its road, nowhere to go.
        assert_eq!(offer(&meetup, false, hour - 300), Offer::Missing);
        // Asked along and silent: an answer first, even at its hour.
        meetup.answer = Some(Answer::Invited);
        assert_eq!(offer(&meetup, true, hour - 300), Offer::Answer);
        assert_eq!(listed(std::slice::from_ref(&meetup)).count(), 1);
        // One declined is not listed; its host's own is.
        meetup.answer = Some(Answer::No);
        assert_eq!(listed(std::slice::from_ref(&meetup)).count(), 0);
        meetup.answer = None;
        meetup.yours = true;
        assert_eq!(offer(&meetup, true, hour), Offer::Go);
        // No more than a few, the next first.
        let many = vec![meetup.clone(); 5];
        assert_eq!(listed(&many).count(), SHOWN);
    }

    #[test]
    fn who_comes_late_sets_off_beside_one_of_its_riders() {
        let mut meetup = meetup();
        meetup.room = track_room();
        let now = |name: &str, room: Option<&str>| RidingNow {
            rider: rider(name),
            room: room.map(str::to_string),
            distance_m: 1200.0,
            speed_mps: 9.0,
        };
        let riding = [
            // Someone followed who is not of it, on the same track.
            now("zoe", None),
            // One of it, but on a road of their own.
            now("tom", Some("elsewhere")),
            // Its host, on its track.
            now("seb", None),
        ];
        // Before its hour, all set off from the line.
        assert_eq!(beside(&meetup, &riding, meetup.starts_at - 1), None);
        // After it: beside its host, who rides it.
        let found = beside(&meetup, &riding, meetup.starts_at + 300).unwrap();
        assert_eq!(found.rider.username, "seb");
        // Nobody of it on its road: from the line.
        assert_eq!(beside(&meetup, &riding[..2], meetup.starts_at + 300), None);
    }

    /// Two riders of unequal legs, each drawn by the other's game as by
    /// its own: they end up riding as one, at about the mean of their
    /// paces.
    #[test]
    fn two_riders_of_unequal_legs_stay_together() {
        let (dt, strong, weak) = (0.1_f32, 11.0_f32, 8.0_f32);
        let (mut a, mut b) = (0.0_f32, 0.0_f32);
        for _ in 0..3000 {
            let (to_a, to_b) = (pull_mps(&[b - a], true, dt), pull_mps(&[a - b], true, dt));
            a += (strong + to_a) * dt;
            b += (weak + to_b) * dt;
        }
        assert!((a - b).abs() < 7.0, "apart by {}", a - b);
        let pace = a / 300.0;
        assert!((pace - 9.5).abs() < 0.3, "at {pace} m/s");
    }
}
