//! What the app's pages show, ready to draw: a server's answers
//! (`rustine_net`) said as the game says them (`rustine_game::menus`: a
//! ride's day and what it adds up to, who did what, where someone rides,
//! what an achievement takes), in the language in use, so that the phone
//! and the game tell a rider the same things in the same words. Kotlin
//! draws these as they come and words nothing of them itself.

use rustine_game::i18n;
// The game's own texts, by another name than the app's (`crate::texts`),
// which a test looks for in these sources.
use rustine_game::i18n::t as game;
use rustine_game::menus::{achievements, people, rides};
use rustine_net::achievements::{Got, Key, Metal, Mine};
use rustine_net::activity::ActivitySummary;
use rustine_net::meetups::{Answer, Meetup, News};
use rustine_net::push::Pushed;
use rustine_net::ride::{TRACK_ROUTE, route_room, track_room};
use rustine_net::routes::SharedRoute;
use rustine_net::social::{
    Bravos, Circle, FeedRide, Found, Notice, NoticeKind, Notices, Relation, Rider, RiderCard,
    RidingNow,
};
use serde_json::{Value, json};

use crate::texts::{t, tr};

/// A country's flag, from its code (`FR`): the two letters as the signs
/// a phone draws a flag for.
pub fn flag(code: &str) -> Option<String> {
    let letters: Vec<char> = code.chars().collect();
    if letters.len() != 2 || !letters.iter().all(char::is_ascii_uppercase) {
        return None;
    }
    letters
        .iter()
        .map(|letter| char::from_u32(0x1F1E6 + (*letter as u32 - 'A' as u32)))
        .collect()
}

/// A rider, as a list shows them.
pub fn rider(rider: &Rider) -> Value {
    let country = rider.country.as_deref();
    json!({
        "username": rider.username,
        "name": rider.display_name,
        "from": country.and_then(i18n::country),
        "flag": country.and_then(flag),
    })
}

/// A rider's card, as members see it.
pub fn card(card: &RiderCard) -> Value {
    let mut said = rider(&card.rider);
    said["region"] = json!(card.region);
    said["strava_url"] = json!(card.strava_url);
    said["avatar"] = json!(card.avatar);
    said
}

/// A route's name as a page says it: the track's in the reader's
/// language.
fn route_named(route: &str) -> String {
    if route == TRACK_ROUTE {
        game("routes.velodrome").to_string()
    } else {
        route.to_string()
    }
}

/// One of the rider's own rides: its line in the list, and what it adds
/// up to.
pub fn ride(ride: &ActivitySummary) -> Value {
    let figures: Vec<Value> = rides::figures(ride)
        .into_iter()
        .map(|(name, value, unit)| json!({ "name": name, "value": value, "unit": unit }))
        .collect();
    let session = rides::session_lines(ride).map(|(line, erg)| json!({ "line": line, "erg": erg }));
    json!({
        "id": ride.id,
        "title": ride.title,
        "brief": rides::brief(ride),
        "headline": rides::headline(ride),
        "route": ride.route.as_deref().map(route_named),
        "figures": figures,
        "session": session,
        "bravos": ride.bravos,
        "started_at": ride.started_at,
    })
}

/// The bravos a ride was given, as its button says them.
pub fn bravos(bravos: &Bravos) -> Value {
    let who: Vec<&str> = bravos
        .who
        .iter()
        .map(|rider| rider.display_name.as_str())
        .collect();
    json!({
        "count": bravos.count,
        "said": people::bravo_count(bravos),
        "given": bravos.given,
        "who": who,
    })
}

/// A ride of someone followed.
pub fn feed_ride(ride: &FeedRide) -> Value {
    json!({
        "id": ride.id,
        "rider": rider(&ride.rider),
        "title": ride.title,
        "brief": people::feed_brief(ride),
        "route": ride.route.as_deref().map(route_named),
        "bravos": bravos(&ride.bravos),
    })
}

/// Who a rider follows and who follows them, and what waits for a yes.
pub fn circle(circle: &Circle) -> Value {
    let listed = |riders: &[Rider]| riders.iter().map(rider).collect::<Vec<Value>>();
    json!({
        "following": listed(&circle.following),
        "asked": listed(&circle.asked),
        "followers": listed(&circle.followers),
        "requests": listed(&circle.requests),
    })
}

/// A rider a search found, and where the one who searched stands with
/// them.
pub fn found(found: &Found) -> Value {
    let relation = match found.relation {
        Relation::Asked => "asked",
        Relation::Following => "following",
        Relation::None | Relation::Unknown => "none",
    };
    json!({
        "rider": rider(&found.rider),
        "relation": relation,
        "follows_you": found.follows_you,
    })
}

