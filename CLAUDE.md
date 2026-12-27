# Rustine

Open-source indoor cycling game for Linux and Windows, in Rust. The README
holds the pitch, the roadmap and the design; this file holds the rules for
working on the code. Machine-specific setup (where builds run, which machine
is next to the bike) lives in `CLAUDE.local.md`, which is not committed.

## This repository is public

- Never commit internal hostnames, IP addresses, credentials, tokens or
  personal data.
- Raw captures (`captures/`, gitignored) contain device addresses and serial
  numbers. Tests may use excerpts, with addresses and serials replaced.
- Strava and other API secrets never go in the repository or in the client:
  OAuth token exchanges go through the server.

## Layout and boundaries

Each crate's boundaries and the rules that hold across it are here. What
the large ones hold, part by part, and the rules each part keeps, is in
`docs/crates/` (`world.md`, `server.md`, `game.md`, `godot.md`,
`companion.md`): read
the part you are about to change first (they are long: search them),
and keep it true in the commit that changes the code. The detail of a
new thing goes there, not here: this file is read at every start and
stays short (Claude Code warns past 150k characters of instructions).

- `crates/proto`: wire formats only. No I/O, no async, no platform code.
  Every decoder has unit tests, ideally built from real captures. `fit.rs`
  writes a ride as a FIT activity file, from the public description of the
  format: Garmin's SDK is under a licence that does not go with the GPL,
  none of its code comes here (reading a file with it, out of the
  repository, to check ours is fine). A file says who made it
  (`fit::Maker`): Rustine, but the one a player imports into Garmin
  Connect says an Edge 830, as Garmin counts no independent maker's ride
  in a training load (the owner's choice of 2026-11-18). `fec.rs` is
  FE-C over Bluetooth (Tacx's service: ANT+'s Fitness Equipment pages in
  ANT messages), written from the public descriptions (openant,
  GoldenCheetah's, the community's), never from the ANT+ documents
  behind Garmin's adopter agreement.
- `crates/hub`: Bluetooth LE through btleplug (BlueZ on Linux, WinRT on
  Windows), tokio, and the `rustine-hub` CLI. `feed.rs` is what the game
  sees of the devices (a trainer's FTMS Feature read once connected: it
  holds a power asked, `Event::HoldsPower`; a cadence counted from the
  power service's crank, else the speed and cadence service's, else as
  the trainer says it); `control.rs` drives a trainer from what the game
  wishes (`Plan` decides what to write and when, tested without
  Bluetooth: a road, a gear, or a power to hold, ERG, within what the
  trainer says it holds and 1500 W, no road nor gear meanwhile and both
  at once after), with Zwift's protocol, FTMS, FTMS by resistance levels
  on a machine that takes no road (an exercise bike: the Domyos EB140 B;
  `Protocol::Levels`, the grade made a level, `level_share`, within the
  levels it says, 1 to 15 where it says none, on one byte where it
  refuses two, `Event::Resistance`; control asked again, every 3 s at
  most, where the machine says it took it back), or FE-C over Bluetooth where there
  is no FTMS (`DeviceKind::FecTrainer`, `Protocol::Fec`: Van Rysel's
  first D500, older Tacx; what it can do asked once it is driven, a flat
  road when it is handed back; tried on a D500 on 2026-11-28, which does
  not answer that ask: no ERG). Levels and the estimated power are on
  trial until tried on a bike (`feed::Options::trials`, the settings'
  `config::Trainer::trials`, unticked at first, from the next start;
  `rustine-hub trainer` has them): unticked, the game does exactly what
  it did before them (FE-C was on it up to 0.84); `erg.rs`'s `Guard` keeps a power held from stalling the
  legs (asked from 50 rpm, let go under 45 for 2 s until 65, a big rise
  over 3 s, or, `at_once`, only from the road); `rustine-hub trainer`
  goes through the same feed. A device
  that says nothing for 5 s is asked whether it is still connected
  (WinRT never ends the notifications of a device that is gone, which
  then stayed "connected" and was never connected again); a heart rate
  monitor silent for 15 s is subscribed to again, then let go
  (`Event::Silent`).
- `crates/sim`: physics shared by client and server. No I/O.
- `crates/workout`: structured training sessions (`rustine_workout`), no
  I/O: a session's parts (`model.rs`: steps and repeats of them, targets
  in thousandths of the FTP, a ramp's from one to the other, all out on
  a floor, or free, whole seconds, a range of cadence), the game's own
  (`catalogue.rs`: written from published protocols, Seiler's 4 × 8,
  Rønnestad's 30/15, Tabata's…, each with a key that never changes and
  a version a server judges a ride on; never a session copied from
  another game), and how a ride follows one (`run.rs`'s `Runner`: the
  ride's seconds held against it, its clock going on only while the
  rider pushes, a few seconds freewheeling counted once the pedals turn
  again; each second of an effort in its band or not, under it fine
  elsewhere, an all-out step judged on its mean; the seconds the trainer
  held the power, ERG, counted apart and judged as the others; a score
  out of 100 and a line for each part), and the plans (`plans.rs`: weeks
  of the catalogue's sessions and the FTP test, each plan with a key and
  a version; `schedule` suggests each item still to do on the next of the
  rider's days, in their order, never a hard one the day after another,
  in whole days of the rider's time); `zwo.rs` reads a `.zwo` file
  (Zwift's format, as the community describes it: never a session of
  Zwift's) into a session, what it does not know let go and counted. The
  ramp test is in the catalogue (`RAMP_TEST`: a minute at a time, 6 % of
  the FTP harder each; the FTP 75 % of the best minute). `road.rs` is a
  session's own road: its grade every few metres, from the intensity
  asked smoothed over a minute and a half (a gentle descent at an easy
  one, 8 % at the hardest; short repeats one climb), flat over the last
  seconds of a long effort, laid along by the game's physics at what is
  asked, so that its top falls where the effort ends (tested), a fifth
  more road after (in floats: nobody judges it). All of it in whole numbers: a server that runs
  it again on a ride's samples (`WorkoutRun::replay`) finds what the
  game found, to the last figure (tested).
- `crates/i18n`: the languages (French, English, German) and the
  catalogues of texts: TOML, dotted keys, `{name}` values, `one`/`other`
  forms for a number. No I/O; the game and the server embed their own
  catalogues (`crates/game/locales/`, `crates/server/locales/`). The
  countries' names (`[countries]` of the game's catalogues, the codes in
  `rustine_net::countries` and `crates/game/src/countries.rs`) are the
  Unicode CLDR's, written by `scripts/make-countries.py` (on the box,
  Babel): never by hand; their licence goes with the notices.
