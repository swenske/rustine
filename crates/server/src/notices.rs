//! The mails that tell riders what others did (`db::tell`: a follow
//! asked, a follow accepted, a bravo; `db::first_lost`: a first place
//! taken): not a mail each, but one for all that a rider was told of,
//! once it has settled.
//!
//! Every minute the notices not yet mailed are looked at, rider by rider.
//! A rider's go once the latest of them is five minutes old, or the
//! oldest half an hour (a steady trickle goes too): in one mail, in the
//! rider's language, what they want by mail, of riders still active, and
//! not seen in the game meanwhile. All of them are then mailed, those
//! left out too. What is taken back before is not in it, and what is done
//! again afterwards is the same notice, never mailed twice (`db::untell`).

use std::time::Duration;

use anyhow::Result;
use rustine_net::api::AccountState;

use crate::db::{self, Told, Unmailed};
use crate::mail::Notice;
use crate::state::AppState;

const EVERY: Duration = Duration::from_secs(60);
/// A rider's notices go once the latest is this old…
const QUIET_S: i64 = 5 * 60;
/// …or the oldest this old.
const LONGEST_S: i64 = 30 * 60;

/// Mails the notices every minute, for as long as the server lives.
pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(EVERY);
        loop {
            tick.tick().await;
            let worker = state.clone();
            match tokio::task::spawn_blocking(move || run(&worker, db::now())).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => tracing::error!("notices not mailed: {e:#}"),
                Err(e) => tracing::error!("the notices' mailer stopped: {e}"),
            }
        }
    });
}

/// Mails each rider whose notices have settled at `now`. How many mails
/// it made (the mailer's budget may still hold some back).
pub fn run(state: &AppState, now: i64) -> Result<usize> {
    let unmailed = db::unmailed_notices(&state.db())?;
    let mut sent = 0;
    for told in unmailed.chunk_by(|a, b| a.user_id == b.user_id) {
        if !settled(told, now) {
            continue;
        }
        let user_id = told[0].user_id;
        let ids: Vec<i64> = told.iter().map(|notice| notice.id).collect();
        let (user, settings) = {
            let conn = state.db();
            // Whatever happens next, these are done with: never twice.
            db::mark_mailed(&conn, &ids)?;
            match db::user_by_id(&conn, user_id)? {
                Some(user) => {
                    let settings = db::mail_settings(&conn, user_id)?;
                    (user, settings)
                }
                None => continue,
            }
        };
        if user.state != AccountState::Active {
            continue;
        }
        let Some(address) = user.email.as_deref() else {
            continue;
        };
        let wanted = |kind: Told| match kind {
            Told::Asked | Told::Accepted => settings.follows,
            Told::Bravo => settings.bravos,
            Told::FirstLost => settings.firsts.unwrap_or(true),
        };
        let notices: Vec<Notice<'_>> = told
            .iter()
            .filter(|notice| notice.from_active && !notice.seen && wanted(notice.kind))
            .map(notice_of)
            .collect();
        let texts = state.texts().speaking(user.lang);
        if let Some(mail) = texts.notices(address, &user.display_name, &notices) {
            state.mailer().notify(mail, now);
            sent += 1;
        }
    }
    Ok(sent)
}

/// Whether nothing more is likely to come soon, or it has waited enough.
fn settled(told: &[Unmailed], now: i64) -> bool {
    let at = told.iter().map(|notice| notice.at);
    let (Some(latest), Some(oldest)) = (at.clone().max(), at.min()) else {
        return false;
    };
    now - latest >= QUIET_S || now - oldest >= LONGEST_S
}

fn notice_of(notice: &Unmailed) -> Notice<'_> {
    let who = notice.from_name.as_str();
    match notice.kind {
        Told::Asked => Notice::Asked {
            who,
            username: &notice.from_username,
        },
        Told::Accepted => Notice::Accepted { who },
        Told::Bravo => Notice::Bravo {
            who,
            ride: notice.ride.as_deref().unwrap_or_default(),
        },
        Told::FirstLost => Notice::FirstLost {
            who,
            route: notice.ride.as_deref().unwrap_or_default(),
        },
    }
}

#[cfg(test)]
mod tests {
    use rustine_i18n::Lang;

    use super::*;
    use crate::db::NewUser;
    use crate::state::Settings;
    use crate::testutil::TestServer;

    fn rider(server: &TestServer, username: &str, lang: Option<Lang>) -> i64 {
        let email = format!("{username}@example.org");
        let user = db::create_user(
            &server.state.db(),
            &NewUser {
                username,
                display_name: &username.to_uppercase(),
                password_hash: "phc",
                is_admin: false,
                email: Some(&email),
                state: AccountState::Active,
                message: None,
                lang,
            },
        )
        .unwrap();
        user.id
    }

    #[test]
    fn a_trickle_goes_after_half_an_hour_and_a_burst_once_it_is_over() {
        let server = TestServer::with(Settings {
            name: "Test".into(),
            ..Settings::default()
        });
        let lea = rider(&server, "lea", Some(Lang::De));
        let others: Vec<i64> = (0..9)
            .map(|n| rider(&server, &format!("r{n}"), None))
            .collect();
        let t0 = 1_790_000_000;
        // One rider asks every four minutes: never quiet for five.
        for minute in 0..30 {
            let now = t0 + minute * 60;
            if minute % 4 == 0 {
                let from = others[minute as usize / 4];
                db::tell(&server.state.db(), lea, Told::Asked, from, None, now).unwrap();
            }
            assert_eq!(run(&server.state, now).unwrap(), 0, "minute {minute}");
        }
        // Half an hour after the first: all of it, in her language.
        assert_eq!(run(&server.state, t0 + 30 * 60).unwrap(), 1);
        let mails = server.new_mails();
        assert_eq!(mails.len(), 1);
        assert_eq!(mails[0].to, "lea@example.org");
        assert_eq!(mails[0].subject, "Test: 8 Neuigkeiten aus der Community");
        for n in 0..8 {
            let line = format!("• R{n} (r{n}) möchte dir folgen.\n");
            assert!(mails[0].body.contains(&line), "{}", mails[0].body);
        }
        // Nothing twice.
        assert_eq!(run(&server.state, t0 + 3600).unwrap(), 0);

        // A burst: the mail goes five minutes after its last.
        let t1 = t0 + 7200;
        db::tell(&server.state.db(), others[8], Told::Accepted, lea, None, t1).unwrap();
        db::tell(
            &server.state.db(),
            others[8],
            Told::Asked,
            lea,
            None,
            t1 + 60,
        )
        .unwrap();
        assert_eq!(run(&server.state, t1 + 5 * 60).unwrap(), 0);
        assert_eq!(run(&server.state, t1 + 6 * 60).unwrap(), 1);
        let mails = server.new_mails();
        assert_eq!(mails[0].to, "r8@example.org");
        assert!(mails[0].body.contains("• LEA a accepté ta demande"));
        assert!(mails[0].body.contains("• LEA (lea) demande à te suivre."));
    }
}
