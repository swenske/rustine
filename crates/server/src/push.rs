//! Notifications pushed to riders' phones (see `rustine_net::push` for
//! the contract; the companion subscribes, `docs/crates/companion.md`).
//!
//! Every few seconds, what riders are told of that was not pushed yet
//! (`db::take_unpushed`: who asks to follow them, who said yes, a bravo,
//! a first place taken; never twice, whatever becomes of it) goes to
//! their phones, with what there is to say of the rides with friends
//! (`db::take_meetup_news`: asked along, starting soon, called off), and
//! now and then who started riding to those who follow them. A notification says what happened, never words: the phone words
//! it. It is encrypted for the phone alone (`rustine_push::seal`), and
//! goes to the phone's push service, which carries it without reading
//! it: only a known push service's address is ever sent to
//! (`rustine_net::push::audience`), an address being what whoever
//! subscribes gives. A subscription its service knows no more is
//! forgotten. Nothing of a subscription is logged, nor of what is sent.
//!
//! Pushing blocks: on the blocking pool, and never while holding the
//! database.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use std::time::Duration;

use anyhow::Result;
use rustine_net::meetups::News;
use rustine_net::push::{Pushed, audience};
use rustine_net::social::{NoticeKind, RidingNow};

use crate::db::{self, Subscription};
use crate::state::AppState;

/// How often what is to be pushed is looked for.
const EVERY: Duration = Duration::from_secs(5);
/// Every so many looks, who started riding is looked for too.
const RIDING_EVERY: u32 = 4;
/// Nobody is told who rides for this long after the server starts: every
/// game there comes back on the track then, having started nothing.
const QUIET_AFTER_START_S: i64 = 120;
/// A rider's followers are told they ride again this long after the last
/// time at least.
const RIDING_AGAIN_S: i64 = 3600;
/// A push service keeps a notification for a phone that is off this long,
/// seconds: a day for what a rider is told of, ten minutes for who rides
/// now, which is news no longer after that.
const KEPT_S: u32 = 86_400;
const RIDING_KEPT_S: u32 = 600;
/// How long the server's word for a push service is good.
const SIGNED_FOR_S: i64 = 12 * 3600;

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into()
});

/// Who answers for the notifications, as push services are told: the
/// sender of the server's mails, else its website where it is encrypted.
/// None pushes nothing.
pub fn contact(mail_from: Option<&str>, site: Option<&str>) -> Option<String> {
    let address = mail_from.map(|from| match from.rsplit_once('<') {
        Some((_, address)) => address.trim_end_matches('>').trim(),
        None => from.trim(),
    });
    address
        .filter(|address| address.contains('@') && !address.contains(char::is_whitespace))
        .map(|address| format!("mailto:{address}"))
        .or_else(|| {
            site.filter(|site| site.starts_with("https://"))
                .map(str::to_string)
        })
}

/// What became of a notification sent to a phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sent {
    Taken,
    /// The subscription is no more: to forget.
    Gone,
    Failed,
}

/// Who was riding at the last look, and when each rider's followers were
/// last told: a server's own (`AppState::push_riding`).
#[derive(Default)]
pub struct Riding {
    seen: HashSet<String>,
    told: HashMap<String, i64>,
    looks: u32,
}

/// Pushes for as long as the server lives, where it pushes at all.
pub fn spawn(state: AppState) {
    if state.settings().push_contact.is_none() {
        return;
    }
    let started = db::now();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(EVERY);
        loop {
            tick.tick().await;
            let worker = state.clone();
            match tokio::task::spawn_blocking(move || run(&worker, started, db::now())).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => tracing::error!("notifications not pushed: {e:#}"),
                Err(e) => tracing::error!("the notifications' worker stopped: {e}"),
            }
        }
    });
}

/// Pushes what is to be at `now`, on a server started at `started`. How
/// many notifications phones took.
pub fn run(state: &AppState, started: i64, now: i64) -> Result<usize> {
    if state.settings().push_contact.is_none() {
        return Ok(0);
    }
    let mut due: Vec<(i64, Pushed, u32, bool)> = db::take_unpushed(&state.db())?
        .into_iter()
        .filter(|(_, notice)| notice.kind != NoticeKind::Unknown)
        .map(|(user, notice)| (user, Pushed::Notice { notice }, KEPT_S, false))
        .collect();
    for (user, riding) in started_riding(state, started, now)? {
        due.push((user, Pushed::Riding { riding }, RIDING_KEPT_S, true));
    }
    for (user, news, meetup) in db::take_meetup_news(&state.db(), now)? {
        // One that starts soon is news for as long as it has not started.
        let (kept_s, urgent) = match news {
            News::Soon => ((meetup.starts_at - now).clamp(60, 3600) as u32, true),
            _ => (KEPT_S, false),
        };
        due.push((user, Pushed::Meetup { news, meetup }, kept_s, urgent));
    }
    let mut taken = 0;
    for (user, pushed, kept_s, urgent) in due {
        let phones = db::push_subscriptions(&state.db(), user)?;
        for phone in phones {
            match send(state, &phone, &pushed, kept_s, urgent, now) {
                Sent::Taken => {
                    taken += 1;
                    db::push_used(&state.db(), phone.id, now)?;
                }
                Sent::Gone => db::push_gone(&state.db(), phone.id)?,
                Sent::Failed => {}
            }
        }
    }
    Ok(taken)
}