- `crates/world`: routes (a real road, its relief and its landscape): the
  file format and what reads it, no I/O and no engine. Listenbourg's own
  roads are made in code, the same file every time, each with a version
  changed with what it makes (`listenbourg.rs`, the Col du Lurenberg,
  pinned to the byte by a test; `corridor.rs`, a session's road and the
  routes of the lands: the Col du Firn, the Grand Erg, the Glutberg, the
  Voie céleste). The other route files are made by
  `scripts/import-route.py` from a GPX track and public data (one class
  per country, `France` and `Spain`, over a common pipeline: a change to
  the pipeline leaves a French route byte for byte as it was, unless it
  is meant to change it; `scripts/tests/` holds that, a village that
  does not exist whose route the importer has to write again, and
  `scripts/route-diff.py` says what a change moved in a real route).
  What a route takes from a source credits it in its `sources`, under a
  licence that goes with ours. A route made from someone's track is
  personal data: never in the repository, nor in a test (but the
  simplified line and profile on its poster, see Conventions). A new
  thing a file may say is optional, and a file that does not say it is
  read, drawn and ridden exactly as before. What the importer takes from
  which source, what reading a route puts right, and how the game builds
  and draws each thing: `docs/crates/world.md`.
- `crates/net`: API types and the rules both sides enforce (user names,
  passwords, versions, the countries a rider may say they are from:
  `countries.rs`, ISO 3166-1 and `XK`). No I/O. The server answers in
  English with an `ErrorCode`; the client words the code in its language.
  The API only grows:
  new fields are optional (`#[serde(default)]`), because a game meets a
  newer server before it updates. `activity.rs` is a ride: its samples, a
  column each, one value a second, what they add up to (worked out by the
  server, never taken from a game) and what makes them a ride; the
  session it followed, as ridden (`NewActivity::workout`) and as the
  server judged it again on the samples (`SessionResult::judge`: one the
  catalogue does not hold as sent, the rider's own, without its key).
  `fitness.rs` is what a rider's rides say of them (`Bests`: the best
  power over durations from 5 s to an hour, on a trainer only, and the
  highest heart rate held 5 s, its first minute left out; worked out by
  whoever holds the samples) and their FTP and highest heart rate: an
  effort of 8 to 60 minutes at `p` watts says an FTP of
  `p × (t / 1 h)^0.0467` (95 % of twenty minutes, 91 % of eight), and
  what the rides say is offered, never taken (`Fitness::of`: a rise as
  soon as a ride shows it, a fall only from three hard rides, the heart
  at 93 % of its highest, against an FTP six weeks old; an offer
  declined comes again a month later, or further).
