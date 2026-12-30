# `crates/server`: the server and the website

What `crates/server` holds, part by part, and the rules each part
keeps. `CLAUDE.md` keeps the crate's boundaries and points here: read
the part you are about to change first (search this file), and keep it
true in the commit that changes the code, as `CLAUDE.md` itself.

`crates/server`: axum + SQLite (rusqlite, bundled) + Argon2. No secret
is ever logged, at any level: every server of a test logs at `trace`
and fails on a secret it saw go by (`testutil.rs`: a field that carries
a new kind of secret goes into its `SECRET_FIELDS`), and what a
dependency dumps of the bytes it exchanges is held down whatever
`RUST_LOG` says (`quiet` in `main.rs`, the game's `logfile::QUIET`;
`docs/security.md`, "Logs"). Session
tokens are stored as SHA-256 hashes; the first account needs the one-time
setup code printed in the log. A password is proven, never sent, where
the server says `sign_in` 2 (`rustine_net::proof`, `docs/security.md`):
the game or the page stretches it with the account's salt, the server
keeps a hash of the proof; an account made before gets its keys at a
game's sign-in (after its second factor), and older games are then told
to update; a game that saw it never sends that password again
(`crates/game`'s `proven.rs`, `trust.rs`). It also serves the website from
`crates/server/web/` (built into the binary; no inline script or style,
the content security policy forbids them), `/download/` and `/healthz`.
Behind its pages, hills under a sky that turns from day to night with
cyclists riding along them (`sky.svg`, written by `scripts/make-sky.py`,
animated by SVG alone), still (`hero.svg`) for a reader who asks for
less motion; the home page's opening and closing pictures are the
owner's photos from the game's photo mode (`img/`, each also twice as
large), and its routes are shown by their travel posters in the
reader's language (`img/affiches/<lang>/`), in a row
drawn in a random order that chevrons scroll sideways (`index.js`); so
is its FTP section, the Col du Lurenberg's three posters (its map, the
test, the col); a poster clicked opens large over the page darkened
(a link to its large picture where scripts do not run; `site.js`, as
the guide's pictures do); all made from `assets/posters/` (its README).
Where a place has several pictures, the next fades in over the one
shown, both in one cell of a grid (`.stack`), never measured in whole
pixels: laid over in pixels, it stood a fraction off, and the picture
moved back into place as it went.
Its pages are templates rendered in the reader's language (`i18n.rs`:
`{{key}}`, `{{base}}`, `{{>nav}}`): the one the address names
(`/de/compte`), else the browser's; `?lang=de` redirects there. A link
inside a page starts with `{{base}}`. `users.lang`, set from
`Accept-Language` when a user registers (or signs in, where an account
older than it has none), then only by their choice (`PUT /me/profile`:
the game's language, their profile, their account's page, "Langue"), is
the language their mails are written in and their games speak: a device
in another language never changes it.
Schema changes are new entries of `MIGRATIONS` that only add (columns,
tables). Docker files in `deploy/server/`.
Accounts are asked for, verified by e-mail, then approved
(`api/register.rs`, `api/admin.rs`; whole journeys tested in
`api/flows.rs`). Three rules hold everywhere: a stranger never learns
whether an address has an account (same answer, and a mail to its
owner); tokens sent by mail sit in the URL fragment and are used by a
POST, never by opening the link; the website's session is a cookie that
only this site's own pages can use (`extract.rs`). The mails (`mail.rs`),
in the reader's language, are plain text and the same in HTML in the
website's colours with its logo, its message on paper between the
website's hills (`assets/mail-logo.png`, `mail-sky.png` above it and
`mail-hills.png` under it, made by `scripts/make-icons.sh`:
pictures above and under, never behind, which many mail readers do not
show, Outlook on the web among them), what people typed escaped, a
version's name in bold in the HTML of the mail that tells what is new;
each has its own `Message-ID`. Web pages put what people typed in the page
as text (`textContent`), never as HTML. The account's page and the
administrators' (`/compte`, `/admin`) show one section at a time, from
a menu beside it (a row of tabs on a phone; `site.js`' `sections`), the
one the address names (a mail links to `/admin#feedback`); the way
around the site shows an administrator logged in their page, which the
server renders (`{{admin_hidden}}`). A member logged in finds their
profile in the way around the site and no longer how to ask for an
account (`{{member_hidden}}`, `{{guest_hidden}}`, as the server renders
them; `site.js`' `navMember` follows every `GET /me`). `/profil`
(`profil.js`) is what a member finds of themselves: their card, their
rides as the server keeps them (never their seconds; a `.fit` only
where they are not sealed), who they follow and who follows them, and
what they achieved, worded by the page in the game's own words
(`[js.achievement]` of the server's catalogues, copied from
`crates/game/locales`' `[achievements]`: a test fails on an achievement
without its words or its badge there; the catalogue itself from
`GET /achievements`, `rustine_net::achievements::listed`). `/guide`
(`guide.html`) is the game's manual, for players: its pictures are the
game's own screens in the three languages (`img/guide/<lang>/`, made by
`scripts/make-guide-shots.sh` from a debug build: again after a change
to a screen it shows), its list of what there is to achieve written by
the server from the same catalogue and words (`i18n.rs`'
`achievements`), its section of the devices supported (`#devices`,
kept true with `crates/hub` and `compat.rs`: what each kind does, what
is on trial, what not yet), and a text of a page holds no markup but a
link (a key's name is the page's to dress). `/sitemap.xml` lists the pages that
do not say `noindex`, in the three languages with their alternates, on
a server that knows its address; a page for members or administrators
says `noindex`. The administrators see when an account was last used
(`users.seen_at`, noted at sign-in and with a session, every ten
minutes at most) and the version of the game it last played with
(`users.game_version`: the game's `User-Agent`, `Rustine/<version>`;
never a browser's); an administrator's account labelled "Admin", one
linked with Strava "Strava" (`AdminUser::strava`), whose link an
administrator takes back ("Revoke Strava",
`DELETE /admin/users/{id}/strava`: its tokens given back to Strava,
noted in its journal), and above them how many are linked of how many
the application takes (`GET /admin/strava`, `StravaCapacity`). The
accounts (but those asked for, which wait above them) are labelled
where they cannot log in ("Disabled", "Refused", "Address to verify" in
grey, "Banned" in red), each folded down to its line (its picture, its
names, its labels, its address) until unfolded, what an administrator
folded or unfolded kept while the list is drawn again (`admin.js`'
`foldable`, as the reports), chosen by state (one at a time), by what
they have (Strava, a second factor, an administrator's: all those
pressed) and by a word of their names or address. An administrator
bans an account's address (`POST /admin/users/{id}/ban`, `BanRequest`:
its user name typed again, which a dialog asks before its button bans,
and a reason): the account is switched off whatever it was, its
sessions and the links mailed to it end, its owner is mailed the reason
(`mail.banned`) and its journal says it (`EventKind::Banned`); the
address goes into `bans` (with the account's name then, the reason, who
and when), where it stays when the account is deleted, until an
administrator lifts it (`GET /admin/bans`, `DELETE /admin/bans/{id}`,
the pane's list of banned addresses). Meanwhile no account is made with
it and none takes it, answered as for an address that has an account,
the owner told by `mail.banned_address`; the account is switched on
again only once its ban is lifted (`ErrorCode::AddressBanned`).

`home.rs` is the home page's pictures (`rustine_net::home`): the game's
own two until an administrator gives others on the admin page, which
frames each in the page's shape (`web/crop.js`: a canvas, dragged and
zoomed, no library); a WebP or a JPEG of exactly 1240 × 698, and the
same twice as large, read without being decoded and kept with nothing
but the picture in it (`picture.rs`), in the data directory (`home/`),
served with the website's own (`/img/shots/`). They are one lot: the
page shows two of them drawn at random, never the same, one at its
opening and one at its close (one alone at its opening, the game's own
at its close), and where there are more its script changes one, then
the other half a turn later, never both at once, each to a picture
neither shows, laid over it and fading in, never the page between them
(`index.js`, `.shot.over`), not for a reader who asks for less
motion. Their list is anyone's too (`GET /home/shots`: where each is
served and what it shows, nothing of an administrator's, none on a
server that keeps none): the game shows them on its Accueil, before
anyone is in.

