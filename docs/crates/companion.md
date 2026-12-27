# `crates/companion` and `companion/`: the companion, a phone's app

What the companion holds, part by part, and the rules each part keeps.
`CLAUDE.md` keeps its boundaries and points here: read the part you are
about to change first, and keep it true in the commit that changes the
code, as `CLAUDE.md` itself.

The companion is an Android app for a rider's phone (the owner's wish,
his page « Idées »; a native app, his choice of 2026-12-24): their
profile, their rides, the riders they follow, what they are told of. It
is two things: `companion/`, the app in Kotlin (Jetpack Compose), which
draws; and `crates/companion`, a library in Rust the app loads, which
talks to servers and remembers. Its package is
`net.sw_servers.rustine.companion`, for ever; its name under its icon,
« Rustine Compagnon » in French and « Rustine Companion » in English and
German (`companion/app/src/main/res/values*/strings.xml`: the one text
that is not in the catalogues, Android reads it before the app runs).
Android 8 at least.

## `crates/companion`: what the app asks and remembers

Made of the game's own (`rustine_game`: its client `api::Client`, its
sign-in `proven`, `trust`, `menus::identity`, its secrets, its folders,
its words), so that the phone and the game talk to a server the same
way: a change to how the game signs in is the app's too. To a server it
says it is `RustineCompanion/<version>` (`rustine_game::api::named`):
never the game, whose version a server's administrators see an account
last played with.

Kotlin and Rust say two things to each other, through two native
methods (`android.rs`, the only `unsafe` code allowed in the crate, on
their export alone: the owner's choice of 2026-12-24, as for
`crates/godot` and `crates/vault-wasm`): where the app's folders are,
the phone's language and its name, once (`start`); then requests and
their answers, in JSON (`ask::answer`). `{"ask": "sign_in", …}` in;
out, `{"ok": …}` or `{"error": {"kind", "message", "code"}}`, the
message worded for the player in the language in use. A call blocks
until the server answered: Kotlin makes it off the thread that draws. A
request is never logged, only its name (it may carry a password); the
app's log goes to Android's (logcat, `rustine-companion`), nothing below
`info`, whoever says it (at `trace` a dependency dumps the bytes it
exchanges, the proof of a password among them).

`session.rs` is who is signed in and where: the server chosen, what it
proved of itself, the account's session. What is remembered from a run
to the next is `companion.json` in the app's folder, nothing secret (the
server's address, the user name, the account's language; what a newer
app wrote there is kept as it is); the session's token and the token of
a phone trusted to skip the second factor are kept with the game's
secrets (`rustine_game::secrets`), under the keys the game keeps its
own. Tests remember in memory only.