fn notice(notice: &Notice) -> Value {
    let kind = match notice.kind {
        NoticeKind::Asked => "asked",
        NoticeKind::Accepted => "accepted",
        NoticeKind::Bravo => "bravo",
        NoticeKind::FirstLost => "first_lost",
        NoticeKind::Unknown => "unknown",
    };
    json!({
        "id": notice.id,
        "kind": kind,
        "line": people::notice_line(notice),
        "rider": rider(&notice.rider),
        "seen": notice.seen,
    })
}

/// What a rider is told of, the latest first; what a newer server tells
/// that this app cannot word is left out.
pub fn notices(notices: &Notices) -> Value {
    let listed: Vec<Value> = notices
        .notices
        .iter()
        .filter(|notice| notice.kind != NoticeKind::Unknown)
        .map(notice)
        .collect();
    json!({ "unseen": notices.unseen, "notices": listed })
}

/// The rooms of the roads a phone can name, each with its road's name:
/// the server's shared routes and Listenbourg's own roads. A phone holds
/// no route file: a room of anything else stays unnamed.
pub fn places(shared: &[SharedRoute]) -> Vec<(String, String)> {
    let listenbourg = std::iter::once((
        rustine_world::listenbourg::NAME,
        rustine_world::listenbourg::LENGTH_M,
    ))
    .chain(rustine_world::corridor::roads());
    shared
        .iter()
        .map(|route| (route.name.as_str(), route.length_m))
        .chain(listenbourg)
        .map(|(name, length_m)| (route_room(name, length_m), name.to_string()))
        .collect()
}

/// Someone followed who rides now: where, how far along, how fast.
pub fn riding(riding: &RidingNow, places: &[(String, String)]) -> Value {
    let km = i18n::number(riding.distance_m / 1000.0, 1);
    let kmh = i18n::number(f64::from(riding.speed_mps) * 3.6, 0);
    let place = match &riding.room {
        None => Some(game("routes.velodrome").to_string()),
        Some(room) => places
            .iter()
            .find(|(known, _)| known == room)
            .map(|(_, name)| name.clone()),
    };
    let line = match place {
        Some(place) => tr(
            "riding.on",
            &[("place", &place), ("km", &km), ("kmh", &kmh)],
        ),
        None => tr("riding.somewhere", &[("km", &km), ("kmh", &kmh)]),
    };
    json!({ "rider": rider(&riding.rider), "line": line })
}

/// The roads a meetup may be on, for the app to choose from: the track
/// first, then those the phone can name, by name.
pub fn roads(places: &[(String, String)]) -> Value {
    let mut named: Vec<&(String, String)> = places.iter().collect();
    named.sort_by_key(|place| place.1.to_lowercase());
    let track = json!({ "room": track_room(), "name": game("routes.velodrome"), "route": null });
    let roads: Vec<Value> = std::iter::once(track)
        .chain(
            named
                .into_iter()
                .map(|(room, name)| json!({ "room": room, "name": name, "route": name })),
        )
        .collect();
    json!(roads)
}

/// A ride with friends, as the app shows it at `now`: what it is called,
/// where and when, who hosts it, who was asked along and what each said,
/// and whether it is time to go.
pub fn meetup(meetup: &Meetup, now: i64) -> Value {
    let said = |answer: Answer| match answer {
        Answer::Yes => "yes",
        Answer::No => "no",
        Answer::Invited | Answer::Unknown => "invited",
    };
    let guests: Vec<Value> = meetup
        .guests
        .iter()
        .map(|guest| {
            let mut one = rider(&guest.rider);
            one["answer"] = json!(said(guest.answer));
            one
        })
        .collect();
    // The host comes, and who said yes.
    let coming = 1 + meetup
        .guests
        .iter()
        .filter(|guest| guest.answer == Answer::Yes)
        .count();
    json!({
        "id": meetup.id,
        "title": meetup.title,
        "where": meetup
            .route
            .clone()
            .unwrap_or_else(|| game("routes.velodrome").to_string()),
        "starts_at": meetup.starts_at,
        "host": rider(&meetup.host),
        "together": meetup.together,
        "yours": meetup.yours,
        "answer": meetup.answer.map(said),
        "guests": guests,
        "coming": coming,
        "open": meetup.open(now) && meetup.going(),
    })
}

/// A number for a notification of Android's, the same for the same
/// thing, so that it is shown once.
fn number_of(text: &str) -> i32 {
    let hash = text.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    (hash & 0x7fff_ffff) as i32
}