- `crates/vault`: the keys of what is kept sealed (`rustine_vault`): a
  versioned envelope (XChaCha20-Poly1305), keys derived and tags (HKDF,
  HMAC-SHA256), and in `password.rs` what a password gives (Argon2id with
  the account's salt: a proof the server keeps a hash of, a key it never
  sees; a data key wrapped by it and by a recovery key). No I/O and
  nothing drawn at random (the caller gives it); it builds for
  WebAssembly. Secrets are zeroized and their `Debug` says nothing.
- `crates/push`: Web Push as a server sends it and a phone opens it
  (`rustine_push`): a message encrypted for one subscription (RFC
  8291), and the server's word that it is the one subscribed to
  (VAPID). No I/O; its test is the RFC's own example.
- `crates/vault-wasm`: `password.rs` for the website's pages,
  `crates/server/web/vault.wasm`, made by `scripts/make-vault-wasm.sh`
  and committed (again after a change to `crates/vault`: a test of the
  server runs the file against the game's code with wasmi, and fails on a
  stale one). Its exports take pointers into its memory: with
  `crates/godot` and `crates/companion`, the only crates where `unsafe`
  is allowed, on those exports only (the owner's choice of 2026-11-22).
- `crates/server`: axum + SQLite (rusqlite, bundled) + Argon2, and the
  website (`crates/server/web/`, built into the binary). No secret is
  ever logged, at any level: every server of a test logs at `trace` and
  fails on a secret it saw go by (`testutil.rs`: a field that carries a
  new kind of secret goes into its `SECRET_FIELDS`), and what a
  dependency dumps of the bytes it exchanges is held down whatever
  `RUST_LOG` says (`quiet` in `main.rs`; `docs/security.md`, "Logs").
  Session tokens are stored as SHA-256 hashes; the first account needs
  the one-time setup code printed in the log; a password is proven,
  never sent, where the server says `sign_in` 2 (`docs/security.md`).
  Schema changes are new entries of `MIGRATIONS` that only add (columns,
  tables). Docker files in `deploy/server/`. Three rules hold
  everywhere: a stranger never learns whether an address has an account
  (same answer, and a mail to its owner); tokens sent by mail sit in the
  URL fragment and are used by a POST, never by opening the link; the
  website's session is a cookie that only this site's own pages can use
  (`extract.rs`). The pages have no inline script or style (the content
  security policy forbids them), put what people typed in the page as
  text (`textContent`), never as HTML, and are templates rendered in the
  reader's language (`i18n.rs`: a link inside a page starts with
  `{{base}}`); a mail escapes what people typed. A rider's rides are
  shown to nobody else, administrators included (somebody else's is a
  404), but to the followers they accepted, and to them only what each
  adds up to; what the server works out (what a ride adds up to, laps,
  climb times, bests, achievements, a session judged again) it works out
  from what it keeps, never from what a game says (but the souvenirs,
  `Def::souvenir`, shown apart as such). Strava's tokens
  stay in the database: never in an answer, never in the log, given back
  to Strava when a link or an account goes; calls to Strava block: on
  the blocking pool, and never while holding the database (`state.db()`
  is not re-entrant: a function that takes it says so). The directory
  never fetches an address it is given; a phone's remote (`remote.rs`)
  is relayed between an account's own game and phones, and kept
  nowhere; a notification (`push.rs`) says what happened, never words,
  goes encrypted for the phone alone and only to a known push
  service's address; riding together relays and
  simulates nothing (its virtual riders, `virtual_riders.rs`, play back
  members' rides kept in clear, or laps of the boards, once each, under
  made-up names and countries, anonymous: the owner's wish of
  2026-11-30). What a server stores about people is said on its
  privacy page (`web.privacy` in the catalogues): a change to one is a
  change to the other. Whole journeys are tested in `api/*_flows.rs`.
  Each part (accounts, mails, the pages, rides, boards, social, notices,
  achievements, training, fitness, routes and proposals, feedback,
  telemetry, Strava, the weekly mail): `docs/crates/server.md`.