`ask.rs` is the requests. Signing in is the game's: the server asked to
prove who it is and judged against the directory's signed list and the
key remembered of it (`reach`: an impostor or a key that changed stops
on a warning, the player's to decide, `trust_anyway`; no password's
proof goes to a server not reached, nor to one that did not prove who
it should be, tested), the password stretched on the phone and proven,
never sent (`sign_in`), the second factor (`code`; a security key in a
browser, `browser` then `wait`, its page opened only if it is the
server's own), the phone trusted to skip it. A server that knows a
session no more ends it on the phone too (`Kind::Session`: the app goes
back to signing in). The app speaks the account's language once it
knows it, the phone's until then, as the game does.

`views.rs` is what the app's pages show, ready to draw: a server's
answers (`rustine_net`) said as the game says them
(`rustine_game::menus`' `rides`, `people`, `achievements`: a ride's day
and what it adds up to, who did what, what an achievement takes), in
the language in use, so that the phone and the game tell a rider the
same things in the same words; Kotlin words nothing of them itself.
Someone followed who rides now is placed where the phone can name the
road: the track, the server's shared routes and Listenbourg's own roads,
by their rooms (`places`); a phone holds no route file, and a room of
anything else is "a route". A rider's picture is kept in the app's
cache under the server's name, theirs and when it last changed, and
asked for only where their card says they have one. A user name goes
through `rustine_net::rules` before it goes into an address or a file's
name.

`remote.rs` is the phone's end of the remote (`rustine_net::remote`,
`rustine_game::socket`): a line to the server, open while the app's
remote is shown and the app in front (`Ask::RemoteOpen`, `RemoteClose`;
a session over closes it too), on a server that says `remote`. Kotlin
asks what it shows (`RemoteNext`, which waits for the line's next word
a second at most, off the thread that draws): where the line stands,
whether a game of the account rides, and the ride worded as a HUD's
(`Seen::said`: the figures, a dash where the game has none, the cameras
this app can name with the one in use, the signs, the gear, the
session's step as the game worded it); what came of an ask is said
once. `RemoteSend` asks the game for something
(`rustine_net::remote::Command`, as the game reads it). Nothing of a
ride is kept on the phone.

`push.rs` is notifications on the phone (`rustine_net::push`): the
phone's keys (`rustine_push::Keys`), drawn when the rider says yes and
kept with the app's secrets, a pair an account, of which the server is
given the public key and the secret that goes with it (`PushBegin`,
then `PushSubscribe` with the address Android's push service gave);
what that service hands the app is opened here and worded as the game
words it (`PushOpen`, `views::pushed`: which kind it is, a few words
above, what happened; nothing for what does not open or cannot be
worded), without asking the server anything: where someone rides is
named from what was last read of the server's roads, kept in the app's
cache (`places.rs`). Saying no, or signing out, unsubscribes the phone
and forgets its keys. `PushSettings` and `PushSet` are of what the
account's phones are told, a kind at a time.

`texts.rs` is the app's own texts, in French, English and German
(`locales/`, as the game's and the server's): Kotlin is handed them
whole in the language in use (`Ask::Texts`) and reads them with its own
`t("key")`, `tr("key", "name" to value)` and `trn("key", n)`; this
crate with `texts::t` and `texts::tr`. Tests fail on a key one language
lacks, a key asked for (in the Kotlin sources or here) that does not
exist, and a text nobody uses. The game's own texts are read here under
another name (`game(…)`), which that test does not look for.

## `companion/`: the app

A Gradle project in text files (Kotlin, Jetpack Compose, Material 3;
the versions of its plugins and libraries in
`gradle/libs.versions.toml`): one activity, no XML layout.
`scripts/companion.sh` builds both halves: the library for Android with
cargo-ndk, into `app/src/main/jniLibs/` (not committed), then the app
around it with Gradle (`GRADLE`: no wrapper is committed), for the ABIs
`ANDROID_ABIS` says, signed with Android's debug key for a trial, or
left unsigned (`ANDROID_UNSIGNED=1`) for `scripts/sign-apk.sh`, with the
game's key (the owner's choice of 2026-12-24). It is compiled against
the Android platform its libraries ask for (`compileSdk`), which the
builder's SDK must hold: Gradle fetches nothing of Google's SDK.

`Core.kt` is the library as Kotlin sees it (`ask`, off the thread that
draws; `Failed` where nothing came of a request), `Texts.kt` the texts
(a screen is drawn again when the language changes), `Models.kt` what
the library answers, only what the app reads of it (a server's answers
only grow: what the app does not know is let go). `AppModel.kt` is what
the app holds whatever screen shows it: which screen is up, who is
signed in, what each tab shows; the screens (`ui/`) draw what it says
and word nothing but through the catalogues. The password typed is
never kept with a screen's saved state. Nothing of the app goes into
Android's backups (its folder holds the session's token).

The way in (`ui/Entry.kt`): the choice of a server (the directory's, or
an address typed), the password, the second factor, over the website's
sky and hills (`ui/Landscape.kt`). Signed in (`ui/Home.kt`), a tab each:
the first page (who asks to follow, who of those followed rides now,
what the rider is told of, seen once shown a moment, so that the server
mails no more of it), their rides and what each adds up to, the riders
(the rides of those followed and the bravo to give them, who is
followed, who follows, the search by name), the rides with friends to
come on the first page (`ui/Meetups.kt`, `rustine_net::meetups`: what,
when on the phone's clock, where, who hosts it and how many come, a yes
or a no for a guest, the calling off for its host once confirmed; and a
page to plan one: its name, its road among the track, Listenbourg's own
and the server's shared routes, its day and its hour, whether those
riding it stay together, who is asked along among those followed and
following), the ride on in their game
(`ui/RemoteTab.kt`, where the server relays it: what its HUD shows, and
what the Ride's pad would ask, a gear on buttons large enough for a
hand on the bars, a camera, a sign, the next step of a session at a
second press, a picture, the end of the ride once confirmed; the screen
stays on while a ride shows, and what came of an ask is said over the
page, which does not move under the finger), their own page (their
card, what there is to achieve). A pull down reads a page again; the gesture
back closes what is opened over the tabs. The app opens no address but
the server's own pages, a rider's page at Strava
(`https://www.strava.com/athletes/…`) and the source of its own version
(the Profile's « À propos », `ui/About.kt`: that it is free software,
where its source is, `start`'s `source`, and what it is made of, the
release's notices read from the package a line at a time, where a
release packed them). Its colours are the website's
(`ui/Theme.kt`), the same inks at night; its few icons are drawn in
`ui/Icons.kt`, no library of icons comes with it.

