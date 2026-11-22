# Accounts and players' data: what protects them

What a Rustine server does to keep its players' accounts theirs, what it
keeps of them and from whom, and where that stops. Whoever runs a server
reads it to know what they hold; players' side of it is the website's
privacy page (`/confidentialite`), which says the same in their words.

## Who we guard against

- **Someone who knows or guesses a player's password**, or found their
  session open: they should not take the account quietly.
- **Someone who gets hold of the database or of its copies** (a stolen
  disk, a backup left lying around): they should find no password, no
  usable session.
- **The administrators of the server**, and whoever runs it: what they can
  do to an account is never done in silence.

A server whose operator changes its code, or the scripts its website
serves, can do what that code does: nothing here protects a player from
the server they chose, beyond telling them what happens to their account.

## Passwords and sessions

- Passwords are kept as Argon2id hashes (`crates/server/src/auth.rs`),
  never as they were typed, and never written to the log.
- A login gives a session token of 32 random bytes; the database keeps
  only its SHA-256. A session lasts 30 days. The game sends it as a bearer
  token; the website keeps it in a cookie scripts cannot read, sent only
  with this site's own requests (`SameSite=Strict`, its `Origin`
  checked), `__Host-` and `Secure` over HTTPS.
- Tokens sent by mail (an address to prove, a password to choose) sit in
  the link's fragment, which browsers never send to a server, and are
  used by a POST, once, for a short while.
- A stranger never learns whether an address has an account: the same
  answer either way, and a mail to the address's owner.

## Guessing

- Logins are limited for each address they come from (30 in ten
  minutes), and each wrong password waits half a second.
- Wrong passwords are also counted for each account, from wherever they
  come: at the twentieth in an hour its owner is told, once a day at most
  (`FailedLogins`). Nothing is refused for it, since user names are no
  secret: anyone could otherwise keep an account from logging in.
- Asking for one's password again (before a new password, a new address,
  deleting the account) is limited to ten tries an hour, and the setup
  code to ten tries an hour from one address.

## The security journal

Each account has a journal (`security_events`, `rustine_net::security`)
that its owner reads on the website's account page (`GET
/api/v1/me/security`): what happened to it, when, who did it (an
administrator by name) and from which address. Each event is erased after
a year. It notes:

| Event | Who | Mailed to the owner |
|---|---|---|
| password changed | the owner | yes |
| new password chosen from a reset link | whoever had the link | yes |
| reset link made with `rustine-server reset-link` | the operator | yes, when an SMTP server is set |
| e-mail address replaced | the owner | yes, to the address it replaces |
| twenty wrong passwords in an hour | the server | yes, once a day at most |
| account disabled, enabled again, picture taken away | an administrator, named | no |
| Strava linked or unlinked | the owner | no |

The log says the same, without anything secret: no password, no token,
no code. `rustine-server reset-link` refuses to make a link it cannot
note in the account's journal.

## What comes next

Two-step verification (an app's codes, security keys, recovery codes),
trusted browsers and computers, players' data the server keeps without
being able to read it, and servers that prove who they are: each part
will be described here as it comes.