- `crates/game`: what the game is made of, whatever engine draws it
  (glam, no engine): the world a route or the track is built into
  (`geometry::FlatMesh`, one colour per face, and the builders: no art
  assets), what lives in it and the traffic, the hour and the weather,
  the ride (`RideSession::step`), the rider, the devices, what is asked
  of the trainer (`trainer::wish`, where the hardware rule below is
  kept), riding together, the menus' model (`menus/`: which screen is
  up, what it holds, what it asks the server), the game's services
  (server, updates, rides kept, shared routes, settings, log), its texts
  (`locales/`) and its command line. Its threads pass plain data; the
  game shell (`crates/godot`) calls its steps every frame and draws what
  they say. Nothing goes to the server without the player's word (a
  report, what telemetry they ticked); a ride's journal goes only to the
  server and the account it was ridden for; the session's token is kept
  with the other secrets (`secrets.rs`), never in `config.json`; the
  game opens an address the server gives only when it is Strava's own,
  and never sees a token. A new setting is a field whose default is
  what a first start has; a file written by an older or a newer game
  never loses the rest of what it says (tests in `config.rs`); an option
  a release brings that a player should hear of goes into `news.rs`.
  The game's speed comes from the power, never from the trainer's (but
  in a ride with friends whose host ticked that they stay together,
  `meetup.rs`: each game draws its rider towards the others, and such
  a ride makes no time on a board, the owner's choice of 2026-12-24). What
  lives and drives is placed with numbers drawn from positions (`dice`),
  the same at every ride and on every machine, and never stands or moves
  where a rider can ride; a car on the rider's road follows the rules of
  `traffic.rs`' `manners` (tested), which a change keeps true. Summer
  without snow is the world as it always was (tested). Each module (the
  screens, the HUD, sessions and the FTP test, riding together, the
  recorder, the hour, the weather, the sound, life, what is built by the
  road), and the options that show it (`--demo`, `--preview`…):
  `docs/crates/game.md`.
- `crates/godot`: the game, in Godot 4.7 (up to 0.26 it was a Bevy game,
  `crates/client`): a library Godot loads (godot-rust,
  `godot/rustine.gdextension`), whose `RustineGame` node (`game.rs`) is
  the root of `godot/main.tscn`. It draws what `rustine-game` says: the
  world, the light and the sky (`light.rs`, `shaders/sky.gdshader`, which
  `rustine_game::daylight`'s `Daylight::sky_from` mirrors: a change to
  one is a change to both, tested), life and traffic, the riders, the
  HUD (`hud.rs`, which tells Godot only what has changed, `hud_kit.rs`)
  and the menus (built in code from `rustine_game::menus`). Nothing of
  Godot leaves the main thread. The crate denies `unsafe` rather than
  forbids it: only `lib.rs`'s `entry` (with Android's `JNI_OnLoad`)
  and `gpus.rs` (ash; DXGI) may use it (the owner's choice of
  2026-11-21). `godot/` is the Godot project in
  text files: the game runs with `godot --path godot -- <the game's
  options>` once `cargo build -p rustine-godot` has built the library
  (in a fresh checkout, `godot --headless --path godot --import`
  first). How each thing is drawn, the materials and shaders, the
  loading, the keys and the Ride's moves, the screen reader, the start
  on another graphics card: `docs/crates/godot.md`.