`api/keys.rs` is the administrators' API keys (`rustine_net::keys`,
`docs/security.md`, "API keys"): made on the admin page for a tool,
shown once, kept hashed, each for one kind of thing (`Scope::Feedback`:
read and answer the reports, `extract::FeedbackReader`;
`Scope::Proposals`: list the proposed tracks and download them, never
publish nor decline one, `extract::ProposalReader`; `Scope::Riding`: how
many ride now and, of their names, those its maker sees riding anyway,
`social::riding_count`, `extract::RidingReader`), worth what their
maker is.

What waits for the administrators is counted for them, and nothing
more (`GET /admin/waiting`, `rustine_net::api::AdminWaiting`, a server
that says `admin_waiting`): the accounts asked for whose address is
verified, and the reports nobody has said anything of yet, each with
its newest, so that a game waiting in the notification area tells an
administrator of a new one (`rustine_game::away`) without listing
anybody.

`api/feedback.rs` is what players tell the administrators
(`rustine_net::feedback`): a problem their game met, a comment, or
something wrong they saw on a route (from the photo mode: what they
wrote, which it needs, where it was, `Place`, and its picture, a JPEG
sent apart once by its sender, `report_pictures`, checked by its first
bytes), kept with the end of the game's log when it came with it (what
a page of the website sends says `web` where a game says its version,
and nothing of a system); each
mailed to the administrators, who alone read them, on the admin page,
and say where each stands with a word to its sender (`ReportStatus`,
`/answer`: the sender mailed); a player reads theirs again, with their
route proposals, on their account's page (`/me/feedback`, `#reports`).

