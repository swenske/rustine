//! An account's security journal (`rustine_net::security`): what happened
//! to it that its owner is to know of, written as it happens and said in
//! the log; what they should hear of at once (their password changed,
//! their address replaced, many wrong passwords tried) is mailed to them
//! too. Nothing secret goes in: no password, no token, no code.

use std::net::IpAddr;

use anyhow::Result;
use rusqlite::Connection;
use rustine_net::security::{Actor, Event, EventKind};

use crate::db::{self, User};
use crate::mail::{Mail, Texts};
use crate::state::AppState;

/// A day: how often an account's owner is told that many wrong passwords
/// were tried, at most.
const FAILED_LOGINS_MAILED_EVERY: i64 = 24 * 3600;

/// What happened, who did it and from where.
#[derive(Debug, Clone, Copy)]
pub struct Happened<'a> {
    pub kind: EventKind,
    pub by: Actor,
    /// The administrator's user name, when one did it.
    pub by_name: Option<&'a str>,
    pub ip: Option<IpAddr>,
    /// What the mail says besides: the new address, for `EmailChanged`.
    /// Never kept.
    pub detail: Option<&'a str>,
}

impl<'a> Happened<'a> {
    /// Done by the account's owner, from `ip`.
    pub fn by_owner(kind: EventKind, ip: Option<IpAddr>) -> Self {
        Self {
            kind,
            by: Actor::Owner,
            by_name: None,
            ip,
            detail: None,
        }
    }

    /// Done by the administrator `name`.
    pub fn by_admin(kind: EventKind, name: &'a str) -> Self {
        Self {
            kind,
            by: Actor::Administrator,
            by_name: Some(name),
            ip: None,
            detail: None,
        }
    }

    /// Done by whoever runs the server, from its command line.
    pub fn by_operator(kind: EventKind) -> Self {
        Self {
            kind,
            by: Actor::Operator,
            by_name: None,
            ip: None,
            detail: None,
        }
    }

    /// Seen by the server itself, coming from `ip`.
    pub fn by_server(kind: EventKind, ip: Option<IpAddr>) -> Self {
        Self {
            kind,
            by: Actor::Server,
            by_name: None,
            ip,
            detail: None,
        }
    }

    pub fn with_detail(self, detail: &'a str) -> Self {
        Self {
            detail: Some(detail),
            ..self
        }
    }
}

/// Writes the event in `user`'s journal and in the log, and says what to
/// mail them, if anything. `user` is the account as it was before what
/// happened (its old address, for a new one).
pub fn write(
    conn: &Connection,
    texts: Texts<'_>,
    user: &User,
    happened: Happened<'_>,
    now: i64,
) -> Result<Option<Mail>> {
    // Said once a day at most, however often it happens.
    let mailed_lately = happened.kind == EventKind::FailedLogins
        && db::last_event(conn, user.id, happened.kind)?
            .is_some_and(|at| now - at < FAILED_LOGINS_MAILED_EVERY);
    db::record_event(
        conn,
        user.id,
        &Event {
            at: now,
            kind: happened.kind,
            by: happened.by,
            by_name: happened.by_name.map(str::to_string),
            ip: happened.ip.map(|ip| ip.to_string()),
        },
    )?;
    tracing::info!(
        username = %user.username,
        event = happened.kind.code(),
        by = happened.by.code(),
        by_name = happened.by_name.unwrap_or_default(),
        ip = %happened.ip.map(|ip| ip.to_string()).unwrap_or_default(),
        "security event"
    );
    if mailed_lately {
        return Ok(None);
    }
    Ok(user.email.as_deref().and_then(|to| {
        texts
            .speaking(user.lang)
            .security(to, &user.display_name, happened.kind, happened.detail)
    }))
}

/// The same, mailed at once, with the database the caller holds (it is
/// not taken again).
pub fn record(
    conn: &Connection,
    state: &AppState,
    user: &User,
    happened: Happened<'_>,
) -> Result<()> {
    let now = db::now();
    if let Some(mail) = write(conn, state.texts(), user, happened, now)? {
        state.mailer().send(mail, now);
    }
    Ok(())
}