- `crates/companion` and `companion/`: the companion, an Android app
  for a rider's phone (`net.sw_servers.rustine.companion`): the app in
  Kotlin (Jetpack Compose), which draws, around a library in Rust, which
  talks to servers and remembers, made of the game's own client and
  sign-in (`rustine_game`), so that both talk to a server the same way.
  Kotlin and Rust say requests and answers to each other, in JSON
  (`ask.rs`); the native methods that carry them are the crate's only
  `unsafe`, on their export alone (the owner's choice of 2026-12-24). What
  a page shows is worded in Rust as the game words it (`views.rs`); the
  app's own texts are catalogues as the game's (`locales/`, read by
  Kotlin with `t("key")`). No password's proof goes to a server that did
  not prove who it should be. The ride on in the rider's game shows
  there and takes what the Ride's pad would ask (`rustine_net::remote`,
  which the server relays between an account's own game and phones). `scripts/companion.sh` builds both halves
  (`make companion-apk` a release's, unsigned: the Android game's key
  signs it, the owner's choice of 2026-12-24); it updates itself as the
  game on a tablet does, through the game's own check. On a phone
  without such an app (an iPhone), the same pages are a web app the
  server serves, confined to `/app/` (`crates/server/web/app/`, the
  owner's wish of 2026-12-27: never the whole website).
  Each part: `docs/crates/companion.md`.
- `scripts/game.sh` builds the game a release is made of: the library of
  `crates/godot` (for Windows `x86_64-pc-windows-msvc`, through
  cargo-xwin; `make check` keeps building `x86_64-pc-windows-gnu`), then
  Godot's export of `godot/` around it (`export_presets.cfg`, which says
  the version the executable carries). `make linux-archive` makes the Linux game, which the manifest offers
  too; games on Linux say it is out and do not install it.
  `make android-apk` makes the Android game (tablets: `docs/crates/godot.md`,
  "Android"), with Google's SDK and NDK, unsigned: `scripts/sign-apk.sh`
  signs it where its key is, which builds nothing (a release's, in the
  pipeline: `ANDROID_KEYSTORE`; Android updates a game only with the same
  key, which is never to be lost).
  `godot/GODOT-COPYRIGHT.txt` is Godot's own list of what it is made of
  and under which licences, for the version the game is exported with:
  `make notices` adds it to ours.
- `installer/windows/rustine.nsi`: the Windows installer, per user, without
  administrator rights; `/S /UPDATE /STAY` is what the game runs to update itself
  while it stays open (the installer moves the running game and its
  library aside and says how far it is; `/S /UPDATE` alone, which waits
  for the game to close and starts it again, is what games up to 0.16
  run and must keep working; it takes away what a game built with DLSS
  left) (`crates/game/src/update.rs`: a minisign-signed manifest, a
  strictly newer version, a download checked against it; the manifest
  also carries what is new at more length, `news`, the weekly mail's
  lines of `release-notes/mail/`, which the game lists when it offers
  the update, each with its emoji, `Offer::news_in`, in a box that
  scrolls; without the mark that asks a mail reader for an emoji's
  colour picture, U+FE0F, which the game's fonts drew as a little box
  after some: `scripts/make-manifest.sh` leaves it out, and so does
  `NewsLine::of`; a release that says none has its short notes there;
  the companion asks the same manifest for its own file, through
  `update::check_as` and `fetch_as`, held to the same checks). A change to either goes
  through `make test-self-update` (Wine, two release builds), and
  `docs/release.md` stays true. `assets/icon/` holds the logo, and
  `scripts/make-icons.sh` makes the game's icons (`godot/icon.*`) and the
  website's from it.
- `.gitlab-ci.yml`: the pipeline (`docs/release.md`, "From a pipeline").
  The checks below on every branch, and a release from a tag, in an image
  of the tools that it builds itself (`deploy/ci/Dockerfile`: free
  software only, Godot and its export templates included; Microsoft's
  SDK comes from the runner, never from an image). The version is nobody's to edit: `semantic-release`
  (`.releaserc.yml`) works it out from the commits when a release is asked
  for, and `scripts/set-version.sh` writes it everywhere it is.
  `deploy/server/rustine-deploy` is all a pipeline may do on the machine
  of a server: it publishes a game only if its manifest is signed and
  names that installer (and that Linux archive). `renovate.json` says
  what Renovate proposes (godot-rust together, as it goes with a
  version of Godot: the one of `godot/project.godot` and of the
  pipeline's image).
- Shared logic goes in engine-independent crates; Godot only appears in
  `crates/godot` and `godot/`.
- A route is a profile (distance → elevation, grade, coordinates). Video,
  procedural 3D and real topography are interchangeable ways of showing it.
- Linux and Windows are both first-class: no platform-only dependency in a
  shared crate, platform code behind `cfg`, and the Windows target must keep
  building. Android is coming (`target_os = "android"` is not `"linux"`):
  the game keeps what it keeps where `rustine_game::folders` says, never
  in a folder of its own making.

## Hardware safety

- Nothing writes to a trainer unless the user asked for that command (an
  FE-C trainer is asked what it can do only once it is driven): in
  the game, while "the trainer follows the grade" is ticked
  (`config::Trainer`: ticked at a first start, at 50 %, as in Zwift, the
  owner's choice of 2026-11-17; never in `--demo` nor with
  `--simulate-power`; unticked, nothing is written); on its page of
  the settings, the measure of its delay, started by the player and
  only while that box is ticked (`latency.rs`: a flat road, then 8 %
  at once until the rider presses or for 6 s, four times); on the command
  line, `rustine-hub trainer` (a power to hold, ERG, only with `--power`
  or `p W` typed: FTMS's Set Target Power, or Zwift's
  `HubCommand.PowerTarget`, field 3, both tried on the owner's KICKR
  CORE on 2026-11-25, Zwift's the quicker). In the game, a power is held
  only in a session the rider ticked ERG for, on a trainer that says it
  holds one (`trainer::erg_offered`; never in `--demo` nor with
  `--simulate-power`), through `erg::Guard`; the trainer is the
  session's until it is over (a flat road between its powers where the
  box is unticked), then as the box says. `dump` only listens to
  trainers; its only write is `RideOn` to Zwift controllers.
- A phone's remote (`rustine_game::remote`, the companion) writes
  nothing to a trainer itself: a gear it asks for goes the way the
  keys' and the shifters' go, and only what that way writes is written.
- Never suggest or perform a controller firmware update: Zwift Ride firmware
  newer than 1.2.0 is locked to Zwift.
- Zwift-protocol virtual shifting ends when the game stops, when the box is
  unticked and when the trainer disconnects: the trainer is disconnected,
  FTMS reset first (`hub/src/control.rs`; KICKR CORE firmware 1.5.36 fixed a
  bug where the mode outlived the app). That stays true.

## Licence

Rustine is GPL-3.0-or-later (`LICENSE`, `license.workspace = true` in every
crate). Dependencies and any third-party code must be GPL-3.0 compatible:
MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0, LGPL and the like are fine;
GPL-2.0-only, proprietary or non-commercial licences are not. Godot is
MIT; what it is made of is in `godot/GODOT-COPYRIGHT.txt`, which the
notices carry. (Games 0.20 to 0.26 had NVIDIA DLSS under a permission
of the copyright holder, `LICENSE-DLSS.md` of those tags; it went with
them, and is no precedent.)

## Protocol sources

Protocol facts may come from public community work (see the README) and
from our captures. Do not copy code from projects under non-permissive
licences (BikeControl has been non-commercial since its `gpl3` tag):
reimplement from the facts. pymmog/virtual-cog's `zwift.proto` is in the
public domain (Unlicense) and is the reference for the Zwift trainer
protocol (`HubCommand`, `SimulationParam`, `PhysicalParam.GearRatioX10000`,
`HubRidingData`).

## Checks

All of these must pass before a commit (`make check` runs them):

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo check --release    # what only debug builds have (--preview) stays out
cargo build --target x86_64-pc-windows-gnu   # Windows must keep building
python3 -m unittest discover -s scripts/tests   # the route importer
```

A new dependency also goes through `make notices`, which fails on a licence
`about.toml` does not accept.

The pipeline runs all of this again on every branch and, where the
installer or the updater changed, both tests under Wine: a red pipeline
is to be looked at, not waited out.

Some changes take more, because `make check` cannot see what they touch:

- `companion/` (the app's Kotlin, which nothing of `make check`
  compiles): `scripts/companion.sh`, and a look at the app in the
  emulator; the pipeline's job `companion` builds it again.
- the installer, the updater, `scripts/game.sh`, or what the game is
  exported with (`godot/export_presets.cfg`): `make test-installer` and
  `make test-self-update`. While players may still have 0.26, a change
  to the installer also goes through `make test-self-update FROM=v0.26.0
  DLSS=1` (on the box: it builds that tag's Bevy game, with NVIDIA's
  SDK), the passage from the last Bevy game (`docs/release.md`).
- `deploy/server/rustine-deploy`: `deploy/server/test-deploy.sh`, which
  needs Docker (a registry and a server of its own, thrown away).
- `crates/server/web/`: a look at the pages in a browser, at a phone's
  size too.
- what the picture is made with (`crates/godot`'s `light.rs`,
  `video.rs`, `mesh.rs`, `sky.rs`, `shaders/`; `geometry.rs`): a ride captured in the
  full picture and in the light mode, by day and by night.

To see what the game looks like without a person in front of it, run it
with `godot --path godot -- --demo --screenshot shot.png` (add
`--server <addr>` instead of `--demo` to capture the menus, `--route
FILE` to ride a route; with routes in the routes directory and no
`--route`, a demo opens on the choice of a road; `--hour` and `--weather`
hold the hour and the weather, `--clean` leaves the HUD out) and look at the image; the log of a
`--screenshot` run says how many frames a second were drawn, and what a
frame of them took (from a frame to the next and the longest of them,
a jolt no mean shows; of which the game's own work, Godot getting the
picture ready, the processor telling the graphics card what to draw;
and the card drawing it: what is left of a frame is Godot's and the
driver's, and the wait for the card where the card is behind) and drew
(its draw calls and
triangles): how two builds, or two graphics cards, are compared
(`--still-life` leaves out all that lives and drives, to tell what it
costs, `--no-shadows` the shadows; `--measure FILE` adds that to a file, a line a run with the
graphics card, the picture and the options, as the log keeps only the
last two runs, and the line then also says how the run began: how long
the game took to be there and its route to be ready, and of all its
frames since, the longest and those of more than 50 ms, with the pipelines
compiled, which is what tells a first start from the next and one
rendering driver from another; Godot's own `--gpu-index N` and
`--rendering-driver vulkan|d3d12` draw a run on another card or with
another driver without touching the settings, and on Windows
`scripts/measure-drivers.ps1` runs them all, cold, Godot's caches for the
game emptied, then warm). It runs on
Mesa's software renderer (lavapipe) under Xvfb, slowly. A picture does
not show what flickers: `--screenshots 8` saves eight frames in a row,
and with the rider still (`--demo-power=-100`) what differs between
them does (`--screenshots-every 0.5` spaces them out, for what wavers
more slowly). The hidden `--hdr` keeps the window's picture as the
light is up to the screen (the HUD and the menus mixed over the world
as light mixes) and asks the screen for its high dynamic range, whatever
the settings say: what HDR changes, seen without a screen that shows it.
A capture of such a window is read in floating numbers and made a
file's along sRGB's curve, before it is brought to eight bits
(`screenshot::srgb8`). The menus and the HUD are to look the same with
it as without: a change to what they lay over the picture is captured
both ways.

## Conventions

- English for code, comments, docs and commit messages. What a player
  reads exists in French, English and German, and never in the code: a
  new text is a key in the three catalogues of its crate (`locales/`),
  a whole sentence with named values, never pieces glued together. The
  game reads it with `t("…")`, `tr!("…", name = value)` or
  `trn!("…", n)`; a page of the website with `{{key}}` (`web.key`), its
  script with `t("key")` (`js.key`); a mail is `mail.<kind>.subject` and
  `.body`. Tests fail on a key one language lacks, a key asked for that
  does not exist, and a text nobody uses. Tests read French (the default
  language there). The server never words anything for the game: it
  sends codes (`crates/net`).
- Conventional Commits (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`,
  `ci:`, `chore:`). The type is what the next version is made from: a
  `fix:`, a `perf:` or a `refactor:` makes a patch version, a `feat:` a
  minor one, and so does what breaks something (`feat!:`) before 1.0; the
  others release nothing. So a `feat:` is something a player or whoever
  runs a server gets, not a new test or a new job.
- `release-notes/` says what is new since the last release, in the game's
  three languages, three short lines at most
  (`scripts/check-release-notes.sh`): it is what a game shows when it
  offers the update, to people who are not developers. Its `mail/` says
  it again for the server's weekly mail, at more length (a dozen lines
  at most), a line a thing, each its emoji for what it is about, from a
  palette wide enough that a mail of several versions is no column of
  gears (the owner's wish of 2026-11-27): 🚴 riding, 🎯 training, 📅
  plans, 📡 devices, 📱 the game on a tablet, 🎮 the HUD and the menus, 🎨 the locker, 🏆 times,
  🏅 achievements, 📊 figures, 👥 community; 🗺️ routes, 🏡 villages and
  what is built, ⛪ heritage, 🚧 roads and junctions, 🚦 signs and
  markings, 🌳 trees and animals, 🌊 water, ⛅ weather and sky, 🌙 night,
  🚗 traffic, 🔊 sound, 📸 the photo mode, 🖼️ posters; 🖥️ the picture,
  ⚡ speed, 🔐 the account, 🔒 privacy, 🌐 the website, ✉️ mails, 📖 the
  guide, 👋 first steps, ⬆️ updates, 🛠️ administration (for the
  administrators of a server alone: their own Monday mail, never the
  players' nor the game's), ⚙️ a setting
  that is none of these, 🔧 fixes, last. The game lists the same lines
  when it offers the update, with its own fonts: the script holds the
  palette and refuses an emoji that is not of it, and a new one goes
  there once the update page (`--preview update`) is seen to draw it.
  Kept up to date the same way. What a player
  sees or can do, in everyday words: no technical term, nothing of how;
  several changes share a line, and fixes come last in a few words
  ("Corrigé : …"). A change players will notice is said there, in the
  commit that makes it, rewriting the whole so that it stays that short;
  the first one after a release starts the text again.
- Dependencies are declared once in the root `Cargo.toml`
  (`[workspace.dependencies]`) and lints in `[workspace.lints]`.
- Default rustfmt settings.
- Every route the website shows has its travel poster, in the series
  "Les parcours de Rustine" (the owner's wish of 2026-11-22): a new route
  gets the next number, on the series' template (its name large at the
  top, the place drawn below in flat low-poly shapes with the sun and a
  rider in coral, an ink band with where it goes, a line of what it is,
  its distance and climb as the website says them, its real profile, its
  line seen from above in the logo's patch, and "rustine" with the
  website's address small in orange, bottom right). The game's own
  places in Listenbourg have theirs in a series of their own, « Les
  routes du Listenbourg » (the owner's choice of 2026-11-25), on the same
  template and numbered apart: N° 1 the velodrome, N° 2 the Col du
  Lurenberg, N° 3 the Col du Firn, N° 4 the Grand Erg, N° 5 the
  Glutberg, N° 6 the Voie céleste, a region's route the next, and the
  map of them all (`Listenbourg-Carte`), on the website's home page in a
  row of their own (the Col
  du Lurenberg's first poster, A, `Main`, stays on the website's FTP
  row; the game shows N° 2 as the col loads), each in
  the three languages, which the game shows as the route loads
  (`listenbourg.rs`). Every poster has its
  English copy, and the travel posters, which the website shows, their
  German one. Their sources are in `assets/posters/` (its README says
  how they are seen, changed and exported), the copies written by
  `scripts/posters/translate.py`, and what draws their data and their
  pictures in `scripts/posters/`; a new route's poster goes on the
  website's home page too. A route's line and profile on its poster,
  simplified, with no coordinates nor scale, are the one thing of a track
  the repository holds (the owner's choice of 2026-11-22).