`api/telemetry.rs` is what players let their game tell
(`rustine_net::telemetry`): kind by kind (their devices with their
firmware, their play time and settings, their computer), chosen with
the account (`users.telemetry`, nothing at first, offered when asking
for one) and changed from the game's settings; a report keeps only what
is consented to, per computer (a number the game drew), and what is
taken back is erased at once. Only the administrators read it, on the
admin page.
A rider's profile (`PUT /me/profile`, `rustine_net::api::Profile`):
their first and last names, asked for with the account (on the
website's form, and the game's where the server says `profiles`), which
only they and the administrators read; the name others see, made of
them at first (`short_name`: "Léa M."), then chosen again once in
`RENAME_DAYS`; where they ride and their page at Strava
(`strava_athlete`: only `https://www.strava.com/athletes/<number>`),
which members see on their card (`/riders/{name}`); their picture
(`/me/avatar`): a PNG the game made, square, `AVATAR_PX` at most, kept
with only its header, palette, transparency and pixels (never what a
photo says of itself), shown to members (`/riders/{name}/avatar`) and
taken away by an administrator if need be. Everything is checked
before anything is kept.

`directory.rs` is the directory of instances (`--directory`): read by
anyone, proposed to by this server's players, decided by its
administrators. It never fetches an address it is given.

`presence.rs` is riding together (`rustine_net::ride`, a WebSocket):
the server relays where each game says its rider is, bounded, and
simulates nothing (but plays back its virtual riders, below); one seat
per account, on the track or in the room
of a route (`?route=`, a digest of its name and length: the server
never learns which route), each hearing only those of its own, and
the signs a rider sends them from the icons' menu (`Emote`, one every
`EMOTE_EVERY_S` at most, the rest let go).

`virtual_riders.rs` is the virtual riders a room has while a game that
asks for them (`?virtual=1`) rides there (the owner's wish of
2026-11-30): each rides an outing of the room again, once, whole, then
leaves as a rider whose ride ends, and another comes in its place
5 s to a minute later (`Pack::turnover`, the owner's wish of
2026-12-02: up to 0.90 each rode one lap again and again, setting off
anew at its line). Its outings (`Outings`, read off the server's
threads, `outings_of`, only for a room without them yet) are, first,
the latest whole rides of the room kept as they came
(`db::virtual_rides`: never a sealed one, which the server cannot
read and asks nothing more of; at least five minutes, on a trainer;
its distance at each second, the seconds standing at its end let go
and but three before it set off, `ride`), on a route from where it
began along it (`activities.route_from_m`, kept since 0.91; the start
for a ride kept before), its laps going round; and, where a room has
fewer than three of those, the latest laps of its board whose trace is
kept (`db::virtual_laps`): on a route a lap, the road whole, on the
track a chain of 15 to 40 of them (`Pack::chain`, each next lap one
that sets off within 1 m/s of how the last one ended, else the
nearest, laid end to end on one clock, `chained`). The track's are
under `track_room`; only an active member's, every member's alike:
nothing of whose outing it is goes with it, which keeps it anonymous,
the owner's word; an outing that goes back, or averages under 12 km/h,
let go. A route's length is its laps' (the shortest trace's: a trace
ends at most a second past its line); a route without a lap has none.
They are as many as the route's length says (`how_many`: four on the
track, one every 2.5 km of a route, 3 to 12), each under a name and a
country it draws together (`PEOPLE`: common names of fourteen
countries, none of a champion's), in colours it draws (no climber's
dots), with a user name no account can have (`~` and its number).
`presence.rs` makes them with the first game that asks
(`Room::join_asking`), sets them off on its first word
(`Pack::set_off`), each on its way: ahead and behind it in turn on a
route, up to a fifth of its length (300 m to 3 km), where its outing
passes within its first four fifths (the whole rides first, else the
next, wherever it then is), round the lap on the track, 15 to 60 % into
its outing; one that comes later sets off at the start of its own
(standing, where the ride did), on a route where it began, on the
track round the lap as far as it can from the riders there
(`Pack::away`). It plays each back (on the track from the finish line,
`TRACK_FINISH_M`, laps adding up; on a route along it, a lap from its
line again), to the games that ask only, at the relay's pace, telling
them of those who leave and come (`Left`, `Joined`), with no line
(each game chooses it) and no watts; a second game that asks finds
them where they are; they go with the last that asked. `GET /ride/rooms` tells a member how many
ride each room, and how many virtual riders with them
(`rustine_net::ride::RoomCount`), nothing of who. Whole journeys in
`api/boards_flows.rs`.