Notifications (`Push.kt`, the Profile's switches): the app holds none
of Google's code. It asks the push service the phone already has
(Google's, `Push.register`) for this phone's address for the rider's
server, with the server's key as its sender, which is how a browser
subscribes to Web Push on Android, and gives the server that address;
asked again each time the app opens, as the service may change it. It
asks as Google's own libraries do: bound to the services
(`com.google.android.c2dm.intent.REGISTER`), a message there and one
back. The same asking sent as an intent, which is how 0.100.0 asked,
gets no answer from the Google Play services of a phone (26.49; seen on
2026-12-27, where an emulator's 25.26 answered). The name it asks under
is one subscription's alone (`push::begin`: from the phone's own keys,
the same as long as they are kept, another once notifications were
turned off and on): the service gives an address back for a name it
knows, a dead one among them, which it then refuses (410) at the first
notification. A refusal and a silence are each said in plain words.
Trying it takes an emulator with the real services
(`google_apis_playstore`), as those of `google_apis` are older. What the service hands over (`PushReceiver`, which only it
may talk to) is what the server sent, encrypted for this phone: the
library opens and words it, and Android shows it, in a channel a kind
(the rider's to set in Android too), named in the account's language.
Nothing is subscribed before the rider said yes on that phone, Android
asking its own leave to show notifications the first time; a phone
without that push service is told so, and gets none.

Its own updates (`update.rs`, `Update.kt`, `ui/About.kt`'s
`UpdateCard`): a release carries the companion beside the game
(`companion-android-arm64` among the manifest's files,
`scripts/make-manifest.sh`), and the app asks for it as it shows, at
its start and when come back to, every ten minutes at most
(`AppModel.shown`: Android keeps an app alive behind the others for
days, and 0.100.0, which asked at its start alone, offered nothing
until then), as the game asks for its own, through the game's check
(`rustine_game::update::check_as` and `fetch_as`: the manifest signed
by a key the build was told, a strictly newer version, the file served
from where the releases are, its size and SHA-256 the manifest's). A
newer app shows on the first page and on the way to sign in (a server
may ask for it before it lets in): its version, what is new in a few
words in the app's language, a button. The library downloads it
(`update_fetch`, the bytes come so far asked meanwhile,
`update_progress`) into the app's cache, under a name of its own, and
Kotlin hands it to Android (`Installer`: its `PackageInstaller`, as the
game on a tablet does), which asks the rider and installs it over the
app, only if the same key signed both; the first time, Android's page
where the rider allows the app to install apps. A rider's no leaves
the offer as it was; a build told of no releases (a trial's) asks
nothing.

## The web app, for an iPhone

A phone that has no app of its own gets the same pages as a web app the
server serves, confined to `/app/` and installed on the home screen
(`crates/server/web/app/`, the owner's wish of 2026-12-27): it is the
website's, not this crate's, and `docs/crates/server.md` says how it is
made. What a page shows there is worded by the site's own catalogues,
as the profile page words it.

## Building it

`scripts/companion.sh` builds both halves: the library for the ABIs
asked (cargo-ndk), then the app around it (Gradle), signed with
Android's debug key for a trial, or left unsigned for
`scripts/sign-apk.sh` (`make companion-apk`, a release's: arm64 alone,
the notices packed as `THIRD-PARTY-NOTICES.txt`). The Java libraries
Gradle resolves for the package (`:app:javaLibraries`) are those
`companion/JAVA-LIBRARIES.txt` lists, which `make notices` adds to the
notices: the build fails where they are no longer those. The pipeline
builds it where it changed (`companion`), and for a release
(`companion-android`, signed with the Android game by `sign-android`,
published beside it by `rustine-deploy`): `docs/release.md`.