/// What a notification says, opened (`rustine_net::push`): which kind it
/// is (Android's channel), a few words above, and what happened as the
/// game words it. Nothing for what this app cannot word.
pub fn pushed(pushed: &Pushed, places: &[(String, String)]) -> Value {
    match pushed {
        Pushed::Notice { notice } => {
            let (channel, title) = match notice.kind {
                NoticeKind::Asked => ("follows", t("push.asked")),
                NoticeKind::Accepted => ("follows", t("push.accepted")),
                NoticeKind::Bravo => ("bravos", t("push.bravo")),
                NoticeKind::FirstLost => ("firsts", t("push.first_lost")),
                NoticeKind::Unknown => return Value::Null,
            };
            json!({
                "channel": channel,
                "title": title,
                "text": people::notice_what(notice),
                "id": number_of(&format!("notice {}", notice.id)),
            })
        }
        Pushed::Riding { riding } => {
            let name = &riding.rider.display_name;
            let place = match &riding.room {
                None => Some(game("routes.velodrome").to_string()),
                Some(room) => places
                    .iter()
                    .find(|(known, _)| known == room)
                    .map(|(_, name)| name.clone()),
            };
            let text = match place {
                Some(place) => tr("push.riding_on", &[("name", name), ("place", &place)]),
                None => tr("push.riding_somewhere", &[("name", name)]),
            };
            json!({
                "channel": "riding",
                "title": t("push.riding"),
                "text": text,
                "id": number_of(&format!("riding {}", riding.rider.username)),
            })
        }
        Pushed::Meetup { news, meetup } => {
            let host = &meetup.host.display_name;
            let title = &meetup.title;
            let (above, text) = match news {
                News::Invited => (
                    t("push.meetup_invited"),
                    tr(
                        "push.meetup_invited_text",
                        &[("host", host), ("title", title)],
                    ),
                ),
                News::Soon => (
                    t("push.meetup_soon"),
                    tr("push.meetup_soon_text", &[("title", title)]),
                ),
                News::CalledOff => (
                    t("push.meetup_called_off"),
                    tr(
                        "push.meetup_called_off_text",
                        &[("host", host), ("title", title)],
                    ),
                ),
                News::Unknown => return Value::Null,
            };
            json!({
                "channel": "meetups",
                "title": above,
                "text": text,
                "id": number_of(&format!("meetup {}", meetup.id)),
            })
        }
        Pushed::Unknown => Value::Null,
    }
}

/// What a badge is cast in, as the app is told.
fn metal(metal: Metal) -> &'static str {
    match metal {
        Metal::Locked => "locked",
        Metal::Bronze => "bronze",
        Metal::Silver => "silver",
        Metal::Gold => "gold",
        Metal::Platinum => "platinum",
        Metal::Legendary => "legendary",
    }
}

/// What there is to achieve, in the catalogue's order, as the rider
/// stands: each with its name, what its next tier takes and how far along
/// it they are.
pub fn achievements(mine: &Mine) -> Value {
    let listed: Vec<Value> = achievements::all(mine)
        .into_iter()
        .map(|shown| {
            let tier = shown.got.map_or(0, |got| got.tier);
            let next = (tier + 1).min(shown.tiers);
            let value = mine
                .progress
                .iter()
                .find(|progress| progress.key == shown.key)
                .map_or(0.0, |progress| progress.value);
            let (name, takes) = if shown.secret {
                (
                    game("achievements.secret").to_string(),
                    game("achievements.secret_takes").to_string(),
                )
            } else {
                (
                    achievements::name(shown.key, tier).to_string(),
                    achievements::takes(shown.key, next),
                )
            };
            json!({
                "key": shown.key,
                "name": name,
                "takes": takes,
                "tier": tier,
                "tiers": shown.tiers,
                "metal": shown.got.map(|got| metal(got.metal())),
                "stars": shown.key.def().is_some_and(|def| def.stars),
                "standing": shown.got.and_then(|got| achievements::standing(shown.key, got.tier)),
                "progress": (tier < shown.tiers && !shown.secret)
                    .then(|| achievements::progress(shown.key, value, next))
                    .flatten(),
                "shown": mine.showcase.contains(&shown.key),
            })
        })
        .collect();
    let got = mine.got.len();
    json!({ "got": got, "of": listed.len(), "achievements": listed })
}