`remote.rs` is a rider's phone as a remote for their game
(`rustine_net::remote`, a WebSocket, `/remote/ws?as=game|phone`, on a
server that says `remote`; the companion, `docs/crates/companion.md`):
the server relays between an account's own game and its own phones, and
nothing more. What the game says of the ride on (`Status`, what its HUD
shows) and what came of an ask (`Done`) go to that account's phones;
what a phone asks (`Command`) goes to that account's game; each end is
told who of the account is there (`There`), and a word an end may not
say (`Word::said_by`), or that does not read, goes nowhere. Nothing of
it is kept nor logged, and nothing of a rider reaches anyone else, an
administrator no more than anyone (tested). One game an account, the
latest to come (two games of one account take the seat from each other,
as on the track), and a few phones, the oldest giving its seat to one
too many; a phone that reads slowly misses where the ride stood, which
is said again in a moment, not its seat; words beyond so many a second
are let go, and only a flood loses its seat. With a cookie, only this
site's own pages get there, as on the track. The privacy page says it
(`connections_remote`). Whole journeys in `api/remote_flows.rs`.

`api/meetups.rs` is rides with friends, agreed on beforehand
(`rustine_net::meetups`, on a server that says `meetups`; whole
journeys in `api/meetups_flows.rs`): a rider hosts one (a title, a
road as riding together names it, its room and its name, an hour, and
whether those riding it stay together) and asks along riders linked
with them, one following the other who said yes, either way: a
stranger, nobody or oneself refuses the whole, with one answer for
all. A guest says yes or no, and otherwise until it is long begun; the
host calls it off (`called_off`: kept until its guests are told, then
with the others a week past its hour, `forget_old_meetups`). Host and
guests see it with who was asked and what each said, and nobody else:
somebody else's is a 404. The phones of those concerned are told
(`db::take_meetup_news`, `Pushed::Meetup`, a kind riders turn off,
`push_meetups`): who is asked along, its host and who said yes a
quarter of an hour before, who did not say no when it is called off,
each once. The privacy page says it (`rides_meetups`). The server
starts nothing at its hour: the games of those who come hold their
riders at the line until then, and keep them together where it says
so (`crates/game`'s `meetup.rs`); it only times no lap of a ride that
says it was ridden so.

`push.rs` and `api/push.rs` push notifications to riders' phones
(`rustine_net::push`, `rustine_push`; the companion subscribes,
`docs/crates/companion.md`), on a server that has somebody to answer
for them (`Settings::push_contact`: the sender of its mails,
`--mail-from`, else its website where it is encrypted; else nothing is
pushed, and `ServerInfo::push` says no key). A phone subscribes
(`PUT /me/push/subscription`: the address its system's push service
gave it, its public key and its secret, checked before anything is
kept; a few phones an account, an address one phone's, whoever
subscribes it last) and its rider says of what they are told so, a
kind at a time (`GET`/`PUT /me/push`: follows, bravos, first places,
who rides). Every few seconds, what riders are told of that was not
pushed yet goes to their phones (`db::take_unpushed`: the notices and
the first places lost, `pushed`; never twice whatever becomes of it,
not what was taken back, seen in the game first or turned off, and
nothing that happened before a phone subscribed), and now and then who
started riding goes to those who follow them (`started_riding`, from
who is on the track and the routes: once a rider, again an hour later
at least, nobody for two minutes after a start, when every game comes
back having started nothing). A notification says what happened, never
words (`Pushed`: the notice, or who rides and in which room): the phone
words it. It is encrypted for the phone alone (RFC 8291), signed as the
server the phone subscribed to (VAPID, the key pair `keys/push.key`,
made at the first start), and sent to the phone's push service, which
cannot read it: only to a known push service's address
(`rustine_net::push::audience`: Google's, Mozilla's, Apple's,
Microsoft's, in https), an address being what whoever subscribes
gives; never anywhere else. A subscription its service knows no more
is forgotten, and the log says so with the service's own words, which
name no phone (a phone that gets nothing has no other trace; a
refusal is said the same way). Nothing of a subscription nor of what
is sent is logged (`endpoint` and `auth` are among the tests' secrets). Pushing blocks:
on the blocking pool, never while holding the database. The privacy
page says it (`account_push`). The tests talk to a push service of
their own (`--push-url`, hidden, as Strava's), which a phone of theirs
opens what it was handed with (`api/push_flows.rs`).

Every page is a phone's too (the end of `theme.css`, under 720 px; the
owner's wish of 2026-12-27): the way around folds behind a button (the
browser's own popover, `_nav.html`: no script, and side by side where a
browser knows none), a page's margins go to what is read, what is
touched is 40 px high at least, fields are in 16 px (an iPhone zooms a
page on a smaller one), an account's sections slide under the thumb with
the open one kept in sight (`sections`, `site.js`), and the hills are a
sheet of the screen's size, as an iPhone holds no background still. A
change to a page is looked at there as on a computer.

`web/app/` is the companion as a web app, for a phone that has no app
of its own (an iPhone: the owner's wish of 2026-12-27, confined to
that use, not the whole website). It is one page, `/app/` (`site_file`:
a folder's address is its `index.html`), which a phone installs on its
home screen: its manifests, one a language as the name under the icon
is theirs (`manifest-<lang>.webmanifest`), say `scope` and `start_url`
`/app/`, so that the icon opens nothing else, nothing of the way around
the site shows in it, and a link to the rest opens in the browser; the
content security policy lets a page load its manifest
(`manifest-src 'self'`). The page is the profile's own, laid out as an
app (`app.css`: a bar, its pages one at a time, their tabs at the
bottom): it loads `profil.js` unchanged, which finds there the
elements it fills (the rides, the riders followed and their rides,
what was achieved, the sign-in of the site's pages), and `app.js` adds
what a phone is for: the first page (who asks to follow, the rides
with friends to come, answered, called off and planned there on a page
of their own, who of those followed rides now and where, what the rider
is told of, seen once shown a moment), how to install it (a browser
offers nothing by itself on an iPhone), signing out; and the remote,
while its page shows: a line to `/remote/ws?as=phone` with the site's
own cookie, the ride's figures, the cameras the game says it has, the
signs, the gears, a session's next step at a second press, a picture,
the end of the ride once confirmed, the screen kept on where the
browser lets it. The roads, for a friend's ride and for one to plan,
are named by the server (`GET /meetups/roads`: the track, Listenbourg's
own, the routes shared, by their rooms), as a page holds no route file.
It is for a phone or a tablet: on a computer (whose first pointer is a
mouse) the page says so, with its address to scan (`/app/qr.svg`, from
the server's public address, never from what was asked for) and the way
to the site; a tablet with a mouse beside keeps it. A page the tabs do
not lead to has its own way back: an app installed
has no browser's button. The download page offers it, first on an
iPhone. Its
notifications are the browser's own Web Push, which is what the server
sends (`push.rs`): the rider ticks a box, on their touch the browser
asks its leave and subscribes with the server's key
(`ServerInfo::push`), and the server is told the address and the keys
as a phone's app tells them (`PUT /me/push/subscription`; again at each
start, and taken back at a sign-out or when the box is unticked). A
worker (`sw.js`, whose reach is `/app/`) shows what is pushed, the app
open or not: the browser opens the message, the worker words it in the
rider's language with the texts and the roads' names the page left it
in the browser's cache the last time it was open (`leaveTexts`: a
worker reads no page), and always shows something, as a browser takes
the subscription back from an app that shows nothing. On an iPhone the
browser subscribes only once the app is on the home screen (iOS 16.4):
the page says so. Seen on 2026-12-27 in Chrome on Android with Google
Play services 26.49: subscribed, and a bravo shown seconds later. The
texts are the site's (`web.app`, `js.app`, the profile's own for the
rest); the icons, the patch to the edges of its square
(`scripts/make-icons.sh`).

`api/activities.rs` keeps rides (`rustine_net::activity`): a game names
each ride itself, so one sent twice is kept once; the session it
followed judged again on its samples as they come, sealed or not
(`session_results`: what it came to, the session as ridden, what the
achievements count of it; one not to be judged let go, the ride kept;
whole journeys in `api/training_flows.rs`), given back with the ride
to its rider (`ActivitySummary::session`); the samples are
stored compressed beside what they add up to, or, from a game whose
rider's vault is open, sealed in it (`NewActivity::sealed`, read once
as they came to work out what is kept, then only the seal kept, a copy
as they came for Strava until Strava has it; rides kept before sealed
again by the game, `PUT /activities/{id}/sealed`, once the server needs
them no more; a game asks for them sealed, `?sealed=1`, and opens them,
`crates/game`'s `vault.rs`); a rider's rides are shown
to nobody else, administrators included (somebody else's is a 404),
but to the followers they accepted, and to them only what each adds up
to; and their fastest whole lap of a route on a trainer that
followed at least half the road's grade all along it (the samples'
`grade_pct`, `MIN_GRADE_PCT`; a ride of a game before 0.50 does not
say, and its laps count; never a ride whose riders stayed together,
each drawn towards the others, `NewActivity::together`, as the game
says of a meetup's where its host ticked it: neither its laps nor its
climbs are timed, `lapped`), which the server works out from the samples (`Samples::best_lap_s`, the route's
length said by the game, and where along it the ride began when not on
its line, `NewActivity::route_from_m`: a lap is from the line to the
line; a game before 0.49 said none: its rides go
on the board of the route shared under their route's name, as long as
its file says it is, when they come, when it is shared and every hour,
`place_old_rides`), goes on that route's board with their name,
and how that lap went, second by second (`lap_traces`,
`Samples::best_lap_trace`: the distance from its line, nothing else
of the ride), a ghost every member may ride against
(`GET /routes/ghost`; older rides traced by the hourly housekeeping,
`trace_old_laps`; of one kept sealed, the game that opens it says how
its lap went, `PUT /activities/{id}/lap`, taken only where it is the
lap the board knows); and each rider's best up each climb of the
route, as the games find them (`NewActivity::climbs`, `poi::climb_spans`,
timed by the server from the samples, `Samples::best_climb_s`, the same
rule as a lap; `climb_times`, `Board::climbs`), the fastest over 90
days with their name painted on the road before the top (`painted.rs`,
`crates/godot`'s `painted.rs`; `--painted NAME` shows it), for every
member to see (`api/routes.rs`' `board`: each active rider's
best over 90 days and since the beginning, and the stars riders gave
it, shown only as their average; a route is its room there, the
digest riding together names it by, shared or not, whole journeys in
`api/boards_flows.rs`). The velodrome's track has its board too
(`rustine_net::ride::track_room`): a ride without a route is on it,
its laps timed from the finish line (where a game says it set off
past it, `route_from_m`, else `TRACK_FROM_M`, where the games up to
0.88 set off), and the rides on the track kept before it had a board
go on it as the old routes' do, those whose samples the server reads
(`place_track_rides`); of those it keeps sealed, the game that opens
them gives their seconds back once (`GET /activities/unplaced`, `PUT
/activities/{id}/placed`, `vault::place_old_track`), taken only where
their SHA-256 is the one the server kept, timed, and not kept. A best lap is kept to the tenth
and to the hundredth too (`best_ds`, `best_cs`, `Samples::best_lap_ds_from`,
`best_lap_cs_from`, `Time::time_ds`, `time_cs`), which rank the boards,
a ride kept before by its tenths, or before those its seconds
(`LAP_KEY`): the laps already kept are not timed again, as the server
does not keep where on the track a ride set off. `api/social.rs` is who follows whom (`rustine_net::social`, whole
journeys in `api/social_flows.rs`): to follow is to ask, and nothing of
a rider shows before they said yes; who says yes may follow back at
once (`?follow_back=true`, `rustine_net::social::Accepting`, on a server
that says `follow_back`: the game's box « Suivre en retour », ticked at
first), the asking being the other's yes, which the privacy page says; a follower sees a ride's summary
(`FeedRide`: never its seconds, its file nor where it went) and may
give it a bravo, whose ride it is sees who did; a rider not active,
oneself or unknown is a 404 alike. Members find each other by name
(`/social/riders`), as riding together shows their names already. A
follower is told who of those they follow rides now (`/social/riding`,
`RidingNow`, on a server that says `riding_now`: the room of their
route, how far along, how fast, as `presence.rs` has them; nothing
kept, and nothing of anyone who did not say yes), to go and ride beside
them.
A rider is told (`notices`, `/social/notices`) of who asks to follow
them, who said yes, who gave a bravo, who took their first place on a
route's board (over 90 days or since the beginning: `firsts_lost`, a
table beside `notices`, whose numbers it gives below zero; the
velodrome's track, which has no route, under `ride::TRACK_ROUTE`,
which the mail and the game word in their language): once each,
no longer once taken
back (done again, it is the same notice, seen and mailed as it was),
and by mail unless they turned that kind off (`/me/mails`) or saw it
in the game first: not at once, but all of a rider's in one mail once
nothing more came for five minutes, or half an hour after the first
(`notices.rs`, every minute); those mails have a budget of their own,
a few an hour to anyone (`Mailer::notify`), never taking the place of
an account's. What is new is mailed too, on Monday mornings at most
once a week (`news.rs`): each version a server runs is kept with what
`release-notes/mail/` says of it (a line a thing, its emoji first, in
the three languages, written with the change like the release notes),
and a member hears, in one mail, of those that came since they were
last told (and since they joined), unless they said no; and of the
routes shared new since (`route_news`, a table filled when a route of
a name not shared yet is, never by a route replaced nor one shared
before it; `db::route_news`), each with its poster in the reader's
language made a small JPEG (`news::small_poster`, the `image` crate),
an inline picture of the HTML above its line (`Mail::pictures`). A line
that starts with 🛠️ (`rustine_net::version::FOR_ADMINISTRATORS`) is
what a version changes for whoever runs the server: never in the
players' mail (a version with nothing else is not named there), nor in
the manifest the game reads (`scripts/make-manifest.sh`; the game leaves
it out of an older one too, `Offer::news_in`), but in a mail of its own
to the administrators, the same Monday morning (`news::administrators`,
first: the first time, from where the players' mail left them, which
said it all before; `users.admin_news_until`), which one turns off on
the website's administration page, « Mes mails » (`GET`/`PUT
/admin/mails`, `AdminMails`, `users.mail_admin_news`). `/stats` adds
up what all the members rode, for the game's home page; the website's
shows the same sums to everyone (`web.rs`' `together`: kilometres,
metres climbed, hours, no names; how many members waits until they are
more). Both also add up the work at the pedals (as many kilocalories)
and the turns of the pedals, on a trainer only
(`activities.pedal_turns`, counted from a ride's cadence; an older ride
sealed since is told by its mean cadence over the time it moved).

`training.rs` and `api/training.rs` keep the training plan a rider
follows (`rustine_net::training`, `plan_enrolments`, `plans_finished`;
for them alone): its next item done by a session the server judged,
in its order and ridden `DONE_PM` through, or by an FTP taken from a
test; a reminder mailed on a day a session is suggested, at the hour
the rider chose in their time, once that day, only where they asked
for one (`remind`, every minute). Whole journeys in
`api/training_flows.rs`.

`api/fitness.rs` keeps a rider's FTP and highest heart rate as they
take them (`fitness_marks`, the latest theirs, how and from which ride),
works out what each ride says of them when it comes (`activities.bests`;
older rides by the hourly housekeeping, `measure_old_rides`), offers
what the rides of 90 days say and remembers what was declined
(`fitness_declined`); with the year they were born and their sex (on
their profile), all for them alone (whole journeys in
`api/fitness_flows.rs`).

`achievements.rs` works out what riders achieve
(`rustine_net::achievements`: a catalogue of keys and their tiers,
Listenbourg's own roads ridden whole among them, their rooms from
`rustine_world::corridor::roads` and the col's, a
secret one kept so until reached) from what the server keeps (what
rides add up to, their bests against the FTP of their day, the best
watts held 3 s, 20 minutes and an hour and the kilowatt-hours made,
on a trainer only (the owner's wish of 2026-12-13; the 3 s, `peak`, a
ride's `peak_w`, worked out when it comes and for older rides by the
hour's work where the server still reads their seconds, those sealed
since told by the 5 s of their bests; each of its tiers named after a
machine that draws as much, a mixer to a nuclear power station, the
owner's wish on his page « Idées »; it took the place of 0.94.0's 5 s,
`sprint`, which the server lets go), the
catalogue's sessions as it judged them, their efforts at the FTP or
above counted where ridden at the FTP of their day, the boards,
bravos, proposals, fitness marks), never from what a game
says, but for the souvenirs (`Def::souvenir`, shown apart as such):
the rides whose game said it saw a rainbow, a shooting star,
lightning, falling snow or the night (`activity::Souvenir`, kept with
the ride, `activities.souvenirs`); a tier kept with when it was first
reached, never lost;
measured again when a ride comes, when a rider or another member
looks, and every hour. A badge is cast in its tier's metal, bronze to
the legendary (`Def::metal`, `Listed::metals` for the website), but
one done again, whose three tiers are stars, silver, gold with the
third (`Def::stars`: the times ridden, led, tested…; the owner's
canvas of 2026-12-14, with its scales, none to be had all in a
fortnight); the Col du Lurenberg ridden under an hour is gold from its
first star (`achievements.gold`, `Got::gold`, kept as a tier is). The
migration that brought them put each tier kept before on the new
scales, as what it proved reaches there (a kilometres' first, 100 km,
let go: measured again, the rider has what they reached). Each rider says who sees theirs
(`users.achievements_audience`: their accepted followers at first, or
every member) and puts three on their card (`users.showcase`), which
every member sees either way (`api/achievements.rs`; whole journeys in
`api/achievements_flows.rs`).

`api/routes.rs` shares routes with the members
(`rustine_net::routes`): an administrator sends a route file from the
website's admin page, the server reads it as the game does
(`rustine_world`) and keeps it gzipped in the data directory
(`routes/`, out of the database and its daily copies); a file of the
same name replaces the route, and keeps its travel posters (a WebP a
language, an administrator's to give and take back on the admin page,
one at a time or many at once, each file named after its route and
its language, `Chaussée Jules-César.fr.webp`; beside the route's file:
`routes/<id>.poster.<lang>.webp`, listed in `SharedRoute::posters`). Members list them and download them,
nobody else. A member may propose a track for a route
(`api/proposals.rs`, `rustine_net::routes::NewProposal`, from the
website's account page or the game): a GPX file, read by
`rustine_world::gpx` to know what it is (a kilometre at least), kept
gzipped in the database until an administrator decides, the
administrators mailed; one downloads it from the admin page, makes its
route with the importer, out of the server, and publishes that file
from the proposal (`POST /admin/routes?proposal=`): the route then says
whose track it was (`SharedRoute::author`, the member's name while
they are active; replaced later, it still does), a community route.
Declined, or published, the track is let go and its member told by
mail; a deleted account takes its proposals along, not its routes.
What a server stores about people is said on its privacy page
(`web.privacy` in the catalogues): a change to one is a change to the
other.

`strava.rs` and `api/connections.rs` send rides on to Strava
(`rustine_net::connections`, `docs/strava.md`), with the application a
server's administrator registered. A linking starts in the game, or
from the account's page, "Services connectés" (`compte.js`, which opens
only Strava's own address, as the game does; a member also proposes
another service to the administrators there, a comment), and
ends on the website's `/strava` page, which names the account and
links nothing before a click: what Strava sends back does not say who
started. Strava's tokens stay in the database: never in an answer,
never in the log, and given back to Strava when a link or an account
goes. Strava lets an application link so many athletes
(`--strava-athletes`, `App::athletes`): once that many accounts are
linked, a link is refused before the player goes there
(`ErrorCode::StravaFull`), but for an account linked already. Calls to
Strava block: on the blocking pool, and never while
holding the database (`state.db()` is not re-entrant: a function that
takes it says so). Rides on their way are a queue in the database,
worked by one task; the tests talk to a Strava of their own
(`api/strava_flows.rs`), which is also how a new call to Strava gets
tested.
