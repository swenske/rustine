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

## Two-step verification

An account may ask for a second factor after its password
(`rustine_net::mfa`, `crates/server/src/mfa.rs`):

- **An authenticator app's codes** (RFC 6238: SHA-1, six digits, 30
  seconds, one step either side). Its secret is drawn by the server,
  shown once as a QR code and a key to type, and kept sealed
  (XChaCha20-Poly1305) with a key of the server's own,
  `data/keys/secrets.key`: never in the database, so never in its daily
  copies. A code serves once: the last step used is kept, and an older or
  equal one is refused.
- **Recovery codes**: ten, of twelve symbols each (about 54 bits), shown
  once when the app is added or when new ones are asked for (the old
  ones then serve no more), kept as HMAC-SHA256 tags under the server's
  key, each good once.
- **Security keys and passkeys** (WebAuthn, `webauthn-rs`, pure Rust):
  added on the website's account page, where they also sign in. The
  server keeps their public credential (nothing secret), its counter
  and a name. A browser only lets a page use them over HTTPS (or on
  `localhost`), for the site it is on: a server offers them where its
  public URL allows (`MfaInfo::passkeys`). The game cannot ask a key
  itself: it opens `/valider` on the server's own website (an address of
  another site is not opened), shows a code of four digits that the page
  asks for first (a link alone, sent by someone else, approves nothing:
  five tries), and asks every two seconds whether the key approved it;
  then it gets its session.
- **Trusted devices**: a computer (90 days) or a browser (30 days, in a
  cookie scripts cannot read, `__Host-` over HTTPS) that gave a second
  factor and asked to be trusted skips it, the password still asked
  for. The database keeps the SHA-256 of their token, their name and
  when they were used; their owner sees them on the account page and
  takes them back, which ends the sessions they opened.

Signing in is versioned (`ServerInfo::sign_in`): games that know it use
`/sign-in`, then `/sign-in/code`; the website `/web/login`, then
`/web/login/code`. Older games use `/login`, unchanged, which refuses an
account with a second factor, or that needs one now, telling them to
update: no older game gets round it.

The game signs in the same way where the server says it can: the
password, then a code (`Screen::SecondFactor`), the computer trusted
unless the box is unticked. Its token goes to the system's own store
(Windows' Credential Manager, a Linux desktop's Secret Service) or,
where there is none, to `secrets.json` in the game's configuration
folder, readable by its user only (`crates/game/src/secrets.rs`); a
demo, a capture or a preview keeps it in memory. It is never in
`config.json` nor in the log. An app is added on the website's account
page, which the game opens when the server asks for one
(`Screen::Enrol`).

What is asked of accounts without a second factor is the operator's
choice (`--mfa`): offered only, recommended at sign-in (put off a month
at a time), or required from a day on (`--mfa-deadline`). Before that
day it is asked for at each sign-in; after it, a session of an account
without one can only add one (everything else answers `MfaRequired`):
nobody is locked out, nor let in without it.

Guessing goes nowhere: a sign-in waits five minutes for its second
factor and takes five codes; ten wrong ones on an account in an hour,
and it takes no more for the rest of the hour, its owner told that
someone knows their password. Only whoever gave the right password
gets that far, so nobody else can keep an account out this way.

An administrator cannot take a player's second factors away: the
website has no way to. Whoever runs the server can, from its command
line, for someone who lost their phone and their codes: `rustine-server
mfa-reset USER` mails the account's owner first (without an SMTP
server, nothing is asked), and the factors go three days later, every
session with them, unless the owner keeps them, from the mail's link,
their account page, or by signing in with a second factor meanwhile.
Each step is in the journal and mailed.

`data/keys/secrets.key` is made at the first start, readable by the
server's user only. Lost, the apps' secrets and the recovery codes
cannot be read again: the server refuses to start without it once the
database holds anything sealed with it. Back it up with the data, apart
from the database's copies.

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
| two-step verification on, off; new recovery codes | the owner | yes |
| a recovery code used | the owner | yes |
| a device trusted | the owner | yes, with its name |
| a device taken back | the owner | no |
| a security key added | the owner | yes, with its name |
| a security key taken away | the owner | no |
| ten wrong second factors in an hour | the server | yes |
| second factors asked to go, kept, gone | the operator, the owner | yes |

The log says the same, without anything secret: no password, no token,
no code. `rustine-server reset-link` refuses to make a link it cannot
note in the account's journal.

## What comes next

Players' data the server keeps without being able to read it, and
servers that prove who they are: each part will be described here as it
comes.