/// What a rider achieved that they show on their card: each by its name
/// and where they stand on it.
pub fn showcase(shown: &[Got]) -> Value {
    let listed: Vec<Value> = shown
        .iter()
        .filter(|got| got.key != Key::Unknown)
        .map(|got| {
            json!({
                "key": got.key,
                "name": achievements::name(got.key, got.tier),
                "metal": metal(got.metal()),
                "standing": achievements::standing(got.key, got.tier),
            })
        })
        .collect();
    json!(listed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lea() -> Rider {
        Rider {
            username: "lea".into(),
            display_name: "Léa".into(),
            country: Some("DE".into()),
        }
    }

    #[test]
    fn a_rider_is_shown_with_their_country() {
        // Tests read French.
        let said = rider(&lea());
        assert_eq!(said["name"], "Léa");
        assert_eq!(said["from"], "Allemagne");
        assert_eq!(said["flag"], "🇩🇪");
        assert_eq!(flag("fr"), None);
        assert_eq!(flag("FRA"), None);
        assert_eq!(flag("XK").as_deref(), Some("🇽🇰"));
    }

    #[test]
    fn a_ride_is_said_as_the_game_says_it() {
        let summary: ActivitySummary = serde_json::from_value(json!({
            "id": 7, "started_at": 1_797_000_000i64, "utc_offset_s": 3600, "title": "Sortie du soir",
            "route": TRACK_ROUTE, "source": "trainer", "elapsed_s": 3700, "moving_s": 3600,
            "distance_m": 32_400.0, "climb_m": 0.0, "avg_power_w": 182, "energy_kj": 655, "bravos": 2
        }))
        .unwrap();
        let said = ride(&summary);
        assert_eq!(said["brief"], rides::brief(&summary));
        // The track's name in the reader's language, not the server's.
        assert_eq!(said["route"], game("routes.velodrome"));
        assert_eq!(said["figures"][0]["value"], "32,4");
        assert_eq!(said["figures"][0]["unit"], "km");
        assert_eq!(said["bravos"], 2);
        assert_eq!(said["session"], Value::Null);
    }

    #[test]
    fn someone_riding_is_placed_where_the_phone_can_name_the_road() {
        let shared: Vec<SharedRoute> = serde_json::from_value(json!([{
            "id": 1, "name": "Tour du lac", "length_m": 10_480.0, "climb_m": 80.0,
            "sha256": "", "size": 1, "updated_at": 0
        }]))
        .unwrap();
        let places = places(&shared);
        let on = |room: Option<String>| {
            let now = RidingNow {
                rider: lea(),
                room,
                distance_m: 4_300.0,
                speed_mps: 8.0,
            };
            riding(&now, &places)["line"].as_str().unwrap().to_string()
        };
        assert_eq!(
            on(Some(route_room("Tour du lac", 10_480.0))),
            "Tour du lac · km 4,3 · 29 km/h"
        );
        // Listenbourg's own roads are known without the server.
        let col = route_room(
            rustine_world::listenbourg::NAME,
            rustine_world::listenbourg::LENGTH_M,
        );
        assert_eq!(on(Some(col)), "Col du Lurenberg · km 4,3 · 29 km/h");
        assert!(on(None).starts_with(game("routes.velodrome")));
        assert_eq!(
            on(Some(route_room("Ailleurs", 5_000.0))),
            "Sur un parcours · km 4,3 · 29 km/h"
        );
    }

    #[test]
    fn what_a_newer_server_tells_that_cannot_be_worded_is_left_out() {
        let told: Notices = serde_json::from_value(json!({
            "unseen": 2,
            "notices": [
                { "id": 1, "kind": "asked", "rider": { "username": "tom", "display_name": "Tom" }, "at": 1_797_000_000i64 },
                { "id": 2, "kind": "cheered_loudly", "rider": { "username": "tom", "display_name": "Tom" }, "at": 1 }
            ]
        }))
        .unwrap();
        let said = notices(&told);
        assert_eq!(said["notices"].as_array().unwrap().len(), 1);
        assert_eq!(said["notices"][0]["kind"], "asked");
        assert!(said["notices"][0]["line"].as_str().unwrap().contains("Tom"));
    }

    #[test]
    fn every_achievement_is_listed_as_the_rider_stands() {
        let mine: Mine = serde_json::from_value(json!({
            "got": [{ "key": "first_ride", "tier": 1, "at": 1 }],
            "progress": [{ "key": "kilometres", "value": 120.0 }],
            "showcase": ["first_ride"], "audience": "followers"
        }))
        .unwrap();
        let said = achievements(&mine);
        assert_eq!(said["got"], 1);
        let all = said["achievements"].as_array().unwrap();
        assert_eq!(all.len(), rustine_net::achievements::CATALOGUE.len());
        let first = all.iter().find(|one| one["key"] == "first_ride").unwrap();
        assert_eq!(first["tier"], 1);
        assert_eq!(first["shown"], true);
        assert_ne!(first["metal"], Value::Null);
        let km = all.iter().find(|one| one["key"] == "kilometres").unwrap();
        assert_eq!(km["tier"], 0);
        assert_eq!(km["metal"], Value::Null);
        assert!(km["progress"].as_str().unwrap().starts_with("120 / "));
    }
}
