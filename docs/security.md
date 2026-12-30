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
  answer either way, and a mail to the address's owner. Nor whether it
  is banned: an administrator may ban an account's address (its user
  name typed again, and a reason, which is mailed to its owner), and
  asking for an account with it, or giving it to an account, answers
  as ever, with a mail to the address that it serves no account here.

## API keys

- An administrator may make a key for a tool, on the admin page
  (`rustine_net::keys`): 32 random bytes behind `rk_`, shown once, kept
  as its SHA-256, sent as a bearer token. It does one kind of thing only
  (`Scope::Feedback`: read the players' reports, their logs and pictures,
  and answer them; never delete one; `Scope::Proposals`: list the tracks
  members propose and download them; never publish nor decline one;
  `Scope::Riding`: how many ride now, and by name only its maker and
  those they follow, as anyone sees whom they follow), and stands for the administrator
  who made it while they are one and their account is active: a key never
  logs in, never makes a key, never reaches an account's pages.
- Its making goes in its maker's security journal and is mailed to them;
  any administrator may take a key back, and its maker's journal says so.
  The page shows when each was last used, never the key.

## Passwords the server never sees

Where a server says `sign_in` 2 (`rustine_net::proof`), the password does
not leave the player's computer:

- The game, or the website's pages, stretch it with Argon2id (64 MiB,
  three passes, the password in Unicode NFC) and a salt of the account's
  own, 16 random bytes; HKDF-SHA256 then draws from the result a **proof**
  (`rustine/v1/auth`), which is sent instead of the password, and another
  key (`rustine/v1/kek`) that never leaves the computer: the key the
  player's data will be sealed with (`crates/vault`'s `password.rs`).
- The server keeps the salt, the costs, and an Argon2id hash of the
  proof (`users.kdf`, `users.auth_verifier`), as it kept the password's.
  The proof is as good as a password to sign in with: whoever holds a
  copy of the database learns no more than before, and the password, which
  players use elsewhere too, is never seen nor logged.
- `POST /api/v1/sign-in/kdf` tells anyone the salt and costs of a name: a
  name that is no account gets a salt of its own all the same, drawn from
  the server's key, the same each time. User names are no secret here.
- The game refuses costs lower than those it makes accounts with: a
  server asking less would guess passwords more easily from what it keeps.
- The website's pages do the same with the same code, compiled to
  WebAssembly (`crates/vault-wasm`, `scripts/make-vault-wasm.sh`,
  `web/vault.wasm`, run in a worker by `vault.js`): a test of the server
  runs that file against the game's code, so a stale one fails the checks.
  Its content security policy allows `'wasm-unsafe-eval'` for it.
- **An account made before** keeps its password until a game that knows
  proofs signs in to it: the game sends the password one last time with
  its new keys, which the server takes once the sign-in is over (after
  the second factor, if the account has one: whoever knows the password
  alone cannot change it this way). The password's hash is then replaced
  by a hash of random bytes, every other session ends, and the journal
  says so (`password_shielded`). A password chosen from then on on the
  website (a new one, a reset) is set as its keys too.
- From then on, a game too old for proofs is told to update
  (`update_required`), at login and wherever it would send a password. A
  game that saw an account take proofs remembers it (`trust.json`) and
  never sends that password to that server again, whatever it asks.
- **The limit**: the website's scripts are the server's. Whoever runs it
  could serve others that send the password away; the game, signed, cannot
  be changed that way. And the proof crosses the network as a password
  did, inside TLS.

## The vault