/// Who started riding since the last look, each with whom to tell: none
/// at most looks, which only count.
fn started_riding(state: &AppState, started: i64, now: i64) -> Result<Vec<(i64, RidingNow)>> {
    let mut riding = state
        .push_riding()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    riding.looks += 1;
    if !riding.looks.is_multiple_of(RIDING_EVERY) {
        return Ok(Vec::new());
    }
    let now_riding = state.room().riding();
    let names: HashSet<String> = now_riding.iter().map(|(name, _, _)| name.clone()).collect();
    let mut all = Vec::new();
    for (username, room, said) in now_riding {
        if riding.seen.contains(&username) {
            continue;
        }
        // Soon after a start, or told not long ago: they ride, and
        // nobody is told.
        let lately = riding
            .told
            .get(&username)
            .is_some_and(|at| now - at < RIDING_AGAIN_S);
        riding.told.insert(username.clone(), now);
        if lately || now - started < QUIET_AFTER_START_S {
            continue;
        }
        let Some((rider, followers)) = db::push_followers(&state.db(), &username)? else {
            continue;
        };
        for follower in followers {
            let riding = RidingNow {
                rider: rider.clone(),
                room: room.clone(),
                distance_m: said.distance_m,
                speed_mps: said.speed_mps,
            };
            all.push((follower, riding));
        }
    }
    riding.seen = names;
    riding.told.retain(|_, at| now - *at < RIDING_AGAIN_S);
    Ok(all)
}

/// Sends a notification to a phone: encrypted for it, to its push
/// service, signed as the server it subscribed to.
fn send(
    state: &AppState,
    phone: &Subscription,
    pushed: &Pushed,
    kept_s: u32,
    urgent: bool,
    now: i64,
) -> Sent {
    let settings = state.settings();
    let (Some(contact), Some(audience)) = (&settings.push_contact, audience(&phone.endpoint))
    else {
        // An address that is no push service's is never sent to.
        return Sent::Gone;
    };
    let keys = rustine_push::decoded(&phone.p256dh).zip(rustine_push::decoded(&phone.auth));
    let body = serde_json::to_vec(pushed)
        .ok()
        .zip(keys)
        .map(|(text, (key, auth))| rustine_push::seal(&text, &key, &auth));
    let body = match body {
        Some(Ok(body)) => body,
        // Keys that are none: a subscription nothing can be sent to.
        Some(Err(rustine_push::Error::Key)) | None => return Sent::Gone,
        Some(Err(e)) => {
            tracing::warn!(phone = phone.id, "notification not sealed: {e}");
            return Sent::Failed;
        }
    };
    let Ok(authorization) =
        state
            .keys()
            .push()
            .authorization(&audience, contact, now + SIGNED_FOR_S)
    else {
        tracing::warn!(phone = phone.id, "notification not signed");
        return Sent::Failed;
    };
    // In tests, a push service of their own, at the same path.
    let to = match &settings.push_via {
        Some(via) => format!("{via}{}", &phone.endpoint[audience.len()..]),
        None => phone.endpoint.clone(),
    };
    let sent = AGENT
        .post(&to)
        .header("Authorization", &authorization)
        .header("Content-Encoding", "aes128gcm")
        .header("Content-Type", "application/octet-stream")
        .header("TTL", &kept_s.to_string())
        .header("Urgency", if urgent { "high" } else { "normal" })
        .send(&body[..]);
    // What the push service says of a notification it does not take: the
    // start of its own words, which name no phone.
    let sent = sent.map(|mut answer| {
        let status = answer.status().as_u16();
        let said = match status {
            200..300 => String::new(),
            _ => answer
                .body_mut()
                .with_config()
                .limit(512)
                .read_to_string()
                .unwrap_or_default(),
        };
        (status, said.chars().take(160).collect::<String>())
    });
    match sent {
        Ok((200..300, _)) => Sent::Taken,
        Ok((status @ (404 | 410), said)) => {
            // Said, as a phone that gets nothing has no other trace: its
            // push service knows the address no more.
            tracing::info!(phone = phone.id, status, service = %audience, said, "a phone's address is gone");
            Sent::Gone
        }
        Ok((status, said)) => {
            tracing::warn!(phone = phone.id, status, service = %audience, said, "notification refused");
            Sent::Failed
        }
        Err(e) => {
            tracing::warn!(phone = phone.id, service = %audience, "notification not sent: {e}");
            Sent::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_answers_for_the_notifications() {
        assert_eq!(
            contact(Some("Rustine <rustine@example.org>"), None).as_deref(),
            Some("mailto:rustine@example.org")
        );
        assert_eq!(
            contact(
                Some("rustine@example.org"),
                Some("https://rustine.example.org")
            )
            .as_deref(),
            Some("mailto:rustine@example.org")
        );
        assert_eq!(
            contact(None, Some("https://rustine.example.org")).as_deref(),
            Some("https://rustine.example.org")
        );
        // Nobody to name: nothing is pushed.
        assert_eq!(contact(None, Some("http://10.0.0.2:7425")), None);
        assert_eq!(contact(Some("Rustine"), None), None);
        assert_eq!(contact(None, None), None);
    }
}