What a player keeps on their server sealed with a key the server never has
(`rustine_net::vault`, `crates/game`'s `vault.rs`), where the server says
`vault`:

- The game draws the vault's data key (32 random bytes) at the first
  sign-in that gives the password, and keeps it twice on the server,
  wrapped (XChaCha20-Poly1305, the account's name as associated data): by
  the key the password gives (`rustine/v1/kek`, which never leaves the
  computer) and by a **recovery key** of 128 random bits, shown once to the
  player (26 symbols of Crockford's base32), to be noted, copied or saved
  in a file of their choice. The game keeps the data key with its other
  secrets (the system's store), so that a remembered session opens the
  vault without the password, and forgets it when the player logs out
  or is forgotten on « Qui roule ? »; "Changer d'utilisateur" keeps it.
- Items are sealed with the data key, each under a context naming its
  account and kind (`rustine/v1/item|<user>|<kind>`), and kept by
  revision (a change names the revision it replaces: two computers do not
  undo each other's). What it holds today: the weight. The server keeps
  them as they come, a few kilobytes each, 32 at most, and cannot open
  them.
- **A new password** wraps the data key anew in the same request (the
  game, or the website with the game's code in WebAssembly): nothing else
  is sealed again. A password changed without it, and **a reset**, which
  cannot do it, lock the vault: the next sign-in asks for the recovery
  key, unless the computer still holds the data key, which it then wraps
  with the new password itself. Without either, the player may give the
  vault up (`DELETE /me/vault`, mailed): what it held is lost, and the
  game starts a new one with the weight it kept.
- A new recovery key can be drawn from the game's settings (mailed); the
  old one opens nothing any more.
- The weight older games told with their settings (telemetry) is no
  longer kept, and erased from what was (`telemetry::UNKEPT`, hourly).
- **The limit**: the server reads every ride as it comes (its power, speed
  and grade), from which it could estimate a weight. And the website's
  scripts are the server's, as for passwords.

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
`config.json` nor in the log. Each rider who signed in on a computer
keeps their session there, under their server and name: whoever sits
at it opens them from « Qui roule ? », as anyone at the computer of a
single rider opened theirs before, and nothing of a rider opens before
they are chosen. "Changer d'utilisateur" keeps the session of who steps
aside; "Oublier", on their card, takes it away with their trusted
device's token and their vault's key, as logging out does. A rider may
ask for a code of four figures before anyone opens theirs from « Qui
roule ? » (on their profile in the game): kept in `riders.json` as an
HMAC-SHA256 under a salt drawn for it, never as typed; every third
wrong one waits 30 s, and "Code oublié ?" asks for the password
instead. It keeps someone at the computer from going on as somebody
else by mistake, and is no more than that: whoever reads that file
tries the ten thousand codes at once, and whoever has the computer's
account has its secrets store; the game says so where the code is
given. An app is added on the website's account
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

## Who a server is

Every server has an identity: an Ed25519 key it makes at its first start
(`data/keys/instance.key`, readable by its user only; back it up, lost,
the server is another one to the games that met it). It is the key
federation will sign the messages between servers with too; the keys
that sign the game's updates (minisign) and a directory's list are
others. Every signature says what it is for (`rustine/<purpose>/v1`),
then each field with its length (`rustine_net::identity`).

- **Proof.** A game reaching a server draws 32 random bytes and asks it to
  sign them with its address, its handle and the time
  (`GET /api/v1/identity?challenge=`): a recorded answer serves nobody
  else. With the proof come the server's earlier keys, each signing the
  next (`rustine-server identity rotate`).
- **The directory.** A directory (`--directory`) signs each instance it
  lists (handle, address, key, until when: 90 days) and its whole list
  (a week, with the keys it revoked) with a key of its own
  (`--directory-key`), never fetching an instance's address: an instance
  is listed with its key from the listing its server prints and signs
  (`rustine-server identity`), pasted in the proposal. Games carry the
  directory's public keys (`RUSTINE_DIRECTORY_KEYS`: one in use, one put
  aside), check the list before reading it, and leave out what it did
  not vouch for.
- **What a game makes of it** (`judge`). At an address the directory
  lists with a key, the server must prove that key, or one it rotated to
  from it: it is official. Not listed (an address typed, a server on a
  local network), it is unofficial, said on the login screen, and its
  key is remembered (`trust.json`, beside the game's configuration). A
  key that changes without the old one having signed the new, a server
  that is not the one the directory lists, a key the directory revoked:
  the game stops on a warning before anything of the player's (their
  session, their password) is sent, and goes on only if they say so. A
  server older than identities proves nothing: it is said, and works as
  it did.
- **Rotation and revocation.** A key rotated is followed by the games
  that met the server; a directory listing it needs its new listing. A
  key stolen is revoked by the directory's administrators: games refuse
  any server proving it. A server outside the directory whose key is
  stolen can only rotate, and the thief could too: what a directory
  adds.

The proof is not bound to the TLS connection: it shows that whoever
answers at that address holds the key, which catches another server
put in its place, not one that relays to it. TLS does the rest.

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
| address banned, account disabled | an administrator, named | yes, with the reason they gave |
| Strava linked or unlinked | the owner | no |
| two-step verification on, off; new recovery codes | the owner | yes |
| a recovery code used | the owner | yes |
| a device trusted | the owner | yes, with its name |
| a device taken back | the owner | no |
| a security key added | the owner | yes, with its name |
| a security key taken away | the owner | no |
| ten wrong second factors in an hour | the server | yes |
| second factors asked to go, kept, gone | the operator, the owner | yes |
| password proven from then on (a game's sign-in) | the owner | no |
| vault made, locked by a new password, opened again | the owner | no |
| new recovery key; vault given up | the owner | yes |

The log says the same, without anything secret: no password, no token,
no code. `rustine-server reset-link` refuses to make a link it cannot
note in the account's journal.

## Rides, sealed

A game whose vault is open sends a ride's samples twice
(`NewActivity::sealed`): as they are, which the server reads once to
work out what it keeps readable (what the ride adds up to, its best lap
on its route's board, its best efforts: `crates/server`'s
`api/activities.rs`), and sealed with the vault's data key under the
ride's own context (`rustine/v1/ride|<user>|<ride>`, the samples' JSON
compressed), which is all the server keeps of them, with the SHA-256 of
what was sealed.

- Strava's tokens, which the server must use with the game closed, are
  sealed with the server's own key (`data/keys/secrets.key`), not the
  player's: that is no zero knowledge, but they are no longer in the
  database's copies as they are (`docs/strava.md`).
- Strava needs the ride as it is: a ride that goes there by itself keeps
  a copy as it came (`clear_samples`) until Strava has it or will not
  take it; one sent there on demand comes with its samples, which must be
  those sealed (their SHA-256).
- Rides kept before are sealed by the game once its vault is open (a
  hundred a session, the latest first): it reads one as it was kept,
  seals it, and the server lets its copy go once the SHA-256 of the
  samples sealed is that of its own, and once it needs it no more (a ride
  of an older game whose route it may yet put it on the board of, a best
  effort not worked out, a sending to Strava on its way).
- What is deleted is overwritten (`secure_delete`). The daily copies keep
  a ride as it was for 14 days; the copy made before a migration, 30.
- A game too old to open a sealed ride is told to update
  (`update_required`), and so is the FIT file asked of the server for
  one: the game makes it itself.
- **The limit**: the server reads every ride as it comes, and keeps what it
  works out of it; whoever runs it could keep more. The seal protects the
  samples kept from a copy of the database, not from the server itself.

## Logs

Neither the server's log nor the game's holds a secret: no password nor
its proof, no token (a session's, a trusted device's, a link's, Strava's),
no code, no key, no weight, at whatever level `RUST_LOG` asks for. Our
own lines never say one. What dependencies say at most is held down
whatever `RUST_LOG` asks: at `trace`, ureq dumps the bytes it exchanges
(`ureq_proto`, `debug` at most) and tungstenite the request that opens a
ride together (`tungstenite::handshake`, the game). The game's log matters
the more as a report carries its end to the administrators.

What they say instead is what tells why somebody cannot connect: the
game's log, how each call of reaching a server and signing in ended
(`api.rs`' `told`: where to, how long it took, the server not reached and
why, with the names of the proxy variables set, never their values; a
refusal's status and code; an answer it could not read, by its kind and
size, never itself), what the server says of itself, how the password
was stretched and how long it took, whether a trusted device's token
went with it (never the token); the server's, at each request, who asks
(its `User-Agent`, cut short: the game's version, or the browser) and
the code of a refusal, as well as the lines it always had of a sign-in
(the account's name, a wrong password, an account not active, too many
attempts).

The tests hold it:

- every server of a test (`crates/server`'s `testutil.rs`) logs at
  `trace`, as a server with `RUST_LOG=trace` does, and keeps every secret
  that goes by: what fields such as `password`, `proof`, `token`, `code`,
  `secret`, `codes`, `by_password`, `envelope` or `weight_kg` hold in what
  is sent and answered, a bearer token, a cookie, a mailed link's token,
  Strava's tokens; after each request, and at the end of the test, none
  may be in its log. Every journey the server's tests make is checked so,
  the ones to come too;
- the game's (`logfile.rs`, `presence.rs`): a sign-in, a call with a
  session and a ride's connection, logged at `trace` as the game shell
  logs, keep their proof and tokens out, which the same at `trace`
  without what the game holds down lets through.

The setup code is the exception, written to the server's log to be read
there; and a server without an SMTP server writes its mails there, their
links with them, as it says when it starts.

## Going back to an older server

A server before 0.58 knows nothing of all this, and going back to one
once this one has run is no way back:

- an account that proves its password cannot sign in there: the hash it
  finds of the password is of random bytes;
- an account with a second factor signs in there without it;
- Strava's tokens are sealed (`tokens_sealed`) and the columns it reads
  are empty: no ride goes to Strava;
- a sealed ride cannot be opened there.

Going back is the older server with the copy of the database made
before the migration (`data/backups/rustine-schema<N>-<time>.db`, kept
30 days): what came since is lost.
